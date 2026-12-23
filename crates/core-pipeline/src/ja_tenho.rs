//! "Já tenho" (porte do `LibraryIndex.lookup` do Audiophile em Python): o que a coleção já tem de um
//! artista, álbum ou faixa. Aqui não há índice próprio: as entradas vêm da biblioteca do player (o mesmo
//! banco), que já lê as tags e acompanha as mudanças das pastas.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use core_model::texto::parecido;

/// Uma faixa da coleção.
#[derive(Debug, Clone, PartialEq)]
pub struct Entrada {
    /// Relativo à coleção, com `/`.
    pub rel: String,
    /// Artista do álbum, ou o da faixa.
    pub artista: String,
    pub album: String,
    pub titulo: String,
    pub ext: String,
    pub bits: Option<u32>,
    pub taxa: Option<u32>,
}

impl Entrada {
    /// Monta a entrada com os mesmos recheios do Python quando falta tag: álbum = nome da pasta sem o
    /// "(1993) " da frente; título = nome do arquivo sem o número da frente.
    pub fn nova(rel: &str, artista: &str, album: &str, titulo: &str, bits: u32, taxa: u32) -> Self {
        let p = Path::new(rel);
        let album = if album.trim().is_empty() {
            let pai = p
                .parent()
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            tirar_ano(&pai).to_owned()
        } else {
            album.to_owned()
        };
        let titulo = if titulo.trim().is_empty() {
            tirar_numero(
                &p.file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        } else {
            titulo.to_owned()
        };
        Entrada {
            rel: rel.replace('\\', "/"),
            artista: artista.to_owned(),
            album,
            titulo,
            ext: p
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default(),
            bits: (bits > 0).then_some(bits),
            taxa: (taxa > 0).then_some(taxa),
        }
    }
}

/// "(1993) Álbum" → "Álbum".
fn tirar_ano(s: &str) -> &str {
    let b = s.as_bytes();
    if b.len() >= 6 && b[0] == b'(' && b[1..5].iter().all(u8::is_ascii_digit) && b[5] == b')' {
        s[6..].trim_start()
    } else {
        s
    }
}

/// "03 - Faixa", "(03) Faixa", "3. Faixa" → "Faixa".
fn tirar_numero(s: &str) -> String {
    let t = s.strip_prefix('(').unwrap_or(s);
    let digitos = t.chars().take_while(char::is_ascii_digit).count();
    if digitos == 0 || digitos > 3 {
        return s.to_owned();
    }
    let r = t[digitos..].strip_prefix(')').unwrap_or(&t[digitos..]).trim_start();
    let r = r.strip_prefix(['-', '.']).unwrap_or(r).trim_start();
    r.to_owned()
}

/// O que existe.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct JaTenho {
    pub na_colecao: bool,
    /// Já convertido para o celular (o Opus de mesmo caminho existe em `prontos`).
    pub nos_prontos: bool,
    /// "FLAC 24/96"
    pub qualidade: Option<String>,
    /// Pasta do álbum (ou o arquivo, se estiver na raiz), relativa à coleção.
    pub pasta: Option<String>,
    pub faixas: usize,
}

/// Procura (artista, álbum[, faixa]). Sem nada para procurar, não acha nada.
pub fn procurar(entradas: &[Entrada], artista: &str, album: &str, faixa: &str, prontos: Option<&Path>) -> JaTenho {
    if artista.trim().is_empty() && album.trim().is_empty() && faixa.trim().is_empty() {
        return JaTenho::default();
    }
    let achados: Vec<&Entrada> = entradas
        .iter()
        .filter(|e| {
            (artista.is_empty() || parecido(artista, &e.artista) || (e.artista.is_empty() && parecido(artista, &e.rel)))
                && (album.is_empty() || parecido(album, &e.album))
                && (faixa.is_empty() || parecido(faixa, &e.titulo))
        })
        .collect();
    if achados.is_empty() {
        return JaTenho::default();
    }
    let mut pastas: BTreeMap<String, Vec<&Entrada>> = BTreeMap::new();
    for e in achados {
        let pasta = Path::new(&e.rel)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        pastas.entry(pasta).or_default().push(e);
    }
    // a pasta com mais faixas (empate: a de maior nome, como no Python)
    let (pasta, faixas) = pastas
        .into_iter()
        .max_by(|a, b| a.1.len().cmp(&b.1.len()).then(a.0.cmp(&b.0)))
        .expect("não vazio");
    let melhor = faixas
        .iter()
        .max_by_key(|e| (e.bits.unwrap_or(0), e.taxa.unwrap_or(0)))
        .expect("não vazio");
    let mut qualidade = melhor.ext.to_uppercase();
    if let (Some(b), Some(t)) = (melhor.bits, melhor.taxa) {
        let khz = f64::from(t) / 1000.0;
        qualidade.push_str(&format!(
            " {b}/{}",
            if khz.fract() == 0.0 {
                format!("{khz:.0}")
            } else {
                format!("{khz}")
            }
        ));
    }
    let nos_prontos = prontos.is_some_and(|p| {
        faixas
            .iter()
            .any(|e| p.join(Path::new(&e.rel).with_extension("opus")).exists())
    });
    JaTenho {
        na_colecao: true,
        nos_prontos,
        qualidade: Some(qualidade),
        pasta: Some(if pasta.is_empty() { faixas[0].rel.clone() } else { pasta }),
        faixas: faixas.len(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn entradas() -> Vec<Entrada> {
        vec![
            Entrada::nova("(1993) T.O.P/01.flac", "Artista", "Álbum", "Um", 16, 44_100),
            Entrada::nova("(1993) T.O.P/02 - Dois.flac", "Artista", "Álbum", "", 24, 96_000),
            Entrada::nova("Outro/01.flac", "Fulano", "", "", 16, 44_100),
            Entrada::nova("solta.flac", "", "", "Solta", 16, 48_000),
        ]
    }

    #[test]
    fn pelas_tags_e_pela_pasta() {
        let e = entradas();
        let r = procurar(&e, "Artista", "Álbum", "", None);
        assert!(r.na_colecao && !r.nos_prontos);
        assert_eq!(r.pasta.as_deref(), Some("(1993) T.O.P"));
        assert_eq!(r.faixas, 2);
        assert_eq!(r.qualidade.as_deref(), Some("FLAC 24/96"));
        // sem tag de álbum: vale o nome da pasta
        assert!(procurar(&e, "fulano", "outro", "", None).na_colecao);
        assert_eq!(
            procurar(&e, "", "", "dois", None).faixas,
            1,
            "título pelo nome do arquivo"
        );
        assert_eq!(procurar(&e, "", "", "solta", None).pasta.as_deref(), Some("solta.flac"));
        assert_eq!(
            procurar(&e, "", "", "solta", None).qualidade.as_deref(),
            Some("FLAC 16/48")
        );
        assert!(!procurar(&e, "Ninguém", "Nada", "", None).na_colecao);
        assert_eq!(procurar(&e, "", "", "", None), JaTenho::default());
    }

    #[test]
    fn nos_prontos_pelo_opus() {
        let t = crate::testes_comuns::Tmp::new("ja-tenho");
        std::fs::create_dir_all(t.0.join("(1993) T.O.P")).unwrap();
        std::fs::write(t.0.join("(1993) T.O.P").join("01.opus"), b"o").unwrap();
        assert!(procurar(&entradas(), "artista", "album", "", Some(&t.0)).nos_prontos);
    }

    #[test]
    fn recheios() {
        assert_eq!(tirar_ano("(1993) Álbum"), "Álbum");
        assert_eq!(tirar_ano("1993 Álbum"), "1993 Álbum");
        assert_eq!(tirar_numero("03 - Faixa"), "Faixa");
        assert_eq!(tirar_numero("(3) Faixa"), "Faixa");
        // 4 dígitos não é número de faixa (o Python deixava só o "9")
        assert_eq!(tirar_numero("1999"), "1999");
        assert_eq!(tirar_numero("3. Faixa"), "Faixa");
    }
}
