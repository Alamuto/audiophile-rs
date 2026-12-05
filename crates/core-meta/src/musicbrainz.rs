//! MusicBrainz (metadados por ID) e Cover Art Archive (capas).
//!
//! Só consultas por ID ou pelo nome exato do artista. Identificar faixas pelo som (AcoustID) e corrigir
//! tags é da R4, com revisão antes de gravar (R-D14). Aqui nada vai para os arquivos: tudo fica no banco.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo, s};

const BASE: &str = "https://musicbrainz.org/ws/2";
/// O MusicBrainz pede no máximo uma requisição por segundo por programa.
static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(1100));
static RITMO_CAA: Ritmo = Ritmo::novo(Duration::from_millis(500));

fn consultar(caminho: &str, q: &[(&str, &str)]) -> Res<Option<Value>> {
    let mut q = q.to_vec();
    q.push(("fmt", "json"));
    let mut r = http::get_com_ritmo(&RITMO, &format!("{BASE}/{caminho}"), &q)?;
    // 503 é como o MusicBrainz diz "devagar": uma segunda tentativa, com folga, antes de desistir
    if r.status == 503 {
        std::thread::sleep(Duration::from_secs(3));
        r = http::get_com_ritmo(&RITMO, &format!("{BASE}/{caminho}"), &q)?;
    }
    match r.status {
        404 | 400 => Ok(None),
        // 503: passou do ritmo (outro programa na mesma rede, por exemplo)
        _ => r.json_ok().map(Some),
    }
}

/// O que interessa de um lançamento.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lancamento {
    pub mbid: String,
    pub titulo: String,
    /// `AAAA`, `AAAA-MM` ou `AAAA-MM-DD`.
    pub data: String,
    /// Album, Single, EP, Broadcast, Other.
    pub tipo: String,
    /// Compilation, Live, Soundtrack, Remix…
    pub tipos_secundarios: Vec<String>,
    pub gravadora: String,
    pub pais: String,
    /// Gêneros votados no MusicBrainz, do mais votado ao menos.
    pub generos: Vec<String>,
    pub grupo: String,
    /// O Cover Art Archive tem a capa da frente.
    pub tem_capa: bool,
}

/// Lê um lançamento pelo ID (`MUSICBRAINZ_ALBUMID` das tags).
pub fn lancamento(mbid: &str) -> Res<Option<Lancamento>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    let Some(v) = consultar(&format!("release/{mbid}"), &[("inc", "release-groups+labels+genres")])? else {
        return Ok(None);
    };
    Ok(Some(lancamento_de(&v)))
}

pub fn lancamento_de(v: &Value) -> Lancamento {
    let grupo = v.get("release-group").cloned().unwrap_or(Value::Null);
    let mut generos: Vec<(i64, String)> = v
        .get("genres")
        .and_then(Value::as_array)
        .into_iter()
        .chain(grupo.get("genres").and_then(Value::as_array))
        .flatten()
        .map(|g| (g.get("count").and_then(Value::as_i64).unwrap_or(0), s(g, "name")))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    generos.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut vistos = std::collections::HashSet::new();
    let generos = generos
        .into_iter()
        .map(|(_, n)| n)
        .filter(|n| vistos.insert(n.clone()))
        .collect();
    let gravadora = v
        .get("label-info")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find_map(|li| li.get("label").map(|l| s(l, "name"))))
        .unwrap_or_default();
    Lancamento {
        mbid: s(v, "id"),
        titulo: s(v, "title"),
        data: s(v, "date"),
        tipo: s(&grupo, "primary-type"),
        tipos_secundarios: grupo
            .get("secondary-types")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
        gravadora,
        pais: s(v, "country"),
        generos,
        grupo: s(&grupo, "id"),
        tem_capa: v
            .get("cover-art-archive")
            .and_then(|c| c.get("front"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

/// Um artista do MusicBrainz.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Artista {
    pub mbid: String,
    pub nome: String,
    /// Person, Group, Orchestra, Choir, Character, Other.
    pub tipo: String,
    pub pais: String,
    pub desambiguacao: String,
    /// Item do Wikidata (`Q…`), pela relação de URL.
    pub wikidata: Option<String>,
}

/// Procura o artista pelo nome exato. Só aceita quando o primeiro resultado tem o mesmo nome (sem
/// acento e caixa) e pontuação alta, e o segundo não é um homônimo igualmente forte.
pub fn buscar_artista(nome: &str) -> Res<Option<Artista>> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Ok(None);
    }
    let q = format!("artist:\"{}\"", nome.replace('"', ""));
    let Some(v) = consultar("artist", &[("query", q.as_str()), ("limit", "5")])? else {
        return Ok(None);
    };
    Ok(escolher_artista(&v, nome))
}

pub fn escolher_artista(v: &Value, nome: &str) -> Option<Artista> {
    let alvo = http::dobrar(nome);
    let lista = v.get("artists")?.as_array()?;
    let iguais: Vec<&Value> = lista
        .iter()
        .filter(|a| {
            a.get("score").and_then(Value::as_i64).unwrap_or(0) >= 90
                && (http::dobrar(&s(a, "name")) == alvo
                    || a.get("aliases")
                        .and_then(Value::as_array)
                        .is_some_and(|al| al.iter().any(|x| http::dobrar(&s(x, "name")) == alvo)))
        })
        .collect();
    // dois homônimos fortes ("Nirvana" de 1965 e o de 1987): sem como saber qual é
    if iguais.len() > 1 {
        let s0 = iguais[0].get("score").and_then(Value::as_i64).unwrap_or(0);
        let s1 = iguais[1].get("score").and_then(Value::as_i64).unwrap_or(0);
        if s0 == s1 && !s(iguais[0], "disambiguation").is_empty() && !s(iguais[1], "disambiguation").is_empty() {
            return None;
        }
    }
    let a = iguais.first()?;
    Some(Artista {
        mbid: s(a, "id"),
        nome: s(a, "name"),
        tipo: s(a, "type"),
        pais: s(a, "country"),
        desambiguacao: s(a, "disambiguation"),
        wikidata: None,
    })
}

/// Detalhes do artista pelo ID, com o link do Wikidata.
pub fn artista(mbid: &str) -> Res<Option<Artista>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    let Some(v) = consultar(&format!("artist/{mbid}"), &[("inc", "url-rels")])? else {
        return Ok(None);
    };
    Ok(Some(artista_de(&v)))
}

pub fn artista_de(v: &Value) -> Artista {
    let wikidata = v
        .get("relations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| s(r, "type") == "wikidata")
        .find_map(|r| {
            let url = r.get("url").map(|u| s(u, "resource")).unwrap_or_default();
            url.rsplit('/').next().filter(|q| q.starts_with('Q')).map(str::to_owned)
        });
    Artista {
        mbid: s(v, "id"),
        nome: s(v, "name"),
        tipo: s(v, "type"),
        pais: s(v, "country"),
        desambiguacao: s(v, "disambiguation"),
        wikidata,
    }
}

/// Capa da frente (500 px) do Cover Art Archive. `Ok(None)`: não tem.
pub fn capa_frente(mbid_lancamento: &str) -> Res<Option<Vec<u8>>> {
    if !e_mbid(mbid_lancamento) {
        return Ok(None);
    }
    RITMO_CAA.esperar();
    let r = http::get(
        &format!("https://coverartarchive.org/release/{mbid_lancamento}/front-500"),
        &[],
        &[],
    )?;
    if r.status == 404 {
        return Ok(None);
    }
    if !r.ok() {
        return Err(r.erro());
    }
    if !r.tipo.starts_with("image/") || r.corpo.len() < 512 {
        return Ok(None);
    }
    Ok(Some(r.corpo))
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`
pub fn e_mbid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn mbid_valido() {
        assert!(e_mbid("b10bbbfc-cf9e-42e0-be17-e2c3e1d2600d"));
        assert!(!e_mbid("1234-abcd"));
        assert!(!e_mbid("b10bbbfc-cf9e-42e0-be17-e2c3e1d2600z"));
    }

    #[test]
    fn le_lancamento() {
        let v = json!({
            "id": "x", "title": "OK Computer", "date": "1997-05-21", "country": "GB",
            "label-info": [{"label": {"name": "Parlophone"}}],
            "genres": [{"name": "alternative rock", "count": 5}],
            "release-group": {"id": "g", "primary-type": "Album", "secondary-types": [],
                "genres": [{"name": "art rock", "count": 9}, {"name": "alternative rock", "count": 3}]},
            "cover-art-archive": {"front": true}
        });
        let l = lancamento_de(&v);
        assert_eq!(l.gravadora, "Parlophone");
        assert_eq!(l.generos, vec!["art rock", "alternative rock"]);
        assert_eq!(l.tipo, "Album");
        assert!(l.tem_capa);
    }

    #[test]
    fn escolhe_artista_pelo_nome_exato() {
        let v = json!({"artists": [
            {"id": "1", "name": "Bjork", "score": 100, "aliases": [{"name": "Björk"}]},
            {"id": "2", "name": "Björk Guðmundsdóttir & tríó", "score": 80}
        ]});
        assert_eq!(escolher_artista(&v, "Björk").unwrap().mbid, "1");
        let homonimos = json!({"artists": [
            {"id": "1", "name": "Nirvana", "score": 100, "disambiguation": "60s band from the UK"},
            {"id": "2", "name": "Nirvana", "score": 100, "disambiguation": "90s US grunge band"}
        ]});
        assert!(escolher_artista(&homonimos, "Nirvana").is_none());
        let outro = json!({"artists": [{"id": "1", "name": "Radiohead Tribute", "score": 95}]});
        assert!(escolher_artista(&outro, "Radiohead").is_none());
    }

    #[test]
    fn wikidata_da_relacao() {
        let v = json!({"id": "a", "name": "Radiohead", "type": "Group", "relations": [
            {"type": "official homepage", "url": {"resource": "https://radiohead.com"}},
            {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q44190"}}
        ]});
        assert_eq!(artista_de(&v).wikidata.as_deref(), Some("Q44190"));
    }
}
