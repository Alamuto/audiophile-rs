//! `biblioteca.json` (porte do `library_albums`/`write_library_json`): índice leve do que existe no PC,
//! em `prontos/.audiofilo/biblioteca.json` (gzip). Vai ao celular pelo Syncthing; o Auxio lê para saber o
//! que já existe no PC sem rede.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::AUDIOFILO;
use core_model::texto::dobrar;

pub const NOME: &str = "biblioteca.json";

/// Uma faixa da coleção.
#[derive(Debug, Clone, PartialEq)]
pub struct Entrada {
    /// Relativo à coleção.
    pub rel: PathBuf,
    pub artista: String,
    pub album: String,
    /// "flac", "mp3"...
    pub ext: String,
    pub bits: Option<u32>,
    pub taxa: Option<u32>,
}

/// Uma linha por pasta de álbum: a = artista, b = álbum, n = faixas, q = qualidade, y = ano (do nome da
/// pasta), p = 1 se a versão do celular existe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub a: String,
    pub b: String,
    pub n: usize,
    pub q: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub y: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub p: Option<u8>,
}

/// O primeiro ano (19xx ou 20xx) que não encosta em outro dígito.
pub fn ano_no_nome(texto: &str) -> Option<i32> {
    let mut i = 0;
    let b = texto.as_bytes();
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let j = (i..b.len()).find(|&k| !b[k].is_ascii_digit()).unwrap_or(b.len());
            let run = &texto[i..j];
            if run.len() == 4 && (run.starts_with("19") || run.starts_with("20")) {
                return run.parse().ok();
            }
            i = j;
        } else {
            i += 1;
        }
    }
    None
}

fn mais_comum<'a>(v: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut conta: Vec<(&str, usize)> = Vec::new();
    for x in v.filter(|x| !x.is_empty()) {
        match conta.iter_mut().find(|(k, _)| *k == x) {
            Some((_, n)) => *n += 1,
            None => conta.push((x, 1)),
        }
    }
    let max = conta.iter().map(|(_, n)| *n).max()?;
    conta.into_iter().find(|(_, n)| *n == max).map(|(k, _)| k.to_owned())
}

/// "96" para 96000, "44.1" para 44100.
fn khz(taxa: u32) -> String {
    let s = format!("{:.3}", taxa as f64 / 1000.0);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Os álbuns da coleção, por artista, ano e álbum. Com `prontos`, marca os que já têm versão no celular.
pub fn albuns(entradas: &[Entrada], prontos: Option<&Path>) -> Vec<Album> {
    let mut pastas: BTreeMap<PathBuf, Vec<&Entrada>> = BTreeMap::new();
    for e in entradas {
        pastas
            .entry(e.rel.parent().map(Path::to_path_buf).unwrap_or_default())
            .or_default()
            .push(e);
    }
    let mut v: Vec<Album> = pastas
        .into_iter()
        .map(|(pasta, faixas)| {
            let artista = mais_comum(faixas.iter().map(|f| f.artista.as_str())).unwrap_or_default();
            let album = mais_comum(faixas.iter().map(|f| f.album.as_str())).unwrap_or_else(|| {
                pasta
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            let melhor = faixas
                .iter()
                .max_by_key(|f| (f.bits.unwrap_or(0), f.taxa.unwrap_or(0)))
                .expect("pasta com faixas");
            let mut q = melhor.ext.to_uppercase();
            if let (Some(b), Some(t)) = (melhor.bits.filter(|b| *b > 0), melhor.taxa.filter(|t| *t > 0)) {
                q.push_str(&format!(" {b}/{}", khz(t)));
            }
            Album {
                a: artista,
                b: album,
                n: faixas.len(),
                q,
                y: ano_no_nome(&pasta.to_string_lossy()),
                p: prontos.map(|p| u8::from(faixas.iter().any(|f| p.join(f.rel.with_extension("opus")).exists()))),
            }
        })
        .collect();
    v.sort_by_cached_key(|x| (dobrar(&x.a), x.y.unwrap_or(0), dobrar(&x.b)));
    v
}

fn ler_albuns(alvo: &Path) -> Option<Value> {
    let bytes = std::fs::read(alvo).ok()?;
    let mut texto = String::new();
    flate2::read::GzDecoder::new(bytes.as_slice())
        .read_to_string(&mut texto)
        .ok()?;
    serde_json::from_str::<Value>(&texto).ok()?.get("albums").cloned()
}

/// Grava `prontos/.audiofilo/biblioteca.json` só se a lista mudou. `true`: gravou.
pub fn gravar(entradas: &[Entrada], prontos: &Path, agora: jiff::Timestamp) -> std::io::Result<bool> {
    let lista = serde_json::to_value(albuns(entradas, Some(prontos))).unwrap_or_default();
    let alvo = prontos.join(AUDIOFILO).join(NOME);
    if ler_albuns(&alvo).as_ref() == Some(&lista) {
        return Ok(false);
    }
    let corpo = json!({"v": 1, "generated": agora.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(), "albums": lista});
    // sem data no cabeçalho do gzip (o `mtime=0` do Python): mesmo conteúdo, mesmos bytes
    let mut gz = flate2::GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), flate2::Compression::default());
    gz.write_all(serde_json::to_string(&corpo).unwrap_or_default().as_bytes())?;
    let dados = gz.finish()?;
    std::fs::create_dir_all(alvo.parent().unwrap_or(prontos))?;
    let tmp = alvo.with_file_name(format!("{NOME}.part"));
    std::fs::write(&tmp, dados)?;
    std::fs::rename(&tmp, &alvo)?;
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn e(rel: &str, artista: &str, album: &str, ext: &str, bits: Option<u32>, taxa: Option<u32>) -> Entrada {
        Entrada {
            rel: rel.into(),
            artista: artista.into(),
            album: album.into(),
            ext: ext.into(),
            bits,
            taxa,
        }
    }

    #[test]
    fn albuns_compactos_em_gzip_e_so_regrava_se_mudar() {
        let t = Tmp::new("bib-json");
        let prontos = t.0.join("Prontos");
        let lista = vec![
            e(
                "Artista/(1999) Álbum/01.flac",
                "Artista",
                "Álbum",
                "flac",
                Some(24),
                Some(96000),
            ),
            e(
                "Artista/(1999) Álbum/02.flac",
                "Artista",
                "Álbum",
                "flac",
                Some(16),
                Some(44100),
            ),
            e("Outro/Disco/01.mp3", "Outro", "Disco", "mp3", None, None),
        ];
        let opus = prontos.join("Artista").join("(1999) Álbum").join("01.opus");
        std::fs::create_dir_all(opus.parent().unwrap()).unwrap();
        std::fs::write(&opus, b"x").unwrap();
        let zero = jiff::Timestamp::UNIX_EPOCH;
        assert!(gravar(&lista, &prontos, zero).unwrap());
        let alvo = prontos.join(AUDIOFILO).join(NOME);
        let mut texto = String::new();
        flate2::read::GzDecoder::new(std::fs::read(&alvo).unwrap().as_slice())
            .read_to_string(&mut texto)
            .unwrap();
        let v: Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(
            (v["v"].clone(), v["generated"].clone()),
            (json!(1), json!("1970-01-01T00:00:00Z"))
        );
        assert_eq!(
            v["albums"],
            json!([
                {"a": "Artista", "b": "Álbum", "n": 2, "q": "FLAC 24/96", "y": 1999, "p": 1},
                {"a": "Outro", "b": "Disco", "n": 1, "q": "MP3", "p": 0}
            ])
        );
        assert!(!gravar(&lista, &prontos, zero + jiff::SignedDuration::from_secs(99)).unwrap());
        assert!(gravar(&lista[..2], &prontos, zero).unwrap());
    }

    #[test]
    fn anos_e_taxas() {
        assert_eq!(ano_no_nome("Banda/(1999) Disco"), Some(1999));
        assert_eq!(ano_no_nome("12019 x 2003"), Some(2003));
        assert_eq!(ano_no_nome("Disco 1"), None);
        assert_eq!(
            (khz(44100), khz(96000), khz(88200)),
            ("44.1".into(), "96".into(), "88.2".into())
        );
    }
}
