//! Qualidade de um álbum, para a busca de uma versão melhor (porte de `quality_of`, `describe_quality`,
//! `better_quality` e `album_quality` do `hub/curation.py`).

use super::ranqueamento::Candidato;

const SEM_PERDAS: &[&str] = &["flac", "wav", "aiff", "aif", "ape", "wv", "alac", "dsf", "dff"];
const SEM_PERDAS_NO_ALBUM: &[&str] = &["flac", "wav", "aiff", "aif", "ape", "wv", "alac"];

/// (sem perdas?, bits, amostragem). Sem perdas e desconhecido = 16 bits/44,1 kHz.
pub type Qualidade = (bool, u32, u32);

pub fn qualidade_de(formato: &str, bits: Option<u32>, taxa: Option<u32>) -> Qualidade {
    let f = formato.to_lowercase();
    let sp = SEM_PERDAS.contains(&f.trim_start_matches('.'));
    (
        sp,
        bits.filter(|b| *b > 0).unwrap_or(if sp { 16 } else { 0 }),
        taxa.filter(|t| *t > 0).unwrap_or(if sp { 44100 } else { 0 }),
    )
}

pub fn descrever(q: Qualidade) -> String {
    if !q.0 {
        return "com perdas".into();
    }
    let khz = f64::from(q.2) / 1000.0;
    // `{:g}` do Python: 44.1, 48, 96
    let khz = if khz.fract() == 0.0 {
        format!("{}", khz as u64)
    } else {
        format!("{khz}")
    };
    format!("sem perdas {} bits/{khz} kHz", q.1)
}

/// O candidato é melhor que o que já existe? Sem perdas ganha de com perdas; entre sem perdas, mais bits
/// ou amostragem maior. Bits e amostragem desconhecidos não provam nada.
pub fn melhor(c: &Candidato, atual: Qualidade) -> bool {
    let q = qualidade_de(&c.formato, c.bits, c.taxa);
    if !q.0 {
        return false;
    }
    if !atual.0 {
        return true;
    }
    if c.bits.is_none() && c.taxa.is_none() {
        return false;
    }
    (q.1, q.2) > (atual.1, atual.2) && q.1 >= atual.1 && q.2 >= atual.2
}

/// Uma faixa do álbum que já existe: (extensão, bits, amostragem).
pub fn do_album(faixas: &[(String, Option<u32>, Option<u32>)]) -> Qualidade {
    if faixas.is_empty() {
        return (false, 0, 0);
    }
    let sp = faixas
        .iter()
        .all(|(e, _, _)| SEM_PERDAS_NO_ALBUM.contains(&e.to_lowercase().as_str()));
    let (_, b, t) = faixas
        .iter()
        .max_by_key(|(_, b, t)| (b.unwrap_or(0), t.unwrap_or(0)))
        .expect("não vazio");
    (
        sp,
        b.filter(|x| *x > 0).unwrap_or(if sp { 16 } else { 0 }),
        t.filter(|x| *x > 0).unwrap_or(if sp { 44100 } else { 0 }),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cand(formato: &str, bits: Option<u32>, taxa: Option<u32>) -> Candidato {
        Candidato {
            formato: formato.into(),
            bits,
            taxa,
            ..Default::default()
        }
    }

    #[test]
    fn versao_melhor() {
        let mp3 = do_album(&[("mp3".into(), None, None)]);
        assert_eq!(mp3, (false, 0, 0));
        assert!(melhor(&cand("FLAC", None, None), mp3), "sem perdas ganha de com perdas");
        let cd = do_album(&[("flac".into(), Some(16), Some(44100)), ("flac".into(), None, None)]);
        assert_eq!(cd, (true, 16, 44100));
        assert!(!melhor(&cand("FLAC", None, None), cd), "desconhecido não prova nada");
        assert!(!melhor(&cand("FLAC", Some(16), Some(44100)), cd), "igual não é melhor");
        assert!(melhor(&cand("FLAC", Some(24), Some(96000)), cd));
        assert!(
            !melhor(&cand("FLAC", Some(24), Some(32000)), cd),
            "mais bits e menos amostragem não"
        );
        assert!(!melhor(&cand("MP3", None, None), mp3));
        assert_eq!(descrever(cd), "sem perdas 16 bits/44.1 kHz");
        assert_eq!(descrever((true, 24, 96000)), "sem perdas 24 bits/96 kHz");
        assert_eq!(descrever(mp3), "com perdas");
    }
}
