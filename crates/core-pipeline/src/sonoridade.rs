//! Volume por etiqueta (porte do `replaygain.py`): mede o volume integrado (EBU R128, `ebur128`) e o
//! pico verdadeiro durante a própria conversão e grava o ajuste em etiquetas; o player aplica na hora de
//! tocar. Nada no áudio muda.
//!
//! ReplayGain 2.0 usa −18 LUFS (`REPLAYGAIN_*`); o Opus usa `R128_*` (RFC 7845), relativo a −23 LUFS, em
//! inteiros Q7.8, porque os players de Opus ignoram as etiquetas `REPLAYGAIN_*`.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use crate::arquivos::extensao;

pub const RG_REFERENCIA: f64 = -18.0;
pub const R128_REFERENCIA: f64 = -23.0;
/// O `ebur128` devolve −70 LUFS (ou menos) para silêncio.
pub const SILENCIO: f64 = -70.0;
/// Formatos que aceitam a etiqueta.
pub const FORMATOS: &[&str] = &["mp3", "flac", "ogg", "oga", "opus", "m4a"];

/// Uma medição.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sonoridade {
    /// Volume integrado.
    pub lufs: f64,
    /// Pico verdadeiro, linear (1,0 = 0 dBFS).
    pub pico: f64,
    /// Segundos (peso no cálculo do álbum).
    pub duracao: f64,
}

impl Sonoridade {
    /// A partir dos números do ffmpeg (`I` em LUFS e o pico em dBFS).
    pub fn de_db(lufs: f64, pico_db: f64, duracao: f64) -> Self {
        Sonoridade {
            lufs,
            pico: 10f64.powf(pico_db / 20.0),
            duracao,
        }
    }
}

/// Média de energia ponderada pela duração (não a média dos LUFS: uma faixa alta pesa mais, como no
/// ouvido). Sem o "gate" relativo do R128 sobre o álbum inteiro, como no Python.
pub fn album(faixas: &[Sonoridade]) -> Option<Sonoridade> {
    if faixas.is_empty() {
        return None;
    }
    let pesos: Vec<f64> = faixas
        .iter()
        .map(|t| if t.duracao > 0.0 { t.duracao } else { 1.0 })
        .collect();
    let soma: f64 = pesos.iter().sum();
    let energia = faixas
        .iter()
        .zip(&pesos)
        .map(|(t, w)| w * 10f64.powf(t.lufs / 10.0))
        .sum::<f64>()
        / soma;
    Some(Sonoridade {
        lufs: 10.0 * energia.log10(),
        pico: faixas.iter().map(|t| t.pico).fold(0.0, f64::max),
        duracao: soma,
    })
}

pub fn ganho_db(lufs: f64) -> f64 {
    RG_REFERENCIA - lufs
}

/// Ganho do Opus em Q7.8 (1/256 dB), no que cabe em 16 bits com sinal. Arredonda como o Python (meio
/// para o par).
pub fn r128(lufs: f64) -> i32 {
    ((R128_REFERENCIA - lufs) * 256.0)
        .round_ties_even()
        .clamp(-32768.0, 32767.0) as i32
}

/// As etiquetas a gravar, na ordem.
pub fn etiquetas(ext: &str, faixa: Option<&Sonoridade>, album: Option<&Sonoridade>) -> Vec<(String, String)> {
    let mut v = Vec::new();
    if ext.eq_ignore_ascii_case("opus") {
        if let Some(t) = faixa {
            v.push(("R128_TRACK_GAIN".into(), r128(t.lufs).to_string()));
        }
        if let Some(a) = album {
            v.push(("R128_ALBUM_GAIN".into(), r128(a.lufs).to_string()));
        }
        return v;
    }
    if let Some(t) = faixa {
        v.push(("REPLAYGAIN_TRACK_GAIN".into(), format!("{:+.2} dB", ganho_db(t.lufs))));
        v.push(("REPLAYGAIN_TRACK_PEAK".into(), format!("{:.6}", t.pico)));
    }
    if let Some(a) = album {
        v.push(("REPLAYGAIN_ALBUM_GAIN".into(), format!("{:+.2} dB", ganho_db(a.lufs))));
        v.push(("REPLAYGAIN_ALBUM_PEAK".into(), format!("{:.6}", a.pico)));
    }
    v
}

/// Mede durante a conversão: recebe as mesmas amostras que vão para o codificador.
pub struct Medidor {
    ebu: ebur128::EbuR128,
    canais: u32,
    quadros: u64,
    taxa: u32,
}

impl Medidor {
    pub fn novo(taxa: u32, canais: usize) -> Result<Self, String> {
        let modo = ebur128::Mode::I | ebur128::Mode::TRUE_PEAK;
        let ebu = ebur128::EbuR128::new(canais as u32, taxa, modo).map_err(|e| format!("medidor de volume: {e}"))?;
        Ok(Medidor {
            ebu,
            canais: canais as u32,
            quadros: 0,
            taxa,
        })
    }

    pub fn somar(&mut self, amostras: &[f32]) -> Result<(), String> {
        self.quadros += amostras.len() as u64 / u64::from(self.canais);
        self.ebu
            .add_frames_f32(amostras)
            .map_err(|e| format!("medidor de volume: {e}"))
    }

    /// `Ok(None)`: áudio silencioso.
    pub fn resultado(&self) -> Result<Option<Sonoridade>, String> {
        let lufs = self
            .ebu
            .loudness_global()
            .map_err(|e| format!("medidor de volume: {e}"))?;
        let mut pico = 0f64;
        for c in 0..self.canais {
            pico = pico.max(self.ebu.true_peak(c).map_err(|e| format!("medidor de volume: {e}"))?);
        }
        if !lufs.is_finite() || lufs <= SILENCIO || pico <= 0.0 {
            return Ok(None);
        }
        Ok(Some(Sonoridade {
            lufs,
            pico,
            duracao: self.quadros as f64 / f64::from(self.taxa),
        }))
    }
}

// Ler e gravar ------------------------------------------------------------------------------------

const CHAVES: &[&str] = &[
    "R128_TRACK_GAIN",
    "R128_ALBUM_GAIN",
    "REPLAYGAIN_TRACK_GAIN",
    "REPLAYGAIN_TRACK_PEAK",
    "REPLAYGAIN_ALBUM_GAIN",
    "REPLAYGAIN_ALBUM_PEAK",
];

fn lofty_chave(nome: &str) -> Option<lofty::tag::ItemKey> {
    use lofty::tag::ItemKey;
    Some(match nome {
        "REPLAYGAIN_TRACK_GAIN" => ItemKey::ReplayGainTrackGain,
        "REPLAYGAIN_TRACK_PEAK" => ItemKey::ReplayGainTrackPeak,
        "REPLAYGAIN_ALBUM_GAIN" => ItemKey::ReplayGainAlbumGain,
        "REPLAYGAIN_ALBUM_PEAK" => ItemKey::ReplayGainAlbumPeak,
        "R128_TRACK_GAIN" => ItemKey::R128TrackGain,
        "R128_ALBUM_GAIN" => ItemKey::R128AlbumGain,
        _ => return None,
    })
}

/// Troca (ou acrescenta) etiquetas `CHAVE=valor` num arquivo convertido. `Ok(false)` se o formato não
/// aceita (WAV) ou se não havia nada a mudar.
pub fn gravar_etiquetas(caminho: &Path, novas: &[(String, String)]) -> Result<bool, String> {
    if novas.is_empty() {
        return Ok(false);
    }
    let ext = extensao(caminho);
    let trocar = |linhas: &mut Vec<Vec<u8>>| {
        let mut mudou = false;
        for (k, v) in novas {
            mudou |= core_library::flac_comentario::trocar(linhas, k, std::slice::from_ref(v));
        }
        mudou
    };
    match ext.as_str() {
        "opus" => crate::ogg::editar_tags(caminho, trocar).map_err(|e| e.to_string()),
        "flac" => core_library::flac_comentario::editar(caminho, trocar).map_err(|e| e.to_string()),
        "mp3" | "m4a" | "ogg" | "oga" => {
            use lofty::config::WriteOptions;
            use lofty::file::TaggedFileExt;
            use lofty::tag::TagExt;
            let mut f = lofty::read_from_path(caminho).map_err(|e| e.to_string())?;
            let tipo = f.primary_tag_type();
            if f.tag(tipo).is_none() {
                f.insert_tag(lofty::tag::Tag::new(tipo));
            }
            let tag = f.tag_mut(tipo).expect("acabou de criar");
            let mut mudou = false;
            for (k, v) in novas {
                let Some(chave) = lofty_chave(k) else { continue };
                if tag.get_string(chave) != Some(v.as_str()) {
                    tag.insert_text(chave, v.clone());
                    mudou = true;
                }
            }
            if mudou {
                tag.save_to_path(caminho, WriteOptions::default())
                    .map_err(|e| e.to_string())?;
            }
            Ok(mudou)
        }
        _ => Ok(false),
    }
}

/// O que o arquivo já tem gravado, para o ganho de álbum.
#[derive(Debug, Clone)]
pub struct Gravada {
    pub caminho: PathBuf,
    /// (artista do álbum, álbum), em minúsculas.
    pub album: (String, String),
    pub sonoridade: Sonoridade,
    /// O ganho de álbum gravado hoje (para não regravar à toa).
    pub valor_album: Option<String>,
}

fn db(texto: &str) -> Option<f64> {
    texto.to_ascii_lowercase().replace("db", "").trim().parse().ok()
}

/// Lê de um arquivo convertido o ReplayGain da faixa e o álbum a que ela pertence.
pub fn ler_gravada(caminho: &Path) -> Option<Gravada> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{Accessor, ItemKey};
    let ext = extensao(caminho);
    if !FORMATOS.contains(&ext.as_str()) {
        return None;
    }
    let f = lofty::read_from_path(caminho).ok()?;
    let duracao = f.properties().duration().as_secs_f64();
    let tag = f.primary_tag().or_else(|| f.first_tag())?;
    let album = tag.album()?.trim().to_owned();
    if album.is_empty() {
        return None; // sem álbum não há como saber com quem a faixa forma um álbum
    }
    let artista = tag
        .get_string(ItemKey::AlbumArtist)
        .map(str::to_owned)
        .or_else(|| tag.artist().map(|a| a.into_owned()))
        .unwrap_or_default();
    let texto = |k: &str| lofty_chave(k).and_then(|c| tag.get_string(c).map(str::to_owned));
    let (lufs, pico, valor_album) = if ext == "opus" {
        let g: i32 = texto("R128_TRACK_GAIN")?.trim().parse().ok()?;
        (R128_REFERENCIA - f64::from(g) / 256.0, 0.0, texto("R128_ALBUM_GAIN"))
    } else {
        let g = db(&texto("REPLAYGAIN_TRACK_GAIN")?)?;
        let pico = texto("REPLAYGAIN_TRACK_PEAK")
            .and_then(|p| p.trim().parse().ok())
            .unwrap_or(0.0);
        (RG_REFERENCIA - g, pico, texto("REPLAYGAIN_ALBUM_GAIN"))
    };
    Some(Gravada {
        caminho: caminho.to_path_buf(),
        album: (artista.to_lowercase(), album.to_lowercase()),
        sonoridade: Sonoridade { lufs, pico, duracao },
        valor_album,
    })
}

fn valor_album(ext: &str, a: &Sonoridade) -> String {
    etiquetas(ext, None, Some(a))
        .into_iter()
        .find(|(k, _)| k.ends_with("_ALBUM_GAIN"))
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// Depois do lote: grava o ganho de álbum de cada álbum (tag de álbum + artista do álbum, na mesma pasta)
/// que recebeu faixa nova. As faixas do mesmo álbum convertidas antes também entram (o valor delas é lido
/// das etiquetas). Só regrava o que mudou. Devolve quantos álbuns foram gravados.
pub fn aplicar_album(novas: &[PathBuf], cancelar: &std::sync::atomic::AtomicBool) -> usize {
    aplicar_album_em(novas, &|_| true, cancelar).0
}

/// O mesmo, só entre os arquivos que `pode` aceita (os outros não são lidos na conta nem regravados).
/// Devolve também os arquivos regravados.
pub fn aplicar_album_em(
    novas: &[PathBuf],
    pode: &dyn Fn(&Path) -> bool,
    cancelar: &std::sync::atomic::AtomicBool,
) -> (usize, Vec<PathBuf>) {
    let mut regravados = Vec::new();
    let mut por_pasta: BTreeMap<PathBuf, HashSet<PathBuf>> = BTreeMap::new();
    for p in novas {
        if let Some(d) = p.parent() {
            por_pasta.entry(d.to_path_buf()).or_default().insert(p.clone());
        }
    }
    let mut feitos = 0;
    for (pasta, frescas) in por_pasta {
        if cancelar.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let Ok(ler) = std::fs::read_dir(&pasta) else { continue };
        let mut arquivos: Vec<PathBuf> = ler
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && FORMATOS.contains(&extensao(p).as_str()) && pode(p))
            .collect();
        arquivos.sort();
        let mut albuns: BTreeMap<(String, String), Vec<Gravada>> = BTreeMap::new();
        for f in &arquivos {
            if let Some(g) = ler_gravada(f) {
                albuns.entry(g.album.clone()).or_default().push(g);
            }
        }
        for membros in albuns.values() {
            if !membros.iter().any(|m| frescas.contains(&m.caminho)) {
                continue;
            }
            let Some(a) = album(&membros.iter().map(|m| m.sonoridade).collect::<Vec<_>>()) else {
                continue;
            };
            let mut ok = true;
            for m in membros {
                let ext = extensao(&m.caminho);
                if m.valor_album.as_deref() == Some(valor_album(&ext, &a).as_str()) {
                    continue;
                }
                let gravou = gravar_etiquetas(&m.caminho, &etiquetas(&ext, None, Some(&a))).is_ok();
                if gravou {
                    regravados.push(m.caminho.clone());
                }
                ok &= gravou;
            }
            feitos += usize::from(ok);
        }
    }
    (feitos, regravados)
}

/// Etiquetas de volume que não devem ser copiadas da fonte (seriam de outra medição).
pub fn e_etiqueta_de_volume(chave: &str) -> bool {
    CHAVES.iter().any(|k| k.eq_ignore_ascii_case(chave))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contas_do_python() {
        // valores conferidos com o replaygain.py
        assert_eq!(r128(-16.0), -1792);
        assert_eq!(r128(-23.0), 0);
        assert_eq!(r128(-200.0), 32767);
        // meio para o par, como o round() do Python: (−23 − (−22.998046875)) × 256 = −0,5 → 0
        assert_eq!(r128(-22.998_046_875), 0);
        let e = etiquetas(
            "flac",
            Some(&Sonoridade {
                lufs: -9.5,
                pico: 0.98765432,
                duracao: 1.0,
            }),
            None,
        );
        assert_eq!(e[0], ("REPLAYGAIN_TRACK_GAIN".into(), "-8.50 dB".into()));
        assert_eq!(e[1], ("REPLAYGAIN_TRACK_PEAK".into(), "0.987654".into()));
        let o = etiquetas(
            "opus",
            None,
            Some(&Sonoridade {
                lufs: -14.0,
                pico: 1.0,
                duracao: 1.0,
            }),
        );
        assert_eq!(o, [("R128_ALBUM_GAIN".to_string(), "-2304".to_string())]);
        assert_eq!(
            etiquetas(
                "flac",
                Some(&Sonoridade {
                    lufs: -20.0,
                    pico: 0.5,
                    duracao: 1.0
                }),
                None
            )[0]
            .1,
            "+2.00 dB"
        );
    }

    #[test]
    fn album_pela_energia() {
        let a = Sonoridade {
            lufs: -10.0,
            pico: 0.9,
            duracao: 100.0,
        };
        let b = Sonoridade {
            lufs: -20.0,
            pico: 0.5,
            duracao: 100.0,
        };
        let m = album(&[a, b]).unwrap();
        // média de energia: 10·log10((10^-1 + 10^-2)/2) = −12,596
        assert!((m.lufs - -12.596).abs() < 0.001, "{}", m.lufs);
        assert_eq!(m.pico, 0.9);
        assert_eq!(m.duracao, 200.0);
        assert!(album(&[]).is_none());
    }

    #[test]
    fn medidor_seno_e_silencio() {
        // seno de 1 kHz a −20 dBFS de pico em estéreo: −20 + 3,01 (seno RMS) − 3,01 (K) + 3,01 (2 canais) ≈ −20 LUFS
        let taxa = 48_000;
        let amp = 10f32.powf(-20.0 / 20.0);
        let mut m = Medidor::novo(taxa, 2).unwrap();
        let v: Vec<f32> = (0..taxa * 5)
            .flat_map(|i| {
                let s = (i as f32 * 1000.0 * std::f32::consts::TAU / taxa as f32).sin() * amp;
                [s, s]
            })
            .collect();
        m.somar(&v).unwrap();
        let r = m.resultado().unwrap().unwrap();
        assert!((r.lufs - -20.0).abs() < 0.3, "{}", r.lufs);
        assert!((r.pico - f64::from(amp)).abs() < 0.01, "{}", r.pico);
        assert!((r.duracao - 5.0).abs() < 1e-9);
        let mut s = Medidor::novo(taxa, 1).unwrap();
        s.somar(&vec![0.0; 48_000]).unwrap();
        assert!(s.resultado().unwrap().is_none());
    }
}
