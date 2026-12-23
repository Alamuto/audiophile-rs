//! Playlists do YouTube e do YouTube Music pela página pública: a mesma que qualquer visitante abre, sem
//! chave de API e sem conta. Só a lista é lida (o título, o canal e a duração de cada vídeo); o áudio nunca.
//!
//! A página traz as primeiras ~100 entradas num JSON dentro do HTML (`ytInitialData`); o resto vem em
//! pedaços pelo mesmo endereço que a própria página chama ao rolar (`youtubei/v1/browse`, com o marcador
//! de continuação que ela mesma deu). Os dois formatos de item que o site já usou são aceitos: o antigo
//! (`playlistVideoRenderer`) e o atual (`lockupViewModel`, conferido em 2026-12-22).
//!
//! Títulos de vídeo são sujos ("Artista - Música (Official Video) [HD]"): [`limpar`] separa artista e
//! música e diz quanto dá para confiar no que separou.

use std::time::Duration;

use serde_json::{Value, json};

use crate::http::{self, ErroRede, Res, Ritmo, achar_sem_caixa, dobrar};

/// Uma playlist enorme não vira uma leitura sem fim.
pub const MAX_VIDEOS: usize = 5_000;
const MAX_PAGINAS: usize = 80;
/// Entre um pedaço e outro, como quem rola a página.
static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(400));
/// Se a página não disser a versão do cliente.
const VERSAO_PADRAO: &str = "2.20261201.00.00";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoYt {
    pub id: String,
    pub titulo: String,
    pub canal: String,
    /// o canal tem o selo de canal oficial do artista
    pub oficial: bool,
    /// 0: não disse
    pub duracao_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaylistYt {
    pub id: String,
    pub titulo: String,
    pub videos: Vec<VideoYt>,
    /// parou antes do fim (teto de vídeos ou de pedaços)
    pub cortada: bool,
    /// vídeos apagados ou particulares, que não dizem o que eram
    pub ignorados: usize,
}

// ------------------------------------------------------------------ o link

fn partes(link: &str) -> Option<(String, Vec<(String, String)>)> {
    let resto = link.trim().split_once("://").map_or(link.trim(), |x| x.1);
    let resto = resto.split('#').next()?;
    let (caminho, q) = resto.split_once('?').unwrap_or((resto, ""));
    let site = caminho.split('/').next()?.trim_start_matches("www.").to_lowercase();
    let q = q
        .split('&')
        .filter_map(|x| x.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    Some((site, q))
}

/// O código de uma lista válida: letras, números, `-` e `_`.
fn codigo_ok(id: &str) -> bool {
    (2..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// O código da playlist de um link do YouTube ou do YouTube Music (`list=`), também num link de vídeo
/// tocando dentro de uma playlist. `None`: não é do YouTube, não tem lista, ou é uma lista que só existe
/// para quem está logado (curtidas, "assistir mais tarde") ou que o site gera na hora (mix).
pub fn lista_do_link(link: &str) -> Option<String> {
    let (site, q) = partes(link)?;
    if !matches!(site.as_str(), "youtube.com" | "m.youtube.com" | "music.youtube.com") {
        return None;
    }
    let id = q.iter().find(|(k, _)| k == "list").map(|(_, v)| v.as_str())?;
    let pessoal = matches!(id, "LL" | "WL" | "LM") || id.starts_with("RD") || id.starts_with("UL");
    (codigo_ok(id) && !pessoal).then(|| id.to_owned())
}

/// O link é de uma playlist do YouTube que dá para ler?
pub fn e_playlist(link: &str) -> bool {
    lista_do_link(link).is_some()
}

// ------------------------------------------------------------------ a página

/// O JSON que a página traz embutido.
fn json_inicial(html: &str) -> Option<Value> {
    let ini = [
        "var ytInitialData = ",
        "window[\"ytInitialData\"] = ",
        "ytInitialData = ",
    ]
    .iter()
    .find_map(|m| html.find(m).map(|i| i + m.len()))?;
    serde_json::Deserializer::from_str(&html[ini..])
        .into_iter::<Value>()
        .next()?
        .ok()
}

fn versao_cliente(html: &str) -> String {
    let m = "\"INNERTUBE_CLIENT_VERSION\":\"";
    html.find(m)
        .map(|i| &html[i + m.len()..])
        .and_then(|r| r.split('"').next())
        .filter(|v| !v.is_empty() && v.len() < 40)
        .unwrap_or(VERSAO_PADRAO)
        .to_owned()
}

/// Texto de um campo que pode vir como `simpleText`, `runs` ou `content`.
fn texto(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_owned();
    }
    if let Some(s) = v.get("simpleText").or_else(|| v.get("content")).and_then(Value::as_str) {
        return s.to_owned();
    }
    v.get("runs")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(|x| x["text"].as_str()).collect())
        .unwrap_or_default()
}

/// "1:02:03" → 3723.
fn segundos(s: &str) -> Option<u64> {
    let mut t = 0u64;
    let mut partes = 0;
    for p in s.trim().split(':') {
        if p.is_empty() || (p.len() > 2 && partes > 0) || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        t = t * 60 + p.parse::<u64>().ok()?;
        partes += 1;
    }
    (partes >= 2).then_some(t)
}

/// A duração no selo da miniatura do item novo.
fn duracao_do_selo(v: &Value) -> Option<u64> {
    match v {
        Value::Object(m) => {
            if let Some(b) = m.get("thumbnailBadgeViewModel")
                && let Some(s) = b["text"].as_str().and_then(segundos)
            {
                return Some(s);
            }
            m.values().find_map(duracao_do_selo)
        }
        Value::Array(a) => a.iter().find_map(duracao_do_selo),
        _ => None,
    }
}

/// O item antigo.
fn do_renderer(r: &Value) -> Option<VideoYt> {
    let id = r["videoId"].as_str().unwrap_or_default().to_owned();
    let canal = texto(&r["shortBylineText"]);
    if id.is_empty() || canal.is_empty() || r["isPlayable"] == Value::Bool(false) {
        return None;
    }
    Some(VideoYt {
        id,
        titulo: texto(&r["title"]),
        canal,
        oficial: false,
        duracao_s: r["lengthSeconds"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0),
    })
}

/// O item atual.
fn do_lockup(l: &Value) -> Option<VideoYt> {
    let id = l["contentId"].as_str().unwrap_or_default().to_owned();
    let m = &l["metadata"]["lockupMetadataViewModel"];
    let primeira = &m["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"][0];
    let canal = texto(&primeira["text"]);
    if id.is_empty() || canal.is_empty() {
        return None;
    }
    Some(VideoYt {
        id,
        titulo: texto(&m["title"]),
        canal,
        oficial: primeira["icon"]["name"].as_str() == Some("AUDIO_BADGE"),
        duracao_s: duracao_do_selo(&l["contentImage"]).unwrap_or(0),
    })
}

fn marcador(v: &Value) -> Option<String> {
    v.pointer("/continuationEndpoint/continuationCommand/token")
        .or_else(|| v.pointer("/continuationCommand/innertubeCommand/continuationCommand/token"))
        .or_else(|| v.pointer("/continuationCommand/token"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// O item é um vídeo da lista (e não uma playlist relacionada, um canal…)?
fn e_video(x: &Value) -> bool {
    x.get("playlistVideoRenderer").is_some()
        || x.get("lockupViewModel").is_some_and(|l| {
            l["contentType"]
                .as_str()
                .is_none_or(|t| t == "LOCKUP_CONTENT_TYPE_VIDEO")
        })
}

#[derive(Default)]
struct Colheita {
    videos: Vec<VideoYt>,
    ignorados: usize,
    marcador: Option<String>,
}

impl Colheita {
    fn de(&mut self, v: &Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    match k.as_str() {
                        "playlistVideoRenderer" => self.item(do_renderer(x)),
                        "lockupViewModel" => {
                            if x["contentType"]
                                .as_str()
                                .is_none_or(|t| t == "LOCKUP_CONTENT_TYPE_VIDEO")
                            {
                                self.item(do_lockup(x));
                            }
                        }
                        _ => self.de(x),
                    }
                }
            }
            Value::Array(a) => {
                // o marcador que vale é o do fim da lista dos vídeos; a página tem outros (playlists
                // relacionadas, filtros)
                let da_lista = a.iter().any(e_video);
                for x in a {
                    let c = x
                        .get("continuationItemRenderer")
                        .or_else(|| x.get("continuationItemViewModel"));
                    match c.and_then(marcador) {
                        Some(t) if da_lista => self.marcador = Some(t),
                        Some(_) => {}
                        None => self.de(x),
                    }
                }
            }
            _ => {}
        }
    }

    fn item(&mut self, v: Option<VideoYt>) {
        match v {
            Some(v) => self.videos.push(v),
            None => self.ignorados += 1,
        }
    }
}

/// O que a página da playlist mostra de cara: o nome, os primeiros vídeos, o marcador do resto e a versão
/// do cliente. `None`: não é a página de uma playlist (ou a playlist é particular ou não existe).
pub fn da_pagina(html: &str) -> Option<(PlaylistYt, Option<String>, String)> {
    let d = json_inicial(html)?;
    let titulo = [
        texto(&d["metadata"]["playlistMetadataRenderer"]["title"]),
        texto(&d["header"]["pageHeaderRenderer"]["pageTitle"]),
        texto(&d["header"]["playlistHeaderRenderer"]["title"]),
    ]
    .into_iter()
    .find(|t| !t.trim().is_empty())
    .unwrap_or_default();
    let mut c = Colheita::default();
    // só o conteúdo: a barra do lado tem outros vídeos
    c.de(&d["contents"]);
    if titulo.is_empty() && c.videos.is_empty() {
        return None;
    }
    let p = PlaylistYt {
        id: String::new(),
        titulo: titulo.trim().to_owned(),
        videos: c.videos,
        cortada: false,
        ignorados: c.ignorados,
    };
    Some((p, c.marcador, versao_cliente(html)))
}

/// Um pedaço a mais: os vídeos, os ignorados e o marcador do próximo.
pub fn da_continuacao(v: &Value) -> (Vec<VideoYt>, usize, Option<String>) {
    let mut c = Colheita::default();
    c.de(&v["onResponseReceivedActions"]);
    c.de(&v["onResponseReceivedEndpoints"]);
    (c.videos, c.ignorados, c.marcador)
}

/// O pedido de mais um pedaço, como a página faz.
fn corpo_continuacao(marcador: &str, versao: &str) -> Value {
    json!({
        "context": {"client": {"clientName": "WEB", "clientVersion": versao, "hl": "en"}},
        "continuation": marcador,
    })
}

/// Lê a playlist `id` com as funções dadas (a página e os pedaços): a rede de verdade em [`ler`], páginas
/// gravadas nos testes. Para em `max` vídeos.
pub fn ler_com(
    id: &str,
    max: usize,
    pagina: &mut dyn FnMut(&str) -> Res<String>,
    pedaco: &mut dyn FnMut(&Value) -> Res<Value>,
) -> Res<Option<PlaylistYt>> {
    let html = pagina(id)?;
    let Some((mut p, mut marca, versao)) = da_pagina(&html) else {
        return Ok(None);
    };
    p.id = id.to_owned();
    let mut paginas = 0;
    while marca.is_some() {
        if p.videos.len() >= max {
            break;
        }
        if paginas >= MAX_PAGINAS {
            p.cortada = true;
            break;
        }
        let Some(m) = marca.take() else { break };
        paginas += 1;
        let v = pedaco(&corpo_continuacao(&m, &versao))?;
        let (mais, ign, prox) = da_continuacao(&v);
        if mais.is_empty() && ign == 0 {
            break;
        }
        p.videos.extend(mais);
        p.ignorados += ign;
        marca = prox;
    }
    if p.videos.len() > max {
        p.videos.truncate(max);
        p.cortada = true;
    } else if p.videos.len() == max && marca.is_some() {
        p.cortada = true;
    }
    Ok(Some(p))
}

/// Lê a playlist pela rede, até `max` vídeos. `Ok(None)`: o link não é de uma playlist do YouTube, ou a
/// página não é de uma playlist que dá para ver sem conta.
pub fn ler(link: &str, max: usize) -> Res<Option<PlaylistYt>> {
    let Some(id) = lista_do_link(link) else {
        return Ok(None);
    };
    let mut pagina = |id: &str| -> Res<String> {
        let r = http::get(
            "https://www.youtube.com/playlist",
            &[("list", id), ("hl", "en")],
            &[("Accept-Language", "en")],
        )?;
        if r.ok() { Ok(r.texto()) } else { Err(r.erro()) }
    };
    let mut pedaco = |corpo: &Value| -> Res<Value> {
        RITMO.esperar();
        http::post_json(
            "https://www.youtube.com/youtubei/v1/browse?prettyPrint=false",
            &[],
            corpo,
        )?
        .json_ok()
    };
    ler_com(&id, max.min(MAX_VIDEOS), &mut pagina, &mut pedaco)
}

/// A playlist não abriu: particular, apagada, ou de quem precisa entrar na conta.
pub fn erro_sem_lista() -> ErroRede {
    ErroRede::Formato(i18n::tr!("Não consegui ler esta playlist. Ela precisa ser pública ou não listada.").into())
}

// ------------------------------------------------------------------ o título

/// Quanto dá para confiar no artista e no título que saíram de um vídeo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certeza {
    /// Do YouTube Music (canal "Artista - Topic"): o nome e a duração são os da faixa.
    Faixa,
    /// Clipe com o artista no título ou de canal oficial: o nome serve; a duração tem introdução e final.
    Video,
    /// O artista é só um palpite pelo nome do canal.
    Incerta,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limpo {
    /// o artista principal e, depois, os convidados que estavam no título ("ft. X")
    pub artistas: Vec<String>,
    pub titulo: String,
    pub certeza: Certeza,
}

impl Limpo {
    pub fn artista(&self) -> String {
        self.artistas.join(", ")
    }
}

/// Palavras que só falam do vídeo, nunca da gravação.
const SUJEIRA: &[&str] = &[
    "official",
    "oficial",
    "officiel",
    "ufficiale",
    "offizielles",
    "video",
    "videos",
    "videoclip",
    "videoclipe",
    "clipe",
    "clip",
    "mv",
    "lyric",
    "lyrics",
    "lyrical",
    "letra",
    "letras",
    "legendado",
    "legendada",
    "legenda",
    "traducao",
    "traduzido",
    "subtitulado",
    "subtitulada",
    "subtitulos",
    "audio",
    "visualizer",
    "visualiser",
    "hd",
    "hq",
    "4k",
    "8k",
    "uhd",
    "1080p",
    "720p",
    "480p",
    "explicit",
    "premiere",
    "estreia",
    "estreno",
    "coded",
    "exclusive",
];
/// Só são sujeira junto de alguma acima ("Official Music Video", "Lyric Video em Português").
const SUJEIRA_JUNTO: &[&str] = &[
    "music",
    "musical",
    "musica",
    "the",
    "of",
    "a",
    "y",
    "e",
    "and",
    "en",
    "em",
    "de",
    "con",
    "com",
    "sub",
    "espanol",
    "english",
    "ingles",
    "portugues",
    "color",
    "colour",
    "dance",
    "vertical",
    "full",
    "new",
    "nuevo",
    "novo",
    "nova",
    "original",
    "version",
    "versao",
    "with",
    "pt",
    "br",
    "eng",
    "esp",
    "kor",
    "jpn",
    "rom",
    "han",
    "performance",
    "telugu",
    "hindi",
    "tamil",
    "punjabi",
    "korean",
    "japanese",
    "spanish",
    "portuguese",
];
/// Numa anotação de vídeo, estas dizem que o resto é crédito ("Video by Fulano", "Dir. Ciclano").
const CREDITO: &[&str] = &["by", "por", "dir", "directed", "shot", "prod"];

fn palavra(p: &str) -> String {
    p.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn suja(p: &str) -> bool {
    SUJEIRA.contains(&palavra(p).as_str())
}

/// O que sobra de uma anotação entre parênteses: `None` se era só sujeira; senão, o texto sem as palavras
/// de vídeo ("Live Video" → "Live").
fn sobra_da_nota(dentro: &str) -> Option<String> {
    let d = dentro.replace("M/V", "MV").replace("m/v", "mv");
    let ps: Vec<&str> = d
        .split(|c: char| c.is_whitespace() || c == '/')
        .filter(|p| !p.is_empty())
        .collect();
    let normas: Vec<String> = ps.iter().map(|p| palavra(p)).collect();
    if normas.first().is_some_and(|p| p == "prod") {
        return None;
    }
    let tem_sujeira = normas.iter().any(|n| SUJEIRA.contains(&n.as_str()));
    if tem_sujeira && normas.iter().any(|n| CREDITO.contains(&n.as_str())) {
        return None;
    }
    let fica: Vec<&str> = ps
        .iter()
        .zip(&normas)
        .filter(|(_, n)| {
            !n.is_empty() && !SUJEIRA.contains(&n.as_str()) && !(tem_sujeira && SUJEIRA_JUNTO.contains(&n.as_str()))
        })
        .map(|(p, _)| *p)
        .collect();
    let so_ano = fica.len() == 1 && fica[0].len() == 4 && fica[0].bytes().all(|b| b.is_ascii_digit());
    if fica.is_empty() || so_ano {
        return None;
    }
    Some(if tem_sujeira {
        fica.join(" ")
    } else {
        dentro.trim().to_owned()
    })
}

/// Espaços em ordem, sem caracteres invisíveis nem separador sobrando nas pontas.
fn junto(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'))
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",");
    s.trim_matches(|c: char| matches!(c, '-' | '–' | '—' | '|' | '/' | ':' | ',' | '~' | '•') || c.is_whitespace())
        .to_owned()
}

/// Tira as anotações de vídeo entre `()`, `[]`, `{}` e `【】`; as outras ficam ("(Ao Vivo)", "(feat. X)").
fn sem_notas_de_video(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    let mut it = t.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let fecha = match c {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            '【' => '】',
            _ => {
                s.push(c);
                continue;
            }
        };
        let resto = &t[i + c.len_utf8()..];
        let Some(j) = resto.find(fecha) else {
            s.push(c);
            continue;
        };
        if let Some(fica) = sobra_da_nota(&resto[..j]) {
            // 【Título】 é o jeito de pôr o nome da música em aspas
            let (a, f) = if c == '【' { ('「', '」') } else { (c, fecha) };
            s.push(a);
            s.push_str(&fica);
            s.push(f);
        }
        let fim = i + c.len_utf8() + j + fecha.len_utf8();
        while it.peek().is_some_and(|(k, _)| *k < fim) {
            it.next();
        }
    }
    junto(&s)
}

/// Tira do fim as palavras de vídeo soltas ("Música Official Video"). Se só sobrar sujeira, fica como veio.
fn sem_sujeira_no_fim(t: &str) -> String {
    let mut ps: Vec<&str> = t.split_whitespace().collect();
    let mut tirou = false;
    while ps.len() > 1 {
        let n = palavra(ps[ps.len() - 1]);
        // "Music" só sai junto ("Official Music Video")
        let lixo = SUJEIRA.contains(&n.as_str())
            || (tirou && ["music", "musical", "musica", "performance", "dance"].contains(&n.as_str()));
        if !lixo {
            break;
        }
        tirou = true;
        ps.pop();
    }
    let r = junto(&ps.join(" "));
    if r.split_whitespace().all(suja) { junto(t) } else { r }
}

/// Separa os convidados soltos no título: "Música ft. X, Y (Ao Vivo)" → ("Música (Ao Vivo)", ["X", "Y"]).
fn convidados(t: &str) -> (String, Vec<String>) {
    let corte = [" ft. ", " ft ", " feat. ", " feat ", " featuring ", " part. "]
        .iter()
        .filter_map(|m| achar_sem_caixa(t, m).map(|i| (i, m.len())))
        .min();
    let Some((i, n)) = corte.filter(|(i, _)| *i > 0) else {
        return (t.to_owned(), Vec::new());
    };
    let depois = &t[i + n..];
    // "ft. X (Live In Tokyo)": o parêntese é da música
    let (depois, nota) = match depois.find(['(', '[']) {
        Some(k) => (&depois[..k], depois[k..].trim()),
        None => (depois, ""),
    };
    let quem: Vec<String> = depois
        .split([',', '&'])
        .flat_map(|x| x.split(" e ").flat_map(|y| y.split(" and ")).collect::<Vec<_>>())
        .map(junto)
        .filter(|x| !x.is_empty())
        .collect();
    (junto(&format!("{} {nota}", &t[..i])), quem)
}

/// O nome do canal sem os enfeites, se é do YouTube Music ("Topic") e se é do próprio artista.
fn nome_do_canal(canal: &str) -> (String, bool, bool) {
    let c = canal.trim();
    if let Some(a) = c.strip_suffix(" - Topic").or_else(|| c.strip_suffix(" – Topic")) {
        return (a.trim().to_owned(), true, true);
    }
    if let Some(a) = c
        .strip_suffix("VEVO")
        .or_else(|| c.strip_suffix("Vevo"))
        .filter(|a| !a.is_empty())
    {
        // "TaylorSwiftVEVO" → "Taylor Swift"
        let mut s = String::new();
        let mut antes: Option<char> = None;
        for ch in a.chars() {
            if ch.is_uppercase() && antes.is_some_and(char::is_lowercase) {
                s.push(' ');
            }
            s.push(ch);
            antes = Some(ch);
        }
        return (junto(&s), false, true);
    }
    let baixo = c.to_lowercase();
    for sufixo in [
        " official channel",
        " canal oficial",
        " official",
        " oficial",
        " officiel",
        " ufficiale",
    ] {
        if baixo.ends_with(sufixo) && baixo.len() > sufixo.len() {
            return (junto(&c[..c.len() - sufixo.len()]), false, true);
        }
    }
    (c.to_owned(), false, false)
}

/// O título entre aspas: `Artista "Música"`, `Artista 'Música' MV`, `Artista「Música」`. Devolve o artista, a
/// música e onde as aspas abrem e fecham.
fn entre_aspas(t: &str) -> Option<(String, String, usize, usize)> {
    for (a, f) in [
        ('"', '"'),
        ('“', '”'),
        ('「', '」'),
        ('『', '』'),
        ('\'', '\''),
        ('‘', '’'),
    ] {
        let Some(i) = t.find(a) else { continue };
        let resto = &t[i + a.len_utf8()..];
        let Some(j) = resto.find(f) else { continue };
        let quem = junto(&t[..i]);
        let nome = junto(&resto[..j]);
        // um apóstrofo no meio de uma palavra não abre aspas ("Don't")
        let solta = i == 0 || t[..i].ends_with(' ') || matches!(a, '「' | '『' | '“');
        if !quem.is_empty() && !nome.is_empty() && solta {
            return Some((quem, nome, i, i + a.len_utf8() + j + f.len_utf8()));
        }
    }
    None
}

/// A música que veio entre aspas depois do separador ("'Música' Dance Practice" → "Música"); o que vem
/// depois só fica se for convidado ou anotação ("'Música' ft. X (Ao Vivo)").
fn sem_aspas(nome: &str) -> String {
    for (a, f) in [('"', '"'), ('“', '”'), ('\'', '\''), ('‘', '’'), ('「', '」')] {
        if let Some(r) = nome.strip_prefix(a)
            && let Some(j) = r.find(f)
            && j > 0
        {
            let dentro = junto(&r[..j]);
            let depois = r[j + f.len_utf8()..].trim();
            let b = depois.to_lowercase();
            let fica = ["ft", "feat", "(", "["].iter().any(|x| b.starts_with(x));
            return if fica {
                junto(&format!("{dentro} {depois}"))
            } else {
                dentro
            };
        }
    }
    nome.to_owned()
}

/// Tira os parênteses do nome do artista ("BTS (방탄소년단)" → "BTS").
fn artista_limpo(a: &str) -> String {
    let mut s = String::new();
    let mut fundo = 0;
    for c in a.chars() {
        match c {
            '(' | '[' | '【' => fundo += 1,
            ')' | ']' | '】' => fundo = (fundo - 1).max(0),
            _ if fundo == 0 => s.push(c),
            _ => {}
        }
    }
    let s = junto(&s);
    if s.is_empty() { junto(a) } else { s }
}

/// Corta o que vem depois de `|`, `#`, `@` e dos créditos soltos. "Música | Artista" vira "Artista - Música"
/// quando o lado de lá é o canal.
fn sem_rabo(t: &str, canal: &str) -> String {
    let corte = ['|', '｜', '‖']
        .iter()
        .filter_map(|c| t.find(*c).map(|i| (i, c.len_utf8())))
        .chain(
            [
                " // ",
                " #",
                " @",
                " dir. ",
                " dir by ",
                " directed by ",
                " shot by ",
                " prod. by ",
            ]
            .iter()
            .filter_map(|m| achar_sem_caixa(t, m).map(|i| (i, m.len()))),
        )
        .filter(|(i, _)| *i > 0)
        .min();
    let Some((i, n)) = corte else {
        return t.to_owned();
    };
    let resto = junto(&t[i + n..]);
    let antes = junto(&t[..i]);
    if dobrar(&resto) == dobrar(canal) && !antes.contains(" - ") {
        format!("{resto} - {antes}")
    } else {
        antes
    }
}

/// Artista, música e quanto confiar, a partir do título do vídeo e do canal.
pub fn limpar(titulo: &str, canal: &str, oficial: bool) -> Limpo {
    let (canal, topic, do_artista) = nome_do_canal(canal);
    let original = junto(titulo);
    if topic {
        // o YouTube Music já escreve o nome da faixa: " - Remastered" é dela
        let (t, mut quem) = convidados(&original);
        quem.insert(0, canal);
        return Limpo {
            artistas: quem,
            titulo: if t.is_empty() { original } else { t },
            certeza: Certeza::Faixa,
        };
    }
    let t = sem_sujeira_no_fim(&sem_rabo(&sem_notas_de_video(&original), &canal));
    let separado = [" - ", " – ", " — ", " ~ "]
        .iter()
        .filter_map(|s| t.find(s).map(|i| (i, s.len())))
        .min();
    let aspas = entre_aspas(&t);
    // 'Música - Remix' no fim, depois do artista: o separador é da música
    let aspas_no_fim = aspas
        .as_ref()
        .filter(|(_, _, i, f)| *f >= t.len() && separado.is_none_or(|(k, _)| k > *i));
    let c = dobrar(&canal);
    let (artista, nome, certeza) = match (separado, aspas_no_fim) {
        (_, Some((a, b, _, _))) => (a.clone(), b.clone(), Certeza::Video),
        (Some((i, n)), None) if i > 0 && i + n < t.len() => {
            let (a, b) = (junto(&t[..i]), junto(&t[i + n..]));
            let primeiro_b = b.split([',', '&']).next().map(dobrar).unwrap_or_default();
            // "Música - Artista": o lado de lá é o canal, o de cá não
            let invertido = !c.is_empty() && primeiro_b.starts_with(&c) && !dobrar(&a).contains(&c);
            if invertido {
                (b, a, Certeza::Video)
            } else {
                (a, sem_aspas(&b), Certeza::Video)
            }
        }
        _ => match aspas {
            Some((a, b, _, _)) => (a, b, Certeza::Video),
            None => {
                let certeza = if oficial || do_artista {
                    Certeza::Video
                } else {
                    Certeza::Incerta
                };
                (canal.clone(), t.clone(), certeza)
            }
        },
    };
    let (nome, mut quem) = convidados(&sem_sujeira_no_fim(&nome));
    let (artista, mais) = convidados(&artista_limpo(&artista));
    quem.splice(0..0, std::iter::once(artista).chain(mais));
    quem.retain(|x| !x.is_empty());
    let nome = sem_aspas(&nome);
    Limpo {
        artistas: if quem.is_empty() { vec![canal] } else { quem },
        titulo: if nome.is_empty() { original } else { nome },
        certeza,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn l(t: &str, c: &str) -> (String, String, Certeza) {
        let x = limpar(t, c, false);
        (x.artista(), x.titulo, x.certeza)
    }

    #[test]
    fn letras_que_mudam_de_tamanho_em_minusculas() {
        assert_eq!(
            convidados("İİİİ ft. 日本 (Ao Vivo)"),
            ("İİİİ (Ao Vivo)".to_owned(), vec!["日本".to_owned()])
        );
        assert_eq!(sem_rabo("İİİİ Prod. By 日本", "canal"), "İİİİ");
        // o caminho inteiro, com o canal também assim
        let _ = l("İİİİ - 日本 FT. İé | İ", "İİİ Official");
    }

    #[test]
    fn os_links_de_playlist() {
        for (link, id) in [
            ("https://www.youtube.com/playlist?list=PLabc_12-x", Some("PLabc_12-x")),
            (
                "https://music.youtube.com/playlist?list=OLAK5uy_abc&si=x",
                Some("OLAK5uy_abc"),
            ),
            ("https://m.youtube.com/watch?v=abc&list=PLzz&index=3", Some("PLzz")),
            ("youtube.com/playlist?list=PLsem", Some("PLsem")),
            ("https://www.youtube.com/watch?v=abc", None),
            ("https://www.youtube.com/watch?v=abc&list=RDabc", None),
            ("https://www.youtube.com/playlist?list=LL", None),
            ("https://www.youtube.com/playlist?list=WL", None),
            ("https://www.youtube.com/playlist?list=PL<script>", None),
            ("https://open.spotify.com/playlist/abc", None),
            ("https://exemplo.com/playlist?list=PLabc", None),
        ] {
            assert_eq!(lista_do_link(link).as_deref(), id, "{link}");
        }
    }

    /// Casos no formato dos títulos reais (conferidos numa playlist pública em 2026-12-22), com nomes
    /// inventados.
    #[test]
    fn titulos_de_video_viram_artista_e_musica() {
        use Certeza::*;
        let casos: &[(&str, &str, (&str, &str, Certeza))] = &[
            (
                "Banda Sol - Manhã (Official Video) [HD]",
                "Canal Qualquer",
                ("Banda Sol", "Manhã", Video),
            ),
            (
                "Banda Sol - Manhã (Official Music Video)",
                "Banda Sol",
                ("Banda Sol", "Manhã", Video),
            ),
            ("Banda Sol – Manhã [Lyric Video]", "x", ("Banda Sol", "Manhã", Video)),
            ("Banda Sol - Manhã ( Video Lyric )", "x", ("Banda Sol", "Manhã", Video)),
            ("Banda Sol - Manhã (Clipe Oficial)", "x", ("Banda Sol", "Manhã", Video)),
            (
                "Banda Sol - Manhã (Videoclipe Oficial) [4K]",
                "x",
                ("Banda Sol", "Manhã", Video),
            ),
            ("Banda Sol - Manhã (Áudio Oficial)", "x", ("Banda Sol", "Manhã", Video)),
            ("Banda Sol - Manhã (Visualizer)", "x", ("Banda Sol", "Manhã", Video)),
            ("Banda Sol - Manhã | Official Video", "x", ("Banda Sol", "Manhã", Video)),
            ("Banda Sol - Manhã Official Video", "x", ("Banda Sol", "Manhã", Video)),
            ("Banda Sol - Manhã (Letra/Lyrics)", "x", ("Banda Sol", "Manhã", Video)),
            (
                "Banda Sol - Manhã (Lyric Video) (2019)",
                "x",
                ("Banda Sol", "Manhã", Video),
            ),
            ("Banda Sol - Manhã (prod. Fulano)", "x", ("Banda Sol", "Manhã", Video)),
            ("【MV】Banda Sol - Manhã", "x", ("Banda Sol", "Manhã", Video)),
            // a versão é da gravação: fica
            (
                "Banda Sol - Manhã (Live Video)",
                "x",
                ("Banda Sol", "Manhã (Live)", Video),
            ),
            (
                "Banda Sol - Manhã (Ao Vivo)",
                "x",
                ("Banda Sol", "Manhã (Ao Vivo)", Video),
            ),
            (
                "Banda Sol - Manhã (Acoustic Version)",
                "x",
                ("Banda Sol", "Manhã (Acoustic Version)", Video),
            ),
            (
                "Banda Sol - Manhã [Remix] (Official Audio)",
                "x",
                ("Banda Sol", "Manhã [Remix]", Video),
            ),
            (
                "Banda Sol - Manhã (feat. Lua) [Official Video]",
                "x",
                ("Banda Sol", "Manhã (feat. Lua)", Video),
            ),
            (
                "Banda Sol - Manhã (The Chosen Performance)",
                "x",
                ("Banda Sol", "Manhã (The Chosen Performance)", Video),
            ),
            // convidados soltos viram artistas
            (
                "Banda Sol - Manhã (Performance Video) ft. Lua, Estrela",
                "Banda Sol",
                ("Banda Sol, Lua, Estrela", "Manhã", Video),
            ),
            ("Banda Sol ft. Lua - Manhã", "x", ("Banda Sol, Lua", "Manhã", Video)),
            (
                "Banda - 'Manhã' ft. Lua (Live In Tokyo)",
                "Banda",
                ("Banda, Lua", "Manhã (Live In Tokyo)", Video),
            ),
            // o artista depois: o canal diz quem é
            (
                "Manhã (Video Oficial) - Banda Sol, Lua",
                "Banda Sol",
                ("Banda Sol, Lua", "Manhã", Video),
            ),
            ("Manhã | Banda Sol", "Banda Sol", ("Banda Sol", "Manhã", Video)),
            // aspas
            (
                "Banda Sol \"Manhã\" (Official Video)",
                "x",
                ("Banda Sol", "Manhã", Video),
            ),
            ("Banda Sol - \"Manhã\"", "x", ("Banda Sol", "Manhã", Video)),
            ("BANDA (밴드) 'Manhã' Official MV", "x", ("BANDA", "Manhã", Video)),
            ("Banda「Manhã」Music Video", "x", ("Banda", "Manhã", Video)),
            (
                "Banda Sol - 'MANHÃ' DANCE PERFORMANCE (DEBUT)",
                "x",
                ("Banda Sol", "MANHÃ", Video),
            ),
            (
                "Cantor (Nome Coreano), Outra ‘Manhã - Outra Remix’ Official Performance Video",
                "x",
                ("Cantor, Outra", "Manhã - Outra Remix", Video),
            ),
            (
                "歌手 SINGER (feat. 某人) 【星 Star】Official MV",
                "歌手 Singer",
                ("歌手 SINGER", "星 Star", Video),
            ),
            // créditos, hashtags, "|" colado e caracteres invisíveis
            (
                "Banda Sol - Manhã (Exclusive Music Video) II Dir. Fulano",
                "x",
                ("Banda Sol", "Manhã II", Video),
            ),
            (
                "Banda Sol - Manhã (Prod. by Fulano) [Video by Ciclano] #Tag #Outra",
                "x",
                ("Banda Sol", "Manhã", Video),
            ),
            (
                "Manhã Lyrical Video |Filme |Ator| Atriz",
                "Selo Grande",
                ("Selo Grande", "Manhã", Incerta),
            ),
            (
                "Banda ❌ Lua - Manhã (Video Oficial) \u{200b}\u{2060}",
                "x",
                ("Banda ❌ Lua", "Manhã", Video),
            ),
            // só o nome da música: o canal é o artista se for oficial
            ("Manhã (Official Video)", "BandaSolVEVO", ("Banda Sol", "Manhã", Video)),
            ("Manhã", "Banda Sol Oficial", ("Banda Sol", "Manhã", Video)),
            (
                "Manhã",
                "Canal de Letras 123",
                ("Canal de Letras 123", "Manhã", Incerta),
            ),
            ("Don't Stop (Lyrics)", "Fã Clube", ("Fã Clube", "Don't Stop", Incerta)),
            // YouTube Music: o título é o da faixa, inteiro
            (
                "Manhã - Remastered 2011",
                "Banda Sol - Topic",
                ("Banda Sol", "Manhã - Remastered 2011", Faixa),
            ),
            (
                "Manhã (Ao Vivo)",
                "Banda Sol - Topic",
                ("Banda Sol", "Manhã (Ao Vivo)", Faixa),
            ),
            // o que não dá para limpar fica como veio
            ("Official Video", "Banda Sol", ("Banda Sol", "Official Video", Incerta)),
            (
                "Video Killed the Radio Star",
                "x",
                ("x", "Video Killed the Radio Star", Incerta),
            ),
        ];
        for (t, c, (a, n, k)) in casos {
            assert_eq!(l(t, c), ((*a).to_owned(), (*n).to_owned(), *k), "{t} | {c}");
        }
        // o selo de canal oficial do artista também vale
        let x = limpar("Manhã", "Banda Sol", true);
        assert_eq!((x.artista().as_str(), x.certeza), ("Banda Sol", Certeza::Video));
    }

    const PAGINA: &str = include_str!("../testes/youtube_pagina.html");
    const PEDACO: &str = include_str!("../testes/youtube_pedaco.json");
    const ANTIGA: &str = include_str!("../testes/youtube_antiga.html");

    #[test]
    fn a_pagina_gravada_vira_a_lista() {
        let (p, marca, versao) = da_pagina(PAGINA).unwrap();
        assert_eq!(p.titulo, "Domingo de Sol");
        assert_eq!(versao, "2.20261221.00.00");
        assert_eq!(marca.as_deref(), Some("MARCA-1"));
        let ids: Vec<&str> = p.videos.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["vid00000001", "vid00000002", "vid00000003"]);
        let v = &p.videos[0];
        assert_eq!((v.canal.as_str(), v.oficial, v.duracao_s), ("Banda Sol", true, 235));
        assert_eq!(p.videos[2].duracao_s, 3723);
        // o apagado não diz quem era, e a barra do lado não entra
        assert_eq!(p.ignorados, 1);
        let (mais, ign, prox) = da_continuacao(&serde_json::from_str(PEDACO).unwrap());
        assert_eq!((mais.len(), ign, prox), (2, 0, None));
        assert_eq!(mais[1].canal, "Lua - Topic");
        // o formato antigo
        let (p, marca, _) = da_pagina(ANTIGA).unwrap();
        assert_eq!(p.titulo, "Antiga");
        assert_eq!(marca.as_deref(), Some("MARCA-ANTIGA"));
        assert_eq!(
            p.videos,
            [VideoYt {
                id: "vidantigo01".into(),
                titulo: "Banda Sol - Noite (Official Video)".into(),
                canal: "BandaSolVEVO".into(),
                oficial: false,
                duracao_s: 201,
            }]
        );
        assert_eq!(p.ignorados, 1);
        assert!(da_pagina("<html>nada</html>").is_none());
    }

    #[test]
    fn o_marcador_das_playlists_relacionadas_nao_vale() {
        let v = json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {"continuationItems": [
            {"itemSectionRenderer": {"contents": [
                {"lockupViewModel": {"contentId": "PLoutra", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST"}},
                {"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "RELACIONADAS"}}}}
            ]}}
        ]}}]});
        assert_eq!(da_continuacao(&v), (Vec::new(), 0, None));
    }

    #[test]
    fn le_os_pedacos_ate_o_fim_ou_o_teto() {
        let mut pedidos = Vec::new();
        let mut pagina = |id: &str| -> Res<String> {
            assert_eq!(id, "PLsol");
            Ok(PAGINA.to_owned())
        };
        let mut pedaco = |c: &Value| -> Res<Value> {
            pedidos.push(c["continuation"].as_str().unwrap_or_default().to_owned());
            assert_eq!(c["context"]["client"]["clientVersion"], "2.20261221.00.00");
            Ok(serde_json::from_str(PEDACO).unwrap())
        };
        let p = ler_com("PLsol", 100, &mut pagina, &mut pedaco).unwrap().unwrap();
        assert_eq!((p.id.as_str(), p.videos.len(), p.cortada), ("PLsol", 5, false));
        assert_eq!(pedidos, ["MARCA-1"]);
        // com teto: não pede o resto e diz que cortou
        let mut nada = |_: &Value| -> Res<Value> { panic!("não devia pedir mais") };
        let p = ler_com("PLsol", 2, &mut pagina, &mut nada).unwrap().unwrap();
        assert_eq!((p.videos.len(), p.cortada), (2, true));
        let p = ler_com("PLsol", 3, &mut pagina, &mut nada).unwrap().unwrap();
        assert_eq!((p.videos.len(), p.cortada), (3, true));
        // a página de outra coisa
        let mut outra = |_: &str| -> Res<String> { Ok("<html></html>".into()) };
        assert!(ler_com("PLx", 10, &mut outra, &mut nada).unwrap().is_none());
    }

    #[test]
    fn segundos_do_selo() {
        assert_eq!(segundos("3:55"), Some(235));
        assert_eq!(segundos("1:02:03"), Some(3723));
        assert_eq!(segundos("LIVE"), None);
        assert_eq!(segundos("55"), None);
        assert_eq!(segundos("1:2:3:"), None);
    }

    /// Na rede de verdade (fora da CI): `cargo test -p core-meta youtube_na_rede -- --ignored`.
    #[test]
    #[ignore = "usa a internet: página de verdade"]
    fn youtube_na_rede() {
        let p = ler(
            "https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI",
            150,
        )
        .unwrap()
        .unwrap();
        assert!(
            !p.titulo.is_empty() && p.videos.len() > 100,
            "{:?}",
            (p.titulo, p.videos.len())
        );
        assert!(p.videos.iter().all(|v| !v.id.is_empty() && !v.canal.is_empty()));
    }
}
