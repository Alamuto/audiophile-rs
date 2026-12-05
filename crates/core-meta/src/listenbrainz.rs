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

#[cfg(test)]
mod testes {
    use super::*;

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
