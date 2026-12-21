//! O editor de informações: ao contrário do enriquecedor, troca o que a pessoa pediu para trocar.
//!
//! Cada arquivo é editado numa cópia ao lado e só depois troca de lugar com o original: uma queda no meio
//! não estraga a música.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::arquivos::extensao;
use crate::flac::Imagem;
use crate::organizar::tags_da_fonte;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Campo {
    Titulo,
    Artista,
    Album,
    ArtistaAlbum,
    Data,
    Genero,
    Faixa,
    Disco,
}

impl Campo {
    pub const TODOS: [Campo; 8] = [
        Campo::Titulo,
        Campo::Artista,
        Campo::Album,
        Campo::ArtistaAlbum,
        Campo::Data,
        Campo::Genero,
        Campo::Faixa,
        Campo::Disco,
    ];

    /// A chave Vorbis e as grafias antigas que somem quando o campo muda.
    fn chaves(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Campo::Titulo => ("TITLE", &[]),
            Campo::Artista => ("ARTIST", &["ARTISTS"]),
            Campo::Album => ("ALBUM", &[]),
            Campo::ArtistaAlbum => ("ALBUMARTIST", &["ALBUM ARTIST"]),
            Campo::Data => ("DATE", &["YEAR"]),
            Campo::Genero => ("GENRE", &[]),
            Campo::Faixa => ("TRACKNUMBER", &["TRACK"]),
            Campo::Disco => ("DISCNUMBER", &["DISC"]),
        }
    }

    fn lofty(self) -> lofty::tag::ItemKey {
        use lofty::tag::ItemKey as K;
        match self {
            Campo::Titulo => K::TrackTitle,
            Campo::Artista => K::TrackArtist,
            Campo::Album => K::AlbumTitle,
            Campo::ArtistaAlbum => K::AlbumArtist,
            Campo::Data => K::RecordingDate,
            Campo::Genero => K::Genre,
            Campo::Faixa => K::TrackNumber,
            Campo::Disco => K::DiscNumber,
        }
    }

    /// Aceita vários valores, escritos com ponto e vírgula.
    pub fn varios(self) -> bool {
        matches!(self, Campo::Artista | Campo::ArtistaAlbum | Campo::Genero)
    }

    /// Igual para o álbum inteiro: faz sentido editar em várias faixas de uma vez.
    pub fn do_album(self) -> bool {
        !matches!(self, Campo::Titulo | Campo::Faixa)
    }

    fn separar(self, v: &str) -> Vec<String> {
        let v = v.trim();
        if self.varios() {
            v.split(';')
                .map(|x| x.trim().to_owned())
                .filter(|x| !x.is_empty())
                .collect()
        } else if v.is_empty() {
            Vec::new()
        } else {
            vec![v.to_owned()]
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MudarCapa {
    Trocar { dados: Vec<u8>, mime: String },
    Tirar,
}

/// O que mudar. Campo com texto vazio é apagado; campo fora da lista fica como está.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edicao {
    pub campos: BTreeMap<Campo, String>,
    pub capa: Option<MudarCapa>,
}

impl Edicao {
    pub fn vazia(&self) -> bool {
        self.campos.is_empty() && self.capa.is_none()
    }
}

/// Formatos em que dá para gravar.
pub fn editavel(p: &Path) -> bool {
    matches!(
        extensao(p).as_str(),
        "flac" | "opus" | "mp3" | "m4a" | "ogg" | "oga" | "wav" | "aiff" | "aif"
    )
}

/// Os valores de agora (vários viram "A; B").
pub fn ler(p: &Path) -> BTreeMap<Campo, String> {
    let (com, _) = tags_da_fonte(p);
    Campo::TODOS
        .into_iter()
        .map(|c| {
            let (k, velhas) = c.chaves();
            let pega = |k: &str| -> Vec<String> {
                com.iter()
                    .filter(|(x, v)| x.eq_ignore_ascii_case(k) && !v.trim().is_empty())
                    .map(|(_, v)| v.trim().to_owned())
                    .collect()
            };
            let mut v = pega(k);
            for x in velhas {
                if v.is_empty() {
                    v = pega(x);
                }
            }
            (c, v.join("; "))
        })
        .collect()
}

/// A capa da frente (ou a primeira que houver).
pub fn capa(p: &Path) -> Option<Imagem> {
    let mut v = tags_da_fonte(p).1;
    let i = v.iter().position(|i| i.tipo == 3).unwrap_or(0);
    (i < v.len()).then(|| v.swap_remove(i))
}

/// JPEG ou PNG, pelo conteúdo.
pub fn tipo_da_imagem(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else {
        None
    }
}

/// Aplica a edição. `Ok(false)`: já estava assim.
pub fn aplicar(p: &Path, e: &Edicao) -> Result<bool, String> {
    if e.vazia() {
        return Ok(false);
    }
    if !editavel(p) {
        return Err(i18n::tr!("este formato não guarda informações que dê para editar").into());
    }
    na_copia(p, |copia| {
        let mut mudou = false;
        if !e.campos.is_empty() {
            mudou |= campos(copia, &e.campos)?;
        }
        if let Some(c) = &e.capa {
            mudou |= trocar_capa(copia, c)?;
        }
        Ok(mudou)
    })
}

/// Edita uma cópia numa pasta ao lado e a põe no lugar do original.
fn na_copia(p: &Path, f: impl FnOnce(&Path) -> Result<bool, String>) -> Result<bool, String> {
    struct Apaga(PathBuf);
    impl Drop for Apaga {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let nome = p.file_name().ok_or("sem nome")?;
    let pasta = p.with_file_name(format!(".audiophile-tmp-{}", std::process::id()));
    let txt = |e: std::io::Error| e.to_string();
    if std::fs::metadata(p).map_err(txt)?.permissions().readonly() {
        return Err(i18n::tr!("o arquivo está marcado como somente leitura").into());
    }
    std::fs::create_dir_all(&pasta).map_err(txt)?;
    let apaga = Apaga(pasta);
    let copia = apaga.0.join(nome);
    std::fs::copy(p, &copia).map_err(txt)?;
    if !f(&copia)? {
        return Ok(false);
    }
    // a cópia precisa continuar abrindo antes de tomar o lugar do original
    lofty::read_from_path(&copia).map_err(|e| e.to_string())?;
    std::fs::rename(&copia, p).map_err(txt)?;
    Ok(true)
}

fn campos(p: &Path, novos: &BTreeMap<Campo, String>) -> Result<bool, String> {
    let por_linhas = |linhas: &mut Vec<Vec<u8>>| {
        use core_library::flac_comentario::trocar;
        let mut mudou = false;
        for (c, v) in novos {
            let (k, velhas) = c.chaves();
            for x in velhas {
                mudou |= trocar(linhas, x, &[]);
            }
            mudou |= trocar(linhas, k, &c.separar(v));
        }
        mudou
    };
    match extensao(p).as_str() {
        "flac" => core_library::flac_comentario::editar(p, por_linhas).map_err(|e| e.to_string()),
        "opus" => crate::ogg::editar_tags(p, por_linhas).map_err(|e| e.to_string()),
        _ => no_lofty(p, |tag| {
            use lofty::tag::{ItemValue, TagItem};
            let mut mudou = false;
            for (c, v) in novos {
                let (k, v) = (c.lofty(), c.separar(v));
                if tag.get_strings(k).eq(v.iter().map(String::as_str)) {
                    continue;
                }
                tag.remove_key(k);
                if *c == Campo::Data {
                    tag.remove_key(lofty::tag::ItemKey::Year);
                }
                for x in v {
                    tag.push(TagItem::new(k, ItemValue::Text(x)));
                }
                mudou = true;
            }
            mudou
        }),
    }
}

fn no_lofty(p: &Path, f: impl FnOnce(&mut lofty::tag::Tag) -> bool) -> Result<bool, String> {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::tag::TagExt;
    let mut a = lofty::read_from_path(p).map_err(|e| e.to_string())?;
    let tipo = a.primary_tag_type();
    if a.tag(tipo).is_none() {
        a.insert_tag(lofty::tag::Tag::new(tipo));
    }
    let tag = a.tag_mut(tipo).expect("acabou de criar");
    let mudou = f(tag);
    if mudou {
        tag.save_to_path(p, WriteOptions::default())
            .map_err(|e| e.to_string())?;
    }
    Ok(mudou)
}

fn trocar_capa(p: &Path, c: &MudarCapa) -> Result<bool, String> {
    use lofty::picture::{MimeType, Picture, PictureType};
    let nova = match c {
        MudarCapa::Tirar => None,
        MudarCapa::Trocar { dados, mime } => Some((dados, mime)),
    };
    let imagem = |dados: &[u8], mime: &str| {
        Picture::unchecked(dados.to_vec())
            .pic_type(PictureType::CoverFront)
            .mime_type(if mime.contains("png") {
                MimeType::Png
            } else {
                MimeType::Jpeg
            })
            .build()
    };
    match extensao(p).as_str() {
        // o FLAC pelo tipo próprio: o genérico do lofty joga fora as chaves que não conhece
        "flac" => {
            use lofty::config::{ParseOptions, WriteOptions};
            use lofty::file::AudioFile;
            use lofty::ogg::OggPictureStorage;
            let mut arq = std::fs::File::open(p).map_err(|e| e.to_string())?;
            let mut f = lofty::flac::FlacFile::read_from(&mut arq, ParseOptions::new()).map_err(|e| e.to_string())?;
            drop(arq);
            let tinha = !f.pictures().is_empty();
            while !f.pictures().is_empty() {
                f.remove_picture(0);
            }
            if let Some((d, m)) = nova {
                f.insert_picture(imagem(d, m), None).map_err(|e| e.to_string())?;
            }
            if !tinha && nova.is_none() {
                return Ok(false);
            }
            f.save_to_path(p, WriteOptions::default()).map_err(|e| e.to_string())?;
            Ok(true)
        }
        "opus" => crate::ogg::editar_tags(p, |l| {
            let antes = l.len();
            l.retain(|x| {
                !matches!(
                    core_library::flac_comentario::chave(x).as_str(),
                    "METADATA_BLOCK_PICTURE" | "COVERART" | "COVERARTMIME"
                )
            });
            let tirou = l.len() != antes;
            if let Some((d, m)) = nova {
                let i = Imagem {
                    tipo: 3,
                    mime: m.clone(),
                    descricao: String::new(),
                    dados: d.clone(),
                };
                l.push(crate::opus::linhas_tags(&[], std::slice::from_ref(&i)).remove(0));
            }
            tirou || nova.is_some()
        })
        .map_err(|e| e.to_string()),
        _ => no_lofty(p, |tag| {
            let tinha = tag.picture_count() > 0;
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
            if let Some((d, m)) = nova {
                tag.push_picture(imagem(d, m));
            }
            tinha || nova.is_some()
        }),
    }
}

/// Põe a letra (LRC, TTML ou texto) dentro do arquivo, no lugar da que houver.
pub fn gravar_letra(p: &Path, letra: &str) -> Result<bool, String> {
    if !editavel(p) {
        return Err(i18n::tr!("este formato não guarda informações que dê para editar").into());
    }
    na_copia(p, |copia| {
        let linhas = |l: &mut Vec<Vec<u8>>| {
            let tirou = core_library::flac_comentario::trocar(l, "UNSYNCEDLYRICS", &[]);
            core_library::flac_comentario::trocar(l, "LYRICS", &[letra.to_owned()]) | tirou
        };
        match extensao(copia).as_str() {
            "flac" => core_library::flac_comentario::editar(copia, linhas).map_err(|e| e.to_string()),
            "opus" => crate::ogg::editar_tags(copia, linhas).map_err(|e| e.to_string()),
            _ => no_lofty(copia, |tag| {
                use lofty::tag::ItemKey;
                // no MP3 a letra mora no USLT; nos outros, em LYRICS
                let k = if tag.tag_type() == lofty::tag::TagType::Id3v2 {
                    ItemKey::UnsyncLyrics
                } else {
                    ItemKey::Lyrics
                };
                if tag.get_string(k) == Some(letra) {
                    return false;
                }
                tag.remove_key(ItemKey::Lyrics);
                tag.remove_key(ItemKey::UnsyncLyrics);
                tag.insert_text(k, letra.to_owned())
            }),
        }
    })
}

/// Mede o volume (EBU R128) e grava as etiquetas da faixa. O ajuste do álbum vem depois, com
/// [`crate::sonoridade::aplicar_album`]. `Ok(false)`: silêncio, ou já estava igual.
pub fn medir_volume(p: &Path, cancelar: &AtomicBool) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let ext = extensao(p);
    if !crate::sonoridade::FORMATOS.contains(&ext.as_str()) {
        return Err(i18n::tr!("este formato não guarda o ajuste de volume").into());
    }
    let mut d = core_audio::decodificar::Decodificador::abrir(p).map_err(|e| e.to_string())?;
    let mut m = crate::sonoridade::Medidor::novo(d.taxa, d.canais.max(1))?;
    let mut buf = Vec::new();
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return Err(i18n::tr!("cancelado").into());
        }
        buf.clear();
        if d.ler(&mut buf).map_err(|e| e.to_string())? == 0 {
            break;
        }
        m.somar(&buf)?;
    }
    drop(d);
    match m.resultado()? {
        Some(s) => crate::sonoridade::gravar_etiquetas(p, &crate::sonoridade::etiquetas(&ext, Some(&s), None)),
        None => Ok(false),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::{Tmp, flac, flac_ruido, jpeg, wav};

    fn edicao(c: &[(Campo, &str)]) -> Edicao {
        Edicao {
            campos: c.iter().map(|(k, v)| (*k, (*v).to_owned())).collect(),
            capa: None,
        }
    }

    #[test]
    fn troca_o_pedido_e_deixa_o_resto() {
        let t = Tmp::new("editor");
        let f = flac(&t.0.join("a.flac"), 0.3);
        core_library::flac_comentario::editar(&f, |l| {
            l.extend([
                b"TITLE=Velho".to_vec(),
                b"YEAR=1999".to_vec(),
                b"CHAVE_RARA=fica".to_vec(),
            ]);
            true
        })
        .unwrap();
        assert_eq!(ler(&f)[&Campo::Data], "1999");
        let e = edicao(&[
            (Campo::Titulo, " Novo "),
            (Campo::Artista, "A; B ;"),
            (Campo::Data, "2001"),
        ]);
        assert!(aplicar(&f, &e).unwrap());
        assert!(!aplicar(&f, &e).unwrap(), "igual não regrava");
        let v = ler(&f);
        assert_eq!(
            (v[&Campo::Titulo].as_str(), v[&Campo::Artista].as_str()),
            ("Novo", "A; B")
        );
        let com = tags_da_fonte(&f).0;
        assert_eq!(com.iter().filter(|(k, _)| k == "ARTIST").count(), 2);
        assert!(!com.iter().any(|(k, _)| k == "YEAR"));
        assert!(com.iter().any(|(k, v)| k == "CHAVE_RARA" && v == "fica"));
        aplicar(&f, &edicao(&[(Campo::Titulo, "")])).unwrap();
        assert_eq!(ler(&f)[&Campo::Titulo], "");
        assert_eq!(std::fs::read_dir(&t.0).unwrap().count(), 1, "sem sobras");
    }

    #[test]
    fn a_capa_troca_e_sai_sem_perder_as_chaves_raras_nem_o_som() {
        let t = Tmp::new("editor-capa");
        let f = flac(&t.0.join("a.flac"), 0.3);
        core_library::flac_comentario::editar(&f, |l| {
            l.push(b"CHAVE_RARA=fica".to_vec());
            true
        })
        .unwrap();
        for lado in [20, 30] {
            let dados = jpeg(lado, lado);
            let e = Edicao {
                capa: Some(MudarCapa::Trocar {
                    dados: dados.clone(),
                    mime: tipo_da_imagem(&dados).unwrap().into(),
                }),
                ..Default::default()
            };
            assert!(aplicar(&f, &e).unwrap());
            assert_eq!(capa(&f).unwrap().dados, dados);
            assert_eq!(tags_da_fonte(&f).1.len(), 1);
        }
        let tirar = Edicao {
            capa: Some(MudarCapa::Tirar),
            ..Default::default()
        };
        assert!(aplicar(&f, &tirar).unwrap());
        assert!(!aplicar(&f, &tirar).unwrap());
        assert!(capa(&f).is_none());
        assert!(tags_da_fonte(&f).0.iter().any(|(k, _)| k == "CHAVE_RARA"));
        assert!(crate::verificar::conferir(&f, &AtomicBool::new(false)).ok);
    }

    #[test]
    fn wav_pelo_lofty_e_formato_estranho_recusado() {
        let t = Tmp::new("editor-wav");
        let w = wav(&t.0.join("a.wav"), 44_100, 1, 16, &[0; 4000]);
        aplicar(&w, &edicao(&[(Campo::Titulo, "Oi"), (Campo::Faixa, "3")])).unwrap();
        assert_eq!(ler(&w)[&Campo::Titulo], "Oi");
        let x = t.0.join("a.txt");
        std::fs::write(&x, b"x").unwrap();
        assert!(aplicar(&x, &edicao(&[(Campo::Titulo, "Oi")])).is_err());
    }

    #[test]
    fn a_letra_vai_para_dentro_do_arquivo() {
        let t = Tmp::new("editor-letra");
        let f = flac(&t.0.join("a.flac"), 0.2);
        let w = wav(&t.0.join("a.wav"), 44_100, 1, 16, &[0; 4000]);
        for p in [f, w] {
            assert!(gravar_letra(&p, "[00:01.00]Oi").unwrap());
            assert!(!gravar_letra(&p, "[00:01.00]Oi").unwrap());
            let (l, _) = core_meta::letras::ler(&p).unwrap_or_else(|| panic!("{}", p.display()));
            assert!(l.sincronizada());
        }
    }

    #[test]
    fn mede_e_grava_o_volume() {
        let t = Tmp::new("editor-volume");
        let f = flac_ruido(&t.0.join("a.flac"), 2.0, None);
        let nao = AtomicBool::new(false);
        aplicar(&f, &edicao(&[(Campo::Album, "Disco"), (Campo::ArtistaAlbum, "Banda")])).unwrap();
        assert!(medir_volume(&f, &nao).unwrap());
        assert!(!medir_volume(&f, &nao).unwrap(), "igual não regrava");
        assert!(crate::sonoridade::ler_gravada(&f).is_some());
    }
}
