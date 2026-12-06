//! De onde vêm os dados: o MusicBrainz, o Cover Art Archive e o AcoustID pela internet, com as
//! respostas guardadas em disco ([`core_store::consultas::Consultas`]) e as capas numa pasta de cache.
//! O enriquecedor fala só com o traço [`Fonte`]; os testes trocam a internet por respostas prontas.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use core_store::consultas::Consultas;
use serde_json::Value;

/// As consultas que o enriquecedor faz. Erros são texto (a busca online é sempre um extra).
pub trait Fonte: Send + Sync {
    /// Busca de gravações (até 5), crua: `{"recordings": [...]}`.
    fn buscar_gravacoes(
        &self,
        titulo: Option<&str>,
        artista: Option<&str>,
        album: Option<&str>,
    ) -> Result<Value, String>;
    /// Lançamento por ID com os `inc` pedidos. `Ok(None)`: não existe.
    fn lancamento(&self, mbid: &str, inc: &str) -> Result<Option<Value>, String>;
    /// Gravação por ID com os `inc` pedidos. `Ok(None)`: não existe.
    fn gravacao(&self, mbid: &str, inc: &str) -> Result<Option<Value>, String>;
    /// Consulta ao AcoustID com a impressão já calculada.
    fn acoustid(&self, chave: &str, impressao: &str, duracao_s: u32) -> Result<Value, String>;
    /// Uma imagem pela URL. `Ok(None)`: não tem.
    fn capa(&self, url: &str) -> Result<Option<(Vec<u8>, String)>, String>;
}

/// Capas baixadas ficam 180 dias (a mesma serve para todas as faixas do álbum e para as próximas vezes).
pub const DIAS_CAPA: u64 = 180;
/// Respostas do MusicBrainz ficam 90 dias (como o `lookup_cache.py`).
pub const DIAS_CONSULTA: u64 = 90;

/// A internet de verdade.
pub struct Internet {
    pub consultas: Arc<Consultas>,
    pub pasta_capas: Option<PathBuf>,
}

impl Internet {
    /// Cache em `pasta/consultas.db` e capas em `pasta/capas`.
    pub fn em(pasta: &Path) -> Self {
        Internet {
            consultas: Arc::new(Consultas::abrir(
                &pasta.join("consultas.db"),
                Duration::from_secs(DIAS_CONSULTA * 86_400),
            )),
            pasta_capas: Some(pasta.join("capas")),
        }
    }

    /// Sem nada em disco (`--no-lookup-cache`).
    pub fn sem_cache() -> Self {
        Internet {
            consultas: Arc::new(Consultas::desligado()),
            pasta_capas: None,
        }
    }

    /// Resposta já vista não gasta requisição nem espera; erros nunca são guardados.
    fn com_cache(
        &self,
        tipo: &str,
        chave: &str,
        buscar: impl FnOnce() -> Result<Value, String>,
    ) -> Result<Value, String> {
        if let Some(v) = self
            .consultas
            .get(tipo, chave)
            .and_then(|t| serde_json::from_str(&t).ok())
        {
            return Ok(v);
        }
        let v = buscar()?;
        self.consultas.put(tipo, chave, &v.to_string());
        Ok(v)
    }

    fn arquivo_capa(&self, url: &str) -> Option<PathBuf> {
        let mut h = sha1_smol::Sha1::new();
        h.update(url.as_bytes());
        Some(self.pasta_capas.as_ref()?.join(format!("{}.img", h.digest())))
    }
}

pub fn mime_da_imagem(dados: &[u8]) -> &'static str {
    if dados.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else {
        "image/jpeg"
    }
}

impl Fonte for Internet {
    fn buscar_gravacoes(
        &self,
        titulo: Option<&str>,
        artista: Option<&str>,
        album: Option<&str>,
    ) -> Result<Value, String> {
        let chave = serde_json::json!({"recording": titulo, "artist": artista, "release": album, "limit": 5});
        self.com_cache("search_recordings", &chave.to_string(), || {
            core_meta::musicbrainz::buscar_gravacoes(titulo, artista, album).map_err(|e| e.to_string())
        })
    }

    fn lancamento(&self, mbid: &str, inc: &str) -> Result<Option<Value>, String> {
        let chave = serde_json::json!({"id": mbid, "inc": inc}).to_string();
        let v = self.com_cache("get_release_by_id", &chave, || {
            core_meta::musicbrainz::lancamento_bruto(mbid, inc)
                .map(|v| v.unwrap_or(Value::Null))
                .map_err(|e| e.to_string())
        })?;
        Ok((!v.is_null()).then_some(v))
    }

    fn gravacao(&self, mbid: &str, inc: &str) -> Result<Option<Value>, String> {
        let chave = serde_json::json!({"id": mbid, "inc": inc}).to_string();
        let v = self.com_cache("get_recording_by_id", &chave, || {
            core_meta::musicbrainz::gravacao_bruta(mbid, inc)
                .map(|v| v.unwrap_or(Value::Null))
                .map_err(|e| e.to_string())
        })?;
        Ok((!v.is_null()).then_some(v))
    }

    fn acoustid(&self, chave: &str, impressao: &str, duracao_s: u32) -> Result<Value, String> {
        core_meta::acoustid::consultar(chave, impressao, duracao_s).map_err(|e| e.to_string())
    }

    fn capa(&self, url: &str) -> Result<Option<(Vec<u8>, String)>, String> {
        let arq = self.arquivo_capa(url);
        if let Some(a) = &arq
            && let Ok(m) = std::fs::metadata(a)
            && m.modified()
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .is_some_and(|d| d.as_secs() <= DIAS_CAPA * 86_400)
            && let Ok(d) = std::fs::read(a)
            && !d.is_empty()
        {
            let mime = mime_da_imagem(&d).to_owned();
            return Ok(Some((d, mime)));
        }
        let r = core_meta::musicbrainz::capa_url(url).map_err(|e| e.to_string())?;
        if let (Some((dados, _)), Some(a)) = (&r, &arq) {
            // o cache é otimização: sem disco, só baixa de novo da próxima vez
            if let Some(p) = a.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let tmp = a.with_extension(format!("{}.tmp", std::process::id()));
            if std::fs::write(&tmp, dados).is_ok() {
                let _ = std::fs::rename(&tmp, a);
            }
        }
        Ok(r)
    }
}

/// Segundos de áudio que entram na impressão (os mesmos 120 s do `fpcalc`).
pub const SEGUNDOS_IMPRESSAO: f64 = 120.0;

/// A impressão digital do áudio (Chromaprint, algoritmo 2, o do `fpcalc`) comprimida em base64 e a
/// duração da faixa em segundos, calculadas pelo decodificador interno.
pub fn impressao(caminho: &Path) -> Result<(String, u32), String> {
    use base64::Engine;
    use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
    let mut dec = core_audio::decodificar::Decodificador::abrir(caminho).map_err(|e| e.to_string())?;
    let (taxa, canais) = (dec.taxa, dec.canais);
    if taxa == 0 || canais == 0 {
        return Err("sem áudio".into());
    }
    let cfg = Configuration::preset_test2();
    let mut fp = Fingerprinter::new(&cfg);
    fp.start(taxa, canais as u32).map_err(|e| format!("{e:?}"))?;
    let limite = (SEGUNDOS_IMPRESSAO * f64::from(taxa)) as u64 * canais as u64;
    let mut lidas: u64 = 0;
    let mut total_quadros: u64 = 0;
    let mut buf = Vec::new();
    let mut i16s = Vec::new();
    loop {
        buf.clear();
        let n = dec.ler(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total_quadros += n as u64;
        if lidas < limite {
            let falta = (limite - lidas) as usize;
            let parte = &buf[..buf.len().min(falta)];
            i16s.clear();
            i16s.extend(parte.iter().map(|&a| (a.clamp(-1.0, 1.0) * 32767.0).round() as i16));
            fp.consume(&i16s);
            lidas += parte.len() as u64;
        } else if dec.quadros_total.is_some() {
            break; // a duração vem do contêiner: não precisa ler o resto
        }
    }
    fp.finish();
    let quadros = dec.quadros_total.unwrap_or(total_quadros);
    let duracao = (quadros as f64 / f64::from(taxa)).round() as u32;
    let comprimida = FingerprintCompressor::from(&cfg).compress(fp.fingerprint());
    Ok((
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(comprimida),
        duracao,
    ))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::{Tmp, flac_ruido};

    #[test]
    fn impressao_de_um_flac() {
        let t = Tmp::new("impressao");
        let f = flac_ruido(&t.0.join("a.flac"), 12.0, None);
        let (fp, dur) = impressao(&f).unwrap();
        assert_eq!(dur, 12);
        // o formato do fpcalc: base64 sem "=", começando pelo algoritmo 2 ("AQ…")
        assert!(fp.starts_with("AQ"), "{}", &fp[..10.min(fp.len())]);
        assert!(!fp.contains('=') && fp.len() > 100);
        // determinística
        assert_eq!(impressao(&f).unwrap().0, fp);
    }

    #[test]
    fn mime_pela_assinatura() {
        assert_eq!(mime_da_imagem(b"\x89PNG\r\n\x1a\nxxxx"), "image/png");
        assert_eq!(mime_da_imagem(b"\xff\xd8\xff"), "image/jpeg");
    }
}
