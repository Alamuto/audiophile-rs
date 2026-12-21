//! Playlists nos dois sentidos entre o PC e o celular (porte do `playlist_bridge.py`).
//!
//! PC → celular: as `.m3u`/`.m3u8` dentro da coleção e as playlists do app (antes eram as do Dopamine)
//! viram `prontos/Playlists/<nome>.m3u8`: UTF-8, nome em NFC e cada faixa apontando para o `.opus`, em
//! caminho relativo com `/`. O mapa FLAC → Opus vem do registro de conversões (vale para o que foi
//! renomeado pelas tags). Faixas ainda sem Opus ficam de fora e entram na próxima rodada. O arquivo só é
//! regravado quando muda (para não acordar o Syncthing à toa). Playlist apagada no PC some de
//! `Playlists/`; só os arquivos que a ponte criou são apagados.
//!
//! Celular → PC: o Auxio grava `do-celular/playlists/<nome>.m3u8` com caminhos relativos aos prontos.
//! Uma playlist nova ou mudada no celular volta para o PC com os FLACs: se veio de um arquivo da coleção,
//! o arquivo é atualizado no estilo dele; senão, vai para o app (que cria ou troca a playlist dele). Só
//! um arquivo do celular que mudou desde a última vez é aplicado, então uma edição feita no PC não é
//! desfeita por uma cópia antiga. Apagar no celular não apaga no PC.
//!
//! Tudo é idempotente: PC → celular → PC devolve o mesmo conteúdo.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::arquivos::{chave, extensao, limpar_nome};
use crate::conversao::manifesto::Manifesto;
use crate::conversao::playlists::{Codificacao, em_cp1252, ler, relativo};

pub const PASTA: &str = "Playlists";
pub const ESTADO: &str = "playlists.json";
const PULAR: &[&str] = &["_quarentena", "_substituidos"];
const EXTENSOES: &[&str] = &["m3u", "m3u8"];

/// FLAC ↔ Opus pelo registro de conversões e, na falta dele, pelo mesmo caminho com `.opus`.
pub struct MapaFaixas {
    colecao: PathBuf,
    prontos: PathBuf,
    para_opus: HashMap<String, PathBuf>,
    para_flac: HashMap<String, PathBuf>,
}

impl MapaFaixas {
    pub fn new(colecao: &Path, prontos: &Path) -> Self {
        let mut m = MapaFaixas {
            colecao: colecao.to_path_buf(),
            prontos: prontos.to_path_buf(),
            para_opus: HashMap::new(),
            para_flac: HashMap::new(),
        };
        for (o, d) in Manifesto::abrir(prontos).entradas() {
            m.para_opus.insert(chave(&o), d.clone());
            m.para_flac.insert(chave(&d), o);
        }
        m
    }

    pub fn opus_de(&self, flac: &Path) -> Option<PathBuf> {
        if let Some(d) = self.para_opus.get(&chave(flac)).filter(|d| d.exists()) {
            return Some(d.clone());
        }
        let rel = flac.strip_prefix(&self.colecao).ok()?;
        Some(self.prontos.join(rel).with_extension("opus")).filter(|p| p.exists())
    }

    /// Onde o Opus de um FLAC estaria, sem olhar o disco (quem chama já tem a lista do que existe).
    pub fn destinos(&self, flac: &Path) -> Vec<PathBuf> {
        let pelo_caminho = flac
            .strip_prefix(&self.colecao)
            .ok()
            .map(|rel| self.prontos.join(rel).with_extension("opus"));
        self.para_opus
            .get(&chave(flac))
            .cloned()
            .into_iter()
            .chain(pelo_caminho)
            .collect()
    }

    pub fn flac_de(&self, opus: &Path) -> Option<PathBuf> {
        if let Some(o) = self.para_flac.get(&chave(opus)).filter(|o| o.exists()) {
            return Some(o.clone());
        }
        let rel = opus.strip_prefix(&self.prontos).ok()?;
        ["flac", "FLAC"]
            .iter()
            .map(|e| self.colecao.join(rel).with_extension(e))
            .find(|p| p.exists())
    }
}

/// Uma playlist do app (no banco).
#[derive(Debug, Clone, PartialEq)]
pub struct ListaDoApp {
    pub nome: String,
    pub faixas: Vec<PathBuf>,
}

/// De onde vem uma playlist do PC.
#[derive(Debug, Clone, PartialEq)]
enum Origem {
    Arquivo(PathBuf),
    App(usize),
}

#[derive(Debug, Clone)]
struct Fonte {
    nome: String,
    origem: Origem,
}

/// Uma playlist do celular a aplicar no app.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParaOApp {
    pub nome: String,
    pub faixas: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Relatorio {
    /// Gravadas em `Playlists/`.
    pub gravadas: Vec<String>,
    /// Espelhos apagados (a origem sumiu).
    pub removidas: Vec<String>,
    pub iguais: usize,
    /// Faixas ainda sem Opus.
    pub faltando: usize,
    /// Do celular para arquivos da coleção.
    pub importadas: Vec<String>,
    /// Do celular para o app.
    pub para_o_app: Vec<ParaOApp>,
    pub erros: Vec<String>,
}

impl Relatorio {
    pub fn mudou(&self) -> bool {
        !self.gravadas.is_empty() || !self.removidas.is_empty()
    }
}

/// Nome de playlist: NFC e válido como arquivo.
pub fn nome_de_playlist(t: &str) -> String {
    limpar_nome(&t.nfc().collect::<String>())
}

fn achar_playlists(raiz: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = walkdir::WalkDir::new(raiz)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0
                || !e.file_type().is_dir()
                || !(e.file_name().to_string_lossy().starts_with('.')
                    || PULAR
                        .iter()
                        .any(|p| e.file_name().to_string_lossy().eq_ignore_ascii_case(p)))
        })
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && EXTENSOES.contains(&extensao(e.path()).as_str()))
        .map(walkdir::DirEntry::into_path)
        .collect();
    // na mesma pasta, o `.m3u8` ganha do `.m3u` de mesmo nome (cópias da mesma lista)
    let tem_m3u8: HashSet<String> = v
        .iter()
        .filter(|p| extensao(p) == "m3u8")
        .map(|p| chave(&p.with_extension("")))
        .collect();
    v.retain(|p| extensao(p) == "m3u8" || !tem_m3u8.contains(&chave(&p.with_extension(""))));
    v
}

/// As playlists do PC, cada uma com um nome único. Nome repetido: a de dentro de um álbum ganha o nome
/// da pasta na frente; a do app ganha " (Audiophile)".
fn fontes(colecao: &Path, app: &[ListaDoApp]) -> Vec<Fonte> {
    let mut v = Vec::new();
    let mut tomados: HashSet<String> = HashSet::new();
    let mut por = |nome: &str, alt: &str, origem: Origem, v: &mut Vec<Fonte>| {
        let mut n = nome_de_playlist(nome);
        if tomados.contains(&n.to_lowercase()) {
            let base = nome_de_playlist(alt);
            n = base.clone();
            let mut i = 2;
            while tomados.contains(&n.to_lowercase()) {
                n = format!("{base} {i}");
                i += 1;
            }
        }
        tomados.insert(n.to_lowercase());
        v.push(Fonte { nome: n, origem });
    };
    if colecao.is_dir() {
        let mut achadas = achar_playlists(colecao);
        // as da raiz primeiro: são as listas "de verdade"; as de dentro dos álbuns cedem o nome
        achadas.sort_by_key(|p| (p.parent() != Some(colecao), p.to_string_lossy().to_lowercase()));
        for p in achadas {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let pai = p
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            por(&stem, &format!("{pai} - {stem}"), Origem::Arquivo(p), &mut v);
        }
    }
    for (i, l) in app.iter().enumerate() {
        por(&l.nome, &format!("{} (Audiophile)", l.nome), Origem::App(i), &mut v);
    }
    v
}

/// As playlists do PC com o nome que elas têm no celular e os arquivos de cada uma (o catálogo da 2.0).
pub fn todas(colecao: &Path, app: &[ListaDoApp]) -> Vec<(String, Vec<PathBuf>)> {
    fontes(colecao, app)
        .into_iter()
        .filter_map(|f| {
            let faixas = match &f.origem {
                Origem::App(i) => app[*i].faixas.clone(),
                Origem::Arquivo(p) => {
                    let base = p.parent().unwrap_or(colecao);
                    let v = entradas(p).ok()?.0.into_iter().filter(|(_, t)| !t.contains("://"));
                    v.map(|(_, t)| resolver(&t, base)).collect()
                }
            };
            Some((f.nome, faixas))
        })
        .collect()
}

/// (linhas `#EXTINF` da faixa, caminho como está escrito).
type Linha = (Vec<String>, String);

fn entradas(p: &Path) -> std::io::Result<(Vec<Linha>, Codificacao)> {
    let (linhas, cod) = ler(p)?;
    let mut v = Vec::new();
    let mut meta = Vec::new();
    for l in linhas {
        let t = l.trim().trim_start_matches('\u{feff}');
        if t.is_empty() {
            continue;
        }
        if t.starts_with('#') {
            if t.to_uppercase().starts_with("#EXTINF") {
                meta.push(t.to_owned());
            }
            continue;
        }
        v.push((std::mem::take(&mut meta), t.to_owned()));
    }
    Ok((v, cod))
}

fn resolver(texto: &str, base: &Path) -> PathBuf {
    let p = PathBuf::from(texto.replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR));
    if p.is_absolute() { p } else { base.join(p) }
}

fn rel_barra(alvo: &Path, base: &Path) -> String {
    relativo(alvo, base)
        .unwrap_or_else(|| alvo.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
}

/// Impressão da lista de faixas, independente de onde a playlist mora e do separador.
fn impressao(prontos: &Path, opus: &[PathBuf]) -> String {
    let rels: Vec<String> = opus
        .iter()
        .map(|p| rel_barra(p, prontos).nfc().collect::<String>().to_lowercase())
        .collect();
    sha1_smol::Sha1::from(rels.join("\n")).digest().to_string()
}

fn gravar_se_mudou(alvo: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if std::fs::read(alvo).is_ok_and(|b| b == bytes) {
        return Ok(false);
    }
    std::fs::create_dir_all(alvo.parent().unwrap_or(alvo))?;
    let tmp = alvo.with_file_name(format!(
        "{}.part",
        alvo.file_name().unwrap_or_default().to_string_lossy()
    ));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, alvo)?;
    Ok(true)
}

/// A ponte. O estado (o que ela criou em `Playlists/` e o que já veio do celular) fica em `estado`.
pub struct Ponte {
    pub colecao: PathBuf,
    pub prontos: PathBuf,
    pub estado: PathBuf,
    /// `do-celular/playlists`
    pub celular: Option<PathBuf>,
}

impl Ponte {
    fn saida(&self) -> PathBuf {
        self.prontos.join(PASTA)
    }

    fn carregar(&self) -> Map<String, Value> {
        std::fs::read(&self.estado)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    fn salvar(&self, e: &Map<String, Value>) {
        if let Some(p) = self.estado.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let tmp = self.estado.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(e).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.estado);
        }
    }

    /// Uma rodada: primeiro o que veio do celular, depois o espelho para o celular. `app`: as playlists
    /// do app como estão agora (as que voltarem do celular vêm em [`Relatorio::para_o_app`]).
    pub fn sincronizar(&self, app: &[ListaDoApp]) -> Relatorio {
        let mut r = Relatorio::default();
        let mut estado = self.carregar();
        let mapa = MapaFaixas::new(&self.colecao, &self.prontos);
        let mut app = app.to_vec();
        if self.celular.is_some() {
            self.do_celular(&mapa, &mut estado, &mut app, &mut r);
        }
        self.para_o_celular(&mapa, &mut estado, &app, &mut r);
        self.salvar(&estado);
        r
    }

    fn faixas_da_fonte(&self, f: &Fonte, app: &[ListaDoApp]) -> std::io::Result<Vec<(Vec<String>, PathBuf)>> {
        Ok(match &f.origem {
            Origem::Arquivo(p) => {
                let base = p.parent().unwrap_or(&self.colecao);
                entradas(p)?
                    .0
                    .into_iter()
                    .filter(|(_, t)| !t.contains("://"))
                    .map(|(m, t)| (m, resolver(&t, base)))
                    .collect()
            }
            Origem::App(i) => app[*i].faixas.iter().map(|p| (Vec::new(), p.clone())).collect(),
        })
    }

    fn para_o_celular(
        &self,
        mapa: &MapaFaixas,
        estado: &mut Map<String, Value>,
        app: &[ListaDoApp],
        r: &mut Relatorio,
    ) {
        let donas = estado
            .get("outputs")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut atuais = Map::new();
        let saida = self.saida();
        for f in fontes(&self.colecao, app) {
            let alvo = saida.join(format!("{}.m3u8", f.nome));
            let faixas = match self.faixas_da_fonte(&f, app) {
                Ok(x) => x,
                Err(e) => {
                    r.erros.push(format!("{}: {e}", f.nome));
                    continue;
                }
            };
            let mut linhas = vec!["#EXTM3U".to_owned()];
            let mut opus = Vec::new();
            for (meta, flac) in faixas {
                match mapa.opus_de(&flac) {
                    Some(o) => {
                        linhas.extend(meta);
                        linhas.push(rel_barra(&o, &saida));
                        opus.push(o);
                    }
                    None => r.faltando += 1,
                }
            }
            if opus.is_empty() {
                continue;
            }
            let (fonte, origem) = match &f.origem {
                Origem::Arquivo(p) => (p.to_string_lossy().into_owned(), "colecao"),
                Origem::App(_) => (String::new(), "app"),
            };
            atuais.insert(
                f.nome.clone(),
                json!({"source": fonte, "origin": origem, "sent": impressao(&self.prontos, &opus)}),
            );
            match gravar_se_mudou(&alvo, (linhas.join("\n") + "\n").as_bytes()) {
                Ok(true) => r.gravadas.push(f.nome),
                Ok(false) => r.iguais += 1,
                Err(e) => r.erros.push(format!("{}: {e}", f.nome)),
            }
        }
        let mut sumidas: Vec<&String> = donas.keys().filter(|k| !atuais.contains_key(*k)).collect();
        sumidas.sort();
        for nome in sumidas {
            let alvo = saida.join(format!("{nome}.m3u8"));
            match std::fs::remove_file(&alvo) {
                Ok(()) => r.removidas.push(nome.clone()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    r.erros.push(format!("{nome}.m3u8: {e}"));
                    atuais.insert(nome.clone(), donas[nome].clone()); // tenta de novo na próxima
                }
            }
        }
        estado.insert("outputs".into(), Value::Object(atuais));
    }

    fn do_celular(
        &self,
        mapa: &MapaFaixas,
        estado: &mut Map<String, Value>,
        app: &mut Vec<ListaDoApp>,
        r: &mut Relatorio,
    ) {
        let Some(pasta) = self.celular.as_ref().filter(|p| p.is_dir()) else {
            return;
        };
        let mut vistos = estado
            .get("phone")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let donas = estado
            .get("outputs")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut lista: Vec<PathBuf> = std::fs::read_dir(pasta)
            .map(|l| l.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        lista.sort();
        for p in lista
            .into_iter()
            .filter(|p| p.is_file() && EXTENSOES.contains(&extensao(p).as_str()))
        {
            let arquivo = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let resumo = sha1_smol::Sha1::from(&bytes).digest().to_string();
            if vistos.get(&arquivo).and_then(Value::as_str) == Some(resumo.as_str()) {
                continue;
            }
            let nome = nome_de_playlist(&p.file_stem().unwrap_or_default().to_string_lossy());
            let Ok((linhas, _)) = entradas(&p) else { continue };
            let mut flacs = Vec::new();
            let mut opus = Vec::new();
            for (meta, t) in linhas.iter().filter(|(_, t)| !t.contains("://")) {
                let o = resolver(t, &self.prontos);
                if let Some(f) = mapa.flac_de(&o) {
                    flacs.push((meta.clone(), f));
                    opus.push(o);
                }
            }
            vistos.insert(arquivo.clone(), json!(resumo));
            if flacs.is_empty() && !linhas.is_empty() {
                r.erros
                    .push(format!("{arquivo}: nenhuma faixa do celular foi achada no PC"));
                continue;
            }
            let info = donas.get(&nome).cloned().unwrap_or(Value::Null);
            if info.get("sent").and_then(Value::as_str) == Some(impressao(&self.prontos, &opus).as_str()) {
                continue; // é a mesma lista que o PC mandou
            }
            let fonte = info
                .get("source")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            match fonte {
                Some(alvo) => {
                    let antigas = self.antigas_do_arquivo(&alvo);
                    let juntas = manter_so_do_pc(antigas, flacs, mapa);
                    match escrever_no_estilo(&alvo, &juntas) {
                        Ok(true) => r.importadas.push(nome),
                        Ok(false) => {}
                        Err(e) => r.erros.push(format!("{arquivo}: {e}")),
                    }
                }
                None => {
                    let i = app.iter().position(|l| nome_de_playlist(&l.nome) == nome);
                    let antigas: Vec<(Vec<String>, PathBuf)> = i
                        .map(|i| app[i].faixas.iter().map(|f| (Vec::new(), f.clone())).collect())
                        .unwrap_or_default();
                    let juntas: Vec<PathBuf> = manter_so_do_pc(antigas, flacs, mapa)
                        .into_iter()
                        .map(|(_, f)| f)
                        .collect();
                    let nome_app = match i {
                        Some(i) if app[i].faixas == juntas => continue,
                        Some(i) => {
                            app[i].faixas = juntas.clone();
                            app[i].nome.clone()
                        }
                        None => {
                            // já entra no espelho desta rodada, como lista do app
                            app.push(ListaDoApp {
                                nome: nome.clone(),
                                faixas: juntas.clone(),
                            });
                            nome.clone()
                        }
                    };
                    r.para_o_app.push(ParaOApp {
                        nome: nome_app,
                        faixas: juntas,
                    });
                }
            }
        }
        estado.insert("phone".into(), Value::Object(vistos));
    }

    fn antigas_do_arquivo(&self, alvo: &Path) -> Vec<(Vec<String>, PathBuf)> {
        let base = alvo.parent().unwrap_or(&self.colecao);
        entradas(alvo)
            .map(|(l, _)| {
                l.into_iter()
                    .filter(|(_, t)| !t.contains("://"))
                    .map(|(m, t)| (m, resolver(&t, base)))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// O celular só conhece as faixas que já têm Opus. As que ainda não têm ficam na playlist do PC, na
/// mesma posição relativa: logo depois da faixa que vinham depois.
fn manter_so_do_pc(
    antigas: Vec<(Vec<String>, PathBuf)>,
    novas: Vec<(Vec<String>, PathBuf)>,
    mapa: &MapaFaixas,
) -> Vec<(Vec<String>, PathBuf)> {
    let mut v = novas;
    let mut chaves: Vec<String> = v.iter().map(|(_, f)| chave(f)).collect();
    let mut anterior: Option<String> = None;
    for (meta, flac) in antigas {
        let k = chave(&flac);
        if mapa.opus_de(&flac).is_none() {
            let pos = match &anterior {
                None => 0,
                Some(a) => chaves.iter().position(|c| c == a).map_or(v.len(), |i| i + 1),
            };
            v.insert(pos, (meta, flac));
            chaves.insert(pos, k.clone());
        }
        anterior = Some(k);
    }
    v
}

/// Grava a playlist do PC no estilo do arquivo que já existe: absoluto ou relativo, `\` ou `/`, a
/// codificação e o cabeçalho. Arquivo novo: caminhos absolutos com `\`.
fn escrever_no_estilo(alvo: &Path, faixas: &[(Vec<String>, PathBuf)]) -> std::io::Result<bool> {
    let (mut absoluto, mut barra_invertida, mut cod, mut cabecalho) = (true, true, Codificacao::Utf8, "");
    if alvo.exists() {
        let (antigas, c) = entradas(alvo)?;
        cod = c;
        if let Some((_, t)) = antigas.iter().find(|(_, t)| !t.contains("://")) {
            absoluto = Path::new(&t.replace('/', std::path::MAIN_SEPARATOR_STR)).is_absolute();
            barra_invertida = t.contains('\\') || (!t.contains('/') && absoluto);
        }
        let inicio = std::fs::read(alvo)?;
        let inicio = String::from_utf8_lossy(&inicio[..inicio.len().min(16)]).to_uppercase();
        let inicio = inicio.trim_start_matches('\u{feff}');
        cabecalho = if inicio.starts_with("#EXTM3U") {
            "#EXTM3U"
        } else if inicio.starts_with("#M3U") {
            "#M3U"
        } else {
            ""
        };
        if extensao(alvo) == "m3u8" {
            cod = Codificacao::Utf8;
        }
    }
    let base = alvo.parent().unwrap_or(alvo);
    let mut linhas: Vec<String> = Vec::new();
    if !cabecalho.is_empty() {
        linhas.push(cabecalho.into());
    }
    for (meta, f) in faixas {
        linhas.extend(meta.iter().cloned());
        let t = if absoluto {
            f.to_string_lossy().into_owned()
        } else {
            relativo(f, base)
                .unwrap_or_else(|| f.clone())
                .to_string_lossy()
                .into_owned()
        };
        linhas.push(if barra_invertida {
            t.replace('/', "\\")
        } else {
            t.replace('\\', "/")
        });
    }
    let fim = if cfg!(windows) { "\r\n" } else { "\n" };
    let texto = linhas.join(fim) + fim;
    let bytes = match cod {
        Codificacao::Utf8 => texto.into_bytes(),
        Codificacao::Cp1252 => em_cp1252(&texto),
    };
    gravar_se_mudou(alvo, &bytes)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn toca(p: &Path, b: &[u8]) -> PathBuf {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
        p.to_path_buf()
    }

    struct Amb {
        t: Tmp,
        colecao: PathBuf,
        prontos: PathBuf,
        celular: PathBuf,
    }

    impl Amb {
        fn new(nome: &str) -> Self {
            let t = Tmp::new(nome);
            let (colecao, prontos) = (t.0.join("flacs"), t.0.join("Prontos"));
            // Álbum A: 3 faixas, duas já em Opus. Álbum B: uma faixa, renomeada pelas tags na saída.
            for n in 1..=3 {
                toca(
                    &colecao.join("Artista").join("A").join(format!("0{n} - Faixa {n}.flac")),
                    b"x",
                );
            }
            for n in 1..=2 {
                toca(
                    &prontos.join("Artista").join("A").join(format!("0{n} - Faixa {n}.opus")),
                    b"x",
                );
            }
            let b = toca(&colecao.join("B").join("faixa.flac"), b"x");
            let novo = toca(
                &prontos.join("Artista").join("B (2001)").join("01 - Nome Novo.opus"),
                b"x",
            );
            let m = Manifesto::abrir(&prontos);
            m.registrar(&b, &novo, None);
            m.gravar();
            let celular = t.0.join("do-celular").join("playlists");
            Amb {
                t,
                colecao,
                prontos,
                celular,
            }
        }
        fn ponte(&self, celular: bool) -> Ponte {
            Ponte {
                colecao: self.colecao.clone(),
                prontos: self.prontos.clone(),
                estado: self.t.0.join("dados").join(ESTADO),
                celular: celular.then(|| self.celular.clone()),
            }
        }
        fn saida(&self, nome: &str) -> String {
            std::fs::read_to_string(self.prontos.join(PASTA).join(format!("{nome}.m3u8"))).unwrap()
        }
        fn do_celular(&self, nome: &str, linhas: &[&str]) {
            toca(
                &self.celular.join(format!("{nome}.m3u8")),
                format!("#EXTM3U\n{}\n", linhas.join("\n")).as_bytes(),
            );
        }
    }

    #[test]
    fn playlist_da_colecao_vira_m3u8_com_opus_relativo() {
        let a = Amb::new("pl-colecao");
        toca(
            &a.colecao.join("Minha.m3u"),
            "#EXTM3U\r\n#EXTINF:100,Artista - Faixa 1\r\nArtista/A/01 - Faixa 1.flac\r\nArtista\\A\\03 - Faixa 3.flac\r\nB/faixa.flac\r\nhttp://radio/x\r\n".as_bytes(),
        );
        let r = a.ponte(false).sincronizar(&[]);
        assert_eq!((r.gravadas, r.faltando), (vec!["Minha".to_owned()], 1));
        assert_eq!(
            a.saida("Minha"),
            "#EXTM3U\n#EXTINF:100,Artista - Faixa 1\n../Artista/A/01 - Faixa 1.opus\n../Artista/B (2001)/01 - Nome Novo.opus\n"
        );
    }

    #[test]
    fn playlist_do_app_e_nomes_repetidos() {
        let a = Amb::new("pl-app");
        toca(
            &a.colecao.join("Artista").join("A").join("play.m3u"),
            b"01 - Faixa 1.flac\n",
        );
        toca(
            &a.colecao.join("Artista").join("A").join("play.m3u8"),
            b"\xef\xbb\xbf02 - Faixa 2.flac\n",
        );
        toca(&a.colecao.join("play.m3u"), b"B/faixa.flac\n");
        let app = [ListaDoApp {
            nome: "play".into(),
            faixas: vec![a.colecao.join("Artista").join("A").join("02 - Faixa 2.flac")],
        }];
        let mut r = a.ponte(false).sincronizar(&app);
        r.gravadas.sort();
        assert_eq!(r.gravadas, ["A - play", "play", "play (Audiophile)"]);
        assert!(a.saida("A - play").contains("02 - Faixa 2.opus"));
        assert_eq!(
            a.saida("play (Audiophile)"),
            "#EXTM3U\n../Artista/A/02 - Faixa 2.opus\n"
        );
    }

    #[test]
    fn segunda_rodada_nao_regrava_e_origem_apagada_some() {
        let a = Amb::new("pl-rodadas");
        toca(&a.colecao.join("Uma.m3u"), b"B/faixa.flac\n");
        toca(&a.colecao.join("Outra.m3u"), b"Artista/A/01 - Faixa 1.flac\n");
        a.ponte(false).sincronizar(&[]);
        toca(&a.prontos.join(PASTA).join("Do usuario.m3u8"), b"#EXTM3U\n");
        let r = a.ponte(false).sincronizar(&[]);
        assert_eq!((r.gravadas.len(), r.iguais), (0, 2));
        std::fs::remove_file(a.colecao.join("Outra.m3u")).unwrap();
        let r = a.ponte(false).sincronizar(&[]);
        assert_eq!(r.removidas, ["Outra"]);
        assert!(!a.prontos.join(PASTA).join("Outra.m3u8").exists());
        assert!(a.prontos.join(PASTA).join("Do usuario.m3u8").exists(), "não é da ponte");
    }

    #[test]
    fn sem_opus_nao_cria_cp1252_e_quarentena() {
        let a = Amb::new("pl-cp1252");
        toca(&a.colecao.join("Vazia.m3u"), b"Artista/A/03 - Faixa 3.flac\n");
        toca(&a.colecao.join("Ç").join("01.flac"), b"x");
        toca(&a.prontos.join("Ç").join("01.opus"), b"x");
        toca(&a.colecao.join("Acentos.m3u"), b"\xc7/01.flac\n");
        toca(
            &a.colecao.join("_quarentena").join("x").join("Q.m3u"),
            b"B/faixa.flac\n",
        );
        let r = a.ponte(false).sincronizar(&[]);
        assert_eq!(r.gravadas, ["Acentos"]);
        assert_eq!(a.saida("Acentos"), "#EXTM3U\n../Ç/01.opus\n");
        assert!(!a.prontos.join(PASTA).join("Vazia.m3u8").exists());
    }

    #[test]
    fn playlist_nova_do_celular_vai_para_o_app() {
        let a = Amb::new("pl-cel-nova");
        a.do_celular(
            "Corrida",
            &[
                "Artista/B (2001)/01 - Nome Novo.opus",
                "Artista/A/02 - Faixa 2.opus",
                "Artista/Nao existe.opus",
            ],
        );
        let r = a.ponte(true).sincronizar(&[]);
        let esperado = vec![
            a.colecao.join("B").join("faixa.flac"),
            a.colecao.join("Artista").join("A").join("02 - Faixa 2.flac"),
        ];
        assert_eq!(
            r.para_o_app,
            [ParaOApp {
                nome: "Corrida".into(),
                faixas: esperado.clone()
            }]
        );
        // o app cria a lista; ela volta para o celular igual, sem vai e vem
        let app = [ListaDoApp {
            nome: "Corrida".into(),
            faixas: esperado,
        }];
        let r = a.ponte(true).sincronizar(&app);
        assert!(r.para_o_app.is_empty() && r.gravadas.is_empty(), "{r:?}");
        assert_eq!(
            a.saida("Corrida"),
            "#EXTM3U\n../Artista/B (2001)/01 - Nome Novo.opus\n../Artista/A/02 - Faixa 2.opus\n"
        );
        // apagar no celular não apaga no PC
        std::fs::remove_file(a.celular.join("Corrida.m3u8")).unwrap();
        let r = a.ponte(true).sincronizar(&app);
        assert!(r.para_o_app.is_empty() && r.removidas.is_empty());
    }

    #[test]
    fn copia_igual_a_do_pc_nao_mexe_no_arquivo() {
        let a = Amb::new("pl-cel-igual");
        let src = toca(
            &a.colecao.join("Lista.m3u"),
            b"#EXTM3U\r\nArtista/A/01 - Faixa 1.flac\r\nArtista/A/03 - Faixa 3.flac\r\n",
        );
        a.ponte(true).sincronizar(&[]);
        a.do_celular("Lista", &["Artista/A/01 - Faixa 1.opus"]);
        let antes = std::fs::read(&src).unwrap();
        let r = a.ponte(true).sincronizar(&[]);
        assert!(r.importadas.is_empty());
        assert_eq!(std::fs::read(&src).unwrap(), antes);
    }

    #[test]
    fn edicao_no_celular_atualiza_a_origem_e_mantem_so_do_pc() {
        let a = Amb::new("pl-cel-edicao");
        let src = toca(
            &a.colecao.join("Lista.m3u"),
            b"#EXTM3U\r\nArtista/A/01 - Faixa 1.flac\r\nArtista/A/03 - Faixa 3.flac\r\n",
        );
        a.ponte(true).sincronizar(&[]);
        a.do_celular("Lista", &["Artista/A/02 - Faixa 2.opus", "Artista/A/01 - Faixa 1.opus"]);
        let r = a.ponte(true).sincronizar(&[]);
        assert_eq!(r.importadas, ["Lista"]);
        let texto = std::fs::read_to_string(&src).unwrap();
        let linhas: Vec<&str> = texto.lines().collect();
        assert_eq!(
            linhas,
            [
                "#EXTM3U",
                "Artista/A/02 - Faixa 2.flac",
                "Artista/A/01 - Faixa 1.flac",
                "Artista/A/03 - Faixa 3.flac"
            ],
            "mantém o estilo (relativo, com /) e a faixa só do PC"
        );
        assert_eq!(
            a.saida("Lista"),
            "#EXTM3U\n../Artista/A/02 - Faixa 2.opus\n../Artista/A/01 - Faixa 1.opus\n"
        );
        // o mesmo arquivo do celular não é aplicado de novo depois de uma edição no PC
        std::fs::write(&src, "#EXTM3U\nArtista/A/01 - Faixa 1.flac\n").unwrap();
        let r = a.ponte(true).sincronizar(&[]);
        assert!(r.importadas.is_empty());
        assert_eq!(a.saida("Lista"), "#EXTM3U\n../Artista/A/01 - Faixa 1.opus\n");
    }
}
