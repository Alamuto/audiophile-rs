//! Junta os serviços: barramento de eventos, configuração, biblioteca, logs e diagnóstico.
//! A interface e o celular não chamam o banco: pedem ao motor e ouvem os eventos (§6.1).

pub mod audio;
pub mod config;
pub mod diagnostico;
pub mod logs;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use core_library::observar::{self, Observador};
use core_library::varredura::{self, Fase, Opcoes, Relatorio};
use core_model::Event;
use core_store::Banco;
use tokio::sync::broadcast;
use tracing::{info, warn};

pub use config::Config;

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use core_meta as _;
use core_pipeline as _;
use slsk_client as _;
use sync as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "engine";

/// Onde cada coisa fica no disco.
#[derive(Debug, Clone)]
pub struct Locais {
    /// `config.toml`
    pub config: PathBuf,
    /// banco, capas e logs
    pub dados: PathBuf,
}

impl Locais {
    /// Configuração em `%APPDATA%\Audiophile`, dados em `%LOCALAPPDATA%\Audiophile\nucleo`
    /// (o hub em Python usa `%LOCALAPPDATA%\Audiophile\hub`; os dois convivem).
    pub fn padrao() -> Self {
        let cfg = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Audiophile");
        let dados = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Audiophile")
            .join("nucleo");
        Self {
            config: cfg.join("config.toml"),
            dados,
        }
    }

    /// Tudo dentro de uma pasta só (testes, instalação portátil).
    pub fn em(dir: &Path) -> Self {
        Self {
            config: dir.join("config.toml"),
            dados: dir.to_path_buf(),
        }
    }

    pub fn banco(&self) -> PathBuf {
        self.dados.join("biblioteca.db")
    }
    /// Pacotes de tema, ao lado da configuração.
    pub fn temas(&self) -> PathBuf {
        self.config
            .parent()
            .map_or_else(|| PathBuf::from("temas"), |d| d.join("temas"))
    }
    pub fn capas(&self) -> PathBuf {
        self.dados.join("capas")
    }
    pub fn logs(&self) -> PathBuf {
        self.dados.join("logs")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    #[error(transparent)]
    Config(#[from] config::ErroConfig),
    #[error(transparent)]
    Banco(#[from] core_store::Erro),
    #[error(transparent)]
    Varredura(#[from] varredura::Erro),
    #[error("observar as pastas: {0}")]
    Observar(#[from] observar::ErroObservar),
    #[error("disco: {0}")]
    Disco(#[from] std::io::Error),
    #[error("{0}")]
    Arquivo(String),
}

pub type Res<T> = Result<T, Erro>;

struct Interno {
    locais: Locais,
    config: Mutex<Config>,
    banco: Mutex<Banco>,
    eventos: broadcast::Sender<Event>,
}

/// O motor. Barato de clonar; todos os clones são o mesmo motor.
#[derive(Clone)]
pub struct Motor(Arc<Interno>);

impl Motor {
    pub fn abrir(locais: Locais) -> Res<Self> {
        let config = Config::ler(&locais.config)?;
        std::fs::create_dir_all(&locais.dados)?;
        let banco = Banco::abrir(&locais.banco())?;
        let (eventos, _) = broadcast::channel(1024);
        Ok(Self(Arc::new(Interno {
            locais,
            config: Mutex::new(config),
            banco: Mutex::new(banco),
            eventos,
        })))
    }

    pub fn locais(&self) -> &Locais {
        &self.0.locais
    }

    pub fn config(&self) -> Config {
        self.0.config.lock().unwrap().clone()
    }

    /// Muda a configuração e grava o arquivo.
    pub fn mudar_config(&self, f: impl FnOnce(&mut Config)) -> Res<()> {
        let mut c = self.0.config.lock().unwrap();
        let mut nova = c.clone();
        f(&mut nova);
        nova.gravar(&self.0.locais.config)?;
        *c = nova;
        Ok(())
    }

    /// Quem quer saber o que acontece (interface, celular) assina aqui.
    pub fn assinar(&self) -> broadcast::Receiver<Event> {
        self.0.eventos.subscribe()
    }

    fn avisar(&self, e: Event) {
        // sem ninguém ouvindo não é erro
        let _ = self.0.eventos.send(e);
    }

    fn banco(&self) -> MutexGuard<'_, Banco> {
        self.0.banco.lock().unwrap()
    }

    /// Acesso de leitura ao banco, para consultas que o motor ainda não embrulha.
    /// A coleção montada para as telas (álbuns, artistas, gêneros, pastas), com as regras de artista
    /// da configuração.
    pub fn colecao(&self) -> Res<core_library::colecao::Colecao> {
        let c = self.config();
        let (linhas, pastas) = self.com_banco(|b| Ok((b.linhas_colecao()?, b.pastas()?)))?;
        let seps: Vec<&str> = c.biblioteca.separadores_artista.iter().map(String::as_str).collect();
        let exc: Vec<&str> = c.biblioteca.nao_separar.iter().map(String::as_str).collect();
        let raizes: Vec<String> = pastas.into_iter().filter(|p| p.na_colecao).map(|p| p.caminho).collect();
        Ok(core_library::colecao::Colecao::montar(linhas, &seps, &exc, &raizes))
    }

    pub fn com_banco<T>(&self, f: impl FnOnce(&mut Banco) -> core_store::Res<T>) -> Res<T> {
        Ok(f(&mut self.banco())?)
    }

    fn opcoes(&self) -> Opcoes {
        let c = self.config();
        let mut op = Opcoes::new(self.0.locais.capas());
        op.separadores = c.biblioteca.separadores_artista;
        op.excecoes = c.biblioteca.nao_separar;
        op
    }

    /// Acerta as pastas do banco com as da configuração: pasta nova entra, pasta tirada sai
    /// (com as faixas). Devolve (id, caminho) das pastas da coleção.
    fn acertar_pastas(&self) -> Res<Vec<(i64, PathBuf)>> {
        let pastas = self.config().biblioteca.pastas;
        let mut b = self.banco();
        let chaves: Vec<String> = pastas.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        for velha in b.pastas()? {
            if !chaves.contains(&velha.caminho) {
                info!(pasta = %velha.caminho, "pasta tirada da coleção");
                b.remover_pasta(velha.id)?;
            }
        }
        let mut v = Vec::new();
        for (p, c) in pastas.into_iter().zip(chaves) {
            v.push((b.adicionar_pasta(&c)?, p));
        }
        Ok(v)
    }

    fn varrer_uma(&self, id: i64, raiz: &Path, escopo: Option<&Path>, op: &Opcoes) -> Res<Relatorio> {
        let nome = raiz.to_string_lossy().into_owned();
        if !raiz.is_dir() {
            let m = format!("a pasta {nome} não está acessível; as faixas dela ficam como estavam");
            warn!("{m}");
            self.avisar(Event::Problem { message: m });
            return Ok(Relatorio::default());
        }
        let mut b = self.banco();
        let rel = varredura::varrer(&mut b, id, raiz, escopo, op, |p| {
            if p.fase != Fase::Concluida {
                self.avisar(Event::LibraryScanProgress {
                    folder: nome.clone(),
                    done: p.feitos as u64,
                    total: p.total as u64,
                });
            }
        })?;
        drop(b);
        info!(
            pasta = %nome,
            escopo = ?escopo,
            encontrados = rel.encontrados,
            novos = rel.novos,
            alterados = rel.alterados,
            removidos = rel.removidos,
            erros = rel.erros_leitura,
            ms = rel.duracao.as_millis() as u64,
            "varredura"
        );
        self.avisar(Event::LibraryScanFinished {
            folder: nome,
            added: rel.novos as u64,
            changed: rel.alterados as u64,
            removed: rel.removidos as u64,
            errors: rel.erros_leitura as u64,
            millis: rel.duracao.as_millis() as u64,
        });
        Ok(rel)
    }

    /// Revê todas as pastas da coleção. Bloqueia; chame de uma thread de trabalho.
    pub fn indexar(&self) -> Res<Vec<(PathBuf, Relatorio)>> {
        let op = self.opcoes();
        let mut res = Vec::new();
        for (id, raiz) in self.acertar_pastas()? {
            let r = self.varrer_uma(id, &raiz, None, &op)?;
            res.push((raiz, r));
        }
        Ok(res)
    }

    /// Começa a observar as pastas; cada mudança revê só o pedaço afetado. Pare soltando o
    /// retorno.
    pub fn observar(&self) -> Res<Observador> {
        let raizes = self.acertar_pastas()?;
        let caminhos: Vec<PathBuf> = raizes.iter().map(|(_, p)| p.clone()).filter(|p| p.is_dir()).collect();
        let calma = Duration::from_millis(self.config().biblioteca.calma_ms.max(100));
        let (eu, eu2) = (self.clone(), self.clone());
        let obs = observar::observar(
            &caminhos,
            calma,
            move |pastas| {
                let op = eu.opcoes();
                for p in pastas {
                    let Some((id, raiz)) = raizes.iter().find(|(_, r)| p.starts_with(r)) else {
                        continue;
                    };
                    if let Err(e) = eu.varrer_uma(*id, raiz, Some(&p), &op) {
                        warn!(erro = %e, pasta = %p.display(), "falha ao rever pasta");
                        eu.avisar(Event::Problem {
                            message: format!("não consegui rever {}: {e}", p.display()),
                        });
                    }
                }
            },
            move |e| {
                warn!(erro = %e, "observador");
                eu2.avisar(Event::Problem { message: e });
            },
        )?;
        Ok(obs)
    }

    // ------------------------------------------------------------------ avaliação (R2.5)

    /// Dá estrelas (0 apaga) às faixas. Com `avaliacao.gravar_nos_arquivos`, grava também em cada
    /// arquivo; devolve os que não deu para gravar (formato sem suporte, arquivo só de leitura), com
    /// o motivo. A nota do banco muda de qualquer jeito.
    pub fn avaliar(&self, caminhos: &[String], estrelas: u32) -> Res<Vec<(String, String)>> {
        self.banco().definir_nota(caminhos, estrelas)?;
        let mut falhas = Vec::new();
        if self.config().avaliacao.gravar_nos_arquivos {
            for c in caminhos {
                if let Err(e) = core_library::avaliacao::gravar_estrelas(Path::new(c), estrelas) {
                    warn!(arquivo = %c, erro = %e, "avaliação não gravada no arquivo");
                    falhas.push((c.clone(), e.to_string()));
                }
            }
        }
        info!(faixas = caminhos.len(), estrelas, falhas = falhas.len(), "avaliação");
        Ok(falhas)
    }

    pub fn amar(&self, caminhos: &[String], amada: bool) -> Res<()> {
        self.banco().definir_amada(caminhos, amada)?;
        Ok(())
    }

    /// Guarda as avaliações e os "amei" num JSON (Dopamine: backup das avaliações).
    pub fn exportar_avaliacoes(&self, destino: &Path) -> Res<usize> {
        let v = self.banco().avaliacoes()?;
        let json = serde_json::to_string_pretty(&v).map_err(|e| Erro::Arquivo(e.to_string()))?;
        std::fs::write(destino, json)?;
        Ok(v.len())
    }

    /// Restaura um backup de avaliações; devolve quantas faixas da coleção mudaram.
    pub fn importar_avaliacoes(&self, origem: &Path) -> Res<usize> {
        let texto = std::fs::read_to_string(origem)?;
        let v: Vec<core_store::AvaliacaoSalva> = serde_json::from_str(&texto)
            .map_err(|e| Erro::Arquivo(format!("o arquivo não é um backup de avaliações: {e}")))?;
        Ok(self.banco().restaurar_avaliacoes(&v)?)
    }

    /// Uma reprodução ouvida (metade da faixa ou 4 minutos): conta e vai para o histórico.
    pub fn registrar_ouvida(&self, r: &core_store::Reproducao) -> Res<()> {
        let b = self.banco();
        b.contar_reproducao(&r.caminho, r.quando)?;
        b.registrar_reproducao(r)?;
        Ok(())
    }

    pub fn registrar_pulo(&self, caminho: &str) -> Res<()> {
        self.banco().contar_pulo(caminho)?;
        Ok(())
    }

    // ------------------------------------------------------------------ playlists (R2.5)

    /// Grava a playlist num arquivo; o formato vem da extensão do destino.
    pub fn exportar_playlist(
        &self,
        nome: &str,
        faixas: &[core_library::playlist_io::Entrada],
        destino: &Path,
    ) -> Res<()> {
        use core_library::playlist_io::{Formato, exportar};
        let formato = Formato::do_caminho(destino)
            .ok_or_else(|| Erro::Arquivo("use .m3u8, .xspf, .csv, .json ou .txt".into()))?;
        std::fs::write(destino, exportar(nome, faixas, formato, Some(destino)))?;
        info!(destino = %destino.display(), faixas = faixas.len(), "playlist exportada");
        Ok(())
    }

    /// Lê um arquivo de playlist, acha as faixas na coleção e cria a playlist com elas (o nome vem do
    /// arquivo). Devolve o id criado e o que não foi achado.
    pub fn importar_playlist(
        &self,
        origem: &Path,
        colecao: &core_library::colecao::Colecao,
        pasta: Option<i64>,
    ) -> Res<(i64, core_library::playlist_io::Importada)> {
        use core_library::playlist_io::{Formato, NaColecao, ler, resolver};
        let formato =
            Formato::do_caminho(origem).ok_or_else(|| Erro::Arquivo("formato de playlist desconhecido".into()))?;
        let bytes = std::fs::read(origem)?;
        // M3U antigo costuma vir em Latin-1
        let texto = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
        let (nome, entradas) = ler(&texto, formato, Some(origem));
        let r = resolver(
            nome,
            &entradas,
            colecao.faixas.iter().map(|f| NaColecao {
                caminho: &f.caminho,
                titulo: f.titulo_ou_arquivo(),
                artistas: &f.artistas,
            }),
        );
        let nome = r
            .nome
            .clone()
            .filter(|n| !n.trim().is_empty())
            .or_else(|| origem.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "Playlist importada".into());
        let mut b = self.banco();
        let id = b.criar_playlist(&nome, pasta, "")?;
        b.definir_faixas_da_playlist(id, &r.caminhos)?;
        info!(origem = %origem.display(), achadas = r.caminhos.len(), faltando = r.faltando.len(), "playlist importada");
        Ok((id, r))
    }

    pub fn buscar(&self, consulta: &str, limite: usize) -> Res<Vec<core_store::Achado>> {
        Ok(self.banco().buscar(consulta, limite)?)
    }

    pub fn contagens(&self) -> Res<core_store::Contagens> {
        Ok(self.banco().contagens()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "engine");
    }

    #[test]
    fn motor_indexa_avisa_e_acerta_pastas() {
        let base = std::env::temp_dir().join(format!("audiophile-motor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musica = base.join("musica");
        std::fs::create_dir_all(musica.join("d")).unwrap();
        std::fs::write(musica.join("d").join("quebrado.mp3"), b"x").unwrap();
        let m = Motor::abrir(Locais::em(&base.join("dados"))).unwrap();
        let mut rx = m.assinar();
        m.mudar_config(|c| c.biblioteca.pastas = vec![musica.clone(), base.join("nao-existe")])
            .unwrap();
        let r = m.indexar().unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].1.encontrados, 1);
        assert_eq!(m.contagens().unwrap().com_erro, 1);

        let mut eventos = Vec::new();
        while let Ok(e) = rx.try_recv() {
            eventos.push(e);
        }
        assert!(eventos.iter().any(|e| matches!(
            e,
            Event::LibraryScanFinished {
                added: 1,
                errors: 1,
                ..
            }
        )));
        assert!(
            eventos.iter().any(|e| matches!(e, Event::Problem { .. })),
            "pasta inexistente avisa"
        );

        // a configuração gravada é a que o próximo motor lê
        let m2 = Motor::abrir(Locais::em(&base.join("dados"))).unwrap();
        assert_eq!(m2.config().biblioteca.pastas.len(), 2);
        drop(m2);

        // tirar a pasta da configuração tira as faixas
        m.mudar_config(|c| c.biblioteca.pastas.clear()).unwrap();
        m.indexar().unwrap();
        assert_eq!(m.contagens().unwrap().faixas, 0);

        let zip = diagnostico::gerar(&m, &base.join("diag.zip")).unwrap();
        assert!(std::fs::metadata(zip).unwrap().len() > 100);
        drop(m);
        let _ = std::fs::remove_dir_all(&base);
    }
}
