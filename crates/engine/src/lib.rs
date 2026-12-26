//! Junta os serviços: barramento de eventos, configuração, biblioteca, logs e diagnóstico.
//! A interface e o celular não chamam o banco: pedem ao motor e ouvem os eventos (§6.1).

pub mod atualizacoes;
pub mod audio;
pub mod colecao;
pub mod conferencia;
pub mod config;
pub mod credenciais;
pub mod curadoria;
pub mod diagnostico;
pub mod escolha;
pub mod estatisticas;
pub mod esteira;
pub mod fundo;
pub mod guia;
pub mod historia;
pub mod imagens;
pub mod instalar;
mod leitura;
pub mod letras;
pub mod logs;
pub mod migracao;
pub mod plugins;
pub mod populares;
pub mod rede;
mod relatos;
pub mod remoto;
pub mod repetidas;
pub mod saidas;
pub mod salvos;
pub mod servicos;
pub mod sincronia;
pub mod soulseek;
pub mod spotify;
pub mod streaming;
pub mod verificacoes;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use core_library::observar::{self, Observador};
use core_library::varredura::{self, Fase, Opcoes, Relatorio};
use core_model::Event;
use core_model::trava::Trava as _;
use core_store::Banco;
use tokio::sync::broadcast;
use tracing::{info, warn};

pub use config::Config;
pub use feedback::{achatar, anonimo, codigo, limpo, relato, trilha, vigia};

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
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
    /// Segredos dos serviços (fora da configuração).
    pub fn credenciais(&self) -> PathBuf {
        self.dados.join("credenciais.toml")
    }
    /// Cifradas só no app instalado: uma pasta à parte (portátil, testes) pode ir para outro computador.
    pub fn cofre(&self) -> credenciais::Cofre {
        credenciais::Cofre::novo(self.credenciais(), self.dados == Self::padrao().dados)
    }
    /// Fotos de artistas baixadas.
    pub fn artistas(&self) -> PathBuf {
        self.dados.join("artistas")
    }
    /// Retorno R9, item 24: as histórias dos álbuns (uma por arquivo).
    pub fn historias(&self) -> PathBuf {
        self.dados.join("historias")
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
    config: Mutex<Arc<Config>>,
    banco: Mutex<Banco>,
    /// Uma varredura de cada vez; ela usa uma conexão só dela, para a tela, a esteira e os aparelhos
    /// não esperarem a coleção inteira ser lida (o PC travava a cada varredura).
    varrendo: Mutex<()>,
    eventos: broadcast::Sender<Event>,
    /// `None`: o arquivo não abriu; tenta de novo quando alguém precisar.
    credenciais: Mutex<Option<credenciais::Credenciais>>,
    painel: Mutex<servicos::PainelServicos>,
    sinais: OnceLock<Mutex<std::sync::mpsc::Sender<servicos::Sinal>>>,
    pedidos: OnceLock<Mutex<std::sync::mpsc::Sender<fundo::Pedido>>>,
    soulseek: Mutex<Option<slsk_client::Cliente>>,
    soulseek_eventos: Mutex<Option<async_channel::Receiver<slsk_client::Evento>>>,
    esteira: Mutex<Option<esteira::Ligada>>,
    espelho: Mutex<rede::Espelho>,
    curadoria: Mutex<curadoria::Estado>,
    /// À parte da `curadoria`: fica preso a rodada inteira, movendo arquivos, e a tela lê a outra a cada quadro.
    propagador: Mutex<Option<core_pipeline::curadoria::remocao::Propagador>>,
    /// O servidor dos aparelhos (R5), se ligado.
    remoto: Mutex<Option<Arc<remoto::Remoto>>>,
    /// A rede do servidor dos aparelhos: `Internet` no app; a bancada usa `Loopback` (docs/TESTES.md).
    rede_aparelhos: Mutex<sync::ponto::Rede>,
    /// O que está tocando, contado pela interface (para o controle remoto).
    tocando: Mutex<Option<serde_json::Value>>,
    /// O que os aparelhos ouvem daqui (R11).
    streaming: streaming::Estado,
    /// A interface executa os comandos de reprodução dos aparelhos.
    controle_remoto: std::sync::atomic::AtomicBool,
    /// Catálogo para completar álbum e álbuns que faltam (o MusicBrainz; trocável no ensaio sem internet).
    catalogo: Mutex<Option<Arc<dyn core_pipeline::busca::faltando::Catalogo + Send + Sync>>>,
    /// Quem responde às verificações da biblioteca (os plugins; trocável nos testes e na bancada).
    verif_fontes: Mutex<Option<Arc<dyn verificacoes::fontes::Fontes>>>,
    verif_contas: Mutex<Option<verificacoes::rodada::Contas>>,
    /// As conversões das saídas extras ("Converter o que falta").
    conferencia: conferencia::Painel,
    saidas: saidas::Painel,
}

/// O resultado de uma procura de substitutas numa playlist.
#[derive(Debug, Clone, Default)]
pub struct Substitutas {
    /// entradas que mudaram sozinhas
    pub trocadas: usize,
    /// ids das trocas (para desfazer)
    pub trocas: Vec<i64>,
    /// entradas com mais de uma cópia possível: a pessoa escolhe
    pub escolher: Vec<core_store::substitutas::Falta>,
    pub sem_par: usize,
}

/// O motor. Barato de clonar; todos os clones são o mesmo motor.
#[derive(Clone)]
pub struct Motor(Arc<Interno>);

impl Motor {
    /// O catálogo de completar álbum (o MusicBrainz, se ninguém trocou).
    pub fn catalogo(&self) -> Arc<dyn core_pipeline::busca::faltando::Catalogo + Send + Sync> {
        self.0
            .catalogo
            .trava()
            .clone()
            .unwrap_or_else(|| Arc::new(core_pipeline::busca::faltando::MusicBrainz))
    }

    /// Troca o catálogo (o ensaio usa um falso, sem internet).
    pub fn usar_catalogo(&self, c: Arc<dyn core_pipeline::busca::faltando::Catalogo + Send + Sync>) {
        *self.0.catalogo.trava() = Some(c);
    }

    pub fn abrir(locais: Locais) -> Res<Self> {
        let config = Config::ler(&locais.config)?;
        std::fs::create_dir_all(&locais.dados)?;
        let banco = Banco::abrir(&locais.banco())?;
        let (eventos, _) = broadcast::channel(1024);
        let cofre = locais.cofre();
        // o que não se cifrar agora fica como está, e tenta de novo na próxima vez
        if let Err(e) = cofre.migrar() {
            warn!("credenciais: {e}");
        }
        migracao::cifrar_pontos(&locais);
        let cred = cofre.ler().inspect_err(|e| warn!("credenciais: {e}")).ok();
        Ok(Self(Arc::new(Interno {
            locais,
            config: Mutex::new(Arc::new(config)),
            banco: Mutex::new(banco),
            varrendo: Mutex::new(()),
            eventos,
            credenciais: Mutex::new(cred),
            painel: Mutex::new(servicos::PainelServicos::default()),
            sinais: OnceLock::new(),
            pedidos: OnceLock::new(),
            soulseek: Mutex::new(None),
            soulseek_eventos: Mutex::new(None),
            esteira: Mutex::new(None),
            espelho: Mutex::new(rede::Espelho::default()),
            curadoria: Mutex::new(curadoria::Estado::default()),
            propagador: Mutex::new(None),
            remoto: Mutex::new(None),
            tocando: Mutex::new(None),
            streaming: streaming::Estado::default(),
            controle_remoto: std::sync::atomic::AtomicBool::new(false),
            catalogo: Mutex::new(None),
            verif_fontes: Mutex::new(None),
            verif_contas: Mutex::new(None),
            conferencia: conferencia::Painel::default(),
            saidas: saidas::Painel::default(),
            rede_aparelhos: Mutex::new(sync::ponto::Rede::Internet),
        })))
    }

    pub fn locais(&self) -> &Locais {
        &self.0.locais
    }

    /// A configuração de agora, compartilhada: ler não copia nada (eram ~110 alocações por chamada, várias por
    /// quadro). Quem guarda o retorno fica com a foto daquele instante.
    pub fn config(&self) -> Arc<Config> {
        self.0.config.trava().clone()
    }

    /// Muda a configuração e grava o arquivo. O registro leva o que mudou, de quanto para quanto, e quem mudou.
    #[track_caller]
    pub fn mudar_config(&self, f: impl FnOnce(&mut Config)) -> Res<()> {
        let onde = std::panic::Location::caller();
        let mut c = self.0.config.trava();
        let mut nova = Config::clone(&c);
        f(&mut nova);
        if let Err(e) = nova.gravar(&self.0.locais.config) {
            trilha::marcar("falhou", "config_nao_gravou");
            tracing::error!(erro = %e, "a configuração não foi gravada");
            return Err(e.into());
        }
        let (antes, depois) = (c.clone(), Arc::new(nova));
        *c = depois.clone();
        drop(c);
        for (opcao, de, para) in achatar::diferencas(&achatar::achatar(&*antes), &achatar::achatar(&*depois)) {
            trilha::passo(
                "ajuste.mudou",
                &[
                    ("opcao", trilha::Valor::Limpo(opcao)),
                    ("antes", trilha::Valor::Limpo(de)),
                    ("depois", trilha::Valor::Limpo(para)),
                    ("onde", trilha::onde(onde)),
                ],
            );
        }
        Ok(())
    }

    /// Quem quer saber o que acontece (interface, celular) assina aqui.
    pub fn assinar(&self) -> broadcast::Receiver<Event> {
        self.0.eventos.subscribe()
    }

    pub(crate) fn avisar(&self, e: Event) {
        if !matches!(e, Event::PlaybackPosition { .. }) {
            let (nome, dados) = trilha::acao(&e);
            trilha::evento(
                "motor.evento",
                &[
                    ("qual", trilha::Valor::Limpo(nome)),
                    ("dados", trilha::Valor::Limpo(dados)),
                ],
            );
        }
        // sem ninguém ouvindo não é erro
        let _ = self.0.eventos.send(e);
    }

    /// Uma gravação que um pânico cortou no meio é desfeita pelo SQLite (a transação não fechou): dá para seguir.
    #[track_caller]
    fn banco(&self) -> MutexGuard<'_, Banco> {
        self.0.banco.trava()
    }

    /// Acesso de leitura ao banco, para consultas que o motor ainda não embrulha.
    /// Quanto as capas guardadas ocupam: (tudo, o que nenhuma música usa); com `apagar`, tira o que sobra.
    pub fn capas_guardadas(&self, apagar: bool) -> Result<(u64, u64), String> {
        let uso = self.com_banco(|b| b.capas_em_uso()).map_err(|e| e.to_string())?;
        core_library::capas::sobras(&self.locais().capas(), &uso, apagar).map_err(|e| e.to_string())
    }

    /// A coleção montada para as telas (álbuns, artistas, gêneros, pastas), com as regras de artista
    /// da configuração.
    pub fn colecao(&self) -> Res<core_library::colecao::Colecao> {
        Ok(self.colecao_e_duvidas()?.0)
    }

    /// A coleção e os álbuns (índices) cuja capa as faixas não decidem.
    pub(crate) fn colecao_e_duvidas(&self) -> Res<(core_library::colecao::Colecao, Vec<usize>)> {
        let c = self.config();
        let (mut linhas, pastas) =
            self.com_banco(|b| Ok((b.linhas_colecao_por(&c.biblioteca.albuns_por)?, b.pastas()?)))?;
        if let Ok(ids) = self.com_banco(|b| b.catalogo_ids()) {
            codigo::mapear(ids.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        }
        let falsos = self.conferencia_falsos();
        if !falsos.is_empty() {
            for l in &mut linhas {
                l.fonte_kbps = falsos.de(&l.caminho);
            }
        }
        let seps: Vec<&str> = c.biblioteca.separadores_artista.iter().map(String::as_str).collect();
        let exc: Vec<&str> = c.biblioteca.nao_separar.iter().map(String::as_str).collect();
        let raizes: Vec<String> = pastas.into_iter().filter(|p| p.na_colecao).map(|p| p.caminho).collect();
        let mut col = core_library::colecao::Colecao::montar(linhas, &seps, &exc, &raizes);
        col.aplicar_prefixos(&c.biblioteca.prefixos_ordem);
        col.busca_aproximada = c.biblioteca.busca_aproximada;
        col.esconder_duplicadas = c.biblioteca.esconder_duplicadas;
        let duvidas = self.acertar_capas(&mut col)?;
        Ok((col, duvidas))
    }

    /// Todo acesso passa por aqui: um erro ou uma demora ficam no registro, com quem pediu.
    #[track_caller]
    pub fn com_banco<T>(&self, f: impl FnOnce(&mut Banco) -> core_store::Res<T>) -> Res<T> {
        let onde = std::panic::Location::caller();
        let t = std::time::Instant::now();
        let mut b = self.banco();
        let espera = t.elapsed();
        let r = f(&mut b);
        drop(b);
        let ms = t.elapsed();
        if ms.as_millis() >= 200 {
            trilha::evento(
                "banco.lento",
                &[
                    ("ms", ms.into()),
                    ("espera_ms", espera.into()),
                    ("onde", trilha::onde(onde)),
                ],
            );
        }
        if let Err(e) = &r {
            trilha::aviso(
                "banco.erro",
                &[("erro", trilha::Valor::de_fora(e)), ("onde", trilha::onde(onde))],
            );
        }
        Ok(r?)
    }

    fn opcoes(&self) -> Opcoes {
        let c = self.config();
        let mut op = Opcoes::new(self.0.locais.capas());
        op.separadores = c.biblioteca.separadores_artista.clone();
        op.excecoes = c.biblioteca.nao_separar.clone();
        op
    }

    /// Acerta as pastas do banco com as da configuração: pasta nova entra, pasta tirada sai
    /// (com as faixas). Devolve (id, caminho) das pastas da coleção.
    fn acertar_pastas(&self, b: &mut Banco) -> Res<Vec<(i64, PathBuf)>> {
        let pastas = self.config().biblioteca.pastas.clone();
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

    /// A conexão das varreduras (só uma por vez; quem chama segura `varrendo`).
    fn banco_da_varredura(&self) -> Res<Banco> {
        Ok(Banco::abrir(&self.0.locais.banco())?)
    }

    fn varrer_uma(&self, b: &mut Banco, id: i64, raiz: &Path, escopo: Option<&Path>, op: &Opcoes) -> Res<Relatorio> {
        let nome = raiz.to_string_lossy().into_owned();
        if !raiz.is_dir() {
            let m = format!("a pasta {nome} não está acessível; as faixas dela ficam como estavam");
            warn!("{m}");
            self.avisar(Event::Problem { message: m });
            return Ok(Relatorio::default());
        }
        let rel = varredura::varrer(b, id, raiz, escopo, op, |p| {
            if p.fase != Fase::Concluida {
                self.avisar(Event::LibraryScanProgress {
                    folder: nome.clone(),
                    done: p.feitos as u64,
                    total: p.total as u64,
                });
            }
        })?;
        info!(
            pasta = %nome,
            escopo = ?escopo,
            encontrados = rel.encontrados,
            novos = rel.novos,
            alterados = rel.alterados,
            removidos = rel.removidos,
            religadas = rel.religadas,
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
        // o que veio pode ser o que faltava nas listas do Spotify
        if rel.novos + rel.alterados > 0 {
            self.spotify_completar_atras();
            self.pedir(fundo::Pedido::ColecaoMudou);
        }
        Ok(rel)
    }

    /// Revê todas as pastas da coleção. Bloqueia; chame de uma thread de trabalho.
    pub fn indexar(&self) -> Res<Vec<(PathBuf, Relatorio)>> {
        let op = self.opcoes();
        let _so_uma = self.0.varrendo.trava();
        let mut b = self.banco_da_varredura()?;
        let mut res = Vec::new();
        for (id, raiz) in self.acertar_pastas(&mut b)? {
            let r = self.varrer_uma(&mut b, id, &raiz, None, &op)?;
            res.push((raiz, r));
        }
        Ok(res)
    }

    /// Começa a observar as pastas; cada mudança revê só o pedaço afetado. Pare soltando o
    /// retorno.
    pub fn observar(&self) -> Res<Observador> {
        let raizes = {
            let _so_uma = self.0.varrendo.trava();
            self.acertar_pastas(&mut self.banco_da_varredura()?)?
        };
        let caminhos: Vec<PathBuf> = raizes.iter().map(|(_, p)| p.clone()).filter(|p| p.is_dir()).collect();
        let calma = Duration::from_millis(self.config().biblioteca.calma_ms.max(100));
        let (eu, eu2) = (self.clone(), self.clone());
        let obs = observar::observar(
            &caminhos,
            calma,
            move |pastas| {
                let op = eu.opcoes();
                let _so_uma = eu.0.varrendo.trava();
                let mut b = match eu.banco_da_varredura() {
                    Ok(b) => b,
                    Err(e) => {
                        warn!(erro = %e, "observador: banco");
                        eu.avisar(Event::Problem { message: e.to_string() });
                        return;
                    }
                };
                for p in pastas {
                    let Some((id, raiz)) = raizes.iter().find(|(_, r)| p.starts_with(r)) else {
                        continue;
                    };
                    if let Err(e) = eu.varrer_uma(&mut b, *id, raiz, Some(&p), &op) {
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
    /// Conta a escuta e a põe na fila dos serviços de scrobbling que estiverem ligados (faixas com
    /// 30 s ou mais, como pedem o Last.fm e o ListenBrainz).
    pub fn registrar_ouvida(&self, r: &core_store::Reproducao) -> Res<()> {
        use core_store::servicos::{NAO_SE_APLICA, PENDENTE};
        let c = self.config();
        let (lfm, lb) = {
            let cred = self.credenciais();
            (
                c.lastfm.ligado && !cred.lastfm.sessao.is_empty(),
                c.listenbrainz.ligado && !cred.listenbrainz.token.is_empty(),
            )
        };
        let vale = r.duracao_ms >= 30_000 && !r.titulo.is_empty() && !r.artistas.trim_matches(';').is_empty();
        let estado = |ligado: bool| if ligado && vale { PENDENTE } else { NAO_SE_APLICA };
        {
            let b = self.banco();
            b.contar_reproducao(&r.caminho, r.quando)?;
            b.registrar_reproducao_para(r, estado(lfm), estado(lb))?;
        }
        if (lfm || lb) && vale {
            self.sinal(servicos::Sinal::Ouvida);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ serviços (R2.6)

    /// Liga a linha de execução do scrobbling e do Discord (uma vez; chamadas seguintes não fazem nada).
    pub fn iniciar_servicos(&self) {
        let mut criou = None;
        self.0.sinais.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            criou = Some(rx);
            Mutex::new(tx)
        });
        if let Some(rx) = criou {
            servicos::iniciar(self.clone(), rx);
        }
    }

    /// Liga os downloads em segundo plano (letras, MusicBrainz, capas, artistas).
    pub fn iniciar_fundo(&self) {
        let mut criou = None;
        self.0.pedidos.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            criou = Some(rx);
            Mutex::new(tx)
        });
        if let Some(rx) = criou {
            fundo::iniciar(self.clone(), rx);
        }
    }

    /// Conta algo aos serviços (sem efeito se não foram ligados).
    pub fn sinal(&self, s: servicos::Sinal) {
        if let Some(tx) = self.0.sinais.get() {
            let _ = tx.trava().send(s);
        }
    }

    /// Pede um download com prioridade (a faixa tocando, o artista aberto).
    pub fn pedir(&self, p: fundo::Pedido) {
        if let Some(tx) = self.0.pedidos.get() {
            let _ = tx.trava().send(p);
        }
    }

    pub fn painel(&self) -> servicos::PainelServicos {
        self.0.painel.trava().clone()
    }

    pub(crate) fn mudar_painel(&self, f: impl FnOnce(&mut servicos::PainelServicos)) {
        f(&mut self.0.painel.trava());
    }

    pub fn credenciais(&self) -> credenciais::Credenciais {
        let mut c = self.0.credenciais.trava();
        if c.is_none() {
            *c = self.0.locais.cofre().ler().ok();
        }
        c.clone().unwrap_or_default()
    }

    /// Muda e grava as credenciais; os serviços releem. Se o arquivo não abrir, nada muda.
    pub fn mudar_credenciais(&self, f: impl FnOnce(&mut credenciais::Credenciais)) -> Res<()> {
        let mut c = self.0.credenciais.trava();
        *c = Some(self.0.locais.cofre().mudar(f)?);
        Ok(())
    }

    /// Login no Last.fm, passo 1: guarda a chave e o segredo, pede um token e devolve a página onde
    /// a pessoa autoriza (abrir no navegador) e o token (para o passo 2).
    pub fn lastfm_comecar(&self, chave_api: &str, segredo: &str) -> Res<(String, String)> {
        let ch = core_meta::lastfm::Chaves {
            api: chave_api.trim().into(),
            segredo: segredo.trim().into(),
        };
        if !ch.completas() {
            return Err(Erro::Arquivo(
                "a chave e o segredo têm 32 letras e números cada (last.fm/api/accounts)".into(),
            ));
        }
        let token = core_meta::lastfm::pedir_token(&ch).map_err(|e| Erro::Arquivo(e.to_string()))?;
        self.mudar_credenciais(|c| {
            c.lastfm.chave_api = ch.api.clone();
            c.lastfm.segredo = ch.segredo.clone();
        })?;
        Ok((core_meta::lastfm::url_autorizar(&ch, &token), token))
    }

    /// Passo 2: depois que a pessoa autorizou no navegador. `Ok(None)`: ainda não autorizou.
    pub fn lastfm_concluir(&self, token: &str) -> Res<Option<String>> {
        let ch = self.credenciais().chaves_lastfm();
        match core_meta::lastfm::sessao(&ch, token) {
            Ok((usuario, sessao)) => {
                self.mudar_credenciais(|c| c.lastfm.sessao = sessao)?;
                self.mudar_config(|c| {
                    c.lastfm.ligado = true;
                    c.lastfm.usuario = usuario.clone();
                })?;
                info!("Last.fm conectado");
                self.sinal(servicos::Sinal::Reconfigurar);
                Ok(Some(usuario))
            }
            // 14: token ainda não autorizado
            Err(core_meta::lastfm::ErroLastfm::Api(14, _)) => Ok(None),
            Err(e) => Err(Erro::Arquivo(e.to_string())),
        }
    }

    /// ListenBrainz: confere e guarda o token. Devolve o nome do usuário.
    pub fn listenbrainz_entrar(&self, token: &str) -> Res<String> {
        let token = token.trim();
        let usuario = core_meta::listenbrainz::validar(token)
            .map_err(|e| Erro::Arquivo(e.to_string()))?
            .ok_or_else(|| Erro::Arquivo("o ListenBrainz não aceitou este token".into()))?;
        self.mudar_credenciais(|c| c.listenbrainz.token = token.to_owned())?;
        self.mudar_config(|c| {
            c.listenbrainz.ligado = true;
            c.listenbrainz.usuario = usuario.clone();
        })?;
        info!("ListenBrainz conectado");
        self.sinal(servicos::Sinal::Reconfigurar);
        Ok(usuario)
    }

    /// Sai do serviço (`lastfm` ou `listenbrainz`): apaga a sessão ou o token e desliga.
    pub fn desconectar(&self, servico: &str) -> Res<()> {
        match servico {
            "lastfm" => {
                self.mudar_credenciais(|c| c.lastfm.sessao.clear())?;
                self.mudar_config(|c| {
                    c.lastfm.ligado = false;
                    c.lastfm.usuario.clear();
                })?;
            }
            "listenbrainz" => {
                self.mudar_credenciais(|c| c.listenbrainz.token.clear())?;
                self.mudar_config(|c| {
                    c.listenbrainz.ligado = false;
                    c.listenbrainz.usuario.clear();
                })?;
            }
            _ => {}
        }
        self.sinal(servicos::Sinal::Reconfigurar);
        Ok(())
    }

    /// Letra baixada guardada para a faixa.
    pub fn letra_online(&self, caminho: &str) -> Option<core_store::servicos::LetraGuardada> {
        self.com_banco(|b| b.letra_online(caminho)).ok().flatten()
    }

    /// A letra da faixa, sem rede: o `.lrc` ao lado vence, depois as tags (a simples delas perde para uma
    /// sincronizada guardada), depois a baixada. Com o tempo das palavras, se o app o tem.
    pub fn letra_da_faixa(&self, caminho: &str) -> Option<(core_meta::letras::Letra, core_meta::letras::Origem)> {
        use core_meta::letras::{Letra, Origem, interpretar, ler};
        let lida = ler(Path::new(caminho));
        let guardada = |g: core_store::servicos::LetraGuardada| {
            let sinc = g.sincronizada.as_deref().and_then(interpretar);
            sinc.or_else(|| Some(Letra::Simples(g.simples?.lines().map(str::to_owned).collect())))
                .map(|l| (l, Origem::Lrclib))
        };
        let mut l = match lida {
            Some((l, Origem::Tags)) if !l.sincronizada() => self
                .letra_online(caminho)
                .and_then(guardada)
                .filter(|g| g.0.sincronizada())
                .or(Some((l, Origem::Tags))),
            None => self.letra_online(caminho).and_then(guardada),
            lida => lida,
        }?;
        self.com_palavras(caminho, &mut l.0);
        Some(l)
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

    /// Grava a coleção inteira num arquivo (o formato vem do nome). Devolve quantas faixas foram.
    pub fn exportar_colecao(&self, colecao: &core_library::colecao::Colecao, destino: &Path) -> Res<usize> {
        use core_library::playlist_io::{Formato, exportar_colecao};
        let formato = Formato::do_caminho(destino)
            .ok_or_else(|| Erro::Arquivo("use .m3u8, .xspf, .csv, .json ou .txt".into()))?;
        std::fs::write(destino, exportar_colecao(&colecao.faixas, formato, Some(destino)))?;
        Ok(colecao.faixas.len())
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
        // o mesmo arquivo importado de novo não cria outra igual (retorno R9, item 11)
        if let Some(id) = b.playlist_igual(&nome, &r.caminhos)? {
            info!(origem = %origem.display(), id, "playlist já importada");
            return Ok((id, r));
        }
        let id = b.criar_playlist(&nome, pasta, "")?;
        b.definir_faixas_da_playlist(id, &r.caminhos)?;
        info!(origem = %origem.display(), achadas = r.caminhos.len(), faltando = r.faltando.len(), "playlist importada");
        Ok((id, r))
    }

    pub fn buscar(&self, consulta: &str, limite: usize) -> Res<Vec<core_store::Achado>> {
        Ok(self.banco().buscar(consulta, limite)?)
    }

    /// Quantas playlists comuns sobram repetidas (mesmo nome e mesmas faixas que uma mais antiga).
    pub fn playlists_repetidas(&self) -> Res<usize> {
        Ok(self.banco().playlists_repetidas()?.iter().map(|(_, s)| s.len()).sum())
    }

    /// Apaga as playlists comuns repetidas (mesmo nome e mesmas faixas), ficando a mais antiga de cada
    /// grupo. Devolve quantas saíram.
    pub fn juntar_playlists_repetidas(&self) -> Res<usize> {
        let b = self.banco();
        let mut n = 0;
        for (_, sobra) in b.playlists_repetidas()? {
            for id in sobra {
                b.apagar_playlist(id)?;
                n += 1;
            }
        }
        info!(n, "playlists repetidas juntadas");
        Ok(n)
    }

    /// Procura substitutas para as faixas desta playlist cujo arquivo sumiu (`so`: só estes caminhos) e
    /// troca sozinho as que têm uma cópia certa na coleção. Nunca copia arquivo: só muda o caminho na
    /// playlist. Devolve as trocas feitas (para desfazer), as que pedem escolha e quantas ficaram sem par.
    pub fn substitutas(&self, playlist: i64, so: Option<&[String]>) -> Res<Substitutas> {
        use core_store::substitutas::Par;
        let falsos = self.conferencia_falsos();
        let faltas = self.banco().procurar_substitutas_com(playlist, so, &|c| falsos.de(c))?;
        let mut r = Substitutas::default();
        for f in faltas {
            match f.par {
                Par::Uma(ref o) => {
                    let ids = self.banco().usar_substituta(playlist, &f.de, &o.caminho)?;
                    r.trocadas += usize::from(!ids.is_empty());
                    r.trocas.extend(ids);
                }
                Par::Varias(_) => r.escolher.push(f),
                Par::Nenhuma => r.sem_par += 1,
            }
        }
        if r.trocadas > 0 {
            info!(playlist, n = r.trocadas, "substitutas nas playlists");
        }
        Ok(r)
    }

    /// A pessoa escolheu a cópia para uma entrada que falta.
    pub fn usar_substituta(&self, playlist: i64, de: &str, para: &str) -> Res<Vec<i64>> {
        let ids = self.banco().usar_substituta(playlist, de, para)?;
        Ok(ids)
    }

    /// Desfaz trocas; devolve quantas voltaram.
    pub fn desfazer_trocas(&self, ids: &[i64]) -> Res<usize> {
        let mut b = self.banco();
        let mut n = 0;
        for id in ids {
            n += usize::from(b.desfazer_troca(*id)?);
        }
        Ok(n)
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
    fn ler_a_config_nao_copia_e_a_foto_nao_muda() {
        let base = std::env::temp_dir().join(format!("audiophile-config-arc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let m = Motor::abrir(Locais::em(&base)).unwrap();
        let antes = m.config();
        assert!(Arc::ptr_eq(&antes, &m.config()), "a mesma config, sem cópia");
        let volume = antes.audio.volume;
        m.mudar_config(|c| c.audio.volume = volume / 2).unwrap();
        assert_eq!(antes.audio.volume, volume, "quem já lia fica com a foto");
        assert_eq!(m.config().audio.volume, volume / 2);
        drop(m);
        let _ = std::fs::remove_dir_all(&base);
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

        // a varredura não espera o banco das telas: com ele preso, ela termina mesmo assim
        m.mudar_config(|c| c.biblioteca.pastas = vec![musica.clone()]).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        m.com_banco(|_| {
            let m2 = m.clone();
            std::thread::spawn(move || {
                let _ = tx.send(m2.indexar().map(|r| r[0].1.encontrados));
            });
            let r = rx.recv_timeout(Duration::from_secs(20));
            assert!(matches!(r, Ok(Ok(1))), "a varredura esperou o banco das telas: {r:?}");
            Ok(())
        })
        .unwrap();
        assert_eq!(m.contagens().unwrap().faixas, 1);

        let zip = diagnostico::gerar(&m, &base.join("diag.zip")).unwrap();
        assert!(std::fs::metadata(zip).unwrap().len() > 100);
        drop(m);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Um pânico com o banco na mão derrubava tudo que viesse depois.
    #[test]
    fn panico_com_o_banco_na_mao_nao_derruba_o_motor() {
        let base = std::env::temp_dir().join(format!("engine-trava-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let m = Motor::abrir(Locais::em(&base)).unwrap();
        m.com_banco(|b| b.criar_playlist("antes", None, "")).unwrap();
        let m2 = m.clone();
        let r = std::thread::spawn(move || m2.com_banco(|_| -> core_store::Res<()> { panic!("com o banco na mão") }));
        assert!(r.join().is_err());
        assert_eq!(m.com_banco(|b| b.playlists()).unwrap().len(), 1);
        m.com_banco(|b| b.criar_playlist("depois", None, "")).unwrap();
        assert_eq!(m.com_banco(|b| b.playlists()).unwrap().len(), 2);

        // e a configuração: quem a mudava caiu, a de antes fica
        let (m2, taxa) = (m.clone(), m.config().biblioteca.calma_ms);
        let r = std::thread::spawn(move || {
            m2.mudar_config(|c| {
                c.biblioteca.calma_ms += 1;
                panic!("no meio da mudança");
            })
        });
        assert!(r.join().is_err());
        assert_eq!(m.config().biblioteca.calma_ms, taxa);
        m.mudar_config(|c| c.biblioteca.calma_ms += 2).unwrap();
        assert_eq!(m.config().biblioteca.calma_ms, taxa + 2);
        drop(m);
        let _ = std::fs::remove_dir_all(&base);
    }
}
