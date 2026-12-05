//! O que a interface tira de uma capa: o acento (k-means em OKLab) e o fundo pré-desfocado.
//!
//! O GPUI não tem desfoque de elemento (prova 1); o fundo é a miniatura reduzida a 40 px e desfocada
//! na CPU uma vez por álbum, gravada ao lado das capas e ampliada pela GPU, que suaviza.

use std::path::{Path, PathBuf};

use crate::cor::{Cor, acento_da_capa};

pub fn miniatura(dir_capas: &Path, hash: &str) -> PathBuf {
    core_library::capas::miniatura(dir_capas, hash)
}

pub fn fundo(dir_capas: &Path, hash: &str) -> PathBuf {
    dir_capas.join(format!("{hash}-fundo.png"))
}

#[derive(Debug, Clone, Default)]
pub struct Derivados {
    pub acento: Option<Cor>,
    pub fundo: Option<PathBuf>,
}

/// Roda fora da linha da interface. Lê a miniatura uma vez para as duas coisas.
pub fn derivar(dir_capas: &Path, hash: &str, croma_min: f32) -> Derivados {
    let Ok(img) = image::open(miniatura(dir_capas, hash)) else {
        return Derivados::default();
    };
    let pequena = img
        .resize_exact(64, 64, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let acento = acento_da_capa(pequena.as_raw(), croma_min);
    let destino = fundo(dir_capas, hash);
    let fundo = if destino.exists() {
        Some(destino)
    } else {
        let base = img.resize_exact(40, 40, image::imageops::FilterType::Triangle);
        let borrada = image::imageops::blur(&base.to_rgb8(), 4.0);
        let tmp = destino.with_extension(format!("tmp{}.png", std::process::id()));
        (borrada.save(&tmp).is_ok() && std::fs::rename(&tmp, &destino).is_ok()).then_some(destino)
    };
    Derivados { acento, fundo }
}
