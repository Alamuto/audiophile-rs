//! Letras do LRCLIB (lrclib.net): aberto, sem chave, com letras sincronizadas feitas pela comunidade.
//!
//! Primeiro a busca exata (artista, título, álbum, duração); se não achar, a busca livre, escolhendo o
//! resultado de duração mais próxima (até 3 s de diferença, para não trazer a letra de outra versão).

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo};

const BASE: &str = "https://lrclib.net/api";
static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(1000));

/// Letra achada online.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LetraOnline {
    /// LRC com tempos, se houver.
    pub sincronizada: Option<String>,
    /// Texto puro.
    pub simples: Option<String>,
    /// A faixa é instrumental (não tem letra, e isso é uma resposta).
    pub instrumental: bool,
}

impl LetraOnline {
    pub fn vazia(&self) -> bool {
        self.sincronizada.is_none() && self.simples.is_none() && !self.instrumental
    }
}

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn de_json(v: &Value) -> LetraOnline {
    LetraOnline {
        sincronizada: texto(v, "syncedLyrics"),
        simples: texto(v, "plainLyrics"),
        instrumental: v.get("instrumental").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// Entre os resultados da busca livre, o de duração mais próxima (até 3 s), preferindo os sincronizados.
pub fn escolher(resultados: &[Value], duracao_s: u32) -> Option<LetraOnline> {
    resultados
        .iter()
        .filter_map(|r| {
            let d = r.get("duration").and_then(Value::as_f64)?;
            let dif = (d - f64::from(duracao_s)).abs();
            (duracao_s == 0 || dif <= 3.0).then(|| {
                let l = de_json(r);
                // menor é melhor: sincronizada ganha; depois, a duração mais próxima
                let peso = if l.sincronizada.is_some() { 0.0 } else { 10.0 } + dif;
                (peso, l)
            })
        })
        .filter(|(_, l)| !l.vazia())
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, l)| l)
}

/// Procura a letra. `Ok(None)`: o serviço respondeu e não tem.
pub fn buscar(artista: &str, titulo: &str, album: &str, duracao_s: u32) -> Res<Option<LetraOnline>> {
    let artista = http::primeiro_artista(artista);
    if artista.is_empty() || titulo.trim().is_empty() {
        return Ok(None);
    }
    let dur = duracao_s.to_string();
    let mut q = vec![("artist_name", artista.as_str()), ("track_name", titulo)];
    if !album.is_empty() {
        q.push(("album_name", album));
    }
    if duracao_s > 0 {
        q.push(("duration", dur.as_str()));
    }
    RITMO.esperar();
    let r = http::get(&format!("{BASE}/get"), &q, &[])?;
    if r.ok() {
        let l = de_json(&r.json()?);
        if !l.vazia() {
            return Ok(Some(l));
        }
    } else if r.status != 404 {
        return Err(r.erro());
    }
    // busca livre, com o título limpo
    let limpo = http::limpar_titulo(titulo);
    RITMO.esperar();
    let r = http::get(
        &format!("{BASE}/search"),
        &[("track_name", limpo.as_str()), ("artist_name", artista.as_str())],
        &[],
    )?;
    let v = r.json_ok()?;
    Ok(v.as_array().and_then(|a| escolher(a, duracao_s)))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn escolhe_a_sincronizada_de_duracao_proxima() {
        let r = vec![
            json!({"duration": 200.0, "plainLyrics": "a", "syncedLyrics": null}),
            json!({"duration": 202.0, "plainLyrics": "b", "syncedLyrics": "[00:01.00]b"}),
            json!({"duration": 260.0, "plainLyrics": "c", "syncedLyrics": "[00:01.00]c"}),
        ];
        let l = escolher(&r, 201).unwrap();
        assert_eq!(l.simples.as_deref(), Some("b"));
        assert!(escolher(&r, 100).is_none(), "nenhuma perto de 100 s");
        let inst = vec![json!({"duration": 100.0, "instrumental": true})];
        assert!(escolher(&inst, 100).unwrap().instrumental);
    }
}
