//! O que um arquivo já tem (para saber o que falta), os IDs do MusicBrainz que o Picard grava e a
//! gravação "só no que está vazio": a regra de ouro do enriquecedor é nunca sobrescrever um campo.

use std::path::Path;

use crate::arquivos::extensao;
use crate::flac::Imagem;
use crate::organizar::tags_da_fonte;

/// Os campos que o enriquecedor sabe completar.
pub const CAMPOS: [&str; 6] = ["title", "artist", "album", "date", "genre", "tracknumber"];

/// Chave do comentário (Vorbis) de cada campo.
pub fn chave_vorbis(campo: &str) -> &'static str {
    match campo {
        "title" => "TITLE",
        "artist" => "ARTIST",
        "album" => "ALBUM",
        "date" => "DATE",
        "genre" => "GENRE",
        "tracknumber" => "TRACKNUMBER",
        _ => "",
    }
}

/// Nome do campo para as pessoas.
pub fn rotulo(campo: &str) -> &'static str {
    match campo {
        "title" => "título",
        "artist" => "artista",
        "album" => "álbum",
        "date" => "data",
        "genre" => "gênero",
        "tracknumber" => "faixa",
        "art" => "capa",
        _ => "?",
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub date: Option<String>,
    pub genre: Option<String>,
    pub tracknumber: Option<String>,
    pub tem_capa: bool,
    /// Só para juntar as faixas do mesmo álbum (nunca é buscado).
    pub albumartist: Option<String>,
}

impl Tags {
    pub fn campo(&self, c: &str) -> Option<&str> {
        match c {
            "title" => self.title.as_deref(),
            "artist" => self.artist.as_deref(),
            "album" => self.album.as_deref(),
            "date" => self.date.as_deref(),
            "genre" => self.genre.as_deref(),
            "tracknumber" => self.tracknumber.as_deref(),
            _ => None,
        }
    }

    /// Os campos vazios, e "art" se não há capa.
    pub fn faltando(&self) -> Vec<&'static str> {
        let mut f: Vec<&'static str> = CAMPOS.into_iter().filter(|c| self.campo(c).is_none()).collect();
        if !self.tem_capa {
            f.push("art");
        }
        f
    }
}

fn primeiro(com: &[(String, String)], chaves: &[&str]) -> Option<String> {
    chaves.iter().find_map(|k| {
        com.iter()
            .find(|(c, v)| c.eq_ignore_ascii_case(k) && !v.trim().is_empty())
            .map(|(_, v)| v.clone())
    })
}

/// Lê as tags de qualquer formato que o `lofty` (ou o leitor próprio de FLAC/Opus) entende.
pub fn ler(caminho: &Path) -> Tags {
    let (com, imagens) = tags_da_fonte(caminho);
    Tags {
        title: primeiro(&com, &["TITLE"]),
        artist: primeiro(&com, &["ARTIST"]),
        album: primeiro(&com, &["ALBUM"]),
        date: primeiro(&com, &["DATE", "YEAR", "ORIGINALDATE"]),
        genre: primeiro(&com, &["GENRE"]),
        tracknumber: primeiro(&com, &["TRACKNUMBER"]),
        tem_capa: !imagens.is_empty(),
        albumartist: primeiro(&com, &["ALBUMARTIST", "ALBUM ARTIST"]),
    }
}

/// IDs do MusicBrainz gravados no arquivo (Picard e afins).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ids {
    pub gravacao: Option<String>,
    pub lancamento: Option<String>,
    pub grupo: Option<String>,
}

impl Ids {
    pub fn algum(&self) -> bool {
        self.gravacao.is_some() || self.lancamento.is_some()
    }
}

fn mbid(v: &str) -> Option<String> {
    let v = v.trim().to_ascii_lowercase();
    core_meta::musicbrainz::e_mbid(&v).then_some(v)
}

/// IDs que o Picard (ou outro etiquetador) gravou: com eles a faixa é identificada com certeza, sem
/// busca por texto. Aceita as grafias cruas de outros formatos ("MusicBrainz Album Id", "UFID").
pub fn ler_ids(caminho: &Path) -> Ids {
    let (com, _) = tags_da_fonte(caminho);
    let mut ids = Ids {
        gravacao: primeiro(&com, &["MUSICBRAINZ_TRACKID"]).and_then(|v| mbid(&v)),
        lancamento: primeiro(&com, &["MUSICBRAINZ_ALBUMID"]).and_then(|v| mbid(&v)),
        grupo: primeiro(&com, &["MUSICBRAINZ_RELEASEGROUPID"]).and_then(|v| mbid(&v)),
    };
    if ids.gravacao.is_some() && ids.lancamento.is_some() {
        return ids;
    }
    for (k, v) in &com {
        let k = k.to_lowercase().replace([' ', '_'], "");
        if !k.contains("musicbrainz") && !k.starts_with("ufid") {
            continue;
        }
        let Some(id) = mbid(v) else { continue };
        if (k.contains("trackid") || k.starts_with("ufid")) && ids.gravacao.is_none() {
            ids.gravacao = Some(id);
        } else if k.contains("releasegroupid") && ids.grupo.is_none() {
            ids.grupo = Some(id);
        } else if k.contains("albumid") && !k.contains("artist") && ids.lancamento.is_none() {
            ids.lancamento = Some(id);
        }
    }
    ids
}

fn chave_lofty(campo: &str) -> Option<lofty::tag::ItemKey> {
    use lofty::tag::ItemKey;
    Some(match campo {
        "title" => ItemKey::TrackTitle,
        "artist" => ItemKey::TrackArtist,
        "album" => ItemKey::AlbumTitle,
        "date" => ItemKey::RecordingDate,
        "genre" => ItemKey::Genre,
        "tracknumber" => ItemKey::TrackNumber,
        _ => return None,
    })
}

/// Grava os campos pedidos **só onde ainda estão vazios**. Devolve os campos que gravou.
pub fn gravar_faltantes(caminho: &Path, campos: &[(String, String)]) -> Result<Vec<String>, String> {
    let campos: Vec<&(String, String)> = campos.iter().filter(|(_, v)| !v.trim().is_empty()).collect();
    if campos.is_empty() {
        return Ok(Vec::new());
    }
    let mut gravados = Vec::new();
    let mut por_linhas = |linhas: &mut Vec<Vec<u8>>| {
        for (c, v) in &campos {
            let k = chave_vorbis(c);
            if k.is_empty() {
                continue;
            }
            let tem = linhas.iter().any(|l| {
                core_library::flac_comentario::chave(l).eq_ignore_ascii_case(k)
                    && l.splitn(2, |b| *b == b'=')
                        .nth(1)
                        .is_some_and(|x| !x.iter().all(u8::is_ascii_whitespace))
            });
            if !tem {
                linhas.retain(|l| !core_library::flac_comentario::chave(l).eq_ignore_ascii_case(k));
                linhas.push(format!("{k}={v}").into_bytes());
                gravados.push(c.clone());
            }
        }
        !gravados.is_empty()
    };
    match extensao(caminho).as_str() {
        "opus" => {
            crate::ogg::editar_tags(caminho, &mut por_linhas).map_err(|e| e.to_string())?;
        }
        "flac" => {
            core_library::flac_comentario::editar(caminho, &mut por_linhas).map_err(|e| e.to_string())?;
        }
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
            for (c, v) in &campos {
                let Some(k) = chave_lofty(c) else { continue };
                if tag.get_string(k).is_none_or(|x| x.trim().is_empty()) {
                    tag.insert_text(k, v.clone());
                    gravados.push(c.clone());
                }
            }
            if !gravados.is_empty() {
                tag.save_to_path(caminho, WriteOptions::default())
                    .map_err(|e| e.to_string())?;
            }
        }
        // WAV e o resto: sem tags (como o `mutagen` "fácil" do Python)
        _ => {}
    }
    Ok(gravados)
}

/// Embute `capa` como capa da frente **se o arquivo ainda não tem nenhuma**. `Ok(true)`: gravou.
pub fn embutir_capa_se_falta(caminho: &Path, dados: &[u8], mime: &str) -> Result<bool, String> {
    let ext = extensao(caminho);
    if !matches!(ext.as_str(), "opus" | "flac" | "mp3" | "m4a" | "ogg" | "oga") {
        return Ok(false);
    }
    if !tags_da_fonte(caminho).1.is_empty() {
        return Ok(false);
    }
    let imagem = Imagem {
        tipo: 3,
        mime: mime.to_owned(),
        descricao: String::new(),
        dados: dados.to_vec(),
    };
    if ext == "opus" {
        let linha = crate::opus::linhas_tags(&[], std::slice::from_ref(&imagem)).remove(0);
        return crate::ogg::editar_tags(caminho, |l| {
            l.push(linha);
            true
        })
        .map_err(|e| e.to_string());
    }
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::tag::TagExt;
    let mut f = lofty::read_from_path(caminho).map_err(|e| e.to_string())?;
    let tipo = f.primary_tag_type();
    if f.tag(tipo).is_none() {
        f.insert_tag(lofty::tag::Tag::new(tipo));
    }
    let tag = f.tag_mut(tipo).expect("acabou de criar");
    let mime = if imagem.mime.contains("png") {
        lofty::picture::MimeType::Png
    } else {
        lofty::picture::MimeType::Jpeg
    };
    tag.push_picture(
        lofty::picture::Picture::unchecked(imagem.dados)
            .pic_type(lofty::picture::PictureType::CoverFront)
            .mime_type(mime)
            .build(),
    );
    tag.save_to_path(caminho, WriteOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::{Tmp, flac};

    fn com_tags(p: &Path, linhas: &[&str]) {
        core_library::flac_comentario::editar(p, |l| {
            for x in linhas {
                l.push(x.as_bytes().to_vec());
            }
            true
        })
        .unwrap();
    }

    #[test]
    fn le_o_que_falta() {
        let t = Tmp::new("meta-tags");
        let f = flac(&t.0.join("a.flac"), 0.2);
        let antes = ler(&f);
        com_tags(&f, &["TITLE=Time", "ARTIST=Pink Floyd", "DATE=", "ALBUMARTIST=PF"]);
        let tg = ler(&f);
        assert_eq!(tg.title.as_deref(), Some("Time"));
        assert_eq!(tg.albumartist.as_deref(), Some("PF"));
        assert_eq!(tg.date, None, "vazio conta como faltando");
        let falta = tg.faltando();
        assert!(falta.contains(&"date") && falta.contains(&"album") && falta.contains(&"art"));
        assert!(!falta.contains(&"title"));
        assert_eq!(antes.faltando().len(), 7);
    }

    #[test]
    fn grava_so_o_vazio() {
        let t = Tmp::new("meta-gravar");
        let f = flac(&t.0.join("a.flac"), 0.2);
        com_tags(&f, &["TITLE=Original", "GENRE="]);
        let g = gravar_faltantes(
            &f,
            &[
                ("title".into(), "Outro".into()),
                ("genre".into(), "Funk".into()),
                ("album".into(), "T.O.P.".into()),
                ("date".into(), " ".into()),
            ],
        )
        .unwrap();
        assert_eq!(g, ["genre", "album"]);
        let tg = ler(&f);
        assert_eq!(tg.title.as_deref(), Some("Original"));
        assert_eq!(tg.genre.as_deref(), Some("Funk"));
        assert_eq!(tg.album.as_deref(), Some("T.O.P."));
        // capa: grava a primeira, recusa a segunda
        let jpg = crate::testes_comuns::jpeg(8, 8);
        assert!(embutir_capa_se_falta(&f, &jpg, "image/jpeg").unwrap());
        assert!(!embutir_capa_se_falta(&f, &jpg, "image/jpeg").unwrap());
        assert!(ler(&f).tem_capa);
    }

    #[test]
    fn ids_do_picard() {
        let t = Tmp::new("meta-ids");
        let f = flac(&t.0.join("a.flac"), 0.2);
        com_tags(
            &f,
            &[
                "MUSICBRAINZ_TRACKID=B1A9C0E9-D987-4042-AE91-78D6A3267D69",
                "MusicBrainz Album Id=0b5b3b4e-0bd1-4b1f-9b55-26b1ad1c6a1f",
                "MUSICBRAINZ_ALBUMARTISTID=11111111-1111-1111-1111-111111111111",
                "MUSICBRAINZ_RELEASEGROUPID=lixo",
            ],
        );
        let ids = ler_ids(&f);
        assert_eq!(ids.gravacao.as_deref(), Some("b1a9c0e9-d987-4042-ae91-78d6a3267d69"));
        assert_eq!(ids.lancamento.as_deref(), Some("0b5b3b4e-0bd1-4b1f-9b55-26b1ad1c6a1f"));
        assert_eq!(ids.grupo, None);
        assert!(ids.algum());
        assert!(!ler_ids(&flac(&t.0.join("b.flac"), 0.2)).algum());
    }
}
