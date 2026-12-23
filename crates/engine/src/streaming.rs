//! O celular ouve a coleção deste PC (R11, a 2.0): o catálogo com só o que mudou, de onde sai o som de cada faixa
//! (o pronto, o original ou uma conversão na hora, com cache), quem está ouvindo agora e o PC acordado para isso.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_audio::decodificar::Decodificador;
use core_model::Event;
use core_model::protecao::sem_panico;
use core_pipeline::curadoria::playlists::{self, ListaDoApp};
use core_pipeline::opus::{Ajustes, EscritorOpus};
use core_store::Reproducao;
use core_store::catalogo::{FaixaDoPc, LinhaCatalogo};
use core_store::servicos::NAO_SE_APLICA;
use core_store::texto::dobrar;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sync::aparelhos::{Aparelho, EstadoAparelho};
use sync::catalogo::{Cabecalho, FAIXAS_POR_PAGINA, FaixaPc, Pagina, PlaylistPc, id_de_faixa};
use sync::manifesto::{self, Regras};
use sync::protocolo::{ErroRemoto, Ouvida, Qualidade, codigos};
use sync::selecao::{chave_musica, e_audio};
use sync::servidor::{Crescendo, Fonte, PedidoColecao};
use tracing::{info, warn};

use crate::{Motor, Res};

/// O catálogo é refeito no máximo uma vez a cada tanto (vários pedidos seguidos do celular).
const CATALOGO_A_CADA: Duration = Duration::from_secs(15);
const LISTAS_A_CADA: Duration = Duration::from_secs(60);
/// De quanto em quanto a conversão avisa que há mais bytes.
const PASSO: u64 = 16 * 1024;
/// Quantas próximas faixas o PC deixa convertidas.
const PREPARAR_MAX: usize = 5;
/// Sem notícia de quem ouve por este tempo além da duração da faixa: parou.
const PAROU_DE_OUVIR: Duration = Duration::from_secs(150);

/// O que o PC faz para os aparelhos ouvirem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Streaming {
    pub pc_acordado: PcAcordado,
    /// Espaço do cache das conversões (GB).
    pub cache_gb: u32,
}

impl Default for Streaming {
    fn default() -> Self {
        Self {
            pc_acordado: PcAcordado::Sempre,
            cache_gb: 10,
        }
    }
}

/// Quando o PC não dorme por causa dos aparelhos. A tela pode apagar. Na bateria, `Sempre` vale como `Ouvindo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PcAcordado {
    /// Enquanto o app estiver aberto (se houver aparelho pareado).
    #[default]
    Sempre,
    /// Só enquanto um aparelho ouve.
    Ouvindo,
    Nunca,
}

/// Um aparelho ouvindo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ouvinte {
    pub aparelho: String,
    pub nome: String,
    pub faixa: String,
    pub titulo: String,
    pub artistas: String,
    /// Hash da capa.
    pub capa: String,
    /// `None`: a faixa toca do próprio celular.
    pub qualidade: Option<Qualidade>,
    /// "local", "direto" ou "relay".
    pub caminho: String,
}

struct Tocando {
    o: Ouvinte,
    duracao: Duration,
    visto: Instant,
    /// Fluxos abertos.
    abertos: usize,
}

/// Preparando as próximas: uma conversão sem nenhum byte novo por este tempo fica para trás.
const CONVERSAO_PARADA: Duration = Duration::from_secs(60);

/// Uma conversão andando: quem pede a mesma faixa entra nela.
struct Conversao {
    arquivo: Arc<File>,
    crescendo: Arc<Crescendo>,
}

#[derive(Default)]
pub(crate) struct Estado {
    catalogo: Mutex<Option<Instant>>,
    /// As playlists do catálogo: de qual versão, de quando.
    listas: Mutex<Option<(i64, Instant, Vec<PlaylistPc>)>>,
    conversoes: Mutex<HashMap<PathBuf, Conversao>>,
    ouvindo: Mutex<HashMap<String, Tocando>>,
    preparar: Mutex<VecDeque<(String, Qualidade)>>,
    preparando: AtomicBool,
}

fn erro(codigo: &str, msg: impl Into<String>) -> ErroRemoto {
    ErroRemoto::novo(codigo, msg)
}

fn interno(e: impl std::fmt::Display) -> ErroRemoto {
    erro(codigos::INTERNO, e.to_string())
}

fn hex(b: &[u8], n: usize) -> String {
    blake3::hash(b).to_hex()[..n].to_owned()
}

fn extensao(p: &str) -> String {
    Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Os celulares tocam este arquivo como ele é? (o ALAC, que também é `.m4a` mas tem bits, quase nenhum toca)
fn tocavel(ext: &str, bits: u32) -> bool {
    match ext {
        "flac" | "mp3" | "ogg" | "oga" | "opus" | "wav" => true,
        "m4a" => bits == 0,
        _ => false,
    }
}

fn tipo_de(ext: &str) -> &'static str {
    match ext {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        _ => "audio/ogg",
    }
}

/// O primeiro nome de um campo de várias vozes (`;a;;b;`).
fn primeiro(s: &str) -> &str {
    s.split(';').map(str::trim).find(|x| !x.is_empty()).unwrap_or("")
}

/// Quem é a música, sem o arquivo: o ID passa para o arquivo novo quando ela muda de lugar ou de formato.
fn chave_da_faixa(f: &FaixaDoPc) -> String {
    if f.titulo.is_empty() {
        return String::new();
    }
    let artista = Some(primeiro(&f.artistas_album))
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| primeiro(&f.artistas));
    [
        dobrar(artista),
        dobrar(&f.album),
        f.disco.max(1).to_string(),
        f.faixa.to_string(),
        dobrar(&f.titulo),
    ]
    .join("|")
}

/// De qual arquivo sai o som.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Origem {
    Original,
    Pronto,
    Converter,
}

/// Decide de onde sai. `(ext, bits, kbps)` do original e `(ext, kbps)` do pronto; `None`: o arquivo não existe.
fn decidir(q: Qualidade, original: Option<(&str, u32, u32)>, pronto: Option<(&str, u32)>) -> Option<Origem> {
    // o original que o celular não toca vira 256k
    let pedido = if q == Qualidade::Original { 256 } else { q.bits() / 1000 };
    if let Some((ext, bits, kbps)) = original {
        // o próprio arquivo, se é o pedido ou se já é tão leve quanto o pedido (converter só pioraria)
        let leve = kbps > 0 && kbps <= pedido * 11 / 10;
        if tocavel(ext, bits) && (q == Qualidade::Original || leve) {
            return Some(Origem::Original);
        }
    }
    if let Some((ext, kbps)) = pronto
        && tocavel(ext, 0)
    {
        // o Opus varia com a música: 160k de alvo dá de 110 a 190 no arquivo
        let cabe = kbps <= pedido * 135 / 100;
        let bom = pedido <= 160 || kbps >= pedido * 7 / 10;
        // sem o original, o pronto é o melhor que há
        if (cabe && (bom || original.is_none())) || (original.is_none() && q == Qualidade::Original) {
            return Some(Origem::Pronto);
        }
    }
    (original.is_some() || pronto.is_some()).then_some(Origem::Converter)
}

fn kbps_de(bytes: u64, ms: u64) -> u32 {
    (bytes * 8).checked_div(ms).unwrap_or(0) as u32
}

/// Abre e identifica o conteúdo (tamanho e data).
fn aberto(p: &Path) -> io::Result<(File, u64, String)> {
    let f = File::open(p)?;
    let md = f.metadata()?;
    let ns = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let rev = hex(format!("{}|{}|{ns}", p.display(), md.len()).as_bytes(), 12);
    Ok((f, md.len(), rev))
}

/// Converte para Opus contando o que já dá para ouvir. Sem tags nem capa: o celular tem as do catálogo.
fn converter(origem: &Path, mut e: EscritorOpus, bruto: &mut Decodificador, c: &Crescendo) -> io::Result<u64> {
    let falha = |x: &dyn std::fmt::Display| io::Error::other(format!("{}: {x}", origem.display()));
    let mut b = Vec::new();
    let mut avisado = 0;
    loop {
        b.clear();
        if bruto.ler(&mut b).map_err(|x| falha(&x))? == 0 {
            break;
        }
        e.escrever(&b)?;
        if e.escritos() >= avisado + PASSO {
            avisado = e.escoar()?;
            c.avancou(avisado);
        }
    }
    let destino = e.terminar()?;
    Ok(std::fs::metadata(destino)?.len())
}

/// Uma conversão registrada em [`Estado::conversoes`]. Saia como sair a linha que converte (até por um pânico), ela
/// sai da lista e quem espera por ela fica sabendo: sem isto a faixa ficaria presa numa conversão morta.
struct EmCurso {
    m: Motor,
    alvo: PathBuf,
    crescendo: Arc<Crescendo>,
    resultado: Option<Result<u64, String>>,
}

impl Drop for EmCurso {
    fn drop(&mut self) {
        let mut g = self.m.st().conversoes.lock().unwrap_or_else(PoisonError::into_inner);
        g.remove(&self.alvo);
        drop(g);
        let r = self.resultado.take();
        self.crescendo
            .terminou(r.unwrap_or_else(|| Err("a conversão foi abandonada".into())));
    }
}

/// Espera a conversão terminar; `false` se ela ficou `parada` sem nenhum byte novo.
fn esperar_conversao(c: &Crescendo, parada: Duration) -> bool {
    let (mut tinha, mut desde) = (c.bytes(), Instant::now());
    while c.andando() {
        std::thread::sleep(Duration::from_millis(100).min(parada));
        let tem = c.bytes();
        if tem != tinha {
            (tinha, desde) = (tem, Instant::now());
        } else if desde.elapsed() >= parada {
            return false;
        }
    }
    true
}

/// Solta os mais antigos até caber em `max` bytes.
fn podar(dir: &Path, max: u64) {
    let mut v: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            let p = e.path();
            // as conversões em andamento (`.part.opus`) não contam
            let nome = p.file_name()?.to_string_lossy().into_owned();
            (md.is_file() && !nome.contains(".part")).then_some((md.modified().ok()?, md.len(), p))
        })
        .collect();
    let mut total: u64 = v.iter().map(|x| x.1).sum();
    if total <= max {
        return;
    }
    v.sort();
    for (_, n, p) in v {
        if total <= max {
            break;
        }
        // um arquivo aberto por quem ouve agora continua legível até o fim
        if std::fs::remove_file(&p).is_ok() {
            total -= n;
        }
    }
}

/// O artista que assina a faixa: o primeiro do álbum, ou o primeiro dela.
fn artista_principal(artistas_album: &str, artistas: &str) -> String {
    use core_library::delimitado::de_delimitado;
    let nomes = de_delimitado(artistas_album).into_iter().chain(de_delimitado(artistas));
    nomes.into_iter().find(|n| !n.trim().is_empty()).unwrap_or_default()
}

impl Motor {
    fn st(&self) -> &Estado {
        &self.0.streaming
    }

    pub fn cache_de_ouvir(&self) -> PathBuf {
        self.locais().dados.join("cache").join("ouvir")
    }

    // ------------------------------------------------------------------ catálogo

    /// Acerta o catálogo do celular com a coleção de agora e devolve a versão. Sem a pasta dos prontos (disco
    /// desligado) fica o catálogo que havia: sem isto o celular tomaria todas as baixadas por órfãs.
    pub fn catalogo_do_celular(&self) -> Res<i64> {
        let c = self.config();
        let prontos = c.esteira.prontos.clone();
        let tem_prontos = !prontos.as_os_str().is_empty();
        if tem_prontos && !prontos.is_dir() && self.com_banco(|b| b.catalogo_com_prontos())? {
            return self.com_banco(|b| b.catalogo_versao());
        }
        // a capa que cada faixa mostra sai da coleção montada (pode ter mudado sem ninguém ter aberto a tela)
        if let Err(e) = self.colecao() {
            tracing::warn!(erro = %e, "capas para o celular");
        }
        let faixas = self.com_banco(|b| b.faixas_do_pc())?;
        let fotos = self.com_banco(|b| b.minis_dos_artistas())?;
        // os prontos que existem, pela chave (o caminho sem a extensão)
        let mut existem: HashMap<String, manifesto::Achado> = HashMap::new();
        if tem_prontos {
            let regras = Regras {
                ignorar: c.rede.ignorar.clone(),
                ..Default::default()
            };
            let (albuns, _, _) = manifesto::listar(&prontos, &regras, crate::sincronia::agora_s());
            for x in albuns.into_iter().flat_map(|(_, v)| v).filter(|x| e_audio(&x.rel)) {
                existem.insert(chave_musica(&x.rel), x);
            }
        }
        let mapa = playlists::MapaFaixas::new(&c.esteira.colecao, &prontos);
        let nos_prontos = |p: &str| {
            if tem_prontos {
                crate::sincronia::rel_de(&prontos, Path::new(p))
            } else {
                None
            }
        };
        // (o pronto da faixa, a faixa é o próprio pronto)
        let mut pronto_de: Vec<(Option<&manifesto::Achado>, bool)> = Vec::with_capacity(faixas.len());
        let mut com_original: HashSet<&str> = HashSet::new();
        for f in &faixas {
            if let Some(rel) = nos_prontos(&f.caminho) {
                pronto_de.push((existem.get(&chave_musica(&rel)), true));
                continue;
            }
            let achado = if tem_prontos {
                mapa.destinos(Path::new(&f.caminho))
                    .iter()
                    .filter_map(|d| crate::sincronia::rel_de(&prontos, d))
                    .find_map(|r| existem.get(&chave_musica(&r)))
            } else {
                None
            };
            if let Some(a) = achado {
                com_original.insert(&a.rel);
            }
            pronto_de.push((achado, false));
        }
        let mut linhas = Vec::with_capacity(faixas.len());
        for (f, (pronto, e_o_pronto)) in faixas.iter().zip(&pronto_de) {
            // a cópia pronta de uma faixa que está na coleção não é outra música
            if *e_o_pronto && pronto.is_some_and(|p| com_original.contains(p.rel.as_str())) {
                continue;
            }
            let marca = format!(
                "{}|{}|{:?}",
                f.tamanho,
                f.modificado_ns,
                pronto.map(|p| (p.tamanho, p.modificado))
            );
            let titulo = if f.titulo.is_empty() {
                let nome = Path::new(&f.caminho).file_name().unwrap_or_default().to_string_lossy();
                crate::escolha::titulo_do_arquivo(&nome).1
            } else {
                f.titulo.clone()
            };
            let dados = FaixaPc {
                titulo,
                artistas: f.artistas.clone(),
                artistas_album: f.artistas_album.clone(),
                album: f.album.clone(),
                generos: f.generos.clone(),
                ano: f.ano,
                disco: f.disco,
                faixa: f.faixa,
                duracao_ms: f.duracao_ms,
                formato: f.formato.clone(),
                taxa: f.taxa,
                bits: f.bits,
                kbps: f.kbps,
                capa: f.capa.clone().unwrap_or_default(),
                foto: fotos
                    .get(&crate::fundo::chave_do_artista(&artista_principal(
                        &f.artistas_album,
                        &f.artistas,
                    )))
                    .map(|x| x.0.clone())
                    .unwrap_or_default(),
                rg_faixa_ganho: f.rg_faixa_ganho,
                rg_faixa_pico: f.rg_faixa_pico,
                rg_album_ganho: f.rg_album_ganho,
                rg_album_pico: f.rg_album_pico,
                adicionada_em: f.adicionada_em,
                amada: f.amada,
                nota: f.nota,
                rel: pronto.map(|p| p.rel.clone()).unwrap_or_default(),
                bytes: f.tamanho,
                bytes_pronto: pronto.map_or(0, |p| p.tamanho),
                rev: hex(marca.as_bytes(), 12),
                original: tocavel(&extensao(&f.caminho), f.bits),
                ..Default::default()
            };
            linhas.push(LinhaCatalogo {
                caminho: f.caminho.clone(),
                chave: chave_da_faixa(f),
                dados: serde_json::to_string(&dados).unwrap_or_default(),
            });
        }
        self.com_banco(|b| b.catalogo_atualizar(&linhas))
    }

    /// As playlists do PC (as do app montadas à mão e as da pasta da coleção), pelas faixas do catálogo.
    fn playlists_do_catalogo(&self) -> Res<Vec<PlaylistPc>> {
        let ids = self.com_banco(|b| b.catalogo_ids())?;
        let por_chave: HashMap<String, &String> = ids.iter().map(|(k, v)| (chave_caminho(k), v)).collect();
        let id = |p: &str| por_chave.get(&chave_caminho(p)).map(|s| (*s).clone());
        let do_app: Vec<ListaDoApp> = self.com_banco(|b| {
            let mut v = Vec::new();
            for p in b.playlists()?.into_iter().filter(|p| p.regras.is_empty()) {
                let faixas = b.faixas_da_playlist(p.id)?.into_iter().map(PathBuf::from).collect();
                v.push(ListaDoApp { nome: p.nome, faixas });
            }
            Ok(v)
        })?;
        Ok(playlists::todas(&self.config().esteira.colecao, &do_app)
            .into_iter()
            .map(|(nome, faixas)| PlaylistPc {
                nome,
                faixas: faixas.iter().filter_map(|p| id(&p.to_string_lossy())).collect(),
            })
            .filter(|p| !p.faixas.is_empty())
            .collect())
    }

    /// Uma página do catálogo para um aparelho.
    pub fn pagina_do_catalogo(&self, a: &Aparelho, p: &PedidoColecao) -> Result<(Value, Vec<u8>), ErroRemoto> {
        let primeira = p.depois.is_empty();
        if primeira {
            // um por vez; quem chega junto usa o que o outro acabou de montar
            let mut g = self.st().catalogo.lock().unwrap();
            if g.is_none_or(|t| t.elapsed() > CATALOGO_A_CADA) {
                self.catalogo_do_celular().map_err(interno)?;
                *g = Some(Instant::now());
            }
            drop(g);
            if !p.app.is_empty() {
                let _ = self.com_banco(|b| b.definir_ajuste(&format!("app.{}", a.id), &p.app));
            }
        }
        let (era, versao, total) = self
            .com_banco(|b| Ok((b.catalogo_era()?, b.catalogo_versao()?, b.catalogo_total()?)))
            .map_err(interno)?;
        let tudo = p.era != era || p.versao <= 0 || p.versao > versao;
        let desde = if tudo { 0 } else { p.versao };
        let mut linhas = self
            .com_banco(|b| b.catalogo_desde(desde, &p.depois, FAIXAS_POR_PAGINA + 1))
            .map_err(interno)?;
        let mais = linhas.len() > FAIXAS_POR_PAGINA;
        linhas.truncate(FAIXAS_POR_PAGINA);
        let faixas = linhas
            .into_iter()
            .map(|l| {
                let mut f: FaixaPc = if l.sumiu {
                    FaixaPc::default()
                } else {
                    serde_json::from_str(&l.dados).unwrap_or_default()
                };
                f.id = l.id;
                f.sumiu = l.sumiu;
                f
            })
            .collect();
        let playlists = if primeira {
            // procurar os .m3u da coleção lê o disco inteiro: não a cada pedido
            let mut g = self.st().listas.lock().unwrap();
            if g.as_ref()
                .is_none_or(|(v, t, _)| *v != versao || t.elapsed() > LISTAS_A_CADA)
            {
                *g = Some((versao, Instant::now(), self.playlists_do_catalogo().map_err(interno)?));
            }
            g.as_ref().map(|x| x.2.clone())
        } else {
            None
        };
        let corpo = sync::catalogo::fechar(&Pagina { faixas, playlists }).map_err(interno)?;
        let c = Cabecalho {
            era,
            versao,
            tudo,
            total,
            mais,
            app: env!("CARGO_PKG_VERSION").into(),
        };
        Ok((serde_json::to_value(c).map_err(interno)?, corpo))
    }

    fn faixa_do_catalogo(&self, id: &str) -> Result<(PathBuf, FaixaPc), ErroRemoto> {
        let nada = || erro(codigos::NAO_ACHADO, "esta faixa não está mais na coleção do PC");
        if !id_de_faixa(id) {
            return Err(nada());
        }
        let (caminho, dados) = self
            .com_banco(|b| b.catalogo_faixa(id))
            .map_err(interno)?
            .ok_or_else(nada)?;
        Ok((PathBuf::from(caminho), serde_json::from_str(&dados).map_err(interno)?))
    }

    // ------------------------------------------------------------------ o som

    /// De onde sai o som de uma faixa do catálogo nesta qualidade. Converte na hora se preciso.
    pub fn fonte_de(&self, id: &str, q: Qualidade) -> Result<Fonte, ErroRemoto> {
        let (original, f) = self.faixa_do_catalogo(id)?;
        let prontos = self.config().esteira.prontos.clone();
        let pronto = (!f.rel.is_empty())
            .then(|| prontos.join(&f.rel))
            .filter(|p| p.is_file());
        let tem_original = original.is_file();
        let (eo, ep) = (extensao(&original.to_string_lossy()), extensao(&f.rel));
        let kbps_pronto = kbps_de(f.bytes_pronto, f.duracao_ms);
        let o = decidir(
            q,
            tem_original.then_some((eo.as_str(), f.bits, f.kbps)),
            pronto.is_some().then_some((ep.as_str(), kbps_pronto)),
        )
        .ok_or_else(|| {
            erro(
                codigos::INDISPONIVEL,
                "o arquivo não está acessível no PC (o disco está ligado?)",
            )
        })?;
        let pronto = pronto.unwrap_or_default();
        let direto = |p: &Path, qualidade: Qualidade| -> Result<Fonte, ErroRemoto> {
            let (arq, tamanho, rev) = aberto(p).map_err(interno)?;
            Ok(Fonte {
                arquivo: Arc::new(arq),
                tamanho: Some(tamanho),
                crescendo: None,
                tipo: tipo_de(&extensao(&p.to_string_lossy())).into(),
                qualidade,
                rev,
                duracao_ms: f.duracao_ms,
            })
        };
        match o {
            Origem::Original => direto(&original, Qualidade::Original),
            Origem::Pronto if q == Qualidade::Original => direto(&pronto, Qualidade::Opus160),
            Origem::Pronto => direto(&pronto, q),
            Origem::Converter => {
                let q = if q == Qualidade::Original {
                    Qualidade::Opus256
                } else {
                    q
                };
                let de = if tem_original { &original } else { &pronto };
                self.convertida(de, id, q, f.duracao_ms)
            }
        }
    }

    fn convertida(&self, origem: &Path, id: &str, q: Qualidade, duracao_ms: u64) -> Result<Fonte, ErroRemoto> {
        let (_, _, rev_origem) = aberto(origem).map_err(interno)?;
        // a mesma origem na mesma qualidade dá os mesmos bytes: dá para retomar até depois de reabrir o PC
        let rev = hex(format!("{rev_origem}|{}|1", q.nome()).as_bytes(), 12);
        let dir = self.cache_de_ouvir();
        let destino = dir.join(format!("{id}-{}-{rev}.opus", q.nome()));
        let fonte = |arquivo: Arc<File>, tamanho: Option<u64>, crescendo: Option<Arc<Crescendo>>| Fonte {
            arquivo,
            tamanho,
            crescendo,
            tipo: "audio/ogg".into(),
            qualidade: q,
            rev: rev.clone(),
            duracao_ms,
        };
        let mut g = self.st().conversoes.lock().unwrap();
        if let Some(c) = g.get(&destino) {
            return Ok(fonte(c.arquivo.clone(), None, Some(c.crescendo.clone())));
        }
        if let Ok(f) = File::options().read(true).write(true).open(&destino) {
            // usado agora: o último a sair do cache
            let _ = f.set_modified(std::time::SystemTime::now());
            let n = f.metadata().map_err(interno)?.len();
            return Ok(fonte(Arc::new(f), Some(n), None));
        }
        std::fs::create_dir_all(&dir).map_err(interno)?;
        // cercado: um pânico aqui envenenaria a trava das conversões, e nenhuma faixa converteria mais
        let mut dec = sem_panico(|| Decodificador::abrir(origem))
            .map_err(interno)?
            .map_err(interno)?;
        let ajustes = Ajustes {
            taxa_bits: q.bits() as i32,
        };
        let esc = EscritorOpus::novo(&destino, dec.taxa, dec.canais, ajustes, &[], &[]).map_err(interno)?;
        let arquivo = Arc::new(File::open(esc.parcial()).map_err(interno)?);
        let crescendo = Arc::new(Crescendo::default());
        g.insert(
            destino.clone(),
            Conversao {
                arquivo: arquivo.clone(),
                crescendo: crescendo.clone(),
            },
        );
        drop(g);
        let mut curso = EmCurso {
            m: self.clone(),
            alvo: destino,
            crescendo: crescendo.clone(),
            resultado: None,
        };
        let origem = origem.to_path_buf();
        let linha = std::thread::Builder::new().name("ouvir-converter".into());
        let feito = linha.spawn(move || {
            let t0 = Instant::now();
            let c = curso.crescendo.clone();
            let r = sem_panico(|| converter(&origem, esc, &mut dec, &c)).and_then(|r| r.map_err(|e| e.to_string()));
            match &r {
                Ok(n) => info!(ms = t0.elapsed().as_millis() as u64, bytes = n, "ouvir: convertida"),
                Err(e) => warn!("ouvir: não converti: {e}"),
            }
            curso.resultado = Some(r);
            let m = curso.m.clone();
            drop(curso);
            podar(
                &m.cache_de_ouvir(),
                u64::from(m.config().streaming.cache_gb.max(1)) << 30,
            );
        });
        // sem a linha, a `EmCurso` que ia com ela já desfez o registro
        feito.map_err(interno)?;
        Ok(fonte(arquivo, None, Some(crescendo)))
    }

    /// Converte as próximas da fila do aparelho antes de elas serem pedidas, uma de cada vez. A lista nova toma o
    /// lugar da anterior.
    pub fn preparar_para_ouvir(&self, faixas: &[String], q: Qualidade) {
        {
            let mut g = self.st().preparar.lock().unwrap();
            g.clear();
            g.extend(faixas.iter().take(PREPARAR_MAX).map(|f| (f.clone(), q)));
            if g.is_empty() {
                return;
            }
        }
        if self.st().preparando.swap(true, Ordering::SeqCst) {
            return;
        }
        let m = self.clone();
        let linha = std::thread::Builder::new().name("ouvir-preparar".into());
        let r = linha.spawn(move || {
            loop {
                let proxima = m.st().preparar.lock().unwrap().pop_front();
                let Some((id, q)) = proxima else {
                    m.st().preparando.store(false, Ordering::SeqCst);
                    // alguém pôs mais entre as duas linhas de cima?
                    let vazia = m.st().preparar.lock().unwrap().is_empty();
                    if vazia || m.st().preparando.swap(true, Ordering::SeqCst) {
                        return;
                    }
                    continue;
                };
                match sem_panico(|| m.fonte_de(&id, q)) {
                    Ok(Ok(f)) => {
                        if let Some(c) = f.crescendo
                            && !esperar_conversao(&c, CONVERSAO_PARADA)
                        {
                            warn!("ouvir: uma conversão parou; sigo para a próxima");
                        }
                    }
                    Ok(Err(_)) => {}
                    Err(e) => warn!("ouvir: não preparei uma faixa: {e}"),
                }
            }
        });
        if r.is_err() {
            self.st().preparando.store(false, Ordering::SeqCst);
        }
    }

    /// Quanto o cache das conversões ocupa.
    pub fn cache_de_ouvir_bytes(&self) -> u64 {
        std::fs::read_dir(self.cache_de_ouvir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    /// Esvazia o cache das conversões (menos as que estão andando).
    pub fn esvaziar_cache_de_ouvir(&self) {
        podar(&self.cache_de_ouvir(), 0);
    }

    // ------------------------------------------------------------------ quem ouve

    /// O aparelho abriu (`Some`) ou fechou um fluxo de uma faixa.
    pub(crate) fn aparelho_ouvindo(&self, a: &Aparelho, faixa: Option<(&str, Qualidade)>) {
        let Some((id, q)) = faixa else {
            if let Some(t) = self.st().ouvindo.lock().unwrap().get_mut(&a.id) {
                t.abertos = t.abertos.saturating_sub(1);
                t.visto = Instant::now();
            }
            return;
        };
        // a próxima carrega antes da hora: se o aparelho já disse o que toca, é ele quem sabe
        let novo = !self.st().ouvindo.lock().unwrap().contains_key(&a.id);
        if novo {
            self.aparelho_tocando(a, id, Some(q));
        }
        if let Some(t) = self.st().ouvindo.lock().unwrap().get_mut(&a.id) {
            t.abertos += 1;
            t.visto = Instant::now();
        }
    }

    /// O aparelho disse o que toca agora (vazio: parou) e em que qualidade (`None`: é um arquivo dele).
    pub(crate) fn aparelho_tocando(&self, a: &Aparelho, id: &str, q: Option<Qualidade>) {
        let faixa = if id.is_empty() {
            None
        } else {
            self.faixa_do_catalogo(id).ok()
        };
        let caminho = self
            .remoto()
            .and_then(|r| r.servidor().lugar(&a.id))
            .unwrap_or_default();
        let mudou = {
            let mut g = self.st().ouvindo.lock().unwrap();
            match faixa {
                None => g.remove(&a.id).is_some(),
                Some((_, f)) => {
                    let vozes: Vec<&str> = f.artistas.split(';').filter(|x| !x.trim().is_empty()).collect();
                    let o = Ouvinte {
                        aparelho: a.id.clone(),
                        nome: a.nome.clone(),
                        faixa: id.to_owned(),
                        titulo: f.titulo,
                        artistas: vozes.join(", "),
                        capa: f.capa,
                        qualidade: q,
                        caminho: caminho.to_owned(),
                    };
                    let antes = g.get(&a.id);
                    let mudou = antes.is_none_or(|t| t.o != o);
                    let abertos = antes.map_or(0, |t| t.abertos);
                    g.insert(
                        a.id.clone(),
                        Tocando {
                            o,
                            duracao: Duration::from_millis(f.duracao_ms),
                            visto: Instant::now(),
                            abertos,
                        },
                    );
                    mudou
                }
            }
        };
        if mudou {
            self.avisar(Event::StreamingChanged);
        }
    }

    /// Quem está ouvindo agora.
    pub fn ouvintes(&self) -> Vec<Ouvinte> {
        let mut g = self.st().ouvindo.lock().unwrap();
        g.retain(|_, t| t.abertos > 0 || t.visto.elapsed() < t.duracao + PAROU_DE_OUVIR);
        let mut v: Vec<Ouvinte> = g.values().map(|t| t.o.clone()).collect();
        v.sort_by(|a, b| a.nome.cmp(&b.nome));
        v
    }

    /// O que tocou no aparelho entra no histórico do PC, uma vez só cada. Não conta em `tocada_vezes` (é o que tocou
    /// **neste** PC) nem vai para o Last.fm. Devolve quantas entraram.
    pub fn registrar_ouvidas_do_aparelho(&self, a: &Aparelho, vezes: &[Ouvida]) -> Res<usize> {
        let mut n = 0;
        for o in vezes.iter().filter(|o| id_de_faixa(&o.faixa) && o.quando > 0) {
            let entrou = self.com_banco(|b| {
                let Some((caminho, dados)) = b.catalogo_faixa(&o.faixa)? else {
                    return Ok(false);
                };
                if b.historico_tem(&a.nome, o.quando, &caminho)? {
                    return Ok(false);
                }
                let f: FaixaPc = serde_json::from_str(&dados).unwrap_or_default();
                let r = Reproducao {
                    faixa_id: b.para_tocar_caminho(&caminho)?.map(|x| x.id),
                    caminho,
                    titulo: f.titulo,
                    artistas: f.artistas,
                    album: f.album,
                    duracao_ms: f.duracao_ms,
                    quando: o.quando,
                    // um relógio maluco no aparelho não vira horas de música
                    tocado_ms: o.ms.min(f.duracao_ms.max(1) * 2),
                    aparelho: a.nome.clone(),
                };
                b.registrar_reproducao_para(&r, NAO_SE_APLICA, NAO_SE_APLICA)?;
                Ok(true)
            })?;
            n += usize::from(entrou);
        }
        if n > 0 {
            self.avisar(Event::StreamingChanged);
        }
        Ok(n)
    }

    /// "Amei" posto ou tirado no aparelho.
    pub(crate) fn amar_do_catalogo(&self, ids: &[String], amada: bool) -> Res<usize> {
        let caminhos: Vec<String> = self.com_banco(|b| {
            let mut v = Vec::new();
            for id in ids.iter().filter(|i| id_de_faixa(i)) {
                v.extend(b.catalogo_faixa(id)?.map(|x| x.0));
            }
            Ok(v)
        })?;
        let n = self.com_banco(|b| b.definir_amada(&caminhos, amada))?;
        // o próximo pedido do catálogo já vem com ele
        *self.st().catalogo.lock().unwrap() = None;
        self.avisar(Event::StreamingChanged);
        Ok(n)
    }

    /// O PC tem estes arquivos agora? Lê cada um do disco: é a resposta que deixa o celular apagar o dele.
    pub(crate) fn conferir_arquivos(&self, v: &[sync::protocolo::RecebidoArquivo]) -> Vec<bool> {
        let prontos = self.config().esteira.prontos.clone();
        if prontos.as_os_str().is_empty() {
            return vec![false; v.len()];
        }
        v.iter()
            .map(|r| {
                !r.hash.is_empty()
                    && sync::recepcao::destino(&prontos, &r.caminho)
                        .is_some_and(|p| manifesto::hash_arquivo(&p).is_ok_and(|h| h == r.hash))
            })
            .collect()
    }

    /// A versão do app de um aparelho que já lê o catálogo da 2.0 (`None`: um app mais antigo).
    pub fn app_do_aparelho(&self, id: &str) -> Option<String> {
        self.com_banco(|b| b.ajuste(&format!("app.{id}"))).ok().flatten()
    }

    // ------------------------------------------------------------------ PC acordado

    /// O PC deve ficar acordado agora, por causa dos aparelhos?
    fn acordado_agora(&self, na_bateria: bool) -> bool {
        match self.config().streaming.pc_acordado {
            PcAcordado::Nunca => false,
            PcAcordado::Sempre if !na_bateria => self.remoto().is_some_and(|r| {
                r.servidor()
                    .aparelhos()
                    .iter()
                    .any(|a| a.estado == EstadoAparelho::Permitido)
            }),
            _ => !self.ouvintes().is_empty(),
        }
    }

    /// Uma linha própria segura o PC acordado: o pedido ao Windows vale enquanto a linha que o fez vive.
    pub(crate) fn vigiar_o_sono(&self, parar: Arc<AtomicBool>) {
        let m = self.clone();
        let _ = std::thread::Builder::new().name("pc-acordado".into()).spawn(move || {
            let mut a = crate::curadoria::Acordado::default();
            let mut n = 0u32;
            while !parar.load(Ordering::Relaxed) {
                if n.is_multiple_of(10) {
                    a.atualizar(m.acordado_agora(na_bateria()));
                }
                n = n.wrapping_add(1);
                std::thread::sleep(Duration::from_millis(500));
            }
            a.atualizar(false);
        });
    }
}

fn chave_caminho(p: &str) -> String {
    p.replace('\\', "/").to_lowercase()
}

#[cfg(windows)]
fn na_bateria() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    // SAFETY: a estrutura é só números, e a função apenas a preenche.
    unsafe {
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0
    }
}

#[cfg(not(windows))]
fn na_bateria() -> bool {
    false
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn de_onde_sai_o_som() {
        use Origem::{Converter, Pronto};
        use Qualidade::{Opus64, Opus96, Opus160, Opus256, Original};
        let flac = Some(("flac", 16, 900));
        let pronto = Some(("opus", 158));
        assert_eq!(decidir(Original, flac, pronto), Some(Origem::Original));
        assert_eq!(decidir(Opus160, flac, pronto), Some(Pronto));
        assert_eq!(
            decidir(Opus160, flac, Some(("opus", 70))),
            Some(Pronto),
            "fala gasta menos"
        );
        assert_eq!(decidir(Opus256, flac, pronto), Some(Converter));
        assert_eq!(decidir(Opus96, flac, pronto), Some(Converter));
        assert_eq!(decidir(Opus160, flac, None), Some(Converter));
        // ALAC e APE o celular não toca
        assert_eq!(decidir(Original, Some(("m4a", 16, 900)), None), Some(Converter));
        // um MP3 de 128k não vira um Opus de 160k
        assert_eq!(decidir(Opus160, Some(("mp3", 0, 128)), None), Some(Origem::Original));
        assert_eq!(decidir(Opus64, Some(("mp3", 0, 320)), None), Some(Converter));
        // sem o original, o pronto é o que há
        assert_eq!(decidir(Original, None, pronto), Some(Pronto));
        assert_eq!(decidir(Opus256, None, pronto), Some(Pronto));
        assert_eq!(decidir(Opus64, None, pronto), Some(Converter));
        assert_eq!(decidir(Opus160, None, None), None);
    }

    #[test]
    fn conversao_que_cai_solta_quem_espera() {
        let d = std::env::temp_dir().join(format!("conversao-cai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = Motor::abrir(crate::Locais::em(&d)).unwrap();
        let c = Arc::new(Crescendo::default());
        std::fs::write(d.join("x"), b"").unwrap();
        let alvo = d.join("a.opus");
        m.st().conversoes.lock().unwrap().insert(
            alvo.clone(),
            Conversao {
                arquivo: Arc::new(File::open(d.join("x")).unwrap()),
                crescendo: c.clone(),
            },
        );
        let curso = EmCurso {
            m: m.clone(),
            alvo,
            crescendo: c.clone(),
            resultado: None,
        };
        let linha = std::thread::spawn(move || {
            let _curso = curso;
            panic!("decodificador");
        });
        assert!(esperar_conversao(&c, Duration::from_secs(10)));
        assert!(linha.join().is_err());
        assert!(!c.andando() && c.tamanho().is_none());
        assert!(m.st().conversoes.lock().unwrap().is_empty());
        drop(m);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn conversao_parada_nao_segura_as_proximas() {
        let c = Crescendo::default();
        assert!(!esperar_conversao(&c, Duration::from_millis(30)));
        c.terminou(Ok(3));
        assert!(esperar_conversao(&c, Duration::from_millis(30)));
    }

    #[test]
    fn o_cache_solta_o_mais_antigo() {
        let d = std::env::temp_dir().join(format!("podar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (i, n) in ["a.opus", "b.opus", "c.opus", "d.part.opus"].iter().enumerate() {
            std::fs::write(d.join(n), vec![0; 100]).unwrap();
            let t = std::time::SystemTime::now() - Duration::from_secs(1000 - i as u64 * 100);
            let f = File::options().write(true).open(d.join(n)).unwrap();
            f.set_modified(t).unwrap();
        }
        podar(&d, 200);
        let tem = |n: &str| d.join(n).exists();
        assert!(!tem("a.opus") && tem("b.opus") && tem("c.opus") && tem("d.part.opus"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
