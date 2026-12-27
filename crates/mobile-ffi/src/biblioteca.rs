//! A biblioteca do celular (R6.1): o mesmo núcleo do PC (`core-library` + `core-store`) varrendo as
//! pastas do celular e montando a coleção. Regra da prova 5: o Kotlin recebe a coleção inteira em
//! **um** lote e só pede de novo quando ela muda; nada de uma chamada por item de lista.

mod auxio;
pub(crate) mod pc;
pub use auxio::{ConfigAuxio, ImportacaoAuxio, ItemImportado};
use core_model::trava::Trava as _;
pub use pc::{FaixaDoPcInfo, LeituraDoPc, SituacaoDoPc};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use core_library::colecao::{ALBUM_DESCONHECIDO, ARTISTA_DESCONHECIDO, Colecao, GENERO_DESCONHECIDO, TipoArtista};
use core_library::{capas, varredura};
use core_meta::letras::{Letra, Linha, Origem};
use core_meta::lrclib::Palavras;
use core_store::servicos::{EstadoPalavras, LetraGuardada, PalavrasGuardadas};
use core_store::{Banco, Reproducao};
use pc::Montada;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ErroBiblioteca {
    #[error("{detalhe}")]
    Falhou { detalhe: String },
}

fn falhou(e: impl std::fmt::Display) -> ErroBiblioteca {
    ErroBiblioteca::Falhou { detalhe: e.to_string() }
}

/// Uma faixa como a interface precisa. `album` é o índice em `ColecaoInfo::albuns`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FaixaInfo {
    pub caminho: String,
    pub titulo: String,
    pub artistas: Vec<String>,
    pub album: u32,
    pub numero: u32,
    pub disco: u32,
    pub ano: u32,
    pub duracao_ms: u64,
    pub generos: Vec<String>,
    /// "FLAC 24/96", "OPUS 160".
    pub qualidade: String,
    /// Hash da capa (para `caminho_capa`).
    pub capa: Option<String>,
    pub adicionada_em: i64,
    pub tocadas: u32,
    pub tocada_em: i64,
    pub amada: bool,
    /// É da coleção do PC (o caminho é `pc:/<id>`).
    pub do_pc: bool,
    /// O arquivo dela neste celular. `None` numa faixa do PC: só ouvindo pela rede.
    pub local: Option<String>,
    /// O arquivo é do próprio usuário (não veio do PC, nunca é apagado pelo app).
    pub propria: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AlbumInfo {
    pub titulo: String,
    pub artista: String,
    pub ano: u32,
    /// Índices em `faixas`, na ordem do disco.
    pub faixas: Vec<u32>,
    pub duracao_ms: u64,
    pub capa: Option<String>,
    pub qualidade: String,
    pub hi_res: bool,
    pub adicionado: i64,
    pub tocado_em: i64,
    pub tocadas: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ArtistaInfo {
    pub nome: String,
    /// a foto que o PC tem dele (hash, pedida como uma capa)
    pub foto: Option<String>,
    pub albuns: Vec<u32>,
    pub faixas: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GeneroInfo {
    pub nome: String,
    pub faixas: Vec<u32>,
}

/// A coleção inteira, num lote só.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ColecaoInfo {
    pub faixas: Vec<FaixaInfo>,
    pub albuns: Vec<AlbumInfo>,
    /// Artistas de álbum (como a aba Artistas do Spotify).
    pub artistas: Vec<ArtistaInfo>,
    pub generos: Vec<GeneroInfo>,
}

// O que o núcleo devolve sozinho (busca, artista, parecidas) sai da coleção de agora, que pode ser mais nova que a da
// tela: por isso vai pelo que não muda de lugar, nunca por posição. Uma faixa é o caminho dela; um álbum, o caminho da
// primeira faixa dele; um artista, o nome.

/// O que casou com a busca, do mais relevante para o menos.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Achados {
    pub faixas: Vec<String>,
    pub albuns: Vec<String>,
    pub artistas: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FaseVarredura {
    Listando,
    Lendo,
    Concluida,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ResumoVarredura {
    pub encontrados: u32,
    pub novos: u32,
    pub alterados: u32,
    pub removidos: u32,
    pub erros: u32,
    pub ms: u64,
}

/// O Kotlin implementa: o andamento da varredura.
#[uniffi::export(with_foreign)]
pub trait OuvinteVarredura: Send + Sync {
    fn andamento(&self, fase: FaseVarredura, feitos: u32, total: u32);
}

/// A página do artista (R7.7).
#[derive(Debug, Clone, uniffi::Record)]
pub struct PaginaArtistaInfo {
    pub albuns: Vec<String>,
    pub singles: Vec<String>,
    pub coletaneas: Vec<String>,
    pub participacoes: Vec<String>,
    pub mais_tocadas: Vec<String>,
    pub destaque: Option<String>,
    /// tocar o artista: as suas mais tocadas primeiro
    pub ordem_tocar: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CreditoInfo {
    pub papel: String,
    pub nome: String,
}

/// A forma de onda de uma faixa (R7.5): picos de 0 a 255 e onde começa o trecho mais forte.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OndaInfo {
    pub picos: Vec<u8>,
    pub climax_s: f64,
    pub duracao_s: f64,
}

#[derive(uniffi::Object)]
pub struct Biblioteca {
    banco: Mutex<Banco>,
    /// O arquivo do banco: a varredura abre uma ligação só dela (WAL), para a coleção, as playlists e
    /// o resto não esperarem a varredura inteira (1.0.3: a abertura ficava preta até ela acabar).
    arquivo_banco: PathBuf,
    /// Uma varredura por vez.
    varrendo: Mutex<()>,
    capas: PathBuf,
    colecao: Mutex<Option<Arc<Montada>>>,
    config: Mutex<ConfigBiblioteca>,
    /// Uma conversa por vez com o PC sobre a coleção (ler o catálogo, mandar o que tocou).
    lendo_pc: tokio::sync::Mutex<()>,
}

/// As configurações de biblioteca do Auxio que mexem no que entra na coleção.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConfigBiblioteca {
    /// Separadores de artista (`;`, ` feat. `...). Vazio: os padrões.
    pub separadores: Vec<String>,
    /// Pastas cujas faixas ficam fora da coleção (Auxio: pastas excluídas).
    pub excluidas: Vec<String>,
    /// Incluir arquivos e pastas ocultos (que começam com ponto).
    pub ocultos: bool,
    /// Deixar de fora toques, notificações, alarmes e gravações (Auxio: "excluir o que não é música").
    pub so_musica: bool,
    /// Listar também quem só participa de faixas (Auxio: o contrário de "esconder colaboradores").
    pub colaboradores: bool,
}

impl Default for ConfigBiblioteca {
    fn default() -> Self {
        Self {
            separadores: vec![],
            excluidas: vec![],
            ocultos: false,
            so_musica: true,
            colaboradores: false,
        }
    }
}

/// O que o player precisa além da coleção: ganho (ReplayGain) e o formato real.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InfoTocar {
    pub rg_faixa_ganho: Option<f64>,
    pub rg_faixa_pico: Option<f64>,
    pub rg_album_ganho: Option<f64>,
    pub rg_album_pico: Option<f64>,
    pub formato: String,
    pub taxa: u32,
    pub bits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinhaLetra {
    pub inicio_ms: u64,
    pub texto: String,
    /// Quando cada pedaço de `texto` é cantado. Vazio: só se sabe a hora da linha.
    pub palavras: Vec<PalavraLetra>,
}

/// Um pedaço da linha: do fim do anterior até `fim`, na conta de letras do Kotlin (UTF-16).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PalavraLetra {
    pub inicio_ms: u64,
    pub fim: u32,
}

/// Letra local (`.lrc` ao lado ou nas tags). Sem tempos, `inicio_ms` vale 0 em todas as linhas.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LetraInfo {
    pub sincronizada: bool,
    /// Alguma linha tem o tempo de cada palavra.
    pub por_palavra: bool,
    pub linhas: Vec<LinhaLetra>,
    pub origem: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlaylistInfo {
    pub id: i64,
    pub nome: String,
    /// Caminhos, na ordem.
    pub faixas: Vec<String>,
    pub modificada: i64,
}

/// R7.10: uma vez que você ouviu (o Histórico da aba Você).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Ouvida {
    pub caminho: String,
    pub titulo: String,
    pub artistas: String,
    /// segundos desde 1970
    pub quando: i64,
    pub tocado_ms: u64,
}

/// Uma linha de ranking das estatísticas.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Contagem {
    pub nome: String,
    /// Faixa: o caminho. Álbum: o nome do álbum. Artista: o nome.
    pub chave: String,
    pub vezes: u32,
    pub ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Estatisticas {
    pub reproducoes: u32,
    pub ms: u64,
    pub faixas_distintas: u32,
    pub artistas: Vec<Contagem>,
    pub albuns: Vec<Contagem>,
    pub faixas: Vec<Contagem>,
    /// 24 posições, na hora local (o Kotlin manda o fuso).
    pub por_hora: Vec<u32>,
    /// 7 posições, domingo primeiro.
    pub por_dia: Vec<u32>,
    /// Maior sequência de dias seguidos com música.
    pub dias_seguidos: u32,
    /// A reprodução mais antiga do período (0 sem nenhuma).
    pub primeira: i64,
}

fn caminho_excluido(caminho: &str, c: &ConfigBiblioteca) -> bool {
    let p = caminho.replace('\\', "/");
    let fora = c.excluidas.iter().any(|e| {
        let e = e.replace('\\', "/");
        let e = e.trim_end_matches('/');
        !e.is_empty() && (p == e || p.starts_with(&format!("{e}/")))
    });
    if fora {
        return true;
    }
    if !c.ocultos && p.split('/').any(|s| s.len() > 1 && s.starts_with('.')) {
        return true;
    }
    const NAO_MUSICA: [&str; 6] = [
        "/Ringtones/",
        "/Notifications/",
        "/Alarms/",
        "/Recordings/",
        "/Call recordings/",
        "/Audiobooks/",
    ];
    c.so_musica && NAO_MUSICA.iter().any(|f| p.contains(f))
}

impl From<core_store::estatisticas::Contagem> for Contagem {
    fn from(c: core_store::estatisticas::Contagem) -> Self {
        Self {
            nome: c.nome,
            chave: c.chave,
            vezes: c.vezes,
            ms: c.ms,
        }
    }
}

/// O `aparelho` das reproduções que vieram do PC.
const ORIGEM_PC: &str = "pc";
/// Até que hora o histórico do PC já foi lido.
const LIDO_PC: &str = "pc.historico";

/// Abre (ou cria) a biblioteca na pasta de dados do app.
#[uniffi::export]
pub fn abrir_biblioteca(dados: String) -> Result<Arc<Biblioteca>, ErroBiblioteca> {
    let dir = PathBuf::from(dados);
    std::fs::create_dir_all(dir.join("capas")).map_err(falhou)?;
    let arquivo_banco = dir.join("biblioteca.db");
    let banco = Banco::abrir(&arquivo_banco).map_err(falhou)?;
    Ok(Arc::new(Biblioteca {
        banco: Mutex::new(banco),
        arquivo_banco,
        varrendo: Mutex::new(()),
        capas: dir.join("capas"),
        colecao: Mutex::new(None),
        lendo_pc: tokio::sync::Mutex::new(()),
        config: Mutex::new(ConfigBiblioteca::default()),
    }))
}

/// Uma cópia do banco, feita sozinha antes de uma mudança de estrutura.
#[derive(Debug, Clone, uniffi::Record)]
pub struct CopiaDaBiblioteca {
    pub arquivo: String,
    pub quando: i64,
    pub bytes: u64,
}

/// As cópias da biblioteca na pasta de dados do app, da mais nova para a mais velha.
#[uniffi::export]
pub fn copias_da_biblioteca(dados: String) -> Vec<CopiaDaBiblioteca> {
    core_store::copias::listar(&PathBuf::from(dados).join("biblioteca.db"))
        .into_iter()
        .map(|c| CopiaDaBiblioteca {
            arquivo: c.arquivo.to_string_lossy().into_owned(),
            quando: c.quando,
            bytes: c.bytes,
        })
        .collect()
}

/// Pede a volta a uma cópia: acontece na próxima vez que o app abrir (o processo tem de recomeçar).
#[uniffi::export]
pub fn voltar_a_copia(dados: String, arquivo: String) -> Result<(), ErroBiblioteca> {
    let banco = PathBuf::from(dados).join("biblioteca.db");
    let c = core_store::copias::listar(&banco)
        .into_iter()
        .find(|c| c.arquivo.to_string_lossy() == arquivo)
        .ok_or_else(|| falhou("a cópia não existe mais"))?;
    core_store::copias::pedir_volta(&banco, Some(&c)).map_err(falhou)
}

fn u(v: &[usize]) -> Vec<u32> {
    v.iter().map(|&i| i as u32).collect()
}

/// O nome como a tela mostra: música sem etiqueta não vira um cartão em branco (no PC, `visivel_ou`).
fn visivel(nome: &str, padrao: &'static str) -> String {
    if nome.trim().is_empty() {
        i18n::tr(padrao).to_owned()
    } else {
        nome.to_owned()
    }
}

fn das_faixas(c: &core_library::colecao::Colecao, v: &[usize]) -> Vec<String> {
    v.iter().map(|&i| c.faixas[i].caminho.clone()).collect()
}

fn dos_albuns(c: &core_library::colecao::Colecao, v: &[usize]) -> Vec<String> {
    v.iter()
        .filter_map(|&i| Some(c.faixas[*c.albuns[i].faixas.first()?].caminho.clone()))
        .collect()
}

fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn letra_info(l: Letra, origem: Origem) -> LetraInfo {
    let por_palavra = l.rica();
    let sincronizada = l.sincronizada();
    let linhas = match l {
        Letra::Sincronizada(v) => v
            .into_iter()
            .map(|x| LinhaLetra {
                inicio_ms: x.inicio_ms,
                palavras: pedacos(&x),
                texto: x.texto,
            })
            .collect(),
        Letra::Simples(v) => v
            .into_iter()
            .map(|texto| LinhaLetra {
                inicio_ms: 0,
                texto,
                palavras: Vec::new(),
            })
            .collect(),
    };
    LetraInfo {
        sincronizada,
        por_palavra,
        linhas,
        origem: origem.nome().to_owned(),
    }
}

/// As palavras da linha, cada uma com onde ela acaba no texto.
fn pedacos(l: &Linha) -> Vec<PalavraLetra> {
    let mut fim = 0;
    l.palavras
        .iter()
        .map(|p| {
            fim += p.texto.encode_utf16().count() as u32;
            PalavraLetra {
                inicio_ms: p.inicio_ms,
                fim,
            }
        })
        .collect()
}

/// A letra do LRCLIB guardada no banco (a sincronizada vence). `None`: o serviço não tinha.
fn da_guardada(g: LetraGuardada) -> Option<(Letra, Origem)> {
    let sinc = g.sincronizada.as_deref().and_then(core_meta::letras::interpretar);
    sinc.or_else(|| Some(Letra::Simples(g.simples?.lines().map(str::to_owned).collect())))
        .map(|l| (l, Origem::Lrclib))
}

/// O tempo das palavras que entra sozinho. A letra que o próprio app baixou pode ter as linhas acertadas; a do arquivo
/// não muda de hora sem a pessoa pedir.
fn palavras_que_servem(r: Option<Palavras>, origem: Origem) -> Option<String> {
    match r? {
        Palavras::Certas(p) => Some(p),
        Palavras::MudamLinhas(p) => (origem == Origem::Lrclib).then_some(p),
    }
}

impl Biblioteca {
    /// A letra da faixa, sem rede, com o tempo das palavras que o app achou. A sem tempo das tags perde para uma por
    /// linha já baixada.
    fn letra_de(&self, caminho: &str) -> Option<(Letra, Origem)> {
        let lida = self
            .no_disco(caminho)
            .and_then(|d| core_meta::letras::ler(Path::new(&d)));
        let baixada = || self.banco().letra_online(caminho).ok()?.and_then(da_guardada);
        let (mut l, origem) = match lida {
            Some((l, Origem::Tags)) if !l.sincronizada() => {
                baixada().filter(|b| b.0.sincronizada()).unwrap_or((l, Origem::Tags))
            }
            Some(l) => l,
            None => baixada()?,
        };
        if let Ok(Some(p)) = self.banco().palavras_da_letra(caminho)
            && p.estado == EstadoPalavras::Tem
        {
            core_meta::letra_palavras::aplicar_na_letra(&mut l, &p.palavras);
        }
        Some((l, origem))
    }

    fn guardar_palavras(&self, caminho: &str, palavras: Option<String>) {
        let p = PalavrasGuardadas {
            estado: if palavras.is_some() {
                EstadoPalavras::Tem
            } else {
                EstadoPalavras::NaoTem
            },
            palavras: palavras.unwrap_or_default(),
            quando: agora_s(),
        };
        let _ = self.banco().gravar_palavras(caminho, &p);
    }

    /// O banco. Depois de um pânico com ele na mão, abre de novo o arquivo de sempre: desfazer a importação do Auxio
    /// põe outro no lugar por um instante, e seguir com aquele perderia tudo que fosse gravado.
    #[track_caller]
    fn banco(&self) -> MutexGuard<'_, Banco> {
        self.banco.trava_refeita(|b| match Banco::abrir(&self.arquivo_banco) {
            Ok(novo) => *b = novo,
            Err(e) => tracing::error!("o banco não reabriu depois de uma falha: {e}"),
        })
    }

    fn tipo_artista(&self) -> TipoArtista {
        if self.config.trava().colaboradores {
            TipoArtista::Todos
        } else {
            TipoArtista::Album
        }
    }

    fn montar(&self) -> Result<Arc<Montada>, ErroBiblioteca> {
        if let Some(c) = self.colecao.trava().clone() {
            return Ok(c);
        }
        let (linhas, raizes, pares) = {
            let b = self.banco();
            let linhas = b.linhas_colecao().map_err(falhou)?;
            let raizes: Vec<String> = b
                .pastas()
                .map_err(falhou)?
                .into_iter()
                .filter(|p| p.na_colecao)
                .map(|p| p.caminho)
                .collect();
            (linhas, raizes, b.remoto_locais().map_err(falhou)?)
        };
        let cfg = self.config.trava().clone();
        // o arquivo que é o par de uma faixa do PC não aparece: quem aparece é a faixa, com ele dentro
        let mut capas_daqui: HashMap<String, String> = HashMap::new();
        let mut linhas: Vec<_> = linhas
            .into_iter()
            .filter(|l| {
                if let Some((id, _)) = pares.get(&l.caminho) {
                    if let Some(c) = &l.capa {
                        capas_daqui.insert(core_store::remoto::caminho_de(id), c.clone());
                    }
                    return false;
                }
                !caminho_excluido(&l.caminho, &cfg)
            })
            .collect();
        // sem a capa do PC ainda, serve a do arquivo daqui (já está no disco)
        for l in &mut linhas {
            if let Some(c) = capas_daqui.get(&l.caminho)
                && l.capa
                    .as_deref()
                    .is_none_or(|h| !capas::miniatura(&self.capas, h).exists())
            {
                l.capa = Some(c.clone());
            }
        }
        let locais = pares
            .into_iter()
            .map(|(arq, (id, proprio))| (core_store::remoto::caminho_de(&id), (arq, proprio)))
            .collect();
        let seps: Vec<&str> = if cfg.separadores.is_empty() {
            core_library::agrupar::SEPARADORES_PADRAO.to_vec()
        } else {
            cfg.separadores.iter().map(String::as_str).collect()
        };
        let c = Arc::new(Montada::nova(Colecao::montar(linhas, &seps, &[], &raizes), locais));
        *self.colecao.trava() = Some(c.clone());
        Ok(c)
    }

    /// Cada lista do PC vira (ou atualiza) a playlist comum de mesmo nome, menos a que foi mexida aqui desde a última
    /// vez.
    fn aplicar_playlists(&self, listas: Vec<(String, Vec<String>)>) -> Result<u32, ErroBiblioteca> {
        let estado_arq = self.arquivo_banco.with_file_name("playlists-do-pc.json");
        let mut estado: HashMap<String, Vec<String>> = std::fs::read(&estado_arq)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // o que a lista tinha pode ter virado faixa do PC desde então
        for v in estado.values_mut() {
            *v = self.canonicos(std::mem::take(v));
        }
        let mut mudaram = 0u32;
        for (nome, faixas) in listas {
            let faixas = self.canonicos(faixas);
            let chave = nome.to_lowercase();
            let mut b = self.banco();
            let existente = b
                .playlists()
                .map_err(falhou)?
                .into_iter()
                .find(|p| p.regras.is_empty() && p.nome.to_lowercase() == chave);
            match existente {
                None => {
                    if faixas.is_empty() {
                        continue;
                    }
                    let id = b.criar_playlist(&nome, None, "").map_err(falhou)?;
                    b.definir_faixas_da_playlist(id, &faixas).map_err(falhou)?;
                }
                Some(p) => {
                    let atuais = b.faixas_da_playlist(p.id).map_err(falhou)?;
                    let nossa = atuais.is_empty() || estado.get(&chave).is_some_and(|e| *e == atuais);
                    if !nossa || atuais == faixas {
                        if atuais == faixas {
                            estado.insert(chave, faixas);
                        }
                        continue;
                    }
                    b.definir_faixas_da_playlist(p.id, &faixas).map_err(falhou)?;
                }
            }
            estado.insert(chave, faixas);
            mudaram += 1;
        }
        if let Ok(b) = serde_json::to_vec(&estado) {
            let _ = std::fs::write(&estado_arq, b);
        }
        Ok(mudaram)
    }

    fn sujar(&self) {
        *self.colecao.trava() = None;
    }
}

#[uniffi::export]
impl Biblioteca {
    /// Varre as pastas (as que não estão mais na lista saem, com as faixas). Bloqueia: chame fora da
    /// thread da interface.
    pub fn varrer(
        &self,
        pastas: Vec<String>,
        tudo: bool,
        ouvinte: Arc<dyn OuvinteVarredura>,
    ) -> Result<ResumoVarredura, ErroBiblioteca> {
        let t0 = std::time::Instant::now();
        let _so_uma = self.varrendo.trava();
        let mut b = Banco::abrir(&self.arquivo_banco).map_err(falhou)?;
        // acerta a lista de pastas com o banco
        for p in b.pastas().map_err(falhou)? {
            // as pastas virtuais do PC não são do disco
            if !pastas.contains(&p.caminho) && !p.caminho.starts_with(core_store::remoto::PASTA_PC) {
                b.remover_pasta(p.id).map_err(falhou)?;
            }
        }
        let mut op = varredura::Opcoes::new(&self.capas);
        op.reler_tudo = tudo;
        // no Android cada listagem de pasta passa pelo FUSE do sistema (~30 ms): 5 mil faixas em 600 pastas
        // levavam 19 s a cada abertura sem nada mudar; pastas com a mesma data não são listadas de novo
        op.reusar_pastas = true;
        let mut r = ResumoVarredura {
            encontrados: 0,
            novos: 0,
            alterados: 0,
            removidos: 0,
            erros: 0,
            ms: 0,
        };
        for p in &pastas {
            let raiz = Path::new(p);
            if !raiz.is_dir() {
                continue;
            }
            let id = b.adicionar_pasta(p).map_err(falhou)?;
            let rel = varredura::varrer(&mut b, id, raiz, None, &op, |g| {
                let fase = match g.fase {
                    varredura::Fase::Listando => FaseVarredura::Listando,
                    varredura::Fase::Lendo => FaseVarredura::Lendo,
                    varredura::Fase::Concluida => FaseVarredura::Concluida,
                };
                ouvinte.andamento(fase, g.feitos as u32, g.total as u32);
            })
            .map_err(falhou)?;
            r.encontrados += rel.encontrados as u32;
            r.novos += rel.novos as u32;
            r.alterados += rel.alterados as u32;
            r.removidos += rel.removidos as u32;
            r.erros += rel.erros_leitura as u32;
        }
        drop(b);
        self.casar_com_o_pc()?;
        self.sujar();
        r.ms = t0.elapsed().as_millis() as u64;
        Ok(r)
    }

    /// A pasta da sincronização mudou de lugar: o banco passa a apontar para lá (contagens, notas,
    /// histórico e playlists continuam). Devolve quantas faixas mudaram.
    pub fn mover_pasta(&self, antiga: String, nova: String) -> Result<u32, ErroBiblioteca> {
        let n = self.banco().mover_pasta(&antiga, &nova).map_err(falhou)?;
        *self.colecao.trava() = None;
        Ok(n as u32)
    }

    /// As playlists do PC: a sincronização traz `<pasta>/Playlists/*.m3u8` (caminhos relativos, com `/`), e
    /// até a 1.0.8 nada no celular lia esses arquivos (o Auxio lia; o backup dele trouxe as playlists, mas
    /// vazias). Cada arquivo vira (ou atualiza) a playlist de mesmo nome com as faixas que já estão no
    /// celular. Uma playlist que você mexeu no celular desde a última importação não é sobrescrita (a
    /// edição vai para o PC, que devolve a lista atualizada). Devolve quantas playlists mudaram.
    pub fn importar_playlists_do_pc(&self, pasta: String) -> Result<u32, ErroBiblioteca> {
        let dir = PathBuf::from(&pasta).join("Playlists");
        let Ok(ler) = std::fs::read_dir(&dir) else { return Ok(0) };
        let mut arquivos: Vec<PathBuf> = ler
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("m3u8") || e.eq_ignore_ascii_case("m3u"))
            })
            .collect();
        arquivos.sort();
        let troncos: std::collections::HashSet<String> = arquivos
            .iter()
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
            .collect();
        let mut listas = Vec::new();
        for arq in &arquivos {
            let Some(tronco) = arq.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let nome = nome_da_playlist_do_pc(&tronco, &troncos);
            let Ok(texto) = std::fs::read_to_string(arq) else {
                continue;
            };
            let base = arq.parent().unwrap_or(&dir);
            let faixas: Vec<String> = texto
                .lines()
                .map(|l| l.trim_start_matches('\u{feff}').trim())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(|l| juntar_relativo(base, l))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            listas.push((nome, faixas));
        }
        self.aplicar_playlists(listas)
    }

    /// Os álbuns que já estão na pasta da música e que a sincronização não pôs lá (do Syncthing, de
    /// outro app, copiados à mão): chave aproximada (artista + álbum) → quantas faixas. A sincronização
    /// usa para não mandar de novo o que o aparelho já tem (retorno 1.0).
    pub fn albuns_alheios(&self, pasta: String) -> HashMap<String, u32> {
        let base = PathBuf::from(&pasta);
        let nossos = sync::recepcao::Indice::ler(&base);
        let faixas = self.banco().faixas_sob(&pasta).unwrap_or_default();
        let raiz = pasta.trim_end_matches(['/', '\\']).replace('\\', "/");
        let mut v: HashMap<String, u32> = HashMap::new();
        for f in faixas {
            let c = f.caminho.replace('\\', "/");
            let rel = c.get(raiz.len()..).unwrap_or("").trim_start_matches('/');
            if rel.is_empty() || rel.starts_with(sync::recepcao::TRABALHO) || nossos.arquivos.contains_key(rel) {
                continue;
            }
            let artista = core_library::delimitado::de_delimitado(&f.artistas_album)
                .into_iter()
                .next()
                .or_else(|| core_library::delimitado::de_delimitado(&f.artistas).into_iter().next())
                .unwrap_or_default();
            let k = sync::manifesto::chave_aproximada(&artista, &f.album);
            if !k.is_empty() {
                *v.entry(k).or_default() += 1;
            }
        }
        v
    }

    /// A coleção inteira, num lote.
    pub fn colecao(&self) -> Result<ColecaoInfo, ErroBiblioteca> {
        let c = self.montar()?;
        let fotos: HashMap<String, String> = self
            .banco()
            .remoto_fotos()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(nomes, hash)| {
                let nomes = core_library::delimitado::de_delimitado(&nomes);
                Some((core_store::dobrar(nomes.iter().find(|n| !n.trim().is_empty())?), hash))
            })
            .collect();
        Ok(ColecaoInfo {
            faixas: c
                .faixas
                .iter()
                .map(|f| FaixaInfo {
                    do_pc: f.caminho.starts_with(core_store::remoto::PREFIXO),
                    local: c.locais.get(&f.caminho).map(|l| l.0.clone()),
                    propria: c.locais.get(&f.caminho).is_some_and(|l| l.1),
                    caminho: f.caminho.clone(),
                    titulo: f.titulo_ou_arquivo().to_owned(),
                    artistas: f.artistas.clone(),
                    album: f.album_idx as u32,
                    numero: f.numero,
                    disco: f.disco,
                    ano: f.ano,
                    duracao_ms: f.duracao_ms,
                    generos: f.generos.clone(),
                    qualidade: f.qualidade(),
                    capa: f.capa.clone(),
                    adicionada_em: f.adicionada_em,
                    tocadas: f.tocada_vezes,
                    tocada_em: f.tocada_em,
                    amada: f.amada,
                })
                .collect(),
            albuns: c
                .albuns
                .iter()
                .map(|a| AlbumInfo {
                    titulo: visivel(&a.titulo, ALBUM_DESCONHECIDO),
                    artista: visivel(&a.artista, ARTISTA_DESCONHECIDO),
                    ano: a.ano,
                    faixas: u(&a.faixas),
                    duracao_ms: a.duracao_ms,
                    capa: a.capa.clone(),
                    qualidade: a.qualidade.clone(),
                    hi_res: a.hi_res,
                    adicionado: a.adicionado,
                    tocado_em: a.tocado_em,
                    tocadas: a.tocadas,
                })
                .collect(),
            artistas: c
                .artistas(self.tipo_artista())
                .iter()
                .map(|a| ArtistaInfo {
                    foto: fotos.get(&core_store::dobrar(&a.nome)).cloned(),
                    nome: visivel(&a.nome, ARTISTA_DESCONHECIDO),
                    albuns: u(&a.albuns),
                    faixas: u(&a.faixas),
                })
                .collect(),
            generos: c
                .generos
                .iter()
                .map(|g| GeneroInfo {
                    nome: visivel(&g.nome, GENERO_DESCONHECIDO),
                    faixas: u(&g.faixas),
                })
                .collect(),
        })
    }

    /// R7.5: o feed do Descobrir (os caminhos), uma faixa por álbum, as menos ouvidas antes.
    pub fn descobrir(
        &self,
        genero: Option<String>,
        semente: u64,
        n: u32,
        pular: Vec<String>,
    ) -> Result<Vec<String>, ErroBiblioteca> {
        let c = self.montar()?;
        let pular: std::collections::HashSet<&str> = pular.iter().map(String::as_str).collect();
        let ids: std::collections::HashSet<i64> = c
            .faixas
            .iter()
            .filter(|f| pular.contains(f.caminho.as_str()))
            .map(|f| f.id)
            .collect();
        let v = core_library::descobrir::feed(&c, genero.as_deref(), semente, n as usize, &ids);
        Ok(das_faixas(&c, &v))
    }

    /// Os gêneros com faixas bastantes para um feed.
    pub fn generos_descobrir(&self) -> Result<Vec<String>, ErroBiblioteca> {
        Ok(core_library::descobrir::generos_do_feed(&*self.montar()?, 6))
    }

    /// Faixas parecidas com a `base` (mesmo artista, gênero, época): a Rádio e "Parecidas".
    pub fn parecidas(
        &self,
        base: String,
        n: u32,
        semente: u64,
        evitar_artistas: Vec<String>,
    ) -> Result<Vec<String>, ErroBiblioteca> {
        let c = self.montar()?;
        let Some(base) = c.faixas.iter().position(|f| f.caminho == base) else {
            return Ok(vec![]);
        };
        let ev = core_library::parecidas::Evitar {
            artistas: evitar_artistas.into_iter().map(|a| a.to_lowercase()).collect(),
            ..Default::default()
        };
        let v = core_library::parecidas::parecidas(&c, base, n as usize, semente, &ev);
        Ok(das_faixas(&c, &v))
    }

    /// A página de um artista: lançamentos separados, participações, as suas mais tocadas e o destaque.
    pub fn pagina_artista(&self, nome: String) -> Result<PaginaArtistaInfo, ErroBiblioteca> {
        let c = self.montar()?;
        let p = core_library::artista::pagina(&c, &nome, 5);
        let ordem = core_library::artista::ordem_de_tocar(&c, &p, &nome);
        Ok(PaginaArtistaInfo {
            albuns: dos_albuns(&c, &p.albuns),
            singles: dos_albuns(&c, &p.singles),
            coletaneas: dos_albuns(&c, &p.coletaneas),
            participacoes: dos_albuns(&c, &p.participacoes),
            mais_tocadas: das_faixas(&c, &p.mais_tocadas),
            destaque: p.destaque.and_then(|d| dos_albuns(&c, &[d]).pop()),
            ordem_tocar: das_faixas(&c, &ordem),
        })
    }

    /// Os créditos das etiquetas de uma faixa (compositor, produtor...).
    pub fn creditos(&self, caminho: String) -> Vec<CreditoInfo> {
        let caminho = self.no_disco(&caminho).unwrap_or(caminho);
        self.banco()
            .creditos(&caminho)
            .unwrap_or_default()
            .into_iter()
            .map(|c| CreditoInfo {
                papel: c.papel,
                nome: c.nome,
            })
            .collect()
    }

    /// A forma de onda e o clímax de uma faixa (analisa uma vez; fica em `ondas/` ao lado das capas).
    pub fn onda(&self, caminho: String) -> Option<OndaInfo> {
        let caminho = self.no_disco(&caminho)?;
        let cache = self.capas.parent()?.join("ondas");
        let o = core_audio::onda::obter(
            &cache,
            std::path::Path::new(&caminho),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .ok()?;
        Some(OndaInfo {
            picos: o.picos,
            climax_s: o.climax,
            duracao_s: o.duracao,
        })
    }

    /// Busca na coleção (sem acento, aproximada), a cada tecla.
    pub fn buscar(&self, termo: String, limite: u32) -> Result<Achados, ErroBiblioteca> {
        let c = self.montar()?;
        let t = termo.trim();
        if t.is_empty() {
            return Ok(Achados {
                faixas: vec![],
                albuns: vec![],
                artistas: vec![],
            });
        }
        let n = limite as usize;
        // a grafia mais perto primeiro; as mais tocadas desempatam (o fuzzy fica por último)
        let mut faixas = c.faixas_por_proximidade(t);
        faixas.truncate(n);
        let mut albuns = c.albuns_por_proximidade(t);
        albuns.truncate(n);
        let mut artistas = c.artistas_por_proximidade(self.tipo_artista(), t);
        artistas.truncate(n);
        let por_nome = c.artistas(self.tipo_artista());
        Ok(Achados {
            faixas: das_faixas(&c, &faixas),
            albuns: dos_albuns(&c, &albuns),
            artistas: artistas.iter().map(|&i| por_nome[i].nome.clone()).collect(),
        })
    }

    /// O arquivo da capa: a miniatura da grade (256 px) ou a grande (512 px).
    pub fn caminho_capa(&self, hash: String, grande: bool) -> Option<String> {
        let p = if grande {
            Some(capas::miniatura(&self.capas, &hash)).filter(|p| p.exists())
        } else {
            capas::garantir_grade(&self.capas, &hash)
        };
        p.map(|p| p.to_string_lossy().into_owned())
    }

    /// Uma faixa tocou (conta como tocada a partir da metade ou de 4 minutos, quem decide é o player).
    pub fn tocou(&self, caminho: String, tocado_ms: u64) -> Result<(), ErroBiblioteca> {
        let caminho = self.canonico(&caminho);
        let c = self.montar()?;
        let f = c.faixas.iter().find(|f| f.caminho == caminho);
        let agora = agora_s();
        let b = self.banco();
        b.registrar_reproducao(&Reproducao {
            faixa_id: f.map(|f| f.id),
            caminho: caminho.clone(),
            titulo: f.map(|f| f.titulo.clone()).unwrap_or_default(),
            artistas: f.map(|f| f.artistas_texto()).unwrap_or_default(),
            album: f.map(|f| f.album.clone()).unwrap_or_default(),
            duracao_ms: f.map_or(0, |f| f.duracao_ms),
            quando: agora,
            tocado_ms,
            aparelho: "celular".into(),
        })
        .map_err(falhou)?;
        b.contar_reproducao(&caminho, agora).map_err(falhou)?;
        drop(b);
        self.sujar();
        Ok(())
    }

    /// A reprodução mais nova que veio do PC (0 sem nenhuma): de onde pedir as próximas.
    pub fn historico_pc_ultimo(&self) -> i64 {
        let b = self.banco();
        // o PC 2.0 pula o que tocou aqui e diz até onde leu: um lote só com pulos não pode voltar sempre
        let lido = b
            .ajuste(LIDO_PC)
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        b.historico_ultimo(ORIGEM_PC).unwrap_or(0).max(lido)
    }

    /// Junta ao histórico daqui as reproduções do PC (a resposta de `historico_pc`): as estatísticas do
    /// celular passam a contar as duas (1.0.1). A faixa é achada pelo título e pelo artista; a que não
    /// está no celular conta assim mesmo, pelo nome. Devolve quantas entraram.
    pub fn importar_historico_pc(&self, json: String) -> Result<u32, ErroBiblioteca> {
        let v: serde_json::Value = serde_json::from_str(&json).map_err(falhou)?;
        let c = self.montar()?;
        use core_model::texto::so_letras as norma;
        let mut por_nome: HashMap<(String, String), usize> = HashMap::new();
        for (i, f) in c.faixas.iter().enumerate() {
            let art = f.artistas.first().map(String::as_str).unwrap_or("");
            por_nome.entry((norma(f.titulo_ou_arquivo()), norma(art))).or_insert(i);
        }
        let ultimo = self.historico_pc_ultimo();
        let b = self.banco();
        let mut n = 0u32;
        for p in v["plays"].as_array().into_iter().flatten() {
            let quando = p["when"].as_i64().unwrap_or(0);
            if quando <= ultimo {
                continue; // já veio
            }
            let titulo = p["title"].as_str().unwrap_or("").to_owned();
            // o PC guarda os artistas delimitados (";A;B;"); aqui o histórico usa "A, B"
            let bruto = p["artists"].as_str().unwrap_or("");
            let artistas: Vec<String> = if bruto.starts_with(';') {
                core_library::delimitado::de_delimitado(bruto)
            } else {
                bruto.split(", ").map(str::to_owned).filter(|s| !s.is_empty()).collect()
            };
            let achada = por_nome
                .get(&(
                    norma(&titulo),
                    norma(artistas.first().map(String::as_str).unwrap_or("")),
                ))
                .map(|&i| &c.faixas[i]);
            b.registrar_reproducao(&Reproducao {
                faixa_id: achada.map(|f| f.id),
                caminho: achada.map_or_else(|| format!("pc:{titulo}"), |f| f.caminho.clone()),
                titulo,
                artistas: artistas.join(", "),
                album: p["album"].as_str().unwrap_or("").to_owned(),
                duracao_ms: p["duration_ms"].as_u64().unwrap_or(0),
                quando,
                tocado_ms: p["ms"].as_u64().unwrap_or(0),
                aparelho: ORIGEM_PC.into(),
            })
            .map_err(falhou)?;
            n += 1;
        }
        if let Some(l) = v["last"].as_i64().filter(|l| *l > ultimo) {
            b.definir_ajuste(LIDO_PC, &l.to_string()).map_err(falhou)?;
        }
        Ok(n)
    }

    /// As últimas faixas tocadas neste celular (caminhos, da mais recente), sem repetir.
    pub fn recentes(&self, limite: u32) -> Result<Vec<String>, ErroBiblioteca> {
        let h = self.banco().historico(limite as usize * 8).map_err(falhou)?;
        let mut v: Vec<String> = Vec::new();
        for r in h.into_iter().filter(|r| r.aparelho != ORIGEM_PC) {
            if !v.contains(&r.caminho) {
                v.push(r.caminho);
            }
            if v.len() >= limite as usize {
                break;
            }
        }
        Ok(v)
    }

    /// R7.10: as últimas `limite` vezes que algo tocou, da mais nova (com repetidas).
    pub fn historico(&self, limite: u32) -> Result<Vec<Ouvida>, ErroBiblioteca> {
        let h = self.banco().historico(limite as usize).map_err(falhou)?;
        Ok(h.into_iter()
            .map(|r| Ouvida {
                caminho: r.caminho,
                titulo: r.titulo,
                artistas: r.artistas,
                quando: r.quando,
                tocado_ms: r.tocado_ms,
            })
            .collect())
    }

    pub fn amar(&self, caminhos: Vec<String>, amada: bool) -> Result<u32, ErroBiblioteca> {
        let caminhos = self.canonicos(caminhos);
        let n = {
            let mut b = self.banco();
            let n = b.definir_amada(&caminhos, amada).map_err(falhou)?;
            Self::anotar_amei(&b, &caminhos, amada)?;
            n
        };
        self.sujar();
        Ok(n as u32)
    }

    /// Troca as configurações de biblioteca; a próxima `colecao()` já sai filtrada.
    pub fn configurar(&self, config: ConfigBiblioteca) {
        let mudou = *self.config.trava() != config;
        *self.config.trava() = config;
        if mudou {
            self.sujar();
        }
    }

    /// Ganho e formato de uma faixa, para o player.
    pub fn info_tocar(&self, caminho: String) -> Option<InfoTocar> {
        let p = self.banco().para_tocar_caminho(&caminho).ok()??;
        Some(InfoTocar {
            rg_faixa_ganho: p.rg_faixa_ganho,
            rg_faixa_pico: p.rg_faixa_pico,
            rg_album_ganho: p.rg_album_ganho,
            rg_album_pico: p.rg_album_pico,
            formato: p.formato,
            taxa: p.taxa,
            bits: p.bits,
        })
    }

    /// A letra da faixa sem rede: o `.lrc` ao lado vence, depois a das tags, depois a do LRCLIB já guardada
    /// no banco do app (nunca nos arquivos de música, R-D14).
    pub fn letra(&self, caminho: String) -> Option<LetraInfo> {
        let (l, origem) = self.letra_de(&self.canonico(&caminho))?;
        Some(letra_info(l, origem))
    }

    /// Procura no LRCLIB o que falta à letra da faixa: ela inteira, ou só o tempo das palavras quando já há uma por
    /// linha (que não é trocada). Bloqueia na rede: chame fora da linha principal. O que o LRCLIB não tinha há menos
    /// de 30 dias não é pedido de novo. A resposta fica no banco; só saem do aparelho artista, título, álbum e
    /// duração. `None`: a letra continua como [`Self::letra`] a dá.
    pub fn buscar_letra_online(&self, caminho: String) -> Option<LetraInfo> {
        const DE_NOVO_S: i64 = 30 * 86_400;
        let caminho = self.canonico(&caminho);
        let ja_tinha = match self.letra_de(&caminho) {
            Some((Letra::Simples(_), Origem::ArquivoLrc)) => return None,
            Some((l, _)) if l.rica() => return None,
            Some((Letra::Sincronizada(l), origem)) => Some((l, origem)),
            _ => None,
        };
        let recente = if ja_tinha.is_some() {
            let p = self.banco().palavras_da_letra(&caminho).ok()?;
            p.is_some_and(|p| p.estado == EstadoPalavras::Recusada || p.quando > agora_s() - DE_NOVO_S)
        } else {
            let g = self.banco().letra_online(&caminho).ok()?;
            g.is_some_and(|g| g.achou || g.quando > agora_s() - DE_NOVO_S)
        };
        if recente {
            return None;
        }
        let c = self.montar().ok()?;
        let f = c.faixas.iter().find(|f| f.caminho == caminho)?;
        let (artistas, segundos) = (f.artistas_texto(), (f.duracao_ms / 1000) as u32);
        // sem rede ou serviço fora do ar: não grava nada, tenta de novo na próxima vez que tocar
        if let Some((linhas, origem)) = ja_tinha {
            let r = core_meta::lrclib::buscar_palavras(&artistas, &f.titulo, &f.album, segundos, &linhas).ok()?;
            self.guardar_palavras(&caminho, palavras_que_servem(r, origem));
        } else {
            let a = core_meta::lrclib::buscar(&artistas, &f.titulo, &f.album, segundos)
                .ok()?
                .unwrap_or_default();
            let g = LetraGuardada {
                achou: !a.vazia(),
                sincronizada: a.sincronizada,
                simples: a.simples,
                instrumental: a.instrumental,
                quando: agora_s(),
            };
            let _ = self.banco().gravar_letra_online(&caminho, &g);
            if !a.palavras_depois {
                self.guardar_palavras(&caminho, a.palavras);
            }
        }
        self.letra(caminho)
    }

    /// As playlists comuns (as inteligentes ficam no PC), com as faixas.
    pub fn playlists(&self) -> Result<Vec<PlaylistInfo>, ErroBiblioteca> {
        let b = self.banco();
        let mut v = Vec::new();
        for p in b.playlists().map_err(falhou)? {
            if !p.regras.is_empty() {
                continue;
            }
            let faixas = b.faixas_da_playlist(p.id).map_err(falhou)?;
            v.push(PlaylistInfo {
                id: p.id,
                nome: p.nome,
                faixas,
                modificada: p.modificada,
            });
        }
        v.sort_by_key(|a| std::cmp::Reverse(a.modificada));
        Ok(v)
    }

    pub fn criar_playlist(&self, nome: String, caminhos: Vec<String>) -> Result<i64, ErroBiblioteca> {
        let caminhos = self.canonicos(caminhos);
        let mut b = self.banco();
        let id = b.criar_playlist(&nome, None, "").map_err(falhou)?;
        if !caminhos.is_empty() {
            b.definir_faixas_da_playlist(id, &caminhos).map_err(falhou)?;
        }
        Ok(id)
    }

    pub fn renomear_playlist(&self, id: i64, nome: String) -> Result<(), ErroBiblioteca> {
        self.banco().renomear_playlist(id, &nome).map_err(falhou)
    }

    pub fn apagar_playlist(&self, id: i64) -> Result<(), ErroBiblioteca> {
        self.banco().apagar_playlist(id).map_err(falhou)
    }

    /// Acrescenta no fim; com `sem_repetir`, o que já está fica de fora. Devolve quantas entraram.
    pub fn adicionar_a_playlist(
        &self,
        id: i64,
        caminhos: Vec<String>,
        sem_repetir: bool,
    ) -> Result<u32, ErroBiblioteca> {
        let caminhos = self.canonicos(caminhos);
        let n = self
            .banco()
            .adicionar_a_playlist(id, &caminhos, sem_repetir)
            .map_err(falhou)?;
        Ok(n as u32)
    }

    /// Reordenar ou tirar faixas: a lista nova inteira.
    pub fn definir_faixas_da_playlist(&self, id: i64, caminhos: Vec<String>) -> Result<(), ErroBiblioteca> {
        let caminhos = self.canonicos(caminhos);
        self.banco().definir_faixas_da_playlist(id, &caminhos).map_err(falhou)
    }

    /// Estatísticas do que tocou desde `desde` (segundos Unix; 0 = sempre). `fuso_s` é o deslocamento
    /// da hora local (para "por hora" e para contar os dias).
    pub fn estatisticas(&self, desde: i64, fuso_s: i64, limite: u32) -> Result<Estatisticas, ErroBiblioteca> {
        let h = self.banco().historico_para_contar(desde).map_err(falhou)?;
        let col = self.montar().ok();
        let faixas = col
            .iter()
            .flat_map(|c| c.faixas.iter().map(|f| (f.caminho.as_str(), f.artistas.as_slice())));
        let e = core_store::estatisticas::contar(&h, faixas, |_| fuso_s, limite as usize);
        let lista = |v: Vec<core_store::estatisticas::Contagem>| v.into_iter().map(Contagem::from).collect();
        Ok(Estatisticas {
            reproducoes: e.reproducoes,
            ms: e.ms,
            faixas_distintas: e.faixas_distintas,
            artistas: lista(e.artistas),
            albuns: lista(e.albuns),
            faixas: lista(e.faixas),
            por_hora: e.por_hora.to_vec(),
            por_dia: e.por_dia.to_vec(),
            dias_seguidos: e.dias_seguidos,
            primeira: e.primeira,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// WAV PCM 16 bits mono de `ms` milissegundos de silêncio.
    fn wav(ms: u32) -> Vec<u8> {
        let taxa = 8000u32;
        let dados = taxa * ms / 1000 * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + dados).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&taxa.to_le_bytes());
        v.extend_from_slice(&(taxa * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&dados.to_le_bytes());
        v.resize(v.len() + dados as usize, 0);
        v
    }

    struct Mudo;
    impl OuvinteVarredura for Mudo {
        fn andamento(&self, _: FaseVarredura, _: u32, _: u32) {}
    }

    /// Segura a varredura no meio até o teste soltar.
    struct Trava(
        std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
        std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
    );
    impl OuvinteVarredura for Trava {
        fn andamento(&self, fase: FaseVarredura, _: u32, _: u32) {
            if fase == FaseVarredura::Lendo
                && let Some(tx) = self.0.lock().unwrap().take()
            {
                tx.send(()).unwrap();
                let _ = self.1.lock().unwrap().recv();
            }
        }
    }

    /// 1.0.3: a coleção (e as playlists) abrem com a varredura rodando, sem esperar por ela.
    #[test]
    fn colecao_nao_espera_a_varredura() {
        let base = std::env::temp_dir().join(format!("ffi-varrendo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musica = base.join("Music").join("A - B");
        std::fs::create_dir_all(&musica).unwrap();
        std::fs::write(musica.join("01 - Um.wav"), wav(500)).unwrap();
        let bib = abrir_biblioteca(base.join("dados").to_string_lossy().into_owned()).unwrap();
        let pasta = base.join("Music").to_string_lossy().into_owned();
        bib.varrer(vec![pasta.clone()], false, Arc::new(Mudo)).unwrap();
        std::fs::write(musica.join("02 - Dois.wav"), wav(500)).unwrap();

        let (no_meio_tx, no_meio) = std::sync::mpsc::channel();
        let (soltar, soltar_rx) = std::sync::mpsc::channel();
        let ouvinte = Arc::new(Trava(
            std::sync::Mutex::new(Some(no_meio_tx)),
            std::sync::Mutex::new(soltar_rx),
        ));
        let b2 = bib.clone();
        let p2 = pasta.clone();
        let t = std::thread::spawn(move || b2.varrer(vec![p2], false, ouvinte).unwrap());
        no_meio.recv().unwrap();
        // a varredura está parada no meio: a coleção de antes sai já
        let (tx, rx) = std::sync::mpsc::channel();
        let b3 = bib.clone();
        std::thread::spawn(move || {
            tx.send((
                b3.colecao().unwrap().faixas.len(),
                b3.playlists().unwrap().len() + b3.recentes(40).unwrap().len(),
            ))
            .unwrap()
        });
        let (n, _) = rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("a coleção esperou a varredura");
        assert_eq!(n, 1);
        soltar.send(()).unwrap();
        assert_eq!(t.join().unwrap().novos, 1);
        assert_eq!(bib.colecao().unwrap().faixas.len(), 2);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Música sem etiqueta nenhuma: álbum, artista e gênero têm nome na tela (achado pela bancada do celular).
    #[test]
    fn sem_etiqueta_nao_fica_em_branco() {
        let base = std::env::temp_dir().join(format!("ffi-sem-etiqueta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musica = base.join("Music");
        std::fs::create_dir_all(&musica).unwrap();
        std::fs::write(musica.join("gravacao.wav"), wav(500)).unwrap();
        let bib = abrir_biblioteca(base.join("dados").to_string_lossy().into_owned()).unwrap();
        bib.varrer(vec![musica.to_string_lossy().into_owned()], false, Arc::new(Mudo))
            .unwrap();
        let c = bib.colecao().unwrap();
        assert_eq!((c.albuns.len(), c.artistas.len(), c.generos.len()), (1, 1, 1));
        for n in [
            &c.albuns[0].titulo,
            &c.albuns[0].artista,
            &c.artistas[0].nome,
            &c.generos[0].nome,
        ] {
            assert!(!n.trim().is_empty(), "{:?} {:?}", c.albuns, c.generos);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Estresse: uma coleção dez vezes a do dono no celular. Fora da bateria normal:
    /// `cargo test --release -p mobile-ffi estresse -- --ignored --nocapture`
    #[test]
    #[ignore = "estresse: pesado, rode à parte em release"]
    fn estresse_colecao_grande_no_celular() {
        let n: usize = std::env::var("AUDIOPHILE_ESTRESSE_FAIXAS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(50_000);
        let base = std::env::temp_dir().join("ffi-estresse");
        let musica = base.join("Music");
        let marca = musica.join(format!(".gerada-{n}"));
        if !marca.exists() {
            let _ = std::fs::remove_dir_all(&base);
            let um = wav(1);
            for i in 0..n {
                let pasta = musica.join(format!("Artista {} - Álbum {}", i / 40, i / 10));
                std::fs::create_dir_all(&pasta).unwrap();
                std::fs::write(pasta.join(format!("{:02} - Faixa {i}.wav", i % 10 + 1)), &um).unwrap();
            }
            std::fs::write(&marca, b"").unwrap();
        }
        let dados = base.join("dados");
        let _ = std::fs::remove_dir_all(&dados);
        let bib = abrir_biblioteca(dados.to_string_lossy().into_owned()).unwrap();
        let pasta = musica.to_string_lossy().into_owned();
        let t = std::time::Instant::now();
        let r = bib.varrer(vec![pasta.clone()], false, Arc::new(Mudo)).unwrap();
        eprintln!(
            "varredura inicial: {} faixas em {:.2} s",
            r.encontrados,
            t.elapsed().as_secs_f64()
        );
        assert_eq!(r.encontrados as usize, n);
        let t = std::time::Instant::now();
        let r = bib.varrer(vec![pasta.clone()], false, Arc::new(Mudo)).unwrap();
        eprintln!("varredura ao abrir (nada mudou): {:.2} s", t.elapsed().as_secs_f64());
        assert_eq!(r.novos + r.alterados + r.removidos, 0);
        for k in 0..2 {
            let t = std::time::Instant::now();
            let c = bib.colecao().unwrap();
            eprintln!(
                "colecao() {k}: {} faixas, {} álbuns, {} artistas em {:.2} s",
                c.faixas.len(),
                c.albuns.len(),
                c.artistas.len(),
                t.elapsed().as_secs_f64()
            );
            assert_eq!(c.faixas.len(), n);
        }
        let t = std::time::Instant::now();
        let a = bib.buscar("Faixa 4242".into(), 50).unwrap();
        eprintln!(
            "busca: {} em {:.1} ms",
            a.faixas.len(),
            t.elapsed().as_secs_f64() * 1000.0
        );
        let t = std::time::Instant::now();
        let _ = bib.recentes(40).unwrap();
        let _ = bib.playlists().unwrap();
        eprintln!("recentes + playlists: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = std::time::Instant::now();
        let alheios = bib.albuns_alheios(pasta);
        eprintln!(
            "albuns_alheios: {} em {:.2} s",
            alheios.len(),
            t.elapsed().as_secs_f64()
        );
        let _ = std::fs::remove_dir_all(&dados);
    }

    #[test]
    fn varre_monta_busca_e_conta() {
        let base = std::env::temp_dir().join(format!("ffi-biblioteca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musica = base.join("Music").join("Artista X - Disco Y");
        std::fs::create_dir_all(&musica).unwrap();
        let f1 = musica.join("01 - Primeira.wav");
        std::fs::write(&f1, wav(1500)).unwrap();
        std::fs::write(musica.join("02 - Segunda.wav"), wav(800)).unwrap();
        let dados = base.join("dados");

        let bib = abrir_biblioteca(dados.to_string_lossy().into_owned()).unwrap();
        let pasta = base.join("Music").to_string_lossy().into_owned();
        let r = bib.varrer(vec![pasta.clone()], false, Arc::new(Mudo)).unwrap();
        assert_eq!(r.encontrados, 2);
        assert_eq!(r.novos, 2);

        let c = bib.colecao().unwrap();
        assert_eq!(c.faixas.len(), 2);
        assert_eq!(c.albuns.len(), 1);
        assert_eq!(c.albuns[0].faixas.len(), 2);

        let a = bib.buscar("primeira".into(), 10).unwrap();
        assert_eq!(a.faixas.len(), 1);
        assert!(bib.parecidas("sumiu".into(), 5, 7, vec![]).unwrap().is_empty());

        let caminho = c
            .faixas
            .iter()
            .find(|f| f.titulo.contains("Primeira"))
            .unwrap()
            .caminho
            .clone();
        bib.tocou(caminho.clone(), 1500).unwrap();
        assert_eq!(bib.recentes(5).unwrap(), vec![caminho.clone()]);
        let c = bib.colecao().unwrap();
        assert_eq!(c.faixas.iter().find(|f| f.caminho == caminho).unwrap().tocadas, 1);

        assert_eq!(bib.amar(vec![caminho.clone()], true).unwrap(), 1);
        assert!(bib.colecao().unwrap().faixas.iter().any(|f| f.amada));

        // estatísticas: uma reprodução, da faixa e do álbum certos; um dia seguido
        let e = bib.estatisticas(0, 0, 10).unwrap();
        assert_eq!(e.reproducoes, 1);
        assert_eq!(e.faixas[0].chave, caminho);
        assert_eq!(e.dias_seguidos, 1);
        assert_eq!(e.por_hora.iter().sum::<u32>(), 1);
        assert_eq!(bib.estatisticas(i64::MAX, 0, 10).unwrap().reproducoes, 0);

        // 1.0.1: o histórico do PC entra nas estatísticas daqui, achando a faixa pelo nome; a que não está
        // no celular conta pelo nome; a segunda importação não repete; "recentes" segue só deste aparelho
        let fx = c.faixas.iter().find(|f| f.caminho == caminho).unwrap();
        let art = format!(";{};", fx.artistas.first().cloned().unwrap_or_default());
        let pc = serde_json::json!({"plays": [
            {"when": 1_000, "ms": 1500, "duration_ms": 1500, "title": fx.titulo, "artists": art, "album": fx.album},
            {"when": 2_000, "ms": 200_000, "duration_ms": 200_000, "title": "Só no PC", "artists": ";Outro;", "album": "Longe"},
        ], "more": false});
        assert_eq!(bib.importar_historico_pc(pc.to_string()).unwrap(), 2);
        assert_eq!(bib.importar_historico_pc(pc.to_string()).unwrap(), 0);
        assert_eq!(bib.historico_pc_ultimo(), 2_000);
        let e = bib.estatisticas(0, 0, 10).unwrap();
        assert_eq!(e.reproducoes, 3);
        assert_eq!(e.faixas.iter().find(|f| f.chave == caminho).unwrap().vezes, 2);
        assert!(e.artistas.iter().any(|a| a.chave == "Outro"));
        assert_eq!(bib.recentes(5).unwrap(), vec![caminho.clone()]);

        // letra: o .lrc ao lado da música
        std::fs::write(
            f1.with_extension("lrc"),
            "[00:01.00]primeira linha\n[00:02.50]segunda\n",
        )
        .unwrap();
        let l = bib.letra(caminho.clone()).unwrap();
        assert!(l.sincronizada);
        assert_eq!(l.linhas[1].inicio_ms, 2500);
        assert!(bib.info_tocar(caminho.clone()).is_some());
        assert!(!l.por_palavra && l.linhas[0].palavras.is_empty());
        // o LRCLIB não tinha o tempo das palavras há pouco: nem pergunta de novo
        bib.guardar_palavras(&caminho, None);
        assert!(bib.buscar_letra_online(caminho.clone()).is_none());
        // achado antes: pinta por palavra, sem rede, e as linhas do arquivo ficam onde estão
        let interpretada = |t: &str| match core_meta::letras::interpretar(t) {
            Some(Letra::Sincronizada(v)) => v,
            _ => panic!("sem linhas"),
        };
        let por_linha = interpretada("[00:01.00]primeira linha\n[00:02.50]segunda\n");
        let com = interpretada("[00:01.00]<00:01.00>primeira <00:01.70>linha\n[00:02.50]<00:02.60>segunda\n");
        let p = core_meta::letra_palavras::escrever(&por_linha, &com);
        bib.guardar_palavras(&caminho, Some(p.clone()));
        let l = bib.letra(caminho.clone()).unwrap();
        assert!(l.por_palavra);
        assert_eq!((l.linhas[0].inicio_ms, l.linhas[1].inicio_ms), (1000, 2500));
        let q = |n: usize| {
            l.linhas[n]
                .palavras
                .iter()
                .map(|p| (p.inicio_ms, p.fim))
                .collect::<Vec<_>>()
        };
        assert_eq!(q(0), [(1000, 9), (1700, 14)]);
        assert_eq!(q(1), [(2600, 7)]);
        assert!(bib.buscar_letra_online(caminho.clone()).is_none());
        // vindo do PC no próprio `.lrc`, com o banco do celular sem nada
        std::fs::write(
            f1.with_extension("lrc"),
            core_meta::letra_palavras::no_lrc("[00:01.00]primeira linha\n[00:02.50]segunda\n", &p),
        )
        .unwrap();
        bib.guardar_palavras(&caminho, None);
        let l = bib.letra(caminho.clone()).unwrap();
        assert!(l.por_palavra && l.linhas.len() == 2 && l.linhas[0].texto == "primeira linha");

        // letra do LRCLIB guardada no banco: sai sem rede, por `letra` e por `buscar_letra_online`
        let outra = c
            .faixas
            .iter()
            .find(|f| f.titulo.contains("Segunda"))
            .unwrap()
            .caminho
            .clone();
        assert!(bib.letra(outra.clone()).is_none());
        let g = LetraGuardada {
            sincronizada: Some("[00:00.50]do LRCLIB\n".into()),
            simples: Some("do LRCLIB".into()),
            instrumental: false,
            achou: true,
            quando: agora_s(),
        };
        bib.banco.lock().unwrap().gravar_letra_online(&outra, &g).unwrap();
        let l = bib.letra(outra.clone()).unwrap();
        assert!(l.sincronizada);
        assert_eq!(l.origem, "LRCLIB");
        assert_eq!(l.linhas[0].texto, "do LRCLIB");
        bib.guardar_palavras(&outra, None);
        assert!(bib.buscar_letra_online(outra.clone()).is_none());
        assert_eq!(bib.letra(outra.clone()).unwrap().linhas[0].inicio_ms, 500);
        // "não tem" há pouco: não pergunta de novo (e não precisa de rede para responder)
        let nada = LetraGuardada {
            achou: false,
            quando: agora_s(),
            ..Default::default()
        };
        bib.banco.lock().unwrap().gravar_letra_online(&outra, &nada).unwrap();
        assert!(bib.buscar_letra_online(outra.clone()).is_none());
        assert!(bib.letra(outra).is_none());

        // playlists: criar, acrescentar sem repetir, reordenar, apagar
        let outra = c.faixas.iter().find(|f| f.caminho != caminho).unwrap().caminho.clone();
        let id = bib.criar_playlist("Minha".into(), vec![caminho.clone()]).unwrap();
        assert_eq!(
            bib.adicionar_a_playlist(id, vec![caminho.clone(), outra.clone()], true)
                .unwrap(),
            1
        );
        bib.definir_faixas_da_playlist(id, vec![outra.clone(), caminho.clone()])
            .unwrap();
        assert_eq!(bib.playlists().unwrap()[0].faixas, vec![outra.clone(), caminho.clone()]);
        bib.apagar_playlist(id).unwrap();
        assert!(bib.playlists().unwrap().is_empty());

        // pasta excluída some da coleção sem varrer de novo
        bib.configurar(ConfigBiblioteca {
            excluidas: vec![musica.to_string_lossy().into_owned()],
            ..Default::default()
        });
        assert!(bib.colecao().unwrap().faixas.is_empty());
        bib.configurar(ConfigBiblioteca::default());
        assert_eq!(bib.colecao().unwrap().faixas.len(), 2);
        assert!(caminho_excluido(
            "/sdcard/Ringtones/x.ogg",
            &ConfigBiblioteca::default()
        ));
        assert!(caminho_excluido("/sdcard/.oculta/x.ogg", &ConfigBiblioteca::default()));
        assert!(!caminho_excluido("/sdcard/Music/x.ogg", &ConfigBiblioteca::default()));

        // segunda varredura: nada novo; tirar a pasta da lista some com tudo
        let r = bib.varrer(vec![pasta], false, Arc::new(Mudo)).unwrap();
        assert_eq!(r.novos, 0);
        bib.varrer(vec![], false, Arc::new(Mudo)).unwrap();
        assert!(bib.colecao().unwrap().faixas.is_empty());
        drop(bib);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// O nome da playlist do PC no celular: sem o " (Audiophile)" que o PC põe nas que vêm do app, a não ser
/// que exista também um arquivo com o nome sem ele (as duas ficam).
fn nome_da_playlist_do_pc(tronco: &str, troncos: &std::collections::HashSet<String>) -> String {
    const SUFIXO: &str = " (Audiophile)";
    match tronco.strip_suffix(SUFIXO) {
        Some(n) if !n.trim().is_empty() && !troncos.contains(&n.to_lowercase()) => n.to_owned(),
        _ => tronco.to_owned(),
    }
}

/// `base` + um caminho da playlist (relativo com `/` ou absoluto), sem `.` e `..`.
fn juntar_relativo(base: &Path, linha: &str) -> PathBuf {
    let l = linha.replace('\\', "/");
    let inicio = if l.starts_with('/') {
        PathBuf::from("/")
    } else {
        base.to_path_buf()
    };
    let mut partes: Vec<std::ffi::OsString> = inicio.components().map(|c| c.as_os_str().to_owned()).collect();
    for p in l.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if partes.len() > 1 {
                    partes.pop();
                }
            }
            x => partes.push(x.into()),
        }
    }
    partes.iter().collect()
}

#[cfg(test)]
mod testes_playlists_do_pc {
    use super::*;

    #[test]
    fn nome_e_caminho() {
        let t: std::collections::HashSet<String> =
            ["all (audiophile)", "cl", "cl (audiophile)"].map(String::from).into();
        assert_eq!(nome_da_playlist_do_pc("All (Audiophile)", &t), "All");
        assert_eq!(nome_da_playlist_do_pc("Cl (Audiophile)", &t), "Cl (Audiophile)");
        assert_eq!(nome_da_playlist_do_pc("Pagode", &t), "Pagode");
        let b = Path::new("/sd/Music/Audiophile/Playlists");
        assert_eq!(
            juntar_relativo(b, "../Disco/01 - A.opus"),
            PathBuf::from("/sd/Music/Audiophile/Disco/01 - A.opus")
        );
        assert_eq!(
            juntar_relativo(b, "./x/../y.opus"),
            PathBuf::from("/sd/Music/Audiophile/Playlists/y.opus")
        );
    }

    #[test]
    fn pedaco_da_linha_conta_como_o_kotlin() {
        let p = |t: &str, ms| core_meta::letras::Palavra {
            inicio_ms: ms,
            texto: t.into(),
        };
        let l = Linha {
            inicio_ms: 10,
            texto: "é 🎵 あい".into(),
            palavras: vec![p("é ", 10), p("🎵 ", 20), p("あ", 30), p("い", 40)],
        };
        let v: Vec<_> = pedacos(&l).iter().map(|p| p.fim).collect();
        assert_eq!(v, [2, 5, 6, 7]);
        assert_eq!(v[3] as usize, l.texto.encode_utf16().count());
    }

    #[test]
    fn letra_do_arquivo_nao_muda_as_linhas_de_hora_sozinha() {
        let certas = || Some(Palavras::Certas("a".into()));
        let mudam = || Some(Palavras::MudamLinhas("b".into()));
        assert!(palavras_que_servem(certas(), Origem::ArquivoLrc).is_some());
        assert!(palavras_que_servem(mudam(), Origem::ArquivoLrc).is_none());
        assert!(palavras_que_servem(mudam(), Origem::Tags).is_none());
        assert!(palavras_que_servem(mudam(), Origem::Lrclib).is_some());
    }

    #[test]
    fn m3u8_do_pc_enche_a_vazia_e_respeita_a_editada() {
        let base = std::env::temp_dir().join(format!("ffi-pl-pc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musica = base.join("Music").join("Audiophile");
        let disco = musica.join("Disco");
        std::fs::create_dir_all(&disco).unwrap();
        std::fs::create_dir_all(musica.join("Playlists")).unwrap();
        for f in ["01.opus", "02.opus"] {
            std::fs::write(disco.join(f), b"x").unwrap();
        }
        // a terceira ainda não chegou ao celular
        std::fs::write(
            musica.join("Playlists").join("All (Audiophile).m3u8"),
            "\u{feff}#EXTM3U\n#EXTINF:1,A - B\n../Disco/01.opus\n../Disco/02.opus\n../Outro/03.opus\n",
        )
        .unwrap();
        let bib = abrir_biblioteca(base.join("dados").to_string_lossy().into_owned()).unwrap();
        // a que veio vazia do backup do Auxio
        let vazia = bib.criar_playlist("All".into(), vec![]).unwrap();
        let pasta = musica.to_string_lossy().into_owned();
        assert_eq!(bib.importar_playlists_do_pc(pasta.clone()).unwrap(), 1);
        let faixas = |id| {
            bib.playlists()
                .unwrap()
                .into_iter()
                .find(|p| p.id == id)
                .unwrap()
                .faixas
        };
        assert_eq!(faixas(vazia).len(), 2);
        assert!(faixas(vazia)[0].ends_with("01.opus"));
        assert_eq!(bib.playlists().unwrap().len(), 1, "não cria outra \"All (Audiophile)\"");
        // a terceira chega: a playlist cresce
        std::fs::create_dir_all(musica.join("Outro")).unwrap();
        std::fs::write(musica.join("Outro").join("03.opus"), b"x").unwrap();
        assert_eq!(bib.importar_playlists_do_pc(pasta.clone()).unwrap(), 1);
        assert_eq!(faixas(vazia).len(), 3);
        // sem mudança: nada
        assert_eq!(bib.importar_playlists_do_pc(pasta.clone()).unwrap(), 0);
        // editada no celular: não é sobrescrita
        let editada = vec![faixas(vazia)[2].clone()];
        bib.definir_faixas_da_playlist(vazia, editada.clone()).unwrap();
        assert_eq!(bib.importar_playlists_do_pc(pasta).unwrap(), 0);
        assert_eq!(faixas(vazia), editada);
        let _ = std::fs::remove_dir_all(&base);
    }
}
