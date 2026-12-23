//! O que falta na coleção, pelo MusicBrainz: as faixas que faltam num álbum (completar álbum) e os álbuns
//! de estúdio de um artista que não estão lá. Porte de `find_release`, `missing_tracks` e `missing_albums`
//! do `hub/curation.py`, sobre a API JSON (WS2) em vez do `musicbrainzngs`.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use core_model::texto::{dobrar, tokens};

/// Quem responde pelo MusicBrainz (os testes trocam por um falso).
pub trait Catalogo {
    /// Lançamento pelo ID, com as faixas (`inc=recordings+artist-credits`).
    fn lancamento(&self, mbid: &str) -> Result<Option<Value>, String>;
    fn buscar_lancamentos(&self, artista: &str, album: &str) -> Result<Value, String>;
    fn buscar_artistas(&self, nome: &str) -> Result<Value, String>;
    /// Grupos de lançamento do tipo álbum do artista.
    fn grupos(&self, artista_mbid: &str) -> Result<Value, String>;
}

/// O MusicBrainz de verdade (1 requisição por segundo, como o resto do programa).
pub struct MusicBrainz;

impl Catalogo for MusicBrainz {
    fn lancamento(&self, mbid: &str) -> Result<Option<Value>, String> {
        core_meta::musicbrainz::lancamento_bruto(mbid, "recordings+artist-credits").map_err(|e| e.to_string())
    }
    fn buscar_lancamentos(&self, artista: &str, album: &str) -> Result<Value, String> {
        core_meta::musicbrainz::buscar_lancamentos(artista, album, 10).map_err(|e| e.to_string())
    }
    fn buscar_artistas(&self, nome: &str) -> Result<Value, String> {
        core_meta::musicbrainz::buscar_artistas_brutos(nome, 5).map_err(|e| e.to_string())
    }
    fn grupos(&self, artista_mbid: &str) -> Result<Value, String> {
        core_meta::musicbrainz::grupos_do_artista(artista_mbid, 100).map_err(|e| e.to_string())
    }
}

static NUMERO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\(?\d{1,3}\)?\s*[-.]?\s+").unwrap());
static PARENTESES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(.*?\)|\[.*?\]").unwrap());

fn normal(texto: &str) -> String {
    let t = NUMERO.replace(texto, "");
    tokens(&PARENTESES.replace_all(&t, " ")).join(" ")
}

/// Mesmo título: iguais depois de normalizar ("01 - ", parênteses), ou 80% das palavras em comum.
pub fn mesmo_titulo(a: &str, b: &str) -> bool {
    let (x, y) = (normal(a), normal(b));
    if x.is_empty() || y.is_empty() {
        return false;
    }
    if x == y {
        return true;
    }
    let sx: HashSet<&str> = x.split(' ').collect();
    let sy: HashSet<&str> = y.split(' ').collect();
    sx.intersection(&sy).count() as f64 / sx.union(&sy).count() as f64 >= 0.8
}

fn texto<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn lista<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn numero(v: &Value, k: &str) -> i64 {
    v.get(k)
        .and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(0)
}

/// O lançamento do álbum: pelo identificador das tags ou pela busca (o que bate o nome, com nota alta,
/// oficial, e número de faixas mais perto do que já existe, mas não menos).
pub fn achar_lancamento(
    mb: &dyn Catalogo,
    artista: &str,
    album: &str,
    mbid: Option<&str>,
    faixas_que_tem: usize,
) -> Result<Option<Value>, String> {
    if let Some(id) = mbid.filter(|m| !m.is_empty()) {
        return mb.lancamento(id);
    }
    let achados = mb.buscar_lancamentos(artista, album)?;
    let mut melhor: Option<((bool, bool, i64), &Value)> = None;
    for rel in lista(&achados, "releases") {
        if !mesmo_titulo(texto(rel, "title"), album) {
            continue;
        }
        let conta: i64 = lista(rel, "media").iter().map(|m| numero(m, "track-count")).sum();
        if conta < faixas_que_tem as i64 {
            continue;
        }
        let nota = (
            numero(rel, "score") >= 90,
            texto(rel, "status") == "Official",
            -(conta - faixas_que_tem as i64).abs(),
        );
        if melhor.as_ref().is_none_or(|(n, _)| nota > *n) {
            melhor = Some((nota, rel));
        }
    }
    match melhor {
        Some((_, rel)) => mb.lancamento(texto(rel, "id")),
        None => Ok(None),
    }
}

/// Uma faixa que falta.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Faixa {
    pub numero: String,
    pub titulo: String,
    pub disco: i64,
}

/// Faixas da lista do MusicBrainz que não estão entre `tenho` (títulos).
pub fn faixas_que_faltam(lancamento: &Value, tenho: &[String]) -> Vec<Faixa> {
    let mut saida = Vec::new();
    for m in lista(lancamento, "media") {
        let disco = numero(m, "position").max(1);
        for t in lista(m, "tracks") {
            let titulo = match texto(t, "title") {
                "" => t.get("recording").map_or("", |r| texto(r, "title")),
                x => x,
            };
            if titulo.is_empty() || tenho.iter().any(|h| mesmo_titulo(titulo, h)) {
                continue;
            }
            let numero_ = match texto(t, "number") {
                "" => t.get("position").map(|p| p.to_string()).unwrap_or_default(),
                n => n.to_owned(),
            };
            saida.push(Faixa {
                numero: numero_,
                titulo: titulo.to_owned(),
                disco,
            });
        }
    }
    saida
}

/// Um álbum de estúdio que não está na coleção.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AlbumQueFalta {
    pub titulo: String,
    pub ano: Option<i32>,
    pub mbid: String,
}

/// Álbuns de estúdio do artista que `tenho(artista, album)` diz não existirem, por ano.
pub fn albuns_que_faltam(
    mb: &dyn Catalogo,
    artista: &str,
    tenho: &dyn Fn(&str, &str) -> bool,
) -> Result<Vec<AlbumQueFalta>, String> {
    let achados = mb.buscar_artistas(artista)?;
    let todos = lista(&achados, "artists");
    let iguais: Vec<&Value> = todos
        .iter()
        .filter(|a| dobrar(texto(a, "name")) == dobrar(artista))
        .collect();
    let Some(art) = iguais.first().copied().or(todos.first()) else {
        return Ok(Vec::new());
    };
    let nome = match texto(art, "name") {
        "" => artista,
        n => n,
    };
    let grupos = mb.grupos(texto(art, "id"))?;
    let mut saida = Vec::new();
    for g in lista(&grupos, "release-groups") {
        if !lista(g, "secondary-types").is_empty() {
            continue; // ao vivo, coletânea, trilha...
        }
        let titulo = texto(g, "title");
        if titulo.is_empty() || tenho(nome, titulo) {
            continue;
        }
        let data = texto(g, "first-release-date");
        let ano = data.get(..4).and_then(|a| a.parse().ok());
        saida.push(AlbumQueFalta {
            titulo: titulo.to_owned(),
            ano,
            mbid: texto(g, "id").to_owned(),
        });
    }
    saida.sort_by_key(|a| (a.ano.unwrap_or(9999), dobrar(&a.titulo)));
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    struct Falso;

    impl Catalogo for Falso {
        fn lancamento(&self, mbid: &str) -> Result<Option<Value>, String> {
            Ok((mbid == "r2").then(|| {
                json!({"id": "r2", "media": [
                    {"position": 1, "tracks": [
                        {"number": "1", "title": "Soul With a Capital S"},
                        {"number": "2", "title": "Dirty Water"},
                        {"number": "3", "recording": {"title": "Real Love"}}]},
                    {"position": 2, "tracks": [{"position": 1, "title": "Bônus (Ao Vivo)"}]}]})
            }))
        }
        fn buscar_lancamentos(&self, _: &str, _: &str) -> Result<Value, String> {
            Ok(json!({"releases": [
                {"id": "r1", "title": "T.O.P.", "score": 100, "status": "Official", "media": [{"track-count": 2}]},
                {"id": "r2", "title": "T.O.P. (Remastered)", "score": 95, "status": "Official",
                 "media": [{"track-count": 3}, {"track-count": 1}]},
                {"id": "r3", "title": "Outra Coisa", "score": 100, "media": [{"track-count": 9}]}]}))
        }
        fn buscar_artistas(&self, _: &str) -> Result<Value, String> {
            Ok(
                json!({"artists": [{"id": "x", "name": "Tower of Power Tribute"}, {"id": "a1", "name": "Tower Of Power"}]}),
            )
        }
        fn grupos(&self, mbid: &str) -> Result<Value, String> {
            assert_eq!(mbid, "a1");
            Ok(json!({"release-groups": [
                {"id": "g3", "title": "T.O.P.", "first-release-date": "1993-03-23", "secondary-types": []},
                {"id": "g1", "title": "Bump City", "first-release-date": "1972"},
                {"id": "g2", "title": "Live and in Living Color", "first-release-date": "1976", "secondary-types": ["Live"]},
                {"id": "g4", "title": "Sem Data"}]}))
        }
    }

    #[test]
    fn titulos() {
        assert!(mesmo_titulo("01 - Dirty Water", "Dirty Water (Remastered)"));
        assert!(mesmo_titulo("(3) Real Love", "real love"));
        assert!(!mesmo_titulo("Real Love", "Love Song"));
        assert!(!mesmo_titulo("", "x"));
    }

    #[test]
    fn completar_album() {
        let r = achar_lancamento(&Falso, "Tower of Power", "T.O.P.", None, 3)
            .unwrap()
            .unwrap();
        assert_eq!(r["id"], "r2", "o de 2 faixas tem menos que as 3 que já existem");
        let falta = faixas_que_faltam(&r, &["01 - Soul With A Capital S".into(), "Dirty Water".into()]);
        assert_eq!(
            falta,
            [
                Faixa {
                    numero: "3".into(),
                    titulo: "Real Love".into(),
                    disco: 1
                },
                Faixa {
                    numero: "1".into(),
                    titulo: "Bônus (Ao Vivo)".into(),
                    disco: 2
                }
            ]
        );
        assert_eq!(
            achar_lancamento(&Falso, "a", "b", Some("r2"), 0).unwrap().unwrap()["id"],
            "r2"
        );
        assert!(achar_lancamento(&Falso, "a", "Nada", None, 0).unwrap().is_none());
    }

    #[test]
    fn albuns_de_estudio_que_faltam() {
        let tenho = |_: &str, album: &str| album == "Bump City";
        let f = albuns_que_faltam(&Falso, "tower of power", &tenho).unwrap();
        let t: Vec<(&str, Option<i32>)> = f.iter().map(|a| (a.titulo.as_str(), a.ano)).collect();
        assert_eq!(t, [("T.O.P.", Some(1993)), ("Sem Data", None)]);
    }
}
