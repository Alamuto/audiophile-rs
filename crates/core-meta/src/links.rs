//! Que música é a de um link, e em que links uma música está. Só fontes abertas a isso: o MusicBrainz, a
//! consulta pública do iTunes e o oEmbed que o próprio site publica para quem mostra um link dele.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo, s};
use crate::musicbrainz;
use crate::wikidata::codificar;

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
    for (a, f) in [('(', ')'), ('[', ']')] {
        while let Some(i) = t.find(a) {
            let Some(j) = t[i..].find(f) else { break };
            let dentro = t[i + 1..i + j].to_lowercase();
            let sobra = [
                "official",
                "oficial",
                "video",
                "vídeo",
                "lyric",
                "audio",
                "áudio",
                "visualizer",
                "hd",
                "4k",
            ]
            .iter()
            .any(|p| dentro.contains(p));
            if !sobra {
                break;
            }
            t.replace_range(i..=i + j, "");
        }
    }
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((a, b)) = t.split_once(" - ").or_else(|| t.split_once(" – ")) {
        return DoLink {
            artista: a.trim().into(),
            titulo: b.trim().into(),
        };
    }
    let autor = autor.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    DoLink {
        artista: autor.into(),
        titulo: t,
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
}
