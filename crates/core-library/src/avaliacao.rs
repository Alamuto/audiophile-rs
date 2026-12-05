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

/// Edição direta do bloco VORBIS_COMMENT do FLAC, byte a byte.
///
/// O `lofty` reescreve os comentários ao salvar e normaliza alguns valores (`TRACKNUMBER=09` vira
/// `9`). Aqui só a linha `RATING` muda; o resto do bloco, os outros blocos e o áudio ficam como
/// estavam. Se o bloco de enchimento (PADDING) comporta a diferença, só o começo do arquivo é
/// regravado; senão o arquivo é reescrito numa cópia ao lado (com 4 KiB de enchimento novo) e trocado
/// de uma vez, para nunca deixar um arquivo pela metade.
mod flac {
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Read, Seek, SeekFrom, Write};
    use std::path::Path;

    const COMENTARIO: u8 = 4;
    const ENCHIMENTO: u8 = 1;

    struct Bloco {
        tipo: u8,
        corpo: Vec<u8>,
    }

    fn invalido(m: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, m.to_owned())
    }

    /// Lê só os metadados; devolve os blocos e onde começa o áudio.
    fn ler_blocos(arq: &mut File) -> io::Result<(Vec<Bloco>, u64)> {
        let mut marca = [0u8; 4];
        arq.read_exact(&mut marca)?;
        if &marca != b"fLaC" {
            return Err(invalido("não é um FLAC (talvez tenha ID3 na frente)"));
        }
        let mut blocos = Vec::new();
        let mut pos = 4u64;
        loop {
            let mut h = [0u8; 4];
            arq.read_exact(&mut h)?;
            let n = u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
            let mut corpo = vec![0u8; n];
            arq.read_exact(&mut corpo)?;
            pos += 4 + n as u64;
            blocos.push(Bloco {
                tipo: h[0] & 0x7f,
                corpo,
            });
            if h[0] & 0x80 != 0 {
                break;
            }
            if blocos.len() > 1024 {
                return Err(invalido("metadados demais"));
            }
        }
        Ok((blocos, pos))
    }

    /// O novo corpo do VORBIS_COMMENT: as mesmas entradas, menos as de nota, mais a nossa.
    fn novo_comentario(antigo: Option<&[u8]>, estrelas: u32) -> io::Result<Vec<u8>> {
        let (vendor, mut entradas): (Vec<u8>, Vec<Vec<u8>>) = match antigo {
            None => (b"Audiophile".to_vec(), Vec::new()),
            Some(c) => {
                let u32_em = |i: usize| -> io::Result<usize> {
                    c.get(i..i + 4)
                        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
                        .ok_or_else(|| invalido("comentário cortado"))
                };
                let vl = u32_em(0)?;
                let vendor = c.get(4..4 + vl).ok_or_else(|| invalido("comentário cortado"))?.to_vec();
                let mut j = 4 + vl;
                let n = u32_em(j)?;
                j += 4;
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    let l = u32_em(j)?;
                    j += 4;
                    v.push(c.get(j..j + l).ok_or_else(|| invalido("comentário cortado"))?.to_vec());
                    j += l;
                }
                (vendor, v)
            }
        };
        entradas.retain(|e| {
            let chave = e.split(|&b| b == b'=').next().unwrap_or(&[]);
            let chave = String::from_utf8_lossy(chave).to_ascii_uppercase();
            chave != "RATING" && !chave.starts_with("RATING:")
        });
        if estrelas > 0 {
            entradas.push(format!("RATING={}", estrelas.min(5) * 20).into_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
        out.extend_from_slice(&vendor);
        out.extend_from_slice(&(entradas.len() as u32).to_le_bytes());
        for e in &entradas {
            out.extend_from_slice(&(e.len() as u32).to_le_bytes());
            out.extend_from_slice(e);
        }
        Ok(out)
    }

    fn serializar(blocos: &[Bloco]) -> Vec<u8> {
        let mut out = b"fLaC".to_vec();
        for (i, b) in blocos.iter().enumerate() {
            let ult = if i + 1 == blocos.len() { 0x80 } else { 0 };
            let n = b.corpo.len() as u32;
            out.push(ult | b.tipo);
            out.extend_from_slice(&n.to_be_bytes()[1..]);
            out.extend_from_slice(&b.corpo);
        }
        out
    }

    pub fn gravar_rating(caminho: &Path, estrelas: u32) -> io::Result<()> {
        let mut arq = OpenOptions::new().read(true).write(true).open(caminho)?;
        let (mut blocos, inicio_audio) = ler_blocos(&mut arq)?;
        let i_com = blocos.iter().position(|b| b.tipo == COMENTARIO);
        let novo = novo_comentario(i_com.map(|i| blocos[i].corpo.as_slice()), estrelas)?;
        if novo.len() >= 1 << 24 {
            return Err(invalido("comentário grande demais"));
        }
        match i_com {
            Some(i) => blocos[i].corpo = novo,
            // depois do STREAMINFO (que é sempre o primeiro)
            None => blocos.insert(
                1.min(blocos.len()),
                Bloco {
                    tipo: COMENTARIO,
                    corpo: novo,
                },
            ),
        }
        // cabe no espaço antigo usando o enchimento?
        let sem_enchimento: u64 = 4 + blocos
            .iter()
            .filter(|b| b.tipo != ENCHIMENTO)
            .map(|b| 4 + b.corpo.len() as u64)
            .sum::<u64>();
        let tem_enchimento = blocos.iter().any(|b| b.tipo == ENCHIMENTO);
        if tem_enchimento && sem_enchimento + 4 <= inicio_audio {
            let sobra = (inicio_audio - sem_enchimento - 4) as usize;
            // um só bloco de enchimento, no fim, com o espaço que sobra
            blocos.retain(|b| b.tipo != ENCHIMENTO);
            blocos.push(Bloco {
                tipo: ENCHIMENTO,
                corpo: vec![0; sobra],
            });
            let meta = serializar(&blocos);
            debug_assert_eq!(meta.len() as u64, inicio_audio);
            arq.seek(SeekFrom::Start(0))?;
            arq.write_all(&meta)?;
            arq.sync_all()?;
            return Ok(());
        }
        // não cabe: cópia ao lado com enchimento novo e troca
        blocos.retain(|b| b.tipo != ENCHIMENTO);
        blocos.push(Bloco {
            tipo: ENCHIMENTO,
            corpo: vec![0; 4096],
        });
        let meta = serializar(&blocos);
        let temp = caminho.with_extension("flac.audiophile-tmp");
        {
            let mut out = File::create(&temp)?;
            out.write_all(&meta)?;
            arq.seek(SeekFrom::Start(inicio_audio))?;
            io::copy(&mut arq, &mut out)?;
            out.sync_all()?;
        }
        drop(arq);
        if let Err(e) = fs::rename(&temp, caminho) {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
        Ok(())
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
