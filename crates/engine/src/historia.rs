//! Retorno R9, item 24: a história curta de um álbum (o resumo da Wikipédia do álbum, no idioma da
//! interface, depois inglês e português), achada pelo MusicBrainz e pelo Wikidata. Só quando há
//! fonte; guardada em `historias/` na pasta de dados para não perguntar de novo.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::Motor;

/// O resumo de um álbum (vazio: procurado e não achado).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Historia {
    pub texto: String,
    pub url: String,
    pub idioma: String,
    /// o idioma da interface quando foi buscada (outro idioma: busca de novo)
    pub pedido_em: String,
    /// segundos Unix
    pub quando: u64,
}

/// Não achar vale por 30 dias; achar, para sempre (até mudar o idioma).
const DE_NOVO_S: u64 = 30 * 24 * 3600;

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn arquivo(motor: &Motor, artista: &str, album: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (core_meta::http::dobrar(artista), core_meta::http::dobrar(album)).hash(&mut h);
    motor.locais().historias().join(format!("{:016x}.json", h.finish()))
}

/// A história guardada, se ainda vale para o idioma de agora.
pub fn guardada(motor: &Motor, artista: &str, album: &str) -> Option<Historia> {
    let idioma = motor.config().interface.idioma.clone();
    let h: Historia = serde_json::from_slice(&std::fs::read(arquivo(motor, artista, album)).ok()?).ok()?;
    let vale = if h.texto.is_empty() {
        h.quando + DE_NOVO_S > agora()
    } else {
        h.pedido_em == idioma
    };
    vale.then_some(h)
}

/// Busca na rede (bloqueia: chamar fora da interface) e guarda. `Ok` com texto vazio: não há.
pub fn buscar(motor: &Motor, artista: &str, album: &str) -> Result<Historia, core_meta::http::ErroRede> {
    if let Some(h) = guardada(motor, artista, album) {
        return Ok(h);
    }
    let idioma = motor.config().interface.idioma.clone();
    let mut h = Historia {
        pedido_em: idioma.clone(),
        quando: agora(),
        ..Default::default()
    };
    if let Some(q) = core_meta::musicbrainz::wikidata_do_album(artista, album)?
        && let Some(ent) = core_meta::wikidata::entidade(&q)?
    {
        for (lang, titulo) in ent.ordem_resumo(&idioma) {
            if let Some(r) = core_meta::wikidata::resumo(&lang, &titulo)? {
                h.texto = r.texto;
                h.url = r.url;
                h.idioma = r.idioma;
                break;
            }
        }
    }
    let f = arquivo(motor, artista, album);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(b) = serde_json::to_vec(&h) {
        let _ = std::fs::write(f, b);
    }
    Ok(h)
}
