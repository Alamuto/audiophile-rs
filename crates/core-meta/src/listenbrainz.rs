//! ListenBrainz: só um token do usuário (listenbrainz.org/settings), sem registro de programa.
//! "Tocando agora", escutas (uma ou em lote) e "amei" (precisa do ID da gravação no MusicBrainz).

use serde_json::{Value, json};

use crate::Escuta;
use crate::http::{self, Res};

const API: &str = "https://api.listenbrainz.org/1";

fn auth(token: &str) -> String {
    format!("Token {}", token.trim())
}

/// Confere o token. `Ok(Some(usuario))` se vale; `Ok(None)` se o serviço disse que não.
pub fn validar(token: &str) -> Res<Option<String>> {
    let a = auth(token);
    let r = http::get(&format!("{API}/validate-token"), &[], &[("Authorization", &a)])?;
    let v = r.json_ok()?;
    if v.get("valid").and_then(Value::as_bool) == Some(true) {
        Ok(Some(http::s(&v, "user_name")))
    } else {
        Ok(None)
    }
}

/// O corpo de `submit-listens`.
pub fn corpo(tipo: &str, escutas: &[Escuta]) -> Value {
    let itens: Vec<Value> = escutas
        .iter()
        .map(|e| {
            let mut extra = json!({
                "media_player": "Audiophile",
                "submission_client": "Audiophile",
                "submission_client_version": env!("CARGO_PKG_VERSION"),
            });
            if e.duracao_s > 0 {
                extra["duration_ms"] = json!(u64::from(e.duracao_s) * 1000);
            }
            if !e.mbid.is_empty() {
                extra["recording_mbid"] = json!(e.mbid);
            }
            let mut meta = json!({
                "artist_name": e.artista,
                "track_name": e.titulo,
                "additional_info": extra,
            });
            if !e.album.is_empty() {
                meta["release_name"] = json!(e.album);
            }
            let mut item = json!({ "track_metadata": meta });
            if tipo != "playing_now" {
                item["listened_at"] = json!(e.quando);
            }
            item
        })
        .collect();
    json!({ "listen_type": tipo, "payload": itens })
}

/// `playing_now` (uma), `single` (uma) ou `import` (até 1000).
pub fn enviar(token: &str, tipo: &str, escutas: &[Escuta]) -> Res<()> {
    if escutas.is_empty() {
        return Ok(());
    }
    let a = auth(token);
    let r = http::post_json(
        &format!("{API}/submit-listens"),
        &[("Authorization", &a)],
        &corpo(tipo, escutas),
    )?;
    r.json_ok().map(|_| ())
}

/// "Amei" (1) ou neutro (0) para uma gravação do MusicBrainz.
pub fn amar(token: &str, mbid_gravacao: &str, amada: bool) -> Res<()> {
    let a = auth(token);
    let r = http::post_json(
        &format!("{API}/feedback/recording-feedback"),
        &[("Authorization", &a)],
        &json!({ "recording_mbid": mbid_gravacao, "score": i32::from(amada) }),
    )?;
    r.json_ok().map(|_| ())
}

/// O ListenBrainz pede no máximo uma chamada por segundo de cada programa.
static RITMO: http::Ritmo = http::Ritmo::novo(std::time::Duration::from_millis(1100));

/// Uma gravação popular de um artista (o que mais se ouve dele no ListenBrainz).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Popular {
    pub mbid: String,
    pub titulo: String,
    pub album: String,
    pub duracao_ms: u64,
    /// escutas no ListenBrainz, de todo mundo
    pub escutas: u64,
}

/// As gravações mais ouvidas do artista (pelo ID dele no MusicBrainz), sem conta: a consulta leva só o ID do
/// artista, nada de quem usa o app.
pub fn populares_do_artista(mbid_artista: &str) -> Res<Vec<Popular>> {
    RITMO.esperar();
    let r = http::get(
        &format!("{API}/popularity/top-recordings-for-artist/{}", mbid_artista.trim()),
        &[],
        &[],
    )?;
    if r.status == 400 {
        // ID que o ListenBrainz não conhece: sem dados, não é erro de rede
        return Ok(Vec::new());
    }
    Ok(populares_de(&r.json_ok()?))
}

/// Lê a resposta de `top-recordings-for-artist`: uma lista, a mais ouvida primeiro.
pub fn populares_de(v: &Value) -> Vec<Popular> {
    let Some(l) = v.as_array() else { return Vec::new() };
    let mut out: Vec<Popular> = l
        .iter()
        .map(|i| Popular {
            mbid: http::s(i, "recording_mbid"),
            titulo: http::s(i, "recording_name"),
            album: http::s(i, "release_name"),
            duracao_ms: i.get("length").and_then(Value::as_u64).unwrap_or(0),
            escutas: i.get("total_listen_count").and_then(Value::as_u64).unwrap_or(0),
        })
        .filter(|p| !p.titulo.trim().is_empty())
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.escutas));
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_as_populares() {
        let v = json!([
            {"artist_mbids": ["a"], "artist_name": "X", "length": 200000, "recording_mbid": "r2",
             "recording_name": "Segunda", "release_name": "Disco", "total_listen_count": 10, "total_user_count": 3},
            {"recording_mbid": "r1", "recording_name": "Primeira", "release_name": "Disco",
             "total_listen_count": 99, "length": null},
            {"recording_mbid": "r3", "recording_name": "  ", "total_listen_count": 500}
        ]);
        let p = populares_de(&v);
        assert_eq!(p.len(), 2, "sem título não entra");
        assert_eq!(p[0].titulo, "Primeira", "a mais ouvida primeiro");
        assert_eq!(p[0].duracao_ms, 0);
        assert_eq!(p[1].duracao_ms, 200_000);
        assert_eq!(p[1].mbid, "r2");
        assert!(populares_de(&json!({"erro": 1})).is_empty());
    }

    #[test]
    fn corpo_das_escutas() {
        let e = Escuta {
            artista: "A".into(),
            titulo: "T".into(),
            album: String::new(),
            artista_album: String::new(),
            duracao_s: 180,
            quando: 1_700_000_000,
            mbid: "m".into(),
        };
        let agora = corpo("playing_now", std::slice::from_ref(&e));
        assert!(agora["payload"][0].get("listened_at").is_none());
        let um = corpo("single", &[e]);
        assert_eq!(um["payload"][0]["listened_at"], 1_700_000_000);
        assert_eq!(
            um["payload"][0]["track_metadata"]["additional_info"]["duration_ms"],
            180_000
        );
        assert!(um["payload"][0]["track_metadata"].get("release_name").is_none());
    }
}
