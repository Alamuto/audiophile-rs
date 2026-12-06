//! Texto para comparar nomes (porte do `fold`/`tokens` do Audiophile em Python): minúsculo, sem acento,
//! "&" vira "and", siglas com ponto viram uma palavra ("T.O.P" → "top", "R.E.M." → "rem") e só ficam
//! letras e números. Usado no "já tenho" e no ranqueamento da busca (R4.6).

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Minúsculas, sem acentos: "Ação" e "acao" se encontram.
pub fn dobrar(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn palavra(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

/// Junta siglas: duas ou mais "letra." seguidas (e uma letra final opcional) perdem os pontos.
fn juntar_siglas(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        let comeco = i == 0 || !palavra(c[i - 1]);
        if comeco {
            // conta pares "x."
            let mut j = i;
            let mut pares = 0;
            while j + 1 < c.len() && palavra(c[j]) && c[j + 1] == '.' {
                pares += 1;
                j += 2;
            }
            if pares >= 2 {
                for k in (i..j).step_by(2) {
                    out.push(c[k]);
                }
                // letra final sem ponto, se não continuar uma palavra
                if j < c.len() && palavra(c[j]) && !(j + 1 < c.len() && palavra(c[j + 1])) {
                    out.push(c[j]);
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// As palavras do texto, para comparar.
pub fn tokens(s: &str) -> Vec<String> {
    let s = juntar_siglas(&dobrar(s).replace('&', " and "));
    s.split(|c: char| !palavra(c))
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `consulta` cabe em `valor`: todas as palavras dela estão nele, ou as duas se parecem (≥ 75% em comum).
pub fn parecido(consulta: &str, valor: &str) -> bool {
    use std::collections::HashSet;
    let q: HashSet<String> = tokens(consulta).into_iter().collect();
    let v: HashSet<String> = tokens(valor).into_iter().collect();
    if q.is_empty() || v.is_empty() {
        return false;
    }
    q.is_subset(&v) || q.intersection(&v).count() as f64 / q.union(&v).count() as f64 >= 0.75
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn palavras_e_siglas() {
        assert_eq!(tokens("Tower of Power — T.O.P"), ["tower", "of", "power", "top"]);
        assert_eq!(tokens("R.E.M. & Björk"), ["rem", "and", "bjork"]);
        assert_eq!(tokens("U.S.A"), ["usa"]);
        assert_eq!(tokens("St. Vincent"), ["st", "vincent"], "um ponto só não é sigla");
        assert_eq!(tokens("Águas de Março (1972)"), ["aguas", "de", "marco", "1972"]);
    }

    #[test]
    fn parecidos() {
        assert!(parecido("artista album", "Artista - Álbum (Deluxe)"));
        assert!(parecido("Album", "(1993) Álbum"));
        assert!(!parecido("Outro", "Album"));
        assert!(!parecido("", "Album"));
        assert!(parecido("the beatles abbey road", "beatles abbey road the"));
    }
}
