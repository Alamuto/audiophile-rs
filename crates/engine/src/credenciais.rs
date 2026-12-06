//! Segredos dos serviços (chave e segredo da API do Last.fm, sessão, token do ListenBrainz), num
//! arquivo à parte na pasta de dados: a configuração pode ser copiada ou mostrada sem expor nada.
//! Nunca vão para os logs.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Credenciais {
    pub lastfm: CredLastfm,
    pub listenbrainz: CredListenBrainz,
    pub soulseek: CredSoulseek,
    pub acoustid: CredAcoustId,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredLastfm {
    pub chave_api: String,
    pub segredo: String,
    pub sessao: String,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredListenBrainz {
    pub token: String,
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredSoulseek {
    pub senha: String,
}

/// Chave de aplicação do AcoustID (criada pelo usuário em acoustid.org; nunca vem embutida).
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CredAcoustId {
    pub chave: String,
}

// sem `Debug` derivado: um `{:?}` por engano não pode imprimir segredo
impl std::fmt::Debug for Credenciais {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credenciais")
            .field("lastfm_chaves", &(!self.lastfm.chave_api.is_empty()))
            .field("lastfm_sessao", &(!self.lastfm.sessao.is_empty()))
            .field("listenbrainz_token", &(!self.listenbrainz.token.is_empty()))
            .field("soulseek_senha", &(!self.soulseek.senha.is_empty()))
            .field("acoustid_chave", &(!self.acoustid.chave.is_empty()))
            .finish()
    }
}

const CABECALHO: &str = "\
# Segredos dos serviços do Audiophile. Não compartilhe este arquivo.

";

impl Credenciais {
    pub fn ler(caminho: &Path) -> Self {
        std::fs::read_to_string(caminho)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn gravar(&self, caminho: &Path) -> std::io::Result<()> {
        if let Some(p) = caminho.parent() {
            std::fs::create_dir_all(p)?;
        }
        let corpo = toml::to_string_pretty(self).expect("credenciais sempre serializam");
        let tmp = caminho.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("{CABECALHO}{corpo}"))?;
        std::fs::rename(&tmp, caminho)
    }

    pub fn chaves_lastfm(&self) -> core_meta::lastfm::Chaves {
        core_meta::lastfm::Chaves {
            api: self.lastfm.chave_api.clone(),
            segredo: self.lastfm.segredo.clone(),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn debug_nao_mostra_segredo() {
        let mut c = Credenciais::default();
        c.listenbrainz.token = "segredo-de-verdade".into();
        c.soulseek.senha = "senha-de-verdade".into();
        c.acoustid.chave = "chave-de-verdade".into();
        let d = format!("{c:?}");
        assert!(!d.contains("segredo-de-verdade"));
        assert!(!d.contains("senha-de-verdade"));
        assert!(!d.contains("chave-de-verdade"));
        assert!(d.contains("listenbrainz_token: true"));
        let dir = std::env::temp_dir().join(format!("audiophile-cred-{}", std::process::id()));
        let p = dir.join("credenciais.toml");
        c.gravar(&p).unwrap();
        assert_eq!(Credenciais::ler(&p), c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
