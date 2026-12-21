//! Capas: embutida primeiro, depois um arquivo na pasta (mesma ordem e mesmos nomes do Dopamine).
//! Cada capa é guardada uma vez, pelo BLAKE3 do conteúdo, com uma miniatura de 512 px.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use core_store::Capa;
use image::ImageReader;

/// `Constants.externalCoverArtPatterns` do Dopamine, em ordem de preferência.
const NOMES: &[&str] = &[
    "front.png",
    "front.jpg",
    "front.jpeg",
    "cover.png",
    "cover.jpg",
    "cover.jpeg",
    "folder.png",
    "folder.jpg",
    "folder.jpeg",
    "albumart.png",
    "albumart.jpg",
    "albumart.jpeg",
    "%filename%.png",
    "%filename%.jpg",
    "%filename%.jpeg",
];

pub const MINIATURA_PX: u32 = 512;

/// Escolhe a capa externa entre os arquivos da pasta. Como no Dopamine, vence o primeiro arquivo da
/// pasta cujo nome (sem diferenciar maiúsculas) esteja na lista; `nome_sem_ext` é o da faixa.
pub fn externa<'a>(arquivos_da_pasta: &'a [String], nome_sem_ext: &str) -> Option<&'a str> {
    let possiveis: Vec<String> = NOMES
        .iter()
        .map(|n| n.replace("%filename%", nome_sem_ext).to_lowercase())
        .collect();
    arquivos_da_pasta
        .iter()
        .find(|a| possiveis.contains(&a.to_lowercase()))
        .map(String::as_str)
}

#[derive(Debug, thiserror::Error)]
pub enum ErroCapa {
    #[error("imagem ilegível: {0}")]
    Imagem(#[from] image::ImageError),
    #[error("disco: {0}")]
    Disco(#[from] std::io::Error),
}

fn extensao(formato: image::ImageFormat) -> &'static str {
    formato.extensions_str().first().copied().unwrap_or("img")
}

/// Caminho da miniatura de uma capa guardada.
pub fn miniatura(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}-{MINIATURA_PX}.jpg"))
}

/// A imagem inteira de uma capa guardada (a extensão é a do formato dela).
pub fn inteira(dir: &Path, hash: &str) -> Option<PathBuf> {
    use image::ImageFormat::{Bmp, Gif, Jpeg, Png, WebP};
    [Jpeg, Png, WebP, Gif, Bmp]
        .into_iter()
        .map(|f| dir.join(format!("{hash}.{}", extensao(f))))
        .find(|p| p.exists())
}

/// Lado da miniatura das grades (cartões de até ~200 px em telas de densidade 1,25 a 1,5).
pub const GRADE_PX: u32 = 256;

/// Caminho da miniatura de grade de uma capa.
pub fn miniatura_grade(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}-{GRADE_PX}.jpg"))
}

/// Gera a miniatura de grade a partir da de 512 px, se ainda não existe. Devolve o caminho dela, ou
/// `None` se a capa não está no cache. Roda fora da linha da interface.
pub fn garantir_grade(dir: &Path, hash: &str) -> Option<PathBuf> {
    let destino = miniatura_grade(dir, hash);
    if destino.exists() {
        return Some(destino);
    }
    let img = image::open(miniatura(dir, hash)).ok()?;
    let reduzida = img.resize(GRADE_PX, GRADE_PX, image::imageops::FilterType::Lanczos3);
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 86)
        .encode_image(&reduzida.to_rgb8())
        .ok()?;
    gravar_atomico(&destino, &jpg).ok()?;
    Some(destino)
}

/// Como a capa guardada se parece; `None` se ela não está aqui ou não abre.
pub fn assinatura(dir: &Path, hash: &str) -> Option<crate::capa_album::Assinatura> {
    let img = image::open(garantir_grade(dir, hash)?).ok()?;
    Some(crate::capa_album::Assinatura::de(&img))
}

/// Um JPEG pequeno da capa (o celular mostra nas listas de escolher), feito na hora a partir da miniatura.
pub fn pequena(dir: &Path, hash: &str, lado: u32) -> Option<Vec<u8>> {
    let img = image::open(garantir_grade(dir, hash)?).ok()?;
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80)
        .encode_image(&img.thumbnail(lado, lado).to_rgb8())
        .ok()?;
    Some(jpg)
}

/// Miniatura quadrada da foto de um artista (para listas).
pub fn miniatura_foto(foto: &Path) -> PathBuf {
    sufixo(foto, "-p.jpg")
}

/// Fundo desfocado da foto de um artista (para o topo da página dele).
pub fn fundo_foto(foto: &Path) -> PathBuf {
    sufixo(foto, "-fundo.png")
}

fn sufixo(foto: &Path, s: &str) -> PathBuf {
    let base = foto
        .file_stem()
        .map(|x| x.to_string_lossy().into_owned())
        .unwrap_or_default();
    foto.with_file_name(format!("{base}{s}"))
}

/// Lado da miniatura das fotos de artista.
pub const FOTO_PX: u32 = 192;

/// Gera a miniatura (quadrado tirado do terço de cima, onde o rosto costuma estar) e o fundo
/// desfocado da foto de um artista.
pub fn derivar_foto(foto: &Path) -> Result<(), ErroCapa> {
    // pelo conteúdo: no Commons há PNG, e o arquivo daqui se chama sempre `.jpg`
    let img = ImageReader::open(foto)?.with_guessed_format()?.decode()?;
    let (w, h) = (img.width(), img.height());
    let lado = w.min(h).max(1);
    let x = (w - lado) / 2;
    let y = ((h - lado) as f32 * 0.2) as u32;
    let q = img
        .crop_imm(x, y, lado, lado)
        .resize_exact(FOTO_PX, FOTO_PX, image::imageops::FilterType::Lanczos3);
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88).encode_image(&q.to_rgb8())?;
    gravar_atomico(&miniatura_foto(foto), &jpg)?;
    let base = img.resize_exact(40, 40, image::imageops::FilterType::Triangle);
    let borrada = image::imageops::blur(&base.to_rgb8(), 4.0);
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(borrada).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
    gravar_atomico(&fundo_foto(foto), &png)?;
    Ok(())
}

fn gravar_atomico(destino: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = destino.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, destino).or_else(|e| {
        // outra thread gravou a mesma capa primeiro: tudo certo
        let _ = std::fs::remove_file(&tmp);
        if destino.exists() { Ok(()) } else { Err(e) }
    })
}

/// Quanto as capas guardadas ocupam: (tudo, só as que nenhuma música usa). Com `apagar`, tira estas. As dos
/// últimos minutos ficam: podem ser de uma leitura da coleção que ainda não terminou.
pub fn sobras(dir: &Path, em_uso: &std::collections::HashSet<String>, apagar: bool) -> std::io::Result<(u64, u64)> {
    let ler = match std::fs::read_dir(dir) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((0, 0)),
        Err(e) => return Err(e),
    };
    let (mut tudo, mut sobra) = (0, 0);
    for e in ler.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        tudo += m.len();
        let nome = e.file_name().to_string_lossy().into_owned();
        // `hash.jpg`, `hash-512.jpg`, `hash-fundo.png`: só mexe no que este cache criou
        let Some(hash) = nome.get(..64).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())) else {
            continue;
        };
        let nova = m
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|t| t.as_secs() < 3600);
        if em_uso.contains(hash) || nova {
            continue;
        }
        if !apagar || std::fs::remove_file(e.path()).is_ok() {
            sobra += m.len();
        }
    }
    Ok((tudo, sobra))
}

/// Guarda a capa (se ainda não estiver no cache) e devolve os dados dela para o banco.
pub fn guardar(dir: &Path, bytes: &[u8]) -> Result<Capa, ErroCapa> {
    let hash = blake3::hash(bytes).to_hex().to_string();
    let leitor = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let formato = leitor.format().ok_or(image::ImageError::Unsupported(
        image::error::UnsupportedError::from_format_and_kind(
            image::error::ImageFormatHint::Unknown,
            image::error::UnsupportedErrorKind::Format(image::error::ImageFormatHint::Unknown),
        ),
    ))?;
    let (largura, altura) = leitor.into_dimensions()?;
    let original = dir.join(format!("{hash}.{}", extensao(formato)));
    let mini = miniatura(dir, &hash);
    if !mini.exists() {
        std::fs::create_dir_all(dir)?;
        if !original.exists() {
            gravar_atomico(&original, bytes)?;
        }
        let img = image::load_from_memory_with_format(bytes, formato)?;
        let reduzida = if largura > MINIATURA_PX || altura > MINIATURA_PX {
            img.resize(MINIATURA_PX, MINIATURA_PX, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88).encode_image(&reduzida.to_rgb8())?;
        gravar_atomico(&mini, &jpg)?;
    }
    Ok(Capa {
        hash,
        mime: formato.to_mime_type().to_owned(),
        largura,
        altura,
        bytes: bytes.len() as u64,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_sobra_o_que_ninguem_usa_e_e_deste_cache() {
        let d = std::env::temp_dir().join(format!("capas-sobras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (a, b, c) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
        let velho = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        for (n, antigo) in [
            (format!("{a}.jpg"), true),
            (format!("{b}.jpg"), true),
            (format!("{b}-fundo.png"), true),
            (format!("{c}.jpg"), false),
            ("minha foto.jpg".to_owned(), true),
        ] {
            let f = std::fs::File::create(d.join(n)).unwrap();
            std::io::Write::write_all(&mut &f, b"1234").unwrap();
            if antigo {
                f.set_modified(velho).unwrap();
            }
        }
        let uso = [a.clone()].into();
        assert_eq!(sobras(&d, &uso, false).unwrap(), (20, 8));
        assert_eq!(sobras(&d, &uso, true).unwrap(), (20, 8));
        assert_eq!(sobras(&d, &uso, true).unwrap(), (12, 0));
        assert!(d.join("minha foto.jpg").exists() && d.join(format!("{a}.jpg")).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn capa_externa_na_ordem_da_pasta_e_sem_caixa() {
        let pasta: Vec<String> = ["01 Faixa.flac", "Folder.JPG", "cover.jpg", "scan.png"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // o primeiro arquivo da pasta que bate, como o Dopamine
        assert_eq!(externa(&pasta, "01 Faixa"), Some("Folder.JPG"));
        let pasta2: Vec<String> = ["01 Faixa.flac", "01 Faixa.jpg"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(externa(&pasta2, "01 Faixa"), Some("01 Faixa.jpg"));
        assert_eq!(externa(&pasta2, "02 Outra"), None);
    }

    #[test]
    fn guarda_uma_vez_com_miniatura() {
        let dir = std::env::temp_dir().join(format!("audiophile-capas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let img = image::RgbImage::from_fn(900, 600, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let c = guardar(&dir, &png).unwrap();
        assert_eq!((c.largura, c.altura, c.mime.as_str()), (900, 600, "image/png"));
        let mini = image::open(miniatura(&dir, &c.hash)).unwrap();
        assert_eq!((mini.width(), mini.height()), (512, 341));
        // a mesma capa de novo não cria arquivo novo
        assert_eq!(guardar(&dir, &png).unwrap(), c);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        assert!(guardar(&dir, b"lixo").is_err());
        // a miniatura de grade nasce da de 512 px, uma vez
        let g = garantir_grade(&dir, &c.hash).unwrap();
        let gi = image::open(&g).unwrap();
        assert_eq!((gi.width(), gi.height()), (256, 171));
        assert_eq!(garantir_grade(&dir, &c.hash).unwrap(), g);
        assert!(garantir_grade(&dir, "nao-existe").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
