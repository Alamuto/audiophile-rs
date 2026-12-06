//! Avaliação (estrelas) lida das tags e gravada de volta nos arquivos.
//!
//! Formatos:
//! - Vorbis comments (FLAC, Ogg, Opus): `RATING` de 0 a 100, 20 por estrela (o estilo do MusicBee, o
//!   mais lido por outros players). Na leitura também valem `RATING` de 1 a 5 e `RATING:email`.
//! - ID3v2 (MP3, WAV, AIFF): quadro `POPM` com o e-mail do Windows Media Player, o que o Explorer e o
//!   Dopamine leem (1, 64, 128, 196, 255).
//!
//! A gravação usa o tipo de cada formato, nunca a tag genérica do `lofty`: salvar a genérica
//! reescreveria o bloco de tags só com os campos que ela conhece e apagaria os outros.

use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom};
use std::path::Path;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;

use lofty::id3::v2::{Frame, Id3v2Tag, PopularimeterFrame};
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mpeg::MpegFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OpusFile, VorbisFile};
use lofty::tag::{ItemKey, Tag};

const EMAIL_WMP: &str = "Windows Media Player 9 Series";

/// Estrelas (0 a 5) a partir de um valor cru: 1 a 5 já são estrelas; até 100 é a escala de 0 a 100.
pub fn estrelas_de_valor(v: u32) -> u32 {
    match v {
        0 => 0,
        1..=5 => v,
        6..=100 => v.div_ceil(20).clamp(1, 5),
        _ => estrelas_de_popm(v.min(255) as u8),
    }
}

/// Estrelas de um `POPM` do ID3 (0 a 255), na escala do Windows Media Player.
pub fn estrelas_de_popm(v: u8) -> u32 {
    match v {
        0 => 0,
        1..=31 => 1,
        32..=95 => 2,
        96..=159 => 3,
        160..=223 => 4,
        _ => 5,
    }
}

fn popm_de_estrelas(n: u32) -> u8 {
    match n {
        1 => 1,
        2 => 64,
        3 => 128,
        4 => 196,
        _ => 255,
    }
}

/// A avaliação gravada nas tags (0 sem avaliação). Usa a maior, se houver mais de uma.
pub fn estrelas_das_tags(tag: &Tag) -> u32 {
    // as que o `lofty` reconhece (POPM, RATING:email); depois os números soltos (RATING=80 ou 4)
    let lidas = tag.ratings().map(|p| p.rating() as u32);
    let soltas = tag
        .get_strings(ItemKey::Popularimeter)
        .filter_map(|s| s.trim().parse::<f64>().ok())
        .map(|v| estrelas_de_valor(v.round().max(0.0) as u32));
    lidas.chain(soltas).max().unwrap_or(0)
}

#[derive(Debug, thiserror::Error)]
pub enum ErroAvaliacao {
    #[error("este formato não guarda avaliação no arquivo ({0})")]
    SemSuporte(String),
    #[error("não consegui ler as tags: {0}")]
    Ler(#[from] lofty::error::FileParseError),
    #[error("não consegui gravar a avaliação: {0}")]
    Gravar(#[from] lofty::error::FileEncodingError),
    #[error("não consegui abrir o arquivo: {0}")]
    Io(#[from] std::io::Error),
}

fn vorbis(c: &mut VorbisComments, estrelas: u32) {
    let _ = c.remove("RATING").count();
    // as variantes com e-mail (RATING:MusicBee etc.) também saem, para não haver duas notas diferentes
    let com_email: Vec<String> = c
        .items()
        .filter(|(k, _)| k.to_ascii_uppercase().starts_with("RATING:"))
        .map(|(k, _)| k.to_owned())
        .collect();
    for k in com_email {
        let _ = c.remove(&k).count();
    }
    if estrelas > 0 {
        c.insert("RATING".into(), (estrelas.min(5) * 20).to_string());
    }
}

fn id3(t: &mut Id3v2Tag, estrelas: u32) {
    let contador = t
        .iter()
        .find_map(|f| match f {
            Frame::Popularimeter(p) if p.email == EMAIL_WMP => Some(p.counter),
            _ => None,
        })
        .unwrap_or(0);
    t.retain(|f| !matches!(f, Frame::Popularimeter(p) if p.email == EMAIL_WMP));
    if estrelas > 0 {
        t.insert(Frame::Popularimeter(PopularimeterFrame::new(
            EMAIL_WMP,
            popm_de_estrelas(estrelas.min(5)),
            contador,
        )));
    }
}

/// Grava a avaliação (0 apaga) no próprio arquivo, mexendo só no campo da nota.
pub fn gravar_estrelas(caminho: &Path, estrelas: u32) -> Result<(), ErroAvaliacao> {
    let ext = caminho
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut arq = OpenOptions::new().read(true).write(true).open(caminho)?;
    let ler = ParseOptions::new().read_properties(false);
    let gravar = WriteOptions::default();
    match ext.as_str() {
        "flac" => {
            drop(arq);
            flac::gravar_rating(caminho, estrelas)?;
        }
        "ogg" | "oga" => {
            let mut f = VorbisFile::read_from(&mut arq, ler)?;
            vorbis(f.vorbis_comments_mut(), estrelas);
            arq.seek(SeekFrom::Start(0))?;
            f.save_to(&mut arq, gravar)?;
        }
        "opus" => {
            let mut f = OpusFile::read_from(&mut arq, ler)?;
            vorbis(f.vorbis_comments_mut(), estrelas);
            arq.seek(SeekFrom::Start(0))?;
            f.save_to(&mut arq, gravar)?;
        }
        "mp3" => {
            let mut f = MpegFile::read_from(&mut arq, ler)?;
            if f.id3v2().is_none() {
                f.set_id3v2(Id3v2Tag::default());
            }
            if let Some(t) = f.id3v2_mut() {
                id3(t, estrelas);
            }
            arq.seek(SeekFrom::Start(0))?;
            f.save_to(&mut arq, gravar)?;
        }
        "wav" => {
            let mut f = WavFile::read_from(&mut arq, ler)?;
            if f.id3v2().is_none() {
                f.set_id3v2(Id3v2Tag::default());
            }
            if let Some(t) = f.id3v2_mut() {
                id3(t, estrelas);
            }
            arq.seek(SeekFrom::Start(0))?;
            f.save_to(&mut arq, gravar)?;
        }
        "aif" | "aiff" => {
            let mut f = AiffFile::read_from(&mut arq, ler)?;
            if f.id3v2().is_none() {
                f.set_id3v2(Id3v2Tag::default());
            }
            if let Some(t) = f.id3v2_mut() {
                id3(t, estrelas);
            }
            arq.seek(SeekFrom::Start(0))?;
            f.save_to(&mut arq, gravar)?;
        }
        outro => return Err(ErroAvaliacao::SemSuporte(outro.to_owned())),
    }
    Ok(())
}

/// FLAC: só a linha `RATING` muda (ver [`crate::flac_comentario`]).
mod flac {
    use std::io;
    use std::path::Path;

    use crate::flac_comentario::{chave, editar};

    pub fn gravar_rating(caminho: &Path, estrelas: u32) -> io::Result<()> {
        editar(caminho, |entradas| {
            entradas.retain(|e| {
                let k = chave(e);
                k != "RATING" && !k.starts_with("RATING:")
            });
            if estrelas > 0 {
                entradas.push(format!("RATING={}", estrelas.min(5) * 20).into_bytes());
            }
            true
        })
        .map(|_| ())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use lofty::flac::FlacFile;

    /// FLAC mínimo e válido: marcador, STREAMINFO (último bloco) e nenhum quadro de áudio.
    fn flac_minimo() -> Vec<u8> {
        let mut v = b"fLaC".to_vec();
        v.extend_from_slice(&[0x80, 0, 0, 34]); // último bloco, STREAMINFO, 34 bytes
        let mut si = [0u8; 34];
        si[0..2].copy_from_slice(&4096u16.to_be_bytes());
        si[2..4].copy_from_slice(&4096u16.to_be_bytes());
        // 44100 Hz, 2 canais, 16 bits, 0 amostras: 20 bits de taxa, 3 de canais-1, 5 de bits-1
        let x: u64 = (44100u64 << 44) | (1u64 << 41) | (15u64 << 36);
        si[10..18].copy_from_slice(&x.to_be_bytes());
        v.extend_from_slice(&si);
        // bytes no lugar dos quadros de áudio (começam com o sincronismo 0xFFF8): o gravador precisa
        // achar o áudio depois dos metadados, e ele tem de sair intacto
        v.extend_from_slice(&[0xFF, 0xF8, 0x69, 0x08, 0x00, 0x00]);
        v.extend((0..250u32).map(|i| (i % 251) as u8));
        v
    }

    /// WAV mínimo: cabeçalho, `fmt ` PCM 16 bits estéreo e `data` vazio.
    fn wav_minimo() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36u32 + 400).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&44100u32.to_le_bytes());
        v.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        v.extend_from_slice(&4u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&400u32.to_le_bytes());
        v.extend_from_slice(&[0u8; 400]);
        v
    }

    fn temp(nome: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("audiophile-aval-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(nome);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    /// Lê a nota como a varredura lê (pela tag genérica), sem exigir quadros de áudio.
    fn ler_estrelas(p: &Path) -> u32 {
        let mut arq = std::fs::File::open(p).unwrap();
        let ler = ParseOptions::new().read_properties(false);
        let tag: Option<Tag> = if p.extension().is_some_and(|e| e == "flac") {
            FlacFile::read_from(&mut arq, ler)
                .unwrap()
                .vorbis_comments()
                .cloned()
                .map(Tag::from)
        } else {
            WavFile::read_from(&mut arq, ler)
                .unwrap()
                .id3v2()
                .cloned()
                .map(Tag::from)
        };
        tag.as_ref().map_or(0, estrelas_das_tags)
    }

    #[test]
    fn escalas_viram_estrelas() {
        assert_eq!(estrelas_de_valor(0), 0);
        assert_eq!(estrelas_de_valor(3), 3);
        assert_eq!(estrelas_de_valor(80), 4);
        assert_eq!(estrelas_de_valor(100), 5);
        assert_eq!(estrelas_de_valor(10), 1);
        assert_eq!(estrelas_de_popm(1), 1);
        assert_eq!(estrelas_de_popm(64), 2);
        assert_eq!(estrelas_de_popm(128), 3);
        assert_eq!(estrelas_de_popm(196), 4);
        assert_eq!(estrelas_de_popm(255), 5);
    }

    #[test]
    fn flac_grava_rating_e_preserva_os_outros_campos() {
        let p = temp("nota.flac", &flac_minimo());
        // um campo que a tag genérica não conhece precisa sobreviver
        {
            let mut arq = OpenOptions::new().read(true).write(true).open(&p).unwrap();
            let mut f = FlacFile::read_from(&mut arq, ParseOptions::new()).unwrap();
            let mut c = VorbisComments::default();
            c.insert("TITLE".into(), "Faixa".into());
            c.insert("CAMPO_ESTRANHO".into(), "fica".into());
            c.insert("TRACKNUMBER".into(), "09".into());
            f.set_vorbis_comments(c);
            arq.seek(SeekFrom::Start(0)).unwrap();
            f.save_to(&mut arq, WriteOptions::default()).unwrap();
        }
        let tamanho = std::fs::metadata(&p).unwrap().len();
        let tem = |agulha: &[u8]| std::fs::read(&p).unwrap().windows(agulha.len()).any(|w| w == agulha);
        let tinha_09 = tem(b"TRACKNUMBER=09");
        assert!(tinha_09, "o arquivo de teste precisa ter o 09 cru");
        gravar_estrelas(&p, 4).unwrap();
        assert_eq!(ler_estrelas(&p), 4);
        // o resto do comentário fica byte a byte (o lofty trocaria "09" por "9")
        assert_eq!(tem(b"TRACKNUMBER=09"), tinha_09);
        assert!(tem(b"RATING=80"));
        // havia enchimento: só o começo do arquivo foi regravado, o tamanho não muda
        assert_eq!(std::fs::metadata(&p).unwrap().len(), tamanho);
        let mut arq = std::fs::File::open(&p).unwrap();
        let f = FlacFile::read_from(&mut arq, ParseOptions::new()).unwrap();
        let c = f.vorbis_comments().unwrap();
        assert_eq!(c.get("RATING"), Some("80"));
        assert_eq!(c.get("CAMPO_ESTRANHO"), Some("fica"));
        assert_eq!(c.get("TITLE"), Some("Faixa"));
        drop(arq);
        // o áudio depois dos metadados continua igual, byte a byte
        let bytes = std::fs::read(&p).unwrap();
        let audio = &flac_minimo()[42..];
        assert!(bytes.ends_with(audio), "o áudio mudou");
        gravar_estrelas(&p, 0).unwrap();
        assert_eq!(ler_estrelas(&p), 0);
    }

    #[test]
    fn wav_grava_popm_do_wmp() {
        let p = temp("nota.wav", &wav_minimo());
        gravar_estrelas(&p, 3).unwrap();
        assert_eq!(ler_estrelas(&p), 3);
        gravar_estrelas(&p, 5).unwrap();
        assert_eq!(ler_estrelas(&p), 5);
    }

    #[test]
    fn formato_sem_suporte_avisa() {
        let p = temp("nota.m4a", b"nada");
        assert!(matches!(gravar_estrelas(&p, 3), Err(ErroAvaliacao::SemSuporte(_))));
    }
}
