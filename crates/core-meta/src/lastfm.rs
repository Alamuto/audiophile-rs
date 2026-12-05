//! Last.fm: login pelo navegador (o programa nunca vê a senha), "tocando agora", scrobbles em lotes de
//! até 50 e "amei".
//!
//! A chave e o segredo da API são do usuário (last.fm/api/account/create): cada programa precisa da
//! sua, e usar a de outro programa seria se passar por ele. A chave de sessão que volta do login fica
//! no arquivo de credenciais do motor, nunca na configuração nem nos logs.

use md5::{Digest, Md5};
use serde_json::Value;

use crate::Escuta;
use crate::http::{self, ErroRede, s};

const API: &str = "https://ws.audioscrobbler.com/2.0/";

/// Chave e segredo da API do usuário.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Chaves {
    pub api: String,
    pub segredo: String,
}

impl Chaves {
    pub fn completas(&self) -> bool {
        self.api.trim().len() == 32 && self.segredo.trim().len() == 32
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ErroLastfm {
    #[error(transparent)]
    Rede(#[from] ErroRede),
    /// Erro do Last.fm, com o código da API.
    #[error("Last.fm: {1} (código {0})")]
    Api(i64, String),
}

impl ErroLastfm {
    /// A sessão não vale mais (o usuário revogou o acesso): precisa entrar de novo.
    pub fn sessao_invalida(&self) -> bool {
        matches!(self, ErroLastfm::Api(9, _))
    }
    /// Chave da API errada ou suspensa.
    pub fn chave_invalida(&self) -> bool {
        matches!(self, ErroLastfm::Api(10 | 26, _))
    }
    /// Vale tentar de novo depois.
    pub fn passageiro(&self) -> bool {
        match self {
            ErroLastfm::Rede(e) => e.passageiro(),
            ErroLastfm::Api(c, _) => matches!(c, 8 | 11 | 16 | 29),
        }
    }
}

pub type ResL<T> = Result<T, ErroLastfm>;

/// Assinatura da API: parâmetros em ordem de nome, nome e valor colados, mais o segredo, em MD5.
/// `format` e `callback` ficam de fora.
pub fn assinar(params: &[(String, String)], segredo: &str) -> String {
    let mut p: Vec<&(String, String)> = params
        .iter()
        .filter(|(k, _)| k != "format" && k != "callback")
        .collect();
    p.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut h = Md5::new();
    for (k, v) in p {
        h.update(k.as_bytes());
        h.update(v.as_bytes());
    }
    h.update(segredo.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn chamar(ch: &Chaves, metodo: &str, mut params: Vec<(String, String)>, post: bool) -> ResL<Value> {
    params.push(("method".into(), metodo.into()));
    params.push(("api_key".into(), ch.api.trim().into()));
    let sig = assinar(&params, ch.segredo.trim());
    params.push(("api_sig".into(), sig));
    params.push(("format".into(), "json".into()));
    let pares: Vec<(&str, &str)> = params.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let r = if post {
        http::post_form(API, &pares)?
    } else {
        http::get(API, &pares, &[])?
    };
    let v = r.json().map_err(|_| r.erro())?;
    if let Some(c) = v.get("error").and_then(Value::as_i64) {
        return Err(ErroLastfm::Api(c, s(&v, "message")));
    }
    if !r.ok() {
        return Err(r.erro().into());
    }
    Ok(v)
}

/// Passo 1 do login: um token para o usuário autorizar no navegador.
pub fn pedir_token(ch: &Chaves) -> ResL<String> {
    let v = chamar(ch, "auth.getToken", vec![], false)?;
    let t = s(&v, "token");
    if t.is_empty() {
        return Err(ErroRede::Formato("sem token".into()).into());
    }
    Ok(t)
}

/// Passo 2: a página do Last.fm onde o usuário autoriza.
pub fn url_autorizar(ch: &Chaves, token: &str) -> String {
    format!(
        "https://www.last.fm/api/auth/?api_key={}&token={}",
        ch.api.trim(),
        token
    )
}

/// Passo 3: depois de autorizado, a sessão (usuário, chave). `Api(14)`: ainda não autorizou.
pub fn sessao(ch: &Chaves, token: &str) -> ResL<(String, String)> {
    let v = chamar(ch, "auth.getSession", vec![("token".into(), token.into())], false)?;
    let sess = v.get("session").cloned().unwrap_or(Value::Null);
    let (u, k) = (s(&sess, "name"), s(&sess, "key"));
    if k.is_empty() {
        return Err(ErroRede::Formato("sem chave de sessão".into()).into());
    }
    Ok((u, k))
}

fn campos_da_escuta(e: &Escuta, sufixo: &str, com_hora: bool) -> Vec<(String, String)> {
    let mut v = vec![
        (format!("artist{sufixo}"), e.artista.clone()),
        (format!("track{sufixo}"), e.titulo.clone()),
    ];
    if !e.album.is_empty() {
        v.push((format!("album{sufixo}"), e.album.clone()));
    }
    if !e.artista_album.is_empty() && e.artista_album != e.artista {
        v.push((format!("albumArtist{sufixo}"), e.artista_album.clone()));
    }
    if e.duracao_s > 0 {
        v.push((format!("duration{sufixo}"), e.duracao_s.to_string()));
    }
    if !e.mbid.is_empty() {
        v.push((format!("mbid{sufixo}"), e.mbid.clone()));
    }
    if com_hora {
        v.push((format!("timestamp{sufixo}"), e.quando.to_string()));
    }
    v
}

pub fn tocando_agora(ch: &Chaves, sk: &str, e: &Escuta) -> ResL<()> {
    let mut p = campos_da_escuta(e, "", false);
    p.push(("sk".into(), sk.into()));
    chamar(ch, "track.updateNowPlaying", p, true).map(|_| ())
}

/// Envia até 50 escutas. Devolve quantas o Last.fm aceitou (as recusadas, por regra dele, não voltam).
pub fn scrobble(ch: &Chaves, sk: &str, escutas: &[Escuta]) -> ResL<usize> {
    let mut p = vec![("sk".to_owned(), sk.to_owned())];
    for (i, e) in escutas.iter().take(50).enumerate() {
        p.extend(campos_da_escuta(e, &format!("[{i}]"), true));
    }
    let v = chamar(ch, "track.scrobble", p, true)?;
    Ok(v.pointer("/scrobbles/@attr/accepted")
        .and_then(|a| a.as_u64().or_else(|| a.as_str().and_then(|x| x.parse().ok())))
        .unwrap_or(escutas.len() as u64) as usize)
}

pub fn amar(ch: &Chaves, sk: &str, artista: &str, titulo: &str, amada: bool) -> ResL<()> {
    let p = vec![
        ("artist".into(), artista.into()),
        ("track".into(), titulo.into()),
        ("sk".into(), sk.into()),
    ];
    let metodo = if amada { "track.love" } else { "track.unlove" };
    chamar(ch, metodo, p, true).map(|_| ())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn assinatura_igual_a_da_documentacao() {
        // api_keyxxxxmethodauth.getSessiontokenyyyy + segredo, em MD5
        let p = vec![
            ("token".to_owned(), "yyyy".to_owned()),
            ("method".to_owned(), "auth.getSession".to_owned()),
            ("api_key".to_owned(), "xxxx".to_owned()),
            ("format".to_owned(), "json".to_owned()),
        ];
        let mut h = Md5::new();
        h.update(b"api_keyxxxxmethodauth.getSessiontokenyyyysegredo");
        let esperado: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(assinar(&p, "segredo"), esperado);
    }

    #[test]
    fn lote_numerado() {
        let e = Escuta {
            artista: "A".into(),
            titulo: "T".into(),
            album: "Al".into(),
            artista_album: "A".into(),
            duracao_s: 200,
            quando: 1_700_000_000,
            mbid: String::new(),
        };
        let c = campos_da_escuta(&e, "[3]", true);
        assert!(c.contains(&("timestamp[3]".into(), "1700000000".into())));
        assert!(
            !c.iter().any(|(k, _)| k.starts_with("albumArtist")),
            "igual ao artista: fora"
        );
    }
}
