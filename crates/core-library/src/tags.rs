//! Leitura de tags e propriedades de áudio (lofty), preenchendo a faixa como o `TrackFiller` do
//! Dopamine: textos aparados, vozes múltiplas delimitadas, números ausentes como 0.

use std::path::Path;

use core_model::protecao::sem_panico;
use core_store::{Credito, Faixa};
use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::tag::Tag;

use crate::agrupar::juntar_nomes_com_barra;
use crate::delimitado::para_delimitado;

pub use core_model::arquivos::AUDIO_DA_BIBLIOTECA as EXTENSOES;

pub fn e_audio(caminho: &Path) -> bool {
    caminho
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSOES.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Capa embutida na faixa: bytes e o MIME que a tag declara (pode faltar).
pub struct CapaEmbutida {
    pub bytes: Vec<u8>,
    pub mime: Option<String>,
}

pub struct Lido {
    pub faixa: Faixa,
    pub capa: Option<CapaEmbutida>,
}

fn varios(tag: &Tag, chave: ItemKey) -> Vec<String> {
    tag.get_strings(chave)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

fn um(tag: &Tag, chave: ItemKey) -> String {
    tag.get_string(chave).map(|s| s.trim().to_owned()).unwrap_or_default()
}

fn delimitar(v: Vec<String>) -> String {
    para_delimitado(&juntar_nomes_com_barra(&v))
}

/// "-6.54 dB" → -6.54
fn decibeis(s: &str) -> Option<f64> {
    let t = s
        .trim()
        .trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    t.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

fn ano(tag: &Tag) -> u32 {
    if let Some(d) = tag.date() {
        return u32::from(d.year);
    }
    for chave in [
        ItemKey::Year,
        ItemKey::RecordingDate,
        ItemKey::ReleaseDate,
        ItemKey::OriginalReleaseDate,
    ] {
        let s = um(tag, chave);
        if let Some(a) = s.get(..4).and_then(|a| a.parse().ok()) {
            return a;
        }
    }
    0
}

fn preencher(f: &mut Faixa, tag: &Tag) {
    f.titulo = tag.title().map(|s| s.trim().to_owned()).unwrap_or_default();
    let mut artistas = varios(tag, ItemKey::TrackArtist);
    if artistas.is_empty() {
        artistas = varios(tag, ItemKey::TrackArtists);
    }
    f.artistas = delimitar(artistas);
    f.artistas_album = delimitar(varios(tag, ItemKey::AlbumArtist));
    f.album = tag.album().map(|s| s.trim().to_owned()).unwrap_or_default();
    f.generos = delimitar(varios(tag, ItemKey::Genre));
    f.compositores = delimitar(varios(tag, ItemKey::Composer));
    f.regente = um(tag, ItemKey::Conductor);
    f.faixa_numero = tag.track().unwrap_or(0);
    f.faixa_total = tag.track_total().unwrap_or(0);
    f.disco_numero = tag.disk().unwrap_or(0);
    f.disco_total = tag.disk_total().unwrap_or(0);
    f.ano = ano(tag);
    f.bpm = [ItemKey::IntegerBpm, ItemKey::Bpm]
        .into_iter()
        .find_map(|k| um(tag, k).replace(',', ".").parse::<f64>().ok())
        .map_or(0, |b| b.round().max(0.0) as u32);
    f.tem_letra = [ItemKey::Lyrics, ItemKey::UnsyncLyrics]
        .into_iter()
        .any(|k| !um(tag, k).is_empty());
    f.nota = crate::avaliacao::estrelas_das_tags(tag);
    f.rg_faixa_ganho = decibeis(&um(tag, ItemKey::ReplayGainTrackGain));
    f.rg_faixa_pico = decibeis(&um(tag, ItemKey::ReplayGainTrackPeak));
    f.rg_album_ganho = decibeis(&um(tag, ItemKey::ReplayGainAlbumGain));
    f.rg_album_pico = decibeis(&um(tag, ItemKey::ReplayGainAlbumPeak));
    f.mb_gravacao = um(tag, ItemKey::MusicBrainzRecordingId);
    f.mb_lancamento = um(tag, ItemKey::MusicBrainzReleaseId);
    f.mb_grupo = um(tag, ItemKey::MusicBrainzReleaseGroupId);
    f.creditos = creditos(tag);
}

/// Papéis lidos das tags, com o nome em português que a interface mostra.
const PAPEIS: &[(ItemKey, &str)] = &[
    (ItemKey::Composer, "composição"),
    (ItemKey::Lyricist, "letra"),
    (ItemKey::Writer, "autoria"),
    (ItemKey::Producer, "produção"),
    (ItemKey::Engineer, "engenharia"),
    (ItemKey::MixEngineer, "mixagem"),
    (ItemKey::MixDj, "mixagem (DJ)"),
    (ItemKey::Arranger, "arranjo"),
    (ItemKey::Conductor, "regência"),
    (ItemKey::Performer, "intérprete"),
    (ItemKey::Remixer, "remix"),
    (ItemKey::Director, "direção"),
];

fn creditos(tag: &Tag) -> Vec<Credito> {
    let mut v = Vec::new();
    for (chave, papel) in PAPEIS {
        for nome in juntar_nomes_com_barra(&varios(tag, *chave)) {
            // "Músico (instrumento)" das tags de intérprete fica como está: é a informação que interessa
            if !v.iter().any(|c: &Credito| c.papel == *papel && c.nome == nome) {
                v.push(Credito {
                    papel: (*papel).to_owned(),
                    nome,
                });
            }
        }
    }
    v
}

fn capa_de(tag: &Tag) -> Option<CapaEmbutida> {
    let fotos = tag.pictures();
    let p = fotos
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| fotos.first())?;
    if p.data().is_empty() {
        return None;
    }
    Some(CapaEmbutida {
        bytes: p.data().to_vec(),
        mime: p.mime_type().map(|m| m.as_str().to_owned()),
    })
}

/// Só o álbum e o artista do álbum (ou o da faixa), sem ler a capa: o que a sincronização usa para
/// reconhecer um álbum que o aparelho já tem por outro caminho (retorno 1.0, duplicatas no celular).
pub fn album_e_artista(caminho: &Path) -> Option<(String, String)> {
    sem_panico(|| ler_album_e_artista(caminho)).ok().flatten()
}

fn ler_album_e_artista(caminho: &Path) -> Option<(String, String)> {
    let opcoes = lofty::config::ParseOptions::new().read_cover_art(false);
    let arquivo = lofty::probe::Probe::open(caminho).ok()?.options(opcoes).read().ok()?;
    let tag = arquivo.primary_tag().or_else(|| arquivo.first_tag())?;
    let album = tag.album().map(|s| s.trim().to_owned()).unwrap_or_default();
    let mut artista = varios(tag, ItemKey::AlbumArtist).into_iter().next().unwrap_or_default();
    if artista.is_empty() {
        artista = tag.artist().map(|s| s.trim().to_owned()).unwrap_or_default();
    }
    (!album.is_empty()).then_some((artista, album))
}

/// Lê um arquivo. Nunca falha: um arquivo ilegível volta com `leitura_ok = false` e o motivo,
/// para aparecer no diagnóstico (Dopamine: `indexingSuccess`/`indexingFailureReason`).
pub fn ler(caminho: &Path) -> Lido {
    ler_com(caminho, true)
}

/// O mesmo sem ler a capa (que pode ter vários megabytes): para comparar músicas.
pub fn ler_sem_capa(caminho: &Path) -> Faixa {
    ler_com(caminho, false).faixa
}

/// A leitura cercada: a biblioteca de etiquetas em pânico com um arquivo malformado é uma leitura que falhou, e a
/// varredura segue para o próximo.
fn ler_com(caminho: &Path, com_capa: bool) -> Lido {
    sem_panico(|| ler_de_fato(caminho, com_capa)).unwrap_or_else(|e| {
        let mut faixa = so_o_nome(caminho);
        faixa.leitura_ok = false;
        faixa.leitura_erro = e;
        Lido { faixa, capa: None }
    })
}

/// O que se sabe da faixa sem abrir o arquivo.
fn so_o_nome(caminho: &Path) -> Faixa {
    Faixa {
        caminho: caminho.to_string_lossy().into_owned(),
        nome_arquivo: caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        formato: caminho
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default(),
        leitura_ok: true,
        ..Default::default()
    }
}

fn ler_de_fato(caminho: &Path, com_capa: bool) -> Lido {
    #[cfg(test)]
    assert!(
        !caminho.to_string_lossy().contains("panico-na-tag"),
        "etiqueta malformada"
    );
    let mut f = so_o_nome(caminho);
    let lido = lofty::probe::Probe::open(caminho).and_then(|p| {
        p.options(lofty::config::ParseOptions::new().read_cover_art(com_capa))
            .read()
    });
    let arquivo = match lido {
        Ok(a) => a,
        Err(e) => {
            f.leitura_ok = false;
            f.leitura_erro = e.to_string();
            return Lido { faixa: f, capa: None };
        }
    };
    let p = arquivo.properties();
    f.duracao_ms = p.duration().as_millis() as u64;
    f.kbps = p.audio_bitrate().or(p.overall_bitrate()).unwrap_or(0);
    f.taxa = p.sample_rate().unwrap_or(0);
    f.bits = p.bit_depth().map_or(0, u32::from);
    f.canais = p.channels().map_or(0, u32::from);
    let tag = arquivo.primary_tag().or_else(|| arquivo.first_tag());
    let capa = match tag {
        Some(t) => {
            preencher(&mut f, t);
            // capa: a da tag principal, ou a de qualquer outra tag do arquivo
            capa_de(t).or_else(|| arquivo.tags().iter().find_map(capa_de))
        }
        None => None,
    };
    Lido { faixa: f, capa }
}

/// Só o ISRC do arquivo (sem capa nem propriedades: é barato). Vazio sem etiqueta.
pub fn isrc(caminho: &Path) -> String {
    let op = lofty::config::ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let lido = sem_panico(|| lofty::probe::Probe::open(caminho).and_then(|p| p.options(op).read()));
    let Ok(Ok(arq)) = lido else {
        return String::new();
    };
    arq.tags()
        .iter()
        .find_map(|t| t.get_string(ItemKey::Isrc))
        .map(isrc_limpo)
        .unwrap_or_default()
}

/// "BR-ABC-12-34567" → "BRABC1234567"; vazio se não parece um ISRC.
pub fn isrc_limpo(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if t.len() == 12 { t } else { String::new() }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn decibeis_de_replaygain() {
        assert_eq!(decibeis("-6.54 dB"), Some(-6.54));
        assert_eq!(decibeis("+1,20 dB"), Some(1.2));
        assert_eq!(decibeis("0.988525"), Some(0.988525));
        assert_eq!(decibeis(""), None);
        assert_eq!(decibeis("nan"), None);
    }

    #[test]
    fn extensoes_de_audio() {
        assert!(e_audio(Path::new("a/b.FLAC")));
        assert!(e_audio(Path::new("x.opus")));
        assert!(!e_audio(Path::new("cover.jpg")));
        assert!(!e_audio(Path::new("semextensao")));
    }

    #[test]
    fn arquivo_ilegivel_vira_erro_registrado() {
        let dir = std::env::temp_dir().join(format!("audiophile-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("quebrado.flac");
        std::fs::write(&p, b"isto nao e flac").unwrap();
        let l = ler(&p);
        assert!(!l.faixa.leitura_ok);
        assert!(!l.faixa.leitura_erro.is_empty());
        assert_eq!(l.faixa.formato, "flac");
        assert_eq!(l.faixa.nome_arquivo, "quebrado.flac");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
