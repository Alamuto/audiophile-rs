//! Onde achar imagens livres: a capa oficial de um álbum (MusicBrainz e Cover Art Archive) e as fotos de um artista
//! (a categoria dele no Wikimedia Commons). O Deezer fica de fora: as regras dele proíbem guardar cópia.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo, s};
use crate::musicbrainz;

static RITMO_COMMONS: Ritmo = Ritmo::novo(Duration::from_millis(250));

/// Um disco do MusicBrainz, em todas as edições.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grupo {
    pub mbid: String,
    pub titulo: String,
    pub artista: String,
    pub ano: u32,
    /// Album, EP, Single…
    pub tipo: String,
    /// `disambiguation` dele, se houver.
    pub detalhe: String,
}

/// O título sem o que está entre parênteses ou colchetes ("Deluxe", o ano), comparável. Se não sobra nada, o inteiro.
fn enxuto(t: &str) -> String {
    let mut fora = 0;
    let mut o = String::new();
    for c in t.chars() {
        match c {
            '(' | '[' => fora += 1,
            ')' | ']' => fora = (fora - 1).max(0),
            _ if fora == 0 => o.push(c),
            _ => {}
        }
    }
    let o = http::dobrar(&o);
    if o.is_empty() { http::dobrar(t) } else { o }
}

fn ler_grupos(v: &Value) -> Vec<Grupo> {
    let lista = v.get("release-groups").and_then(Value::as_array);
    lista
        .into_iter()
        .flatten()
        .filter(|g| musicbrainz::e_mbid(&s(g, "id")))
        .map(|g| Grupo {
            mbid: s(g, "id"),
            titulo: s(g, "title"),
            artista: musicbrainz::creditos(g),
            ano: s(g, "first-release-date")
                .get(..4)
                .and_then(|a| a.parse().ok())
                .unwrap_or(0),
            tipo: s(g, "primary-type"),
            detalhe: s(g, "disambiguation"),
        })
        .collect()
}

/// Os discos do artista com esse título ou parecido, os mais prováveis primeiro.
pub fn grupos(artista: &str, album: &str) -> Res<Vec<Grupo>> {
    // só o título sem "(Deluxe…)": a edição não é outro disco
    let titulo = album.split(['(', '[']).next().map(str::trim).filter(|t| !t.is_empty());
    let q = musicbrainz::consulta_lucene(&[("artist", artista), ("releasegroup", titulo.unwrap_or(album))]);
    if q.is_empty() {
        return Ok(Vec::new());
    }
    Ok(ler_grupos(&musicbrainz::buscar_grupos(&q, 15)?))
}

fn mesmo_artista(credito: &str, artistas: &[&str]) -> bool {
    let c = http::dobrar(credito);
    !c.is_empty()
        && artistas.iter().any(|a| {
            let a = http::dobrar(a);
            // o crédito pode ter convidados ("A & B"); o nome do artista vem primeiro
            !a.is_empty() && (a == c || (a.chars().count() >= 4 && c.starts_with(&a)))
        })
}

/// O disco certo entre os achados, sem palpite: mesmo artista e mesmo título. Entre homônimos do mesmo artista
/// (os "Weezer"), só com o ano; `None` se não dá para saber.
pub fn o_disco(v: &[Grupo], artistas: &[&str], album: &str, ano: u32) -> Option<Grupo> {
    let dele = do_artista(v, artistas);
    let mut iguais: Vec<&Grupo> = dele
        .iter()
        .copied()
        .filter(|g| http::dobrar(&g.titulo) == http::dobrar(album))
        .collect();
    if iguais.is_empty() {
        iguais = dele.into_iter().filter(|g| mesmo_titulo(&g.titulo, album)).collect();
    }
    // o single que dá nome ao disco tem outra capa
    let melhor = ["Album", "EP", "Single"]
        .into_iter()
        .find(|t| iguais.iter().any(|g| g.tipo == *t));
    iguais.retain(|g| melhor.is_none_or(|m| g.tipo == m));
    if iguais.len() > 1 {
        iguais.retain(|g| ano > 0 && g.ano == ano);
    }
    match iguais[..] {
        [g] => Some(g.clone()),
        _ => None,
    }
}

/// Os achados que são do artista (para oferecer os discos parecidos na escolha à mão).
pub fn do_artista<'a>(v: &'a [Grupo], artistas: &[&str]) -> Vec<&'a Grupo> {
    v.iter().filter(|g| mesmo_artista(&g.artista, artistas)).collect()
}

/// O título de um lançamento bate com o do álbum?
pub fn mesmo_titulo(a: &str, b: &str) -> bool {
    enxuto(a) == enxuto(b)
}

/// A capa da frente (500 px) de um disco. `Ok(None)`: não tem.
pub fn capa_do_grupo(mbid: &str) -> Res<Option<Vec<u8>>> {
    if !musicbrainz::e_mbid(mbid) {
        return Ok(None);
    }
    let url = format!("https://coverartarchive.org/release-group/{mbid}/front-500");
    Ok(musicbrainz::capa_url(&url)?.map(|(b, _)| b))
}

/// As edições de um disco que têm capa: (lançamento, o que a distingue).
pub fn edicoes_com_capa(grupo: &str) -> Res<Vec<(String, String)>> {
    if !musicbrainz::e_mbid(grupo) {
        return Ok(Vec::new());
    }
    Ok(ler_edicoes(&musicbrainz::lancamentos_do_grupo(grupo)?))
}

fn ler_edicoes(v: &Value) -> Vec<(String, String)> {
    let lista = v.get("releases").and_then(Value::as_array);
    lista
        .into_iter()
        .flatten()
        .filter(|r| r.pointer("/cover-art-archive/front").and_then(Value::as_bool) == Some(true))
        .map(|r| {
            let ano: String = s(r, "date").chars().take(4).collect();
            let partes = [s(r, "disambiguation"), ano, s(r, "country")];
            let partes: Vec<String> = partes.into_iter().filter(|x| !x.is_empty()).collect();
            (s(r, "id"), partes.join(" · "))
        })
        .collect()
}

/// Uma foto do Commons, já reduzida.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Foto {
    pub url: String,
    pub arquivo: String,
    /// Autor e licença.
    pub credito: String,
}

/// As fotos da categoria de um artista no Commons ("Category:…"), até `limite`.
pub fn fotos(categoria: &str, limite: u32) -> Res<Vec<Foto>> {
    if categoria.trim().is_empty() {
        return Ok(Vec::new());
    }
    let limite = limite.to_string();
    pedir_fotos(&[
        ("generator", "categorymembers"),
        ("gcmtitle", categoria),
        ("gcmtype", "file"),
        ("gcmlimit", &limite),
    ])
}

/// Uma foto do Commons pelo nome do arquivo (a principal, do Wikidata).
pub fn foto(arquivo: &str) -> Res<Option<Foto>> {
    let titulo = format!("File:{arquivo}");
    Ok(pedir_fotos(&[("titles", &titulo)])?.pop())
}

fn pedir_fotos(quais: &[(&str, &str)]) -> Res<Vec<Foto>> {
    let mut q = vec![
        ("action", "query"),
        ("format", "json"),
        ("prop", "imageinfo"),
        ("iiprop", "url|size|mime|extmetadata"),
        ("iiextmetadatafilter", "Artist|LicenseShortName"),
        ("iiurlwidth", "500"),
    ];
    q.extend_from_slice(quais);
    let r = http::get_com_ritmo(&RITMO_COMMONS, "https://commons.wikimedia.org/w/api.php", &q)?;
    Ok(ler_fotos(&r.json_ok()?))
}

fn ler_foto(p: &Value) -> Option<Foto> {
    let i = p.pointer("/imageinfo/0")?;
    let lado = |k: &str| i.get(k).and_then(Value::as_u64).unwrap_or(0);
    let meta = |k: &str| {
        let t = i.pointer(&format!("/extmetadata/{k}/value")).and_then(Value::as_str);
        sem_marcas(t.unwrap_or_default())
    };
    let url = s(i, "thumburl");
    let imagem = matches!(s(i, "mime").as_str(), "image/jpeg" | "image/png");
    if url.is_empty() || !imagem || lado("width").min(lado("height")) < 200 {
        return None;
    }
    let credito = [meta("Artist"), meta("LicenseShortName")];
    let credito: Vec<String> = credito.into_iter().filter(|x| !x.is_empty()).collect();
    Some(Foto {
        url,
        arquivo: s(p, "title").trim_start_matches("File:").to_owned(),
        credito: credito.join(" · "),
    })
}

fn ler_fotos(v: &Value) -> Vec<Foto> {
    let paginas = v.pointer("/query/pages").and_then(Value::as_object);
    let mut fotos: Vec<Foto> = paginas
        .into_iter()
        .flat_map(|p| p.values())
        .filter_map(ler_foto)
        .collect();
    // a resposta vem por número de página: a ordem dos nomes é estável
    fotos.sort_by(|a, b| a.arquivo.cmp(&b.arquivo));
    fotos
}

/// O texto de um pedacinho de HTML, curto.
fn sem_marcas(h: &str) -> String {
    let mut o = String::new();
    let mut dentro = false;
    for c in h.chars() {
        match c {
            '<' => dentro = true,
            '>' => dentro = false,
            _ if !dentro => o.push(c),
            _ => {}
        }
    }
    for (de, para) in [("&nbsp;", " "), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] {
        o = o.replace(de, para);
    }
    let o = o.split_whitespace().collect::<Vec<_>>().join(" ");
    o.chars().take(80).collect()
}

/// Baixa uma imagem do Commons. `Ok(None)`: não existe ou não é imagem.
pub fn baixar_do_commons(url: &str) -> Res<Option<Vec<u8>>> {
    let r = http::get_com_ritmo(&RITMO_COMMONS, url, &[])?;
    if r.status == 404 {
        return Ok(None);
    }
    if !r.ok() {
        return Err(r.erro());
    }
    Ok(r.tipo.starts_with("image/").then_some(r.corpo))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn g(mbid: u8, titulo: &str, artista: &str, ano: u32, tipo: &str) -> Grupo {
        Grupo {
            mbid: mbid.to_string(),
            titulo: titulo.into(),
            artista: artista.into(),
            ano,
            tipo: tipo.into(),
            detalhe: String::new(),
        }
    }

    #[test]
    fn so_o_disco_certo_do_artista_certo() {
        let v = [
            g(1, "Twenty One Pilots", "twenty one pilots", 2009, "Album"),
            g(2, "Clancy", "twenty one pilots", 2024, "Album"),
            g(3, "Clancy", "Outra Banda", 2024, "Album"),
        ];
        let acha = |a: &[&str], t: &str| o_disco(&v, a, t, 0).map(|x| x.mbid);
        assert_eq!(
            acha(&["Twenty One Pilots"], "Clancy (Digital Remains Edition)").as_deref(),
            Some("2")
        );
        assert_eq!(acha(&["Twenty One Pilots"], "Breach"), None);
        assert_eq!(acha(&["Ninguém"], "Clancy"), None);
        assert_eq!(do_artista(&v, &["twenty one pilots"]).len(), 2);
    }

    #[test]
    fn homonimos_so_com_o_ano_e_o_album_antes_do_single() {
        let v = [
            g(1, "Weezer", "Weezer", 1994, "Album"),
            g(2, "Weezer", "Weezer", 2001, "Album"),
            g(3, "Toxicity", "System of a Down", 2002, "Single"),
            g(4, "Toxicity", "System of a Down", 2001, "Album"),
        ];
        assert_eq!(o_disco(&v, &["Weezer"], "Weezer", 0), None);
        assert_eq!(o_disco(&v, &["Weezer"], "Weezer", 2001).unwrap().mbid, "2");
        assert_eq!(o_disco(&v, &["System of a Down"], "Toxicity", 0).unwrap().mbid, "4");
    }

    #[test]
    fn le_edicoes_e_fotos() {
        let e = ler_edicoes(&json!({"releases": [
            {"id": "a", "disambiguation": "Dolby Atmos mix", "date": "2024-05-24", "cover-art-archive": {"front": true}},
            {"id": "b", "cover-art-archive": {"front": false}}
        ]}));
        assert_eq!(e, [("a".to_owned(), "Dolby Atmos mix · 2024".to_owned())]);
        let foto = |n: &str, mime: &str, w: u32| {
            json!({"title": format!("File:{n}"), "imageinfo": [{
                "thumburl": format!("https://x/{n}"), "mime": mime, "width": w, "height": 900,
                "extmetadata": {
                    "Artist": {"value": "<a href=\"u\">Ana &amp; Bia</a>"},
                    "LicenseShortName": {"value": "CC BY 4.0"}
                }
            }]})
        };
        let v = ler_fotos(&json!({"query": {"pages": {
            "2": foto("b.jpg", "image/jpeg", 800),
            "1": foto("logo.svg", "image/svg+xml", 800),
            "3": foto("a.png", "image/png", 800),
            "4": foto("mini.jpg", "image/jpeg", 90)
        }}}));
        let nomes: Vec<&str> = v.iter().map(|f| f.arquivo.as_str()).collect();
        assert_eq!(nomes, ["a.png", "b.jpg"]);
        assert_eq!(v[0].credito, "Ana & Bia · CC BY 4.0");
        assert!(ler_fotos(&json!({"batchcomplete": ""})).is_empty());
    }
}
