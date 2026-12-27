//! Exportar e importar playlists: M3U8, XSPF, CSV, JSON e TXT (ideia do Antra, código nosso).
//!
//! Exportar escreve as faixas como estão na playlist. Importar lê os mesmos formatos e acha cada
//! entrada na coleção: primeiro pelo caminho (absoluto, relativo ao arquivo da playlist ou `file://`),
//! depois por artista + título sem acento. O que não é achado volta na lista `faltando`, para a
//! interface mostrar (e, mais tarde, virar busca no Soulseek).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use core_model::chaves::caminho as chave_caminho;
use core_store::dobrar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    M3u8,
    Xspf,
    Csv,
    Json,
    Txt,
}

impl Formato {
    pub const TODOS: [Formato; 5] = [Formato::M3u8, Formato::Xspf, Formato::Csv, Formato::Json, Formato::Txt];

    pub fn extensao(self) -> &'static str {
        match self {
            Formato::M3u8 => "m3u8",
            Formato::Xspf => "xspf",
            Formato::Csv => "csv",
            Formato::Json => "json",
            Formato::Txt => "txt",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Formato::M3u8 => i18n::tr!("M3U8 (players e celular)"),
            Formato::Xspf => i18n::tr!("XSPF (VLC, padrão aberto)"),
            Formato::Csv => i18n::tr!("CSV (planilha)"),
            Formato::Json => i18n::tr!("JSON"),
            Formato::Txt => i18n::tr!("Texto (artista - título)"),
        }
    }

    /// Pelo nome do arquivo (`.m3u` também vale como M3U8).
    pub fn do_caminho(p: &Path) -> Option<Self> {
        match p.extension()?.to_string_lossy().to_ascii_lowercase().as_str() {
            "m3u8" | "m3u" => Some(Formato::M3u8),
            "xspf" => Some(Formato::Xspf),
            "csv" => Some(Formato::Csv),
            "json" => Some(Formato::Json),
            "txt" => Some(Formato::Txt),
            _ => None,
        }
    }
}

/// Uma faixa para exportar (ou como foi lida de um arquivo).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entrada {
    #[serde(default)]
    pub caminho: String,
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub artista: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duracao_ms: u64,
}

impl Entrada {
    fn rotulo(&self) -> String {
        match (self.artista.trim().is_empty(), self.titulo.trim().is_empty()) {
            (false, false) => format!("{} - {}", self.artista.trim(), self.titulo.trim()),
            (true, false) => self.titulo.trim().to_owned(),
            _ => Path::new(&self.caminho)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct PlaylistJson {
    nome: String,
    faixas: Vec<Entrada>,
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn desxml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Caminho → `file:///D:/m/a%20b.flac` (RFC 8089, bytes fora do conjunto seguro em %XX).
fn para_url(caminho: &str) -> String {
    let p = caminho.replace('\\', "/");
    let mut s = String::from("file://");
    if !p.starts_with('/') {
        s.push('/');
    }
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~:".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Dois algarismos hexadecimais → o byte.
fn hex(alto: u8, baixo: u8) -> Option<u8> {
    let n = |c: u8| char::from(c).to_digit(16);
    u8::try_from(n(alto)? * 16 + n(baixo)?).ok()
}

/// `file:///D:/a%20b.flac` → `D:\a b.flac` no Windows (`/a b.flac` nos outros).
fn de_url(url: &str) -> String {
    let resto = url.trim().trim_start_matches("file://");
    let mut bytes = Vec::with_capacity(resto.len());
    let b = resto.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = b.get(i + 1).zip(b.get(i + 2)).and_then(|(&x, &y)| hex(x, y))
        {
            bytes.push(v);
            i += 3;
            continue;
        }
        bytes.push(b[i]);
        i += 1;
    }
    let s = String::from_utf8_lossy(&bytes).into_owned();
    // "/D:/x" → "D:/x"
    let s = if s.len() > 2 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s[1..].to_owned()
    } else {
        s
    };
    if cfg!(windows) { s.replace('/', "\\") } else { s }
}

fn csv_campo(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn csv_linhas(texto: &str) -> Vec<Vec<String>> {
    let mut linhas = Vec::new();
    let mut campos = Vec::new();
    let mut atual = String::new();
    let mut aspas = false;
    let mut it = texto.chars().peekable();
    while let Some(c) = it.next() {
        match (c, aspas) {
            ('"', true) if it.peek() == Some(&'"') => {
                atual.push('"');
                it.next();
            }
            ('"', _) => aspas = !aspas,
            (',' | ';', false) => campos.push(std::mem::take(&mut atual)),
            ('\r', false) => {}
            ('\n', false) => {
                campos.push(std::mem::take(&mut atual));
                if campos.iter().any(|c| !c.trim().is_empty()) {
                    linhas.push(std::mem::take(&mut campos));
                } else {
                    campos.clear();
                }
            }
            (c, _) => atual.push(c),
        }
    }
    campos.push(atual);
    if campos.iter().any(|c| !c.trim().is_empty()) {
        linhas.push(campos);
    }
    linhas
}

/// A coleção inteira num arquivo. A planilha e o JSON levam tudo que o app sabe de cada faixa; os outros
/// formatos saem como uma playlist.
pub fn exportar_colecao(faixas: &[crate::colecao::Faixa], formato: Formato, destino: Option<&Path>) -> String {
    match formato {
        Formato::Csv => {
            let mut s = String::from(
                "titulo,artista,album,artista_do_album,genero,ano,disco,faixa,duracao_s,formato,bits,hz,kbps,nota,amada,tocadas,caminho\n",
            );
            for f in faixas {
                let texto = [
                    f.titulo_ou_arquivo().to_owned(),
                    f.artistas.join("; "),
                    f.album.clone(),
                    f.artistas_album.join("; "),
                    f.generos.join("; "),
                ];
                let numero = |n: u32| if n == 0 { String::new() } else { n.to_string() };
                let resto = [
                    numero(f.ano),
                    numero(f.disco),
                    numero(f.numero),
                    f.duracao_ms.div_ceil(1000).to_string(),
                    csv_campo(&f.formato),
                    numero(f.bits),
                    numero(f.taxa),
                    numero(f.kbps),
                    numero(f.nota),
                    u8::from(f.amada).to_string(),
                    f.tocada_vezes.to_string(),
                    csv_campo(&f.caminho),
                ];
                let linha: Vec<String> = texto.iter().map(|t| csv_campo(t)).chain(resto).collect();
                s.push_str(&linha.join(","));
                s.push('\n');
            }
            s
        }
        Formato::Json => {
            let v: Vec<serde_json::Value> = faixas
                .iter()
                .map(|f| {
                    serde_json::json!({
                        "titulo": f.titulo_ou_arquivo(),
                        "artistas": f.artistas,
                        "album": f.album,
                        "artistas_do_album": f.artistas_album,
                        "generos": f.generos,
                        "ano": f.ano,
                        "disco": f.disco,
                        "faixa": f.numero,
                        "duracao_ms": f.duracao_ms,
                        "formato": f.formato,
                        "bits": f.bits,
                        "hz": f.taxa,
                        "kbps": f.kbps,
                        "nota": f.nota,
                        "amada": f.amada,
                        "tocadas": f.tocada_vezes,
                        "caminho": f.caminho,
                    })
                })
                .collect();
            serde_json::to_string_pretty(&v).unwrap_or_default()
        }
        _ => {
            let v: Vec<Entrada> = faixas
                .iter()
                .map(|f| Entrada {
                    caminho: f.caminho.clone(),
                    titulo: f.titulo_ou_arquivo().to_owned(),
                    artista: f.artistas.join("; "),
                    album: f.album.clone(),
                    duracao_ms: f.duracao_ms,
                })
                .collect();
            exportar("Audiophile", &v, formato, destino)
        }
    }
}

/// O texto do arquivo exportado. No M3U8 os caminhos ficam relativos à pasta do arquivo quando a
/// faixa está abaixo dela (assim a pasta pode mudar de lugar ou ir para o celular inteira).
pub fn exportar(nome: &str, faixas: &[Entrada], formato: Formato, destino: Option<&Path>) -> String {
    let base = destino.and_then(Path::parent);
    let caminho_m3u = |c: &str| -> String {
        if let Some(b) = base
            && let Ok(r) = Path::new(c).strip_prefix(b)
        {
            return r.to_string_lossy().into_owned();
        }
        c.to_owned()
    };
    match formato {
        Formato::M3u8 => {
            let mut s = format!("#EXTM3U\n#PLAYLIST:{nome}\n");
            for f in faixas {
                s.push_str(&format!(
                    "#EXTINF:{},{}\n{}\n",
                    f.duracao_ms.div_ceil(1000),
                    f.rotulo(),
                    caminho_m3u(&f.caminho)
                ));
            }
            s
        }
        Formato::Xspf => {
            let mut s = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\">\n  <title>{}</title>\n  <trackList>\n",
                xml(nome)
            );
            for f in faixas {
                s.push_str("    <track>\n");
                s.push_str(&format!("      <location>{}</location>\n", xml(&para_url(&f.caminho))));
                for (tag, v) in [("title", &f.titulo), ("creator", &f.artista), ("album", &f.album)] {
                    if !v.is_empty() {
                        s.push_str(&format!("      <{tag}>{}</{tag}>\n", xml(v)));
                    }
                }
                if f.duracao_ms > 0 {
                    s.push_str(&format!("      <duration>{}</duration>\n", f.duracao_ms));
                }
                s.push_str("    </track>\n");
            }
            s.push_str("  </trackList>\n</playlist>\n");
            s
        }
        Formato::Csv => {
            let mut s = String::from("titulo,artista,album,duracao_s,caminho\n");
            for f in faixas {
                s.push_str(&format!(
                    "{},{},{},{},{}\n",
                    csv_campo(&f.titulo),
                    csv_campo(&f.artista),
                    csv_campo(&f.album),
                    f.duracao_ms.div_ceil(1000),
                    csv_campo(&f.caminho)
                ));
            }
            s
        }
        Formato::Json => serde_json::to_string_pretty(&PlaylistJson {
            nome: nome.to_owned(),
            faixas: faixas.to_vec(),
        })
        .unwrap_or_default(),
        Formato::Txt => {
            let mut s = String::new();
            for f in faixas {
                s.push_str(&f.rotulo());
                s.push('\n');
            }
            s
        }
    }
}

/// Lê as entradas de um arquivo de playlist (sem procurar na coleção ainda). Devolve também o nome
/// guardado no arquivo, se houver.
pub fn ler(texto: &str, formato: Formato, origem: Option<&Path>) -> (Option<String>, Vec<Entrada>) {
    let texto = texto.trim_start_matches('\u{feff}');
    let base = origem.and_then(Path::parent);
    let absoluto = |c: &str| -> String {
        let c = c.trim();
        if c.starts_with("file:") {
            return de_url(c);
        }
        let p = Path::new(c);
        match base {
            Some(b) if p.is_relative() => b.join(p).to_string_lossy().into_owned(),
            _ => c.to_owned(),
        }
    };
    let mut nome = None;
    let mut v = Vec::new();
    match formato {
        Formato::M3u8 => {
            let mut extinf: Option<(u64, String)> = None;
            for l in texto.lines() {
                let l = l.trim();
                if let Some(r) = l.strip_prefix("#EXTINF:") {
                    let (d, rot) = r.split_once(',').unwrap_or((r, ""));
                    let d = d.split_whitespace().next().unwrap_or("0");
                    extinf = Some((
                        d.parse::<f64>().map_or(0, |x| (x.max(0.0) * 1000.0) as u64),
                        rot.to_owned(),
                    ));
                } else if let Some(r) = l.strip_prefix("#PLAYLIST:") {
                    nome = Some(r.trim().to_owned());
                } else if !l.is_empty() && !l.starts_with('#') {
                    let (dur, rot) = extinf.take().unwrap_or_default();
                    let (artista, titulo) = match rot.split_once(" - ") {
                        Some((a, t)) => (a.trim().to_owned(), t.trim().to_owned()),
                        None => (String::new(), rot.trim().to_owned()),
                    };
                    v.push(Entrada {
                        caminho: absoluto(l),
                        titulo,
                        artista,
                        album: String::new(),
                        duracao_ms: dur,
                    });
                }
            }
        }
        Formato::Xspf => {
            let entre = |s: &str, tag: &str| -> String {
                let (a, b) = (format!("<{tag}>"), format!("</{tag}>"));
                s.find(&a)
                    .and_then(|i| {
                        s[i + a.len()..]
                            .find(&b)
                            .map(|j| desxml(&s[i + a.len()..i + a.len() + j]))
                    })
                    .unwrap_or_default()
            };
            if let Some(i) = texto.find("<trackList>") {
                nome = Some(entre(&texto[..i], "title")).filter(|n| !n.is_empty());
            }
            for bloco in texto.split("<track>").skip(1) {
                let bloco = bloco.split("</track>").next().unwrap_or("");
                let loc = entre(bloco, "location");
                v.push(Entrada {
                    caminho: if loc.is_empty() { String::new() } else { absoluto(&loc) },
                    titulo: entre(bloco, "title"),
                    artista: entre(bloco, "creator"),
                    album: entre(bloco, "album"),
                    duracao_ms: entre(bloco, "duration").trim().parse().unwrap_or(0),
                });
            }
        }
        Formato::Csv => {
            let linhas = csv_linhas(texto);
            let Some(cab) = linhas.first() else {
                return (None, v);
            };
            let col = |nomes: &[&str]| -> Option<usize> {
                cab.iter().position(|c| {
                    let c = dobrar(c.trim());
                    nomes.iter().any(|n| c == *n)
                })
            };
            let (ct, ca, cal, cc, cd) = (
                col(&["titulo", "title", "track name", "track", "name", "nome"]),
                col(&["artista", "artist", "artist name(s)", "artists", "creator"]),
                col(&["album", "album name"]),
                col(&["caminho", "path", "location", "file", "arquivo"]),
                col(&["duracao_s", "duration", "duracao"]),
            );
            let tem_cab = ct.is_some() || ca.is_some() || cc.is_some();
            for l in linhas.iter().skip(usize::from(tem_cab)) {
                let pega = |c: Option<usize>| {
                    c.and_then(|i| l.get(i))
                        .map(|s| s.trim().to_owned())
                        .unwrap_or_default()
                };
                let (titulo, artista) = if tem_cab {
                    (pega(ct), pega(ca))
                } else {
                    // sem cabeçalho: "artista, título"
                    (pega(Some(1)), pega(Some(0)))
                };
                let caminho = pega(cc);
                v.push(Entrada {
                    caminho: if caminho.is_empty() {
                        caminho
                    } else {
                        absoluto(&caminho)
                    },
                    titulo,
                    artista,
                    album: pega(cal),
                    duracao_ms: pega(cd).parse::<u64>().map_or(0, |s| s.saturating_mul(1000)),
                });
            }
        }
        Formato::Json => {
            if let Ok(p) = serde_json::from_str::<PlaylistJson>(texto) {
                nome = Some(p.nome);
                v = p.faixas;
            } else if let Ok(f) = serde_json::from_str::<Vec<Entrada>>(texto) {
                v = f;
            }
        }
        Formato::Txt => {
            for l in texto
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
            {
                let (artista, titulo) = match l.split_once(" - ") {
                    Some((a, t)) => (a.trim().to_owned(), t.trim().to_owned()),
                    None => (String::new(), l.to_owned()),
                };
                v.push(Entrada {
                    titulo,
                    artista,
                    ..Default::default()
                });
            }
        }
    }
    (nome, v)
}

/// Uma faixa da coleção, para achar as entradas importadas.
pub struct NaColecao<'a> {
    pub caminho: &'a str,
    pub titulo: &'a str,
    pub artistas: &'a [String],
}

/// O resultado de uma importação.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Importada {
    pub nome: Option<String>,
    /// caminhos da coleção, na ordem do arquivo
    pub caminhos: Vec<String>,
    /// "Artista - Título" das entradas que a coleção não tem
    pub faltando: Vec<String>,
}

/// Tira o que costuma variar entre serviços: "(Remastered 2011)", "- Live", "feat. X".
fn titulo_limpo(t: &str) -> String {
    let mut s = dobrar(t);
    for corte in [" (", " [", " - ", " feat.", " ft."] {
        if let Some(i) = s.find(corte)
            && i > 0
        {
            s.truncate(i);
        }
    }
    s.trim().to_owned()
}

/// Acha as entradas na coleção.
pub fn resolver<'a>(
    nome: Option<String>,
    entradas: &[Entrada],
    colecao: impl IntoIterator<Item = NaColecao<'a>>,
) -> Importada {
    let mut por_caminho: HashMap<String, &'a str> = HashMap::new();
    let mut por_nome: HashMap<(String, String), &'a str> = HashMap::new();
    let mut por_titulo: HashMap<String, Vec<&'a str>> = HashMap::new();
    for f in colecao {
        por_caminho.insert(chave_caminho(f.caminho), f.caminho);
        let t = titulo_limpo(f.titulo);
        for a in f.artistas {
            por_nome.entry((dobrar(a), t.clone())).or_insert(f.caminho);
        }
        por_titulo.entry(t).or_default().push(f.caminho);
    }
    let mut r = Importada {
        nome,
        ..Default::default()
    };
    for e in entradas {
        if !e.caminho.is_empty()
            && let Some(c) = por_caminho.get(&chave_caminho(&e.caminho))
        {
            r.caminhos.push((*c).to_owned());
            continue;
        }
        let t = titulo_limpo(&e.titulo);
        // "A, B & C" no arquivo: basta um dos artistas casar
        let achado = e
            .artista
            .split([',', '&', ';'])
            .map(|a| dobrar(a.trim()))
            .find_map(|a| por_nome.get(&(a, t.clone())))
            .copied()
            // sem artista, só o título, e só se for único na coleção
            .or_else(|| {
                (e.artista.trim().is_empty())
                    .then(|| por_titulo.get(&t).filter(|v| v.len() == 1).map(|v| v[0]))
                    .flatten()
            });
        match achado {
            Some(c) if !t.is_empty() => r.caminhos.push(c.to_owned()),
            _ => r.faltando.push(e.rotulo()),
        }
    }
    r
}

/// Nome de arquivo seguro para exportar uma playlist.
pub fn nome_de_arquivo(nome: &str, formato: Formato) -> PathBuf {
    let limpo: String = nome
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let limpo = limpo.trim().trim_end_matches('.');
    PathBuf::from(format!(
        "{}.{}",
        if limpo.is_empty() { "playlist" } else { limpo },
        formato.extensao()
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn duracao_que_nao_cabe_no_numero() {
        let (_, v) = ler("titulo,duracao_s\nUm,99999999999999999", Formato::Csv, None);
        assert_eq!(v[0].duracao_ms, u64::MAX);
    }

    #[test]
    fn porcento_mal_formado_fica_como_esta() {
        let fim = |u: &str| de_url(u).rsplit(['/', '\\']).next().unwrap().to_owned();
        assert_eq!(fim("file:///C:/m%aé.flac"), "m%aé.flac");
        assert_eq!(fim("file:///C:/m%é.flac"), "m%é.flac");
        assert_eq!(fim("file:///C:/100%"), "100%");
        assert_eq!(fim("file:///C:/100%2"), "100%2");
        assert_eq!(fim("file:///C:/a%+1b"), "a%+1b");
        assert_eq!(fim("file:///C:/fim%41"), "fimA");
        assert_eq!(fim("file:///C:/%C3%A9.flac"), "é.flac");
    }

    fn base() -> &'static str {
        if cfg!(windows) { "D:\\m" } else { "/m" }
    }

    fn cam(rel: &str) -> String {
        format!(
            "{}{}{}",
            base(),
            std::path::MAIN_SEPARATOR,
            rel.replace('/', std::path::MAIN_SEPARATOR_STR)
        )
    }

    fn entradas() -> Vec<Entrada> {
        vec![
            Entrada {
                caminho: cam("Elis/01 Águas de Março.flac"),
                titulo: "Águas de Março".into(),
                artista: "Elis Regina".into(),
                album: "Elis & Tom".into(),
                duracao_ms: 212_400,
            },
            Entrada {
                caminho: cam("Radiohead/Airbag, live.flac"),
                titulo: "Airbag \"live\"".into(),
                artista: "Radiohead".into(),
                album: "OK Computer".into(),
                duracao_ms: 284_000,
            },
        ]
    }

    #[test]
    fn todos_os_formatos_ida_e_volta() {
        let e = entradas();
        let destino = PathBuf::from(cam("lista.m3u8"));
        for f in Formato::TODOS {
            let texto = exportar("Minha & lista", &e, f, Some(&destino));
            let (nome, lidas) = ler(&texto, f, Some(&destino));
            assert_eq!(lidas.len(), 2, "{f:?}");
            match f {
                Formato::Txt => {
                    assert_eq!(lidas[0].artista, "Elis Regina");
                    assert_eq!(lidas[1].titulo, "Airbag \"live\"");
                }
                _ => {
                    assert_eq!(lidas[0].caminho, e[0].caminho, "{f:?}");
                    assert_eq!(lidas[1].caminho, e[1].caminho, "{f:?}");
                    assert_eq!(lidas[1].titulo, e[1].titulo, "{f:?}");
                }
            }
            if matches!(f, Formato::M3u8 | Formato::Xspf | Formato::Json) {
                assert_eq!(nome.as_deref(), Some("Minha & lista"), "{f:?}");
            }
        }
        // no M3U8 os caminhos abaixo da pasta do arquivo ficam relativos
        let m3u = exportar("x", &e, Formato::M3u8, Some(&destino));
        assert!(m3u.contains("\nElis"), "{m3u}");
        assert!(m3u.contains("#EXTINF:213,Elis Regina - Águas de Março"));
    }

    #[test]
    fn url_de_arquivo() {
        if cfg!(windows) {
            assert_eq!(para_url("D:\\m\\a b#1.flac"), "file:///D:/m/a%20b%231.flac");
            assert_eq!(de_url("file:///D:/m/a%20b%231.flac"), "D:\\m\\a b#1.flac");
        } else {
            assert_eq!(para_url("/m/a b.flac"), "file:///m/a%20b.flac");
            assert_eq!(de_url("file:///m/a%20b.flac"), "/m/a b.flac");
        }
    }

    #[test]
    fn resolver_por_caminho_depois_por_nome() {
        let arts_elis = vec!["Elis Regina".to_owned()];
        let arts_rh = vec!["Radiohead".to_owned()];
        let c1 = cam("Elis/01 Águas de Março.flac");
        let c2 = cam("outra/pasta/airbag.flac");
        let colecao = vec![
            NaColecao {
                caminho: &c1,
                titulo: "Águas de Março",
                artistas: &arts_elis,
            },
            NaColecao {
                caminho: &c2,
                titulo: "Airbag",
                artistas: &arts_rh,
            },
        ];
        // CSV de serviço: outro cabeçalho, sem caminho, título com "(Remastered)"
        let csv = "Track Name,Artist Name(s),Album Name\nAirbag (Remastered),Radiohead,OK Computer\n\"Aguas de Marco\",\"Elis Regina, Tom Jobim\",x\nNão Existe,Ninguém,y\n";
        let (_, e) = ler(csv, Formato::Csv, None);
        let r = resolver(None, &e, colecao);
        assert_eq!(r.caminhos, vec![c2.clone(), c1.clone()]);
        assert_eq!(r.faltando, vec!["Ninguém - Não Existe".to_owned()]);
    }

    #[test]
    fn nome_de_arquivo_seguro() {
        assert_eq!(
            nome_de_arquivo("AC/DC: best?", Formato::M3u8),
            PathBuf::from("AC_DC_ best_.m3u8")
        );
        assert_eq!(nome_de_arquivo("  ", Formato::Csv), PathBuf::from("playlist.csv"));
    }
}
