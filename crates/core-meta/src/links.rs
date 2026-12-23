//! Que música é a de um link, e em que links uma música está. Só fontes abertas a isso: o MusicBrainz, a
//! consulta pública do iTunes e o oEmbed que o próprio site publica para quem mostra um link dele.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo, s};
use crate::musicbrainz;
use crate::wikidata::codificar;
use crate::youtube;

/// O iTunes pede no máximo umas 20 consultas por minuto.
static RITMO: Ritmo = Ritmo::novo(Duration::from_secs(3));

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DoLink {
    pub artista: String,
    pub titulo: String,
}

impl DoLink {
    /// O que procurar com isto.
    pub fn consulta(&self) -> String {
        format!("{} {}", self.artista, self.titulo).trim().to_owned()
    }

    /// Sem o artista, muita música tem o mesmo nome.
    pub fn incerto(&self) -> bool {
        self.artista.is_empty()
    }
}

/// (site, pedaços do caminho, perguntas do endereço)
type Partes<'a> = (String, Vec<&'a str>, Vec<(&'a str, &'a str)>);

fn partes(link: &str) -> Option<Partes<'_>> {
    let resto = link.trim().split_once("://")?.1;
    let resto = resto.split('#').next()?;
    let (caminho, q) = resto.split_once('?').unwrap_or((resto, ""));
    let mut p = caminho.split('/').filter(|x| !x.is_empty());
    let site = p.next()?.trim_start_matches("www.").to_lowercase();
    let q = q.split('&').filter_map(|x| x.split_once('=')).collect();
    Some((site, p.collect(), q))
}

fn valor<'a>(q: &[(&str, &'a str)], k: &str) -> Option<&'a str> {
    q.iter().find(|(c, v)| *c == k && !v.is_empty()).map(|(_, v)| *v)
}

/// O link sem o que só serve para seguir a pessoa (`?si=`, `utm_…`) e na forma que os catálogos guardam.
pub fn limpar(link: &str) -> String {
    let Some((site, p, q)) = partes(link) else {
        return link.trim().to_owned();
    };
    match site.as_str() {
        "youtu.be" if !p.is_empty() => format!("https://www.youtube.com/watch?v={}", p[0]),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            if let Some(v) = valor(&q, "v") {
                format!("https://www.youtube.com/watch?v={v}")
            } else if let Some(l) = valor(&q, "list") {
                format!("https://www.youtube.com/playlist?list={l}")
            } else {
                format!("https://www.youtube.com/{}", p.join("/"))
            }
        }
        "open.spotify.com" => {
            let p: Vec<&str> = p.into_iter().filter(|x| !x.starts_with("intl-")).collect();
            format!("https://open.spotify.com/{}", p.join("/"))
        }
        "music.apple.com" => match valor(&q, "i") {
            Some(i) => format!("https://music.apple.com/{}?i={i}", p.join("/")),
            None => format!("https://music.apple.com/{}", p.join("/")),
        },
        _ => format!("https://{site}/{}", p.join("/")),
    }
}

/// O link é de uma faixa (e não de um álbum)?
pub fn e_de_faixa(link: &str) -> bool {
    let Some((site, p, q)) = partes(link) else { return false };
    match site.as_str() {
        "youtu.be" => true,
        "youtube.com" | "m.youtube.com" | "music.youtube.com" => valor(&q, "v").is_some(),
        "music.apple.com" => valor(&q, "i").is_some() || p.contains(&"song"),
        // soundcloud.com/artista/faixa; listas são artista/sets/nome
        "soundcloud.com" => p.len() == 2,
        _ => {
            // um arquivo de música, ou a página de uma
            let arquivo = p.last().is_some_and(|x| {
                let x = x.to_ascii_lowercase();
                [".flac", ".mp3", ".m4a", ".ogg", ".opus", ".wav", ".aiff"]
                    .iter()
                    .any(|e| x.ends_with(e))
            });
            arquivo || p.iter().any(|x| matches!(*x, "track" | "song" | "recording"))
        }
    }
}

fn nome_e_artista(v: &Value) -> DoLink {
    DoLink {
        artista: musicbrainz::creditos(v),
        titulo: s(v, "title"),
    }
}

/// Quem é o link, pelo que o MusicBrainz sabe.
fn pelo_musicbrainz(link: &str) -> Res<Option<DoLink>> {
    // o próprio MusicBrainz
    if let Some((site, p, _)) = partes(link)
        && site.ends_with("musicbrainz.org")
        && p.len() >= 2
    {
        let v = match p[0] {
            "recording" => musicbrainz::gravacao_bruta(p[1], "artist-credits")?,
            "release" => musicbrainz::lancamento_bruto(p[1], "artist-credits")?,
            "release-group" => musicbrainz::grupo_bruto(p[1], "artist-credits")?,
            _ => None,
        };
        return Ok(v.map(|v| nome_e_artista(&v)));
    }
    let Some(v) = musicbrainz::pelo_link(link)? else {
        return Ok(None);
    };
    for r in v["relations"].as_array().into_iter().flatten() {
        let id = |k: &str| r[k]["id"].as_str();
        let achou = if let Some(i) = id("recording") {
            musicbrainz::gravacao_bruta(i, "artist-credits")?
        } else if let Some(i) = id("release") {
            musicbrainz::lancamento_bruto(i, "artist-credits")?
        } else if let Some(i) = id("release_group") {
            musicbrainz::grupo_bruto(i, "artist-credits")?
        } else {
            None
        };
        if let Some(a) = achou {
            return Ok(Some(nome_e_artista(&a)));
        }
    }
    Ok(None)
}

fn do_itunes(v: &Value) -> Option<DoLink> {
    let r = v["results"].as_array()?.first()?;
    let titulo = [s(r, "trackName"), s(r, "collectionName")]
        .into_iter()
        .find(|t| !t.is_empty())?;
    Some(DoLink {
        artista: s(r, "artistName"),
        titulo,
    })
}

/// "Artista - Título (Official Video)" → as duas partes, sem o que não é da música.
fn do_titulo(titulo: &str, autor: &str) -> DoLink {
    let mut t = titulo.to_owned();
    // "Título by Artista" (SoundCloud)
    if let Some(x) = t.strip_suffix(&format!(" by {autor}"))
        && !autor.is_empty()
    {
        t = x.to_owned();
    }
    let l = youtube::limpar(&t, autor, false);
    DoLink {
        artista: l.artista(),
        titulo: l.titulo,
    }
}

fn pelo_oembed(link: &str) -> Res<Option<DoLink>> {
    let Some((site, _, _)) = partes(link) else {
        return Ok(None);
    };
    let base = match site.as_str() {
        "youtube.com" => "https://www.youtube.com/oembed",
        "soundcloud.com" => "https://soundcloud.com/oembed",
        "open.spotify.com" => "https://open.spotify.com/oembed",
        _ => return Ok(None),
    };
    let r = http::get(base, &[("url", link), ("format", "json")], &[])?;
    if !r.ok() {
        return Ok(None);
    }
    let v = r.json()?;
    let titulo = s(&v, "title");
    Ok((!titulo.is_empty()).then(|| {
        if site == "open.spotify.com" {
            // ele só conta o nome
            DoLink {
                artista: String::new(),
                titulo,
            }
        } else {
            do_titulo(&titulo, &s(&v, "author_name"))
        }
    }))
}

/// Que música (ou álbum) é a deste link. `Ok(None)`: ninguém soube dizer.
pub fn identificar(link: &str) -> Res<Option<DoLink>> {
    let link = limpar(link);
    let mut falha = None;
    match pelo_musicbrainz(&link) {
        Ok(Some(d)) if !d.titulo.is_empty() => return Ok(Some(d)),
        Ok(_) => {}
        Err(e) => falha = Some(e),
    }
    if let Some((site, p, q)) = partes(&link)
        && site == "music.apple.com"
    {
        let id = valor(&q, "i").or_else(|| p.last().copied()).unwrap_or_default();
        if id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty() {
            RITMO.esperar();
            let v = http::get("https://itunes.apple.com/lookup", &[("id", id)], &[])?.json_ok()?;
            return Ok(do_itunes(&v));
        }
    }
    match pelo_oembed(&link)? {
        Some(d) => Ok(Some(d)),
        None => falha.map_or(Ok(None), Err),
    }
}

/// Uma faixa de um álbum ou de uma playlist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FaixaDoLink {
    pub artista: String,
    pub titulo: String,
    /// posição na lista, a partir de 1
    pub numero: u32,
    /// o link da faixa, quando o site dá um (um plugin de links só aceita faixa por faixa)
    pub link: Option<String>,
}

impl FaixaDoLink {
    /// O que pedir: o link da faixa, se houver; senão, as palavras.
    pub fn consulta(&self) -> String {
        self.link
            .clone()
            .unwrap_or_else(|| format!("{} {}", self.artista, self.titulo).trim().to_owned())
    }
}

/// O que há num link de álbum ou de playlist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListaDoLink {
    /// vazio numa playlist (quem a fez não é o artista)
    pub artista: String,
    pub titulo: String,
    pub playlist: bool,
    pub faixas: Vec<FaixaDoLink>,
}

impl ListaDoLink {
    pub fn consulta(&self) -> String {
        format!("{} {}", self.artista, self.titulo).trim().to_owned()
    }
}

/// Teto de faixas de uma lista (uma playlist enorme não vira mil pedidos de uma vez).
pub const MAX_FAIXAS_LISTA: usize = 100;

/// A página que o Spotify publica para quem incorpora um álbum ou uma playlist (a mesma que um blog mostra): o
/// nome, o artista e as faixas com o link de cada uma, num JSON dentro do HTML. Nenhuma chave, nenhuma conta.
pub fn do_embed_spotify(html: &str) -> Option<ListaDoLink> {
    let marca = "<script id=\"__NEXT_DATA__\" type=\"application/json\">";
    let ini = html.find(marca)? + marca.len();
    let fim = ini + html[ini..].find("</script>")?;
    let v: Value = serde_json::from_str(&html[ini..fim]).ok()?;
    let e = v.pointer("/props/pageProps/state/data/entity")?;
    let playlist = s(e, "type") == "playlist";
    let titulo = [s(e, "name"), s(e, "title")].into_iter().find(|t| !t.is_empty())?;
    let artista = if playlist { String::new() } else { s(e, "subtitle") };
    let faixas: Vec<FaixaDoLink> = e["trackList"]
        .as_array()?
        .iter()
        .filter(|t| t.get("entityType").and_then(Value::as_str).is_none_or(|x| x == "track"))
        .filter_map(|t| {
            let titulo = s(t, "title");
            let id = s(t, "uri").strip_prefix("spotify:track:")?.to_owned();
            (!titulo.is_empty()).then(|| FaixaDoLink {
                artista: s(t, "subtitle"),
                titulo,
                numero: 0,
                link: Some(format!("https://open.spotify.com/track/{id}")),
            })
        })
        .take(MAX_FAIXAS_LISTA)
        .enumerate()
        .map(|(i, f)| FaixaDoLink {
            numero: i as u32 + 1,
            ..f
        })
        .collect();
    (!faixas.is_empty()).then_some(ListaDoLink {
        artista,
        titulo,
        playlist,
        faixas,
    })
}

/// As faixas de um álbum pela consulta pública do iTunes (`entity=song`).
fn do_itunes_lista(v: &Value) -> Option<ListaDoLink> {
    let r = v["results"].as_array()?;
    let album = r.iter().find(|x| s(x, "wrapperType") == "collection")?;
    let mut faixas: Vec<FaixaDoLink> = r
        .iter()
        .filter(|x| s(x, "wrapperType") == "track" && !s(x, "trackName").is_empty())
        .map(|x| FaixaDoLink {
            artista: s(x, "artistName"),
            titulo: s(x, "trackName"),
            numero: x["trackNumber"].as_u64().unwrap_or(0) as u32,
            link: Some(s(x, "trackViewUrl")).filter(|l| l.starts_with("https://")),
        })
        .take(MAX_FAIXAS_LISTA)
        .collect();
    faixas.sort_by_key(|f| f.numero);
    (!faixas.is_empty()).then(|| ListaDoLink {
        artista: s(album, "artistName"),
        titulo: s(album, "collectionName"),
        playlist: false,
        faixas,
    })
}

/// As faixas de um lançamento do MusicBrainz (`inc=recordings+artist-credits`), na ordem dos discos.
pub fn do_lancamento_mb(v: &Value) -> Option<ListaDoLink> {
    let artista = musicbrainz::creditos(v);
    let mut faixas = Vec::new();
    for m in v["media"].as_array().into_iter().flatten() {
        for t in m["tracks"].as_array().into_iter().flatten() {
            let titulo = s(t, "title");
            if titulo.is_empty() || faixas.len() >= MAX_FAIXAS_LISTA {
                continue;
            }
            let quem = musicbrainz::creditos(t);
            faixas.push(FaixaDoLink {
                artista: if quem.is_empty() { artista.clone() } else { quem },
                titulo,
                numero: faixas.len() as u32 + 1,
                link: None,
            });
        }
    }
    (!faixas.is_empty()).then(|| ListaDoLink {
        artista,
        titulo: s(v, "title"),
        playlist: false,
        faixas,
    })
}

/// A playlist do YouTube como lista de faixas: artista e música tirados do título de cada vídeo. Cada faixa é
/// pedida pelas palavras (o app não baixa áudio do YouTube).
pub fn do_youtube(p: &youtube::PlaylistYt) -> ListaDoLink {
    ListaDoLink {
        artista: String::new(),
        titulo: p.titulo.clone(),
        playlist: true,
        faixas: p
            .videos
            .iter()
            .take(MAX_FAIXAS_LISTA)
            .enumerate()
            .map(|(i, v)| {
                let l = youtube::limpar(&v.titulo, &v.canal, v.oficial);
                FaixaDoLink {
                    artista: l.artista(),
                    titulo: l.titulo,
                    numero: i as u32 + 1,
                    link: None,
                }
            })
            .collect(),
    }
}

/// Quantas faixas a página de incorporar do Spotify mostra de uma playlist, no máximo.
pub const MAX_EMBED_SPOTIFY: usize = 50;

/// A lista de um link de playlist e, se ela pode ter mais do que veio, até quantas vieram (o teto: 50 do
/// Spotify pela página de incorporar, [`MAX_FAIXAS_LISTA`] do YouTube). `Ok(None)`: não é uma playlist que
/// o app sabe ler pelo link.
pub fn ver_playlist(link: &str) -> Res<Option<(ListaDoLink, Option<usize>)>> {
    let link = limpar(link);
    if youtube::e_playlist(&link) && !e_de_faixa(&link) {
        let Some(p) = youtube::ler(&link, MAX_FAIXAS_LISTA + 1)? else {
            return Err(youtube::erro_sem_lista());
        };
        if p.videos.is_empty() {
            return Err(youtube::erro_sem_lista());
        }
        let mais = (p.videos.len() > MAX_FAIXAS_LISTA || p.cortada).then_some(MAX_FAIXAS_LISTA);
        return Ok(Some((do_youtube(&p), mais)));
    }
    if !e_playlist_do_spotify(&link) {
        return Ok(None);
    }
    Ok(faixas(&link)?.filter(|l| l.playlist).map(|l| {
        let teto = teto_spotify(&l);
        (l, teto)
    }))
}

/// A página de incorporar trouxe o máximo que ela mostra: a playlist pode ter mais.
pub fn teto_spotify(l: &ListaDoLink) -> Option<usize> {
    (l.playlist && l.faixas.len() >= MAX_EMBED_SPOTIFY).then_some(MAX_EMBED_SPOTIFY)
}

/// `open.spotify.com/playlist/…`
pub fn e_playlist_do_spotify(link: &str) -> bool {
    partes(&limpar(link)).is_some_and(|(site, p, _)| site == "open.spotify.com" && p.first() == Some(&"playlist"))
}

/// Uma playlist que o app sabe ler pelo link (do Spotify ou do YouTube)? O link de um vídeo aberto dentro de
/// uma playlist (`watch?v=…&list=…`) é da música, como sempre foi.
pub fn e_playlist_legivel(link: &str) -> bool {
    let link = limpar(link);
    e_playlist_do_spotify(&link) || (youtube::e_playlist(&link) && !e_de_faixa(&link))
}

/// As faixas de um link de álbum ou de playlist. `Ok(None)`: é de uma faixa só, ou ninguém soube dizer; aí vale
/// o pedido de álbum pelas palavras, como sempre.
pub fn faixas(link: &str) -> Res<Option<ListaDoLink>> {
    let link = limpar(link);
    if e_de_faixa(&link) {
        return Ok(None);
    }
    let Some((site, p, _)) = partes(&link) else {
        return Ok(None);
    };
    match (site.as_str(), p.as_slice()) {
        ("open.spotify.com", [tipo @ ("album" | "playlist"), id, ..])
            if id.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            let r = http::get(&format!("https://open.spotify.com/embed/{tipo}/{id}"), &[], &[])?;
            if r.ok()
                && let Some(l) = do_embed_spotify(&r.texto())
            {
                return Ok(Some(l));
            }
        }
        _ if youtube::e_playlist(&link) => {
            return match youtube::ler(&link, MAX_FAIXAS_LISTA)? {
                Some(p) if !p.videos.is_empty() => Ok(Some(do_youtube(&p))),
                _ => Err(youtube::erro_sem_lista()),
            };
        }
        ("music.apple.com", [.., "album", _, id]) if id.bytes().all(|b| b.is_ascii_digit()) => {
            RITMO.esperar();
            let v = http::get(
                "https://itunes.apple.com/lookup",
                &[("id", id), ("entity", "song")],
                &[],
            )?
            .json_ok()?;
            if let Some(l) = do_itunes_lista(&v) {
                return Ok(Some(l));
            }
        }
        _ => {}
    }
    // o MusicBrainz guarda o link de muitos álbuns
    let Some(v) = musicbrainz::pelo_link(&link)? else {
        return Ok(None);
    };
    for r in v["relations"].as_array().into_iter().flatten() {
        if let Some(id) = r["release"]["id"].as_str()
            && let Some(rel) = musicbrainz::lancamento_bruto(id, "recordings+artist-credits")?
            && let Some(l) = do_lancamento_mb(&rel)
        {
            return Ok(Some(l));
        }
    }
    Ok(None)
}

/// Os links de uma entidade do MusicBrainz (as relações de endereço).
fn links_de(v: &Value) -> Vec<String> {
    v["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["url"]["resource"].as_str())
        .filter(|l| l.starts_with("https://"))
        .map(str::to_owned)
        .collect()
}

/// Onde está a música (ou o álbum) destas palavras, pelos links que o MusicBrainz guarda. `serve` confere se o
/// que ele achou é mesmo o que se pediu.
pub fn onde_esta(consulta: &str, faixa: bool, serve: impl Fn(&str) -> bool) -> Res<Vec<String>> {
    let (tipo, lista) = if faixa {
        ("recording", "recordings")
    } else {
        ("release", "releases")
    };
    let v = musicbrainz::procurar(tipo, consulta, 5)?;
    let mut links = Vec::new();
    let certos = v[lista]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| serve(&nome_e_artista(r).consulta()))
        .take(3);
    for r in certos {
        let id = s(r, "id");
        let v = if faixa {
            musicbrainz::gravacao_bruta(&id, "url-rels")?
        } else {
            musicbrainz::lancamento_bruto(&id, "url-rels")?
        };
        links.extend(v.as_ref().map(links_de).unwrap_or_default());
        if !links.is_empty() {
            break;
        }
    }
    Ok(links)
}

/// Põe as palavras num endereço de busca (`…?q={query}`).
pub fn com_consulta(modelo: &str, consulta: &str) -> String {
    modelo.replace("{query}", &codificar(consulta))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_link_fica_como_os_catalogos_guardam() {
        for (de, para) in [
            (
                "https://open.spotify.com/intl-pt/track/abc?si=1&utm_source=x",
                "https://open.spotify.com/track/abc",
            ),
            ("https://youtu.be/abc?t=3", "https://www.youtube.com/watch?v=abc"),
            (
                "https://music.youtube.com/watch?v=abc&feature=share",
                "https://www.youtube.com/watch?v=abc",
            ),
            (
                "https://music.apple.com/br/album/x/12?i=34&l=pt",
                "https://music.apple.com/br/album/x/12?i=34",
            ),
            (
                "http://a.bandcamp.com/album/b?from=x#c",
                "https://a.bandcamp.com/album/b",
            ),
        ] {
            assert_eq!(limpar(de), para);
        }
    }

    #[test]
    fn faixa_ou_album() {
        for (l, f) in [
            ("https://open.spotify.com/track/a", true),
            ("https://open.spotify.com/album/a", false),
            ("https://music.apple.com/br/album/x/12?i=34", true),
            ("https://music.apple.com/br/album/x/12", false),
            ("https://soundcloud.com/a/b", true),
            ("https://soundcloud.com/a/sets/b", false),
            ("https://youtu.be/a", true),
        ] {
            assert_eq!(e_de_faixa(l), f, "{l}");
        }
    }

    #[test]
    fn o_titulo_do_video_vira_artista_e_musica() {
        let d = |t: &str, a: &str| {
            let d = do_titulo(t, a);
            (d.artista, d.titulo)
        };
        assert_eq!(
            d("Banda - Sol (Official Video) [HD]", "Canal"),
            ("Banda".into(), "Sol".into())
        );
        assert_eq!(
            d("Sol (Ao Vivo)", "Banda - Topic"),
            ("Banda".into(), "Sol (Ao Vivo)".into())
        );
        assert_eq!(d("Sol by Banda", "Banda"), ("Banda".into(), "Sol".into()));
    }

    #[test]
    fn os_links_das_relacoes() {
        let v = serde_json::json!({"relations": [
            {"url": {"resource": "https://a.bandcamp.com/album/b"}}, {"artist": {}}, {"url": {"resource": "http://velho.example"}}
        ]});
        assert_eq!(links_de(&v), ["https://a.bandcamp.com/album/b"]);
        assert_eq!(
            com_consulta("https://r.example/?q={query}", "a & b"),
            "https://r.example/?q=a%20%26%20b"
        );
    }

    #[test]
    fn a_pagina_de_incorporar_vira_a_lista_de_faixas() {
        // o formato da página (conferido em 2026-12-22), com dados inventados
        let json = serde_json::json!({"props": {"pageProps": {"state": {"data": {"entity": {
        "type": "album", "name": "Sol e Chuva", "title": "Sol e Chuva", "subtitle": "Banda Sol",
        "trackList": [
            {"uri": "spotify:track:aaa111", "title": "Manhã", "subtitle": "Banda Sol", "entityType": "track"},
            {"uri": "spotify:track:bbb222", "title": "Noite", "subtitle": "Banda Sol, Convidada", "entityType": "track"},
            {"uri": "spotify:episode:ccc", "title": "Conversa", "subtitle": "x", "entityType": "episode"},
            {"uri": "spotify:track:ddd", "title": "", "subtitle": "x"}
        ]}}}}}});
        let html = format!("<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{json}</script></html>");
        let l = do_embed_spotify(&html).unwrap();
        assert_eq!(
            (l.artista.as_str(), l.titulo.as_str(), l.playlist),
            ("Banda Sol", "Sol e Chuva", false)
        );
        assert_eq!(l.faixas.len(), 2);
        assert_eq!(l.faixas[1].numero, 2);
        assert_eq!(l.faixas[1].consulta(), "https://open.spotify.com/track/bbb222");
        assert_eq!(l.consulta(), "Banda Sol Sol e Chuva");
        // numa playlist, o subtítulo é quem a fez, não o artista
        let pl = html.replace("\"type\":\"album\"", "\"type\":\"playlist\"");
        let l = do_embed_spotify(&pl).unwrap();
        assert!(l.playlist && l.artista.is_empty());
        assert!(do_embed_spotify("<html>sem nada</html>").is_none());
    }

    #[test]
    fn o_lancamento_do_musicbrainz_e_o_do_itunes_viram_faixas() {
        let v = serde_json::json!({"title": "Sol e Chuva", "artist-credit": [{"name": "Banda Sol", "joinphrase": ""}],
            "media": [{"tracks": [{"title": "Manhã"}, {"title": "Noite", "artist-credit": [{"name": "Outra", "joinphrase": ""}]}]},
                      {"tracks": [{"title": "Bônus"}]}]});
        let l = do_lancamento_mb(&v).unwrap();
        assert_eq!(l.consulta(), "Banda Sol Sol e Chuva");
        let f: Vec<(&str, &str, u32)> = l
            .faixas
            .iter()
            .map(|f| (f.artista.as_str(), f.titulo.as_str(), f.numero))
            .collect();
        assert_eq!(
            f,
            [
                ("Banda Sol", "Manhã", 1),
                ("Outra", "Noite", 2),
                ("Banda Sol", "Bônus", 3)
            ]
        );
        assert_eq!(l.faixas[0].consulta(), "Banda Sol Manhã");
        let v = serde_json::json!({"results": [
            {"wrapperType": "collection", "artistName": "Banda Sol", "collectionName": "Sol e Chuva"},
            {"wrapperType": "track", "artistName": "Banda Sol", "trackName": "Noite", "trackNumber": 2, "trackViewUrl": "https://music.apple.com/br/album/x/1?i=2"},
            {"wrapperType": "track", "artistName": "Banda Sol", "trackName": "Manhã", "trackNumber": 1, "trackViewUrl": "https://music.apple.com/br/album/x/1?i=1"}
        ]});
        let l = do_itunes_lista(&v).unwrap();
        assert_eq!(l.faixas[0].titulo, "Manhã");
        assert!(l.faixas[0].consulta().ends_with("?i=1"));
    }

    #[test]
    fn a_playlist_do_spotify_com_50_faixas_pode_ter_mais() {
        let lista = |tipo: &str, n: usize| {
            let faixas: Vec<_> = (0..n)
                .map(|i| serde_json::json!({"uri": format!("spotify:track:f{i}"), "title": format!("Faixa {i}"), "subtitle": "Banda"}))
                .collect();
            let json = serde_json::json!({"props": {"pageProps": {"state": {"data": {"entity": {
                "type": tipo, "name": "Lista", "subtitle": "Quem fez", "trackList": faixas}}}}}});
            do_embed_spotify(&format!(
                "<script id=\"__NEXT_DATA__\" type=\"application/json\">{json}</script>"
            ))
            .unwrap()
        };
        let cheia = lista("playlist", MAX_EMBED_SPOTIFY);
        assert_eq!(cheia.faixas.len(), 50);
        assert_eq!(teto_spotify(&cheia), Some(50));
        assert_eq!(teto_spotify(&lista("playlist", 49)), None);
        // um álbum com 50 faixas está inteiro: a página mostra o álbum todo
        assert_eq!(teto_spotify(&lista("album", 50)), None);
    }

    #[test]
    fn os_links_de_playlist_que_o_app_le() {
        assert!(e_playlist_do_spotify(
            "https://open.spotify.com/playlist/37i9dQZF1DX?si=abc"
        ));
        assert!(e_playlist_do_spotify(
            "https://open.spotify.com/intl-pt/playlist/37i9dQZF1DX"
        ));
        assert!(!e_playlist_do_spotify("https://open.spotify.com/album/0MlTOiC5"));
        assert!(e_playlist_legivel("https://music.youtube.com/playlist?list=PLabc123"));
        assert!(!e_playlist_legivel("https://www.youtube.com/watch?v=x&list=PLabc123"));
        assert!(!e_playlist_legivel("https://www.youtube.com/watch?v=x"));
        assert!(!e_playlist_legivel("https://soundcloud.com/a/sets/b"));
        // fora das playlists legíveis, nada de rede: quem chama segue o caminho de sempre
        assert_eq!(ver_playlist("https://open.spotify.com/album/0MlTOiC5").unwrap(), None);
        assert_eq!(ver_playlist("https://soundcloud.com/a/sets/b").unwrap(), None);
    }

    #[test]
    fn a_playlist_do_youtube_vira_pedidos_pelas_palavras() {
        let html = include_str!("../testes/youtube_pagina.html");
        let (p, _, _) = youtube::da_pagina(html).unwrap();
        let l = do_youtube(&p);
        assert!(l.playlist && l.artista.is_empty());
        assert_eq!(l.titulo, "Domingo de Sol");
        assert_eq!(l.faixas[0].consulta(), "Banda Sol Manhã");
        assert!(l.faixas.iter().all(|f| f.link.is_none()));
        assert_eq!(l.faixas.iter().map(|f| f.numero).collect::<Vec<_>>(), [1, 2, 3]);
        // o teto de uma lista vale aqui também
        let mut grande = p.clone();
        grande.videos = std::iter::repeat_n(p.videos[0].clone(), MAX_FAIXAS_LISTA + 5).collect();
        assert_eq!(do_youtube(&grande).faixas.len(), MAX_FAIXAS_LISTA);
    }

    /// Na rede de verdade (fora da CI): `cargo test -p core-meta faixas_na_rede -- --ignored`.
    #[test]
    #[ignore = "usa a internet: páginas de verdade"]
    fn faixas_na_rede() {
        let l = faixas("https://open.spotify.com/intl-pt/album/0MlTOiC5ZYKFGeZ8h3D4rd?si=x")
            .unwrap()
            .unwrap();
        assert!(!l.playlist && !l.artista.is_empty() && l.faixas.len() >= 10, "{l:?}");
        assert!(
            l.faixas
                .iter()
                .all(|f| f.link.as_deref().is_some_and(|x| x.contains("/track/")))
        );
        assert!(
            faixas("https://open.spotify.com/track/1SKPmfSYaPsETbRHaiA18G")
                .unwrap()
                .is_none()
        );
    }
}
