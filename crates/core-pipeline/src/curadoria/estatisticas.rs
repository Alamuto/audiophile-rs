//! Estatísticas entre o PC e o celular (porte do `pc_stats.py` e do `phone_stats.py`).
//!
//! PC → celular: as mais tocadas e as favoritas do player do PC (antes o Dopamine, agora o próprio
//! Audiophile) vão em `prontos/.audiofilo/estatisticas-pc.json`, com o caminho do Opus de cada faixa
//! (relativo aos prontos), no formato do `estatisticas.json` do celular.
//!
//! Celular → PC: o Auxio grava `do-celular/estatisticas.json`; cada faixa é achada na coleção pelas tags
//! (artista e título normalizados; o álbum desempata), porque os identificadores do Auxio não existem
//! aqui.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::AUDIOFILO;
use super::playlists::MapaFaixas;
use crate::arquivos::dentro_de;
use core_model::texto::{dobrar, tokens};

pub const NOME_PC: &str = "estatisticas-pc.json";
pub const NOME_CELULAR: &str = "estatisticas.json";
pub const MAX_TOCADAS: usize = 300;
pub const MAX_FAVORITAS: usize = 2000;

/// Uma faixa do PC com histórico.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tocada {
    pub caminho: PathBuf,
    pub artista: String,
    pub album: String,
    pub titulo: String,
    pub duracao_ms: u64,
    pub vezes: u64,
    /// Segundos desde 1970 (0: nunca).
    pub ultima: i64,
    pub amei: bool,
}

fn iso(s: i64) -> Value {
    if s <= 0 {
        return Value::Null;
    }
    jiff::Timestamp::from_second(s)
        .map(|t| json!(t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()))
        .unwrap_or(Value::Null)
}

/// As estatísticas do PC, só com as faixas da coleção.
pub fn do_pc(faixas: &[Tocada], colecao: &Path, prontos: &Path) -> Value {
    let mapa = MapaFaixas::new(colecao, prontos);
    let mut tocadas: Vec<(u64, i64, Value)> = Vec::new();
    let mut favoritas = Vec::new();
    for f in faixas.iter().filter(|f| dentro_de(&f.caminho, colecao)) {
        let titulo = if f.titulo.is_empty() {
            f.caminho
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            f.titulo.clone()
        };
        let mut item = Map::new();
        item.insert("artist".into(), json!(f.artista));
        item.insert("album".into(), json!(f.album));
        item.insert("title".into(), json!(titulo));
        item.insert("duration_ms".into(), json!(f.duracao_ms));
        item.insert("flac".into(), json!(f.caminho.to_string_lossy()));
        if let Some(opus) = mapa.opus_de(&f.caminho)
            && let Ok(rel) = opus.strip_prefix(prontos)
        {
            item.insert("path".into(), json!(rel.to_string_lossy().replace('\\', "/")));
        }
        if f.vezes > 0 {
            let mut t = item.clone();
            t.insert("count".into(), json!(f.vezes));
            t.insert("last".into(), iso(f.ultima));
            tocadas.push((f.vezes, f.ultima, Value::Object(t)));
        }
        if f.amei {
            favoritas.push(Value::Object(item));
        }
    }
    // mais tocadas primeiro; no empate, a mais recente
    tocadas.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    favoritas.truncate(MAX_FAVORITAS);
    json!({
        "v": 1,
        "source": "audiophile",
        "plays": tocadas.into_iter().take(MAX_TOCADAS).map(|t| t.2).collect::<Vec<_>>(),
        "favorites": favoritas,
    })
}

/// Grava `prontos/.audiofilo/estatisticas-pc.json` só se mudou (sem contar a data, para o Syncthing não
/// mandar o mesmo arquivo à toa). `true`: gravou.
pub fn gravar_pc(prontos: &Path, dados: &Value, agora: jiff::Timestamp) -> std::io::Result<bool> {
    let alvo = prontos.join(AUDIOFILO).join(NOME_PC);
    let mut corpo = dados.clone();
    if let Some(o) = corpo.as_object_mut() {
        o.remove("exported");
        for k in ["plays", "favorites"] {
            if let Some(l) = o.get_mut(k).and_then(Value::as_array_mut) {
                for item in l.iter_mut().filter_map(Value::as_object_mut) {
                    item.remove("flac"); // o celular não precisa do caminho do FLAC
                }
            }
        }
    }
    let antigo = std::fs::read(&alvo)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|mut v| {
            if let Some(o) = v.as_object_mut() {
                o.remove("exported");
            }
            v
        });
    if antigo.as_ref() == Some(&corpo) {
        return Ok(false);
    }
    if let Some(o) = corpo.as_object_mut() {
        o.insert(
            "exported".into(),
            json!(agora.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()),
        );
    }
    std::fs::create_dir_all(alvo.parent().unwrap_or(prontos))?;
    let tmp = alvo.with_extension("part");
    std::fs::write(&tmp, serde_json::to_vec(&corpo).unwrap_or_default())?;
    std::fs::rename(&tmp, &alvo)?;
    Ok(true)
}

/// Uma faixa da coleção, pelas tags.
#[derive(Debug, Clone, PartialEq)]
pub struct FaixaColecao {
    pub rel: PathBuf,
    pub artista: String,
    pub album: String,
    pub titulo: String,
}

fn k(t: &str) -> String {
    tokens(&dobrar(t)).join(" ")
}

/// Lê o `estatisticas.json` do celular (só a versão 1).
pub fn ler_celular(caminho: &Path) -> Option<Value> {
    let v: Value = serde_json::from_slice(&std::fs::read(caminho).ok()?).ok()?;
    (v.get("v") == Some(&json!(1))).then_some(v)
}

/// As faixas do celular com o caminho do FLAC (`path`, ou null se não achou na coleção).
pub fn resolver_celular(dados: &Value, faixas: &[FaixaColecao], colecao: &Path, limite: usize) -> Value {
    let mut indice: HashMap<(String, String), Vec<&FaixaColecao>> = HashMap::new();
    for f in faixas {
        indice.entry((k(&f.artista), k(&f.titulo))).or_default().push(f);
    }
    let achar = |artista: &str, album: &str, titulo: &str| -> Option<&FaixaColecao> {
        let hits = indice.get(&(k(artista), k(titulo)))?;
        hits.iter().find(|e| k(&e.album) == k(album)).or(hits.first()).copied()
    };
    let texto = |v: &Value, c: &str| v.get(c).and_then(Value::as_str).unwrap_or("").to_owned();
    let item = |raw: &Value, chaves: &[&str]| -> Option<Map<String, Value>> {
        if texto(raw, "title").is_empty() {
            return None;
        }
        let mut o: Map<String, Value> = chaves
            .iter()
            .map(|c| ((*c).to_owned(), raw.get(*c).cloned().unwrap_or(Value::Null)))
            .collect();
        let achada = achar(&texto(raw, "artist"), &texto(raw, "album"), &texto(raw, "title"));
        o.insert(
            "path".into(),
            achada.map_or(Value::Null, |f| json!(colecao.join(&f.rel).to_string_lossy())),
        );
        Some(o)
    };
    let lista = |c: &str| dados.get(c).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut tocadas: Vec<Map<String, Value>> = lista("plays")
        .iter()
        .filter_map(|r| {
            item(
                r,
                &["artist", "album", "title", "duration_ms", "count", "seconds", "last"],
            )
        })
        .collect();
    let num = |o: &Map<String, Value>, c: &str| o.get(c).and_then(Value::as_f64).unwrap_or(0.0);
    tocadas.sort_by(|a, b| {
        num(b, "count")
            .total_cmp(&num(a, "count"))
            .then(num(b, "seconds").total_cmp(&num(a, "seconds")))
    });
    let favoritas: Vec<Map<String, Value>> = lista("favorites")
        .iter()
        .filter_map(|r| item(r, &["artist", "album", "title", "duration_ms"]))
        .collect();
    let achadas = tocadas
        .iter()
        .chain(&favoritas)
        .filter(|o| !o["path"].is_null())
        .count();
    let total = tocadas.len() + favoritas.len();
    tocadas.truncate(limite);
    let favoritas: Vec<_> = favoritas.into_iter().take(limite * 5).collect();
    json!({"exported": dados.get("exported").cloned().unwrap_or(Value::Null), "plays": tocadas,
           "favorites": favoritas, "matched": achadas, "total": total})
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conversao::manifesto::Manifesto;
    use crate::testes_comuns::Tmp;

    #[test]
    fn mais_tocadas_e_favoritas_do_pc_para_o_celular() {
        let t = Tmp::new("est-pc");
        let (colecao, prontos) = (t.0.join("flacs"), t.0.join("Prontos"));
        let flac = colecao.join("Banda").join("Disco").join("01 - A.flac");
        let opus = prontos.join("Banda").join("Disco").join("01 - A.opus");
        for p in [&flac, &opus] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let faixas = [
            Tocada {
                caminho: flac.clone(),
                artista: "Banda".into(),
                album: "Disco".into(),
                titulo: "A".into(),
                duracao_ms: 215_000,
                vezes: 7,
                ultima: 86_400,
                amei: true,
            },
            Tocada {
                caminho: "C:/fora/x.flac".into(),
                vezes: 3,
                ..Default::default()
            },
        ];
        let d = do_pc(&faixas, &colecao, &prontos);
        let plays = d["plays"].as_array().unwrap();
        assert_eq!(plays.len(), 1, "fora da coleção não entra");
        assert_eq!(
            (
                &plays[0]["artist"],
                &plays[0]["count"],
                &plays[0]["last"],
                &plays[0]["path"]
            ),
            (
                &json!("Banda"),
                &json!(7),
                &json!("1970-01-02T00:00:00Z"),
                &json!("Banda/Disco/01 - A.opus")
            )
        );
        assert_eq!(d["favorites"][0]["title"], "A");
        let zero = jiff::Timestamp::UNIX_EPOCH;
        assert!(gravar_pc(&prontos, &d, zero).unwrap());
        assert!(
            !gravar_pc(&prontos, &d, zero + jiff::SignedDuration::from_secs(99)).unwrap(),
            "igual: não regrava"
        );
        let salvo: Value =
            serde_json::from_slice(&std::fs::read(prontos.join(AUDIOFILO).join(NOME_PC)).unwrap()).unwrap();
        assert!(salvo["plays"][0].get("flac").is_none());
        // o registro de conversões manda: Opus renomeado pelas tags
        let renomeado = prontos.join("Banda").join("Disco").join("A.opus");
        std::fs::rename(&opus, &renomeado).unwrap();
        let m = Manifesto::abrir(&prontos);
        m.registrar(&flac, &renomeado, None);
        m.gravar();
        assert_eq!(
            do_pc(&faixas, &colecao, &prontos)["plays"][0]["path"],
            "Banda/Disco/A.opus"
        );
    }

    #[test]
    fn faixas_do_celular_achadas_pelas_tags() {
        let colecao = Path::new("D:/flacs");
        let f = |rel: &str, album: &str| FaixaColecao {
            rel: rel.into(),
            artista: "Banda".into(),
            album: album.into(),
            titulo: "Canção Um".into(),
        };
        let faixas = [f("Banda/Disco/01.flac", "Disco"), f("Banda/Ao Vivo/01.flac", "Ao Vivo")];
        let dados = json!({"v": 1, "exported": "2026-12-04T10:00:00Z",
            "plays": [{"artist": "banda", "album": "Ao Vivo", "title": "cancao um", "count": 3, "seconds": 600},
                      {"artist": "Outra", "album": "X", "title": "Y", "count": 9}],
            "favorites": [{"artist": "Banda", "album": "Disco", "title": "Canção Um"}]});
        let r = resolver_celular(&dados, &faixas, colecao, 200);
        let titulos: Vec<&str> = r["plays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["title"].as_str().unwrap())
            .collect();
        assert_eq!(titulos, ["Y", "cancao um"], "mais tocadas primeiro");
        assert!(r["plays"][0]["path"].is_null());
        assert_eq!(
            r["plays"][1]["path"],
            json!(colecao.join("Banda/Ao Vivo/01.flac").to_string_lossy())
        );
        assert_eq!(
            r["favorites"][0]["path"],
            json!(colecao.join("Banda/Disco/01.flac").to_string_lossy())
        );
        assert_eq!((&r["matched"], &r["total"]), (&json!(2), &json!(3)));
        let t = Tmp::new("est-cel");
        std::fs::write(t.0.join("s.json"), br#"{"v": 2}"#).unwrap();
        assert!(ler_celular(&t.0.join("s.json")).is_none());
    }
}
