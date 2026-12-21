//! Capas na conversão: a imagem da pasta (`cover.jpg`, `folder.png`…), a redução para o tamanho máximo
//! e o `cover.jpg` em cada pasta de saída (players de carro, Plex, Jellyfin e o Explorer usam esse
//! arquivo).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::arquivos::{MARCA_PARCIAL, extensao};
use crate::flac::Imagem;

/// Menos que isto não é uma capa (1 px apagaria a imagem).
pub const MINIMO_PX: u32 = 100;
const NOMES: &[&str] = &["cover", "folder", "front", "album", "albumart"];
const EXTENSOES: &[&str] = &["jpg", "jpeg", "png"];

/// Mensagem de erro, ou `None` se o tamanho máximo vale (0 = manter a capa original).
pub fn validar_max(px: i64) -> Option<String> {
    if px < 0 {
        return Some("O tamanho máximo da capa não pode ser negativo.".into());
    }
    if px > 0 && px < i64::from(MINIMO_PX) {
        return Some(format!(
            "Tamanho máximo da capa muito pequeno ({px} px): use 0 para manter a capa original ou um valor a partir de {MINIMO_PX} (ex.: 600)."
        ));
    }
    None
}

/// Imagem de capa que já está na pasta (a primeira em ordem alfabética).
pub fn da_pasta(pasta: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    v.sort();
    v.into_iter().find(|f| {
        f.is_file()
            && EXTENSOES.contains(&extensao(f).as_str())
            && f.file_stem()
                .is_some_and(|s| NOMES.contains(&s.to_string_lossy().to_lowercase().as_str()))
    })
}

/// Deixa a capa de uma pasta recém-baixada com um nome e um formato que o app usa (`cover.jpg` ou `.png`): uma em
/// WebP, ou a única imagem ao lado de uma música só. Com várias músicas, uma imagem sem nome de capa pode ser de
/// outra coisa e fica como está.
pub fn ajeitar_da_pasta(pasta: &Path) {
    if da_pasta(pasta).is_some() {
        return;
    }
    let v: Vec<PathBuf> = std::fs::read_dir(pasta)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    let imagens: Vec<&PathBuf> = v
        .iter()
        .filter(|p| EXTENSOES.contains(&extensao(p).as_str()) || extensao(p) == "webp")
        .collect();
    let musicas = v.iter().filter(|p| core_library::tags::e_audio(p)).count();
    let de_capa = |p: &&&PathBuf| {
        p.file_stem()
            .is_some_and(|s| NOMES.contains(&s.to_string_lossy().to_lowercase().as_str()))
    };
    let qual = imagens
        .iter()
        .find(de_capa)
        .or_else(|| imagens.first().filter(|_| imagens.len() == 1 && musicas == 1));
    let Some(bytes) = qual.and_then(|p| std::fs::read(p).ok()) else {
        return;
    };
    // pelo conteúdo: a extensão pode mentir
    let (nome, dados) = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Jpeg) => ("cover.jpg", bytes),
        Ok(image::ImageFormat::Png) => ("cover.png", bytes),
        _ => {
            let Ok(img) = image::load_from_memory(&bytes) else {
                return;
            };
            let mut jpg = Vec::new();
            if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 92)
                .encode_image(&img.to_rgb8())
                .is_err()
            {
                return;
            }
            ("cover.jpg", jpg)
        }
    };
    let _ = std::fs::write(pasta.join(nome), dados);
}

pub fn mime_de(p: &Path) -> &'static str {
    if extensao(p) == "png" {
        "image/png"
    } else {
        "image/jpeg"
    }
}

/// A imagem da pasta como capa da frente.
pub fn imagem_da_pasta(pasta: &Path) -> Option<Imagem> {
    let p = da_pasta(pasta)?;
    let dados = std::fs::read(&p).ok()?;
    Some(Imagem {
        tipo: 3,
        mime: mime_de(&p).into(),
        descricao: String::new(),
        dados,
    })
}

/// A capa principal entre as embutidas: a "frente" (tipo 3), senão a primeira.
pub fn principal(imagens: &[Imagem]) -> Option<&Imagem> {
    imagens.iter().find(|i| i.tipo == 3).or_else(|| imagens.first())
}

/// Reduz para caber em `max`×`max` (nunca amplia), em JPEG. Uma imagem que já cabe fica como está (sem
/// recomprimir); `None` se não der para ler a imagem.
pub fn reduzir(im: &Imagem, max: u32) -> Option<Imagem> {
    if max == 0 {
        return Some(im.clone());
    }
    let img = image::load_from_memory(&im.dados).ok()?;
    if img.width() <= max && img.height() <= max {
        return Some(im.clone());
    }
    let menor = img.resize(max, max, image::imageops::FilterType::Lanczos3).into_rgb8();
    let mut dados = Vec::new();
    let mut cod = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut dados, 90);
    cod.encode_image(&menor).ok()?;
    Some(Imagem {
        tipo: im.tipo,
        mime: "image/jpeg".into(),
        descricao: im.descricao.clone(),
        dados,
    })
}

fn ext_de_mime(mime: &str) -> &'static str {
    if mime.contains("png") { "png" } else { "jpg" }
}

/// Grava `cover.jpg` (ou `.png`) em cada pasta de saída que ainda não tem capa. `itens` = (origem, saída
/// final). A capa vem, nesta ordem, de uma imagem na pasta da origem, da embutida na origem ou da embutida
/// na saída. Nunca sobrescreve. Devolve quantas pastas ganharam capa.
pub fn capas_de_pasta(itens: &[(PathBuf, PathBuf)], cancelar: &AtomicBool) -> usize {
    let mut grupos: BTreeMap<PathBuf, Vec<&(PathBuf, PathBuf)>> = BTreeMap::new();
    for it in itens {
        if let Some(p) = it.1.parent() {
            grupos.entry(p.to_path_buf()).or_default().push(it);
        }
    }
    let mut feitas = 0;
    for (pasta, membros) in grupos {
        if cancelar.load(Ordering::Relaxed) {
            break;
        }
        if !pasta.is_dir() || EXTENSOES.iter().any(|e| pasta.join(format!("cover.{e}")).exists()) {
            continue;
        }
        let mut achada: Option<(Vec<u8>, &str)> = None;
        let mut vistas: Vec<&Path> = Vec::new();
        for (o, _) in &membros {
            let Some(d) = o.parent() else { continue };
            if vistas.contains(&d) {
                continue;
            }
            vistas.push(d);
            if let Some(f) = da_pasta(d)
                && let Ok(b) = std::fs::read(&f)
            {
                let e = if extensao(&f) == "png" { "png" } else { "jpg" };
                achada = Some((b, e));
                break;
            }
        }
        if achada.is_none() {
            // algumas tentativas bastam: normalmente todas têm a mesma capa
            for (o, s) in membros.iter().take(3) {
                let (_, im) = crate::organizar::tags_da_fonte(o);
                let im = if im.is_empty() && s.exists() {
                    crate::organizar::tags_da_fonte(s).1
                } else {
                    im
                };
                if let Some(c) = principal(&im) {
                    achada = Some((c.dados.clone(), ext_de_mime(&c.mime)));
                    break;
                }
            }
        }
        let Some((dados, ext)) = achada else { continue };
        let alvo = pasta.join(format!("cover.{ext}"));
        let tmp = pasta.join(format!("cover{MARCA_PARCIAL}.{ext}"));
        if std::fs::write(&tmp, &dados)
            .and_then(|_| std::fs::rename(&tmp, &alvo))
            .is_ok()
        {
            feitas += 1;
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    feitas
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn jpeg(l: u32, a: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(l, a, image::Rgb([10, 200, 30]));
        let mut v = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 90)
            .encode_image(&img)
            .unwrap();
        v
    }

    #[test]
    fn a_capa_que_veio_com_outro_nome_ou_formato_passa_a_valer() {
        let t = Tmp::new("ajeitar");
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(120, 120)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let mut webp = Vec::new();
        image::DynamicImage::new_rgb8(120, 120)
            .write_to(&mut std::io::Cursor::new(&mut webp), image::ImageFormat::WebP)
            .unwrap();
        let caso = |nome: &str, arqs: &[(&str, &[u8])]| {
            let d = t.0.join(nome);
            std::fs::create_dir_all(&d).unwrap();
            for (n, b) in arqs {
                std::fs::write(d.join(n), b).unwrap();
            }
            ajeitar_da_pasta(&d);
            da_pasta(&d).map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        };
        let disco = caso("disco", &[("1.flac", b"x"), ("2.flac", b"x"), ("Cover.webp", &webp)]);
        assert_eq!(disco.as_deref(), Some("cover.jpg"));
        assert_eq!(imagem_da_pasta(&t.0.join("disco")).unwrap().dados[..2], [0xff, 0xd8]);
        let uma = caso("uma", &[("Sol.opus", b"x"), ("Sol [1].png", &png)]);
        assert_eq!(uma.as_deref(), Some("cover.png"));
        // várias músicas e uma imagem qualquer: pode ser a da playlist
        assert_eq!(
            caso("lista", &[("1.flac", b"x"), ("2.flac", b"x"), ("lista.png", &png)]),
            None
        );
        assert_eq!(caso("ruim", &[("1.flac", b"x"), ("cover.webp", b"nada")]), None);
    }

    #[test]
    fn validar_e_achar_na_pasta() {
        assert!(validar_max(0).is_none() && validar_max(600).is_none());
        assert!(validar_max(1).unwrap().contains("muito pequeno"));
        assert!(validar_max(-5).is_some());
        let t = Tmp::new("capas-pasta");
        std::fs::write(t.0.join("Folder.PNG"), b"p").unwrap();
        std::fs::write(t.0.join("cover.jpg"), b"j").unwrap();
        std::fs::write(t.0.join("scan.jpg"), b"s").unwrap();
        assert_eq!(da_pasta(&t.0), Some(t.0.join("Folder.PNG")), "a primeira em ordem");
        assert_eq!(imagem_da_pasta(&t.0).unwrap().mime, "image/png");
    }

    #[test]
    fn reduz_sem_ampliar_e_mantem_a_que_cabe() {
        let grande = Imagem {
            tipo: 3,
            mime: "image/jpeg".into(),
            descricao: String::new(),
            dados: jpeg(1200, 800),
        };
        let r = reduzir(&grande, 600).unwrap();
        let (l, a) = image::load_from_memory(&r.dados)
            .map(|i| (i.width(), i.height()))
            .unwrap();
        assert_eq!((l, a), (600, 400));
        let pequena = Imagem {
            dados: jpeg(300, 300),
            ..grande.clone()
        };
        assert_eq!(
            reduzir(&pequena, 600).unwrap().dados,
            pequena.dados,
            "a que cabe não é recomprimida"
        );
        assert!(
            reduzir(
                &Imagem {
                    dados: b"lixo".to_vec(),
                    ..grande
                },
                600
            )
            .is_none()
        );
    }

    #[test]
    fn capa_de_pasta_da_origem_e_nunca_sobrescreve() {
        let t = Tmp::new("capas-de-pasta");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        std::fs::create_dir_all(o.join("A")).unwrap();
        std::fs::create_dir_all(s.join("A")).unwrap();
        std::fs::create_dir_all(s.join("B")).unwrap();
        std::fs::write(o.join("A").join("folder.jpg"), b"capaA").unwrap();
        std::fs::write(s.join("B").join("cover.png"), b"ja").unwrap();
        let itens = vec![
            (o.join("A").join("1.flac"), s.join("A").join("1.opus")),
            (o.join("B").join("1.flac"), s.join("B").join("1.opus")),
        ];
        assert_eq!(capas_de_pasta(&itens, &AtomicBool::new(false)), 1);
        assert_eq!(std::fs::read(s.join("A").join("cover.jpg")).unwrap(), b"capaA");
        assert_eq!(std::fs::read(s.join("B").join("cover.png")).unwrap(), b"ja");
    }
}
