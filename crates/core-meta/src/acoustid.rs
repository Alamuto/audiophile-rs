//! AcoustID: identificar uma música pela "impressão digital" do som, quando o arquivo não tem título
//! nem artista para buscar por texto (porte do `fingerprint_lookup` do Python, que usava o `pyacoustid`
//! e o `fpcalc`).
//!
//! A impressão é calculada por dentro (`core_pipeline::metadados::impressao`, com o `rusty-chromaprint`);
//! aqui só a consulta. Precisa de uma chave de aplicação gratuita, criada pelo próprio usuário em
//! acoustid.org (nunca embutimos chave de ninguém). Só saem do computador a impressão e a duração.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, ErroRede, Res, Ritmo, s};

const URL: &str = "https://api.acoustid.org/v2/lookup";
/// O AcoustID aceita até 3 requisições por segundo.
static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(350));

/// Uma gravação candidata.
#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    /// 0,0 a 1,0.
    pub pontuacao: f64,
    /// ID da gravação no MusicBrainz.
    pub gravacao: String,
    pub titulo: Option<String>,
    pub artista: Option<String>,
}

/// Consulta o AcoustID. `impressao` é a impressão comprimida em base64 (o formato do `fpcalc`).
pub fn consultar(chave: &str, impressao: &str, duracao_s: u32) -> Res<Value> {
    RITMO.esperar();
    let duracao = duracao_s.to_string();
    let r = http::post_form(
        URL,
        &[
            ("client", chave),
            ("duration", duracao.as_str()),
            ("fingerprint", impressao),
            ("meta", "recordings"),
            ("format", "json"),
        ],
    )?;
    let v = r.json().map_err(|_| r.erro())?;
    if s(&v, "status") != "ok" {
        let msg = v
            .get("error")
            .map(|e| s(e, "message"))
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| format!("status {}", s(&v, "status")));
        return Err(ErroRede::Status(r.status, msg));
    }
    Ok(v)
}

/// As gravações de uma resposta, da maior pontuação para a menor (como o `pyacoustid` com
/// `parse=True`): resultados sem gravação ligada são pulados.
pub fn achados(v: &Value) -> Vec<Achado> {
    let mut lista = Vec::new();
    for r in v.get("results").and_then(Value::as_array).into_iter().flatten() {
        let pontuacao = r.get("score").and_then(Value::as_f64).unwrap_or(0.0);
        for g in r.get("recordings").and_then(Value::as_array).into_iter().flatten() {
            let id = s(g, "id");
            if id.is_empty() {
                continue;
            }
            let artista = g.get("artists").and_then(Value::as_array).map(|a| {
                a.iter()
                    .enumerate()
                    .map(|(i, x)| {
                        let ligacao = x.get("joinphrase").and_then(Value::as_str);
                        let fim = i + 1 == a.len();
                        s(x, "name") + ligacao.unwrap_or(if fim { "" } else { "; " })
                    })
                    .collect::<String>()
            });
            lista.push(Achado {
                pontuacao,
                gravacao: id,
                titulo: g.get("title").and_then(Value::as_str).map(str::to_owned),
                artista: artista.filter(|a| !a.is_empty()),
            });
        }
    }
    lista.sort_by(|a, b| b.pontuacao.total_cmp(&a.pontuacao));
    lista
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_os_achados_em_ordem() {
        let v = json!({"status": "ok", "results": [
            {"id": "r1", "score": 0.61, "recordings": [{"id": "g1", "title": "Time",
                "artists": [{"name": "Pink Floyd"}]}]},
            {"id": "r0", "score": 0.4},
            {"id": "r2", "score": 0.97, "recordings": [{"id": "g2", "title": "Breathe",
                "artists": [{"name": "A", "joinphrase": " feat. "}, {"name": "B"}]},
                {"id": "g3"}]}
        ]});
        let a = achados(&v);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].gravacao, "g2");
        assert_eq!(a[0].artista.as_deref(), Some("A feat. B"));
        assert_eq!(a[1].gravacao, "g3");
        assert_eq!(a[1].titulo, None);
        assert_eq!(a[2].artista.as_deref(), Some("Pink Floyd"));
        assert!(achados(&json!({"status": "ok"})).is_empty());
    }
}
