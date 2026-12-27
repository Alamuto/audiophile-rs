//! Texto para comparar: uma dobra só e as formas que saem dela. As chaves de cada coisa estão em
//! [`crate::chaves`].
//!
//! Há dois graus de tirar acento, de propósito:
//!
//! - [`dobrar`]: todo acento de toda escrita (NFKD). É a da busca, da ordem alfabética e de quase todas as chaves.
//!   É larga: "が" vira "か" e as vogais do hindi somem;
//! - [`comparavel`]: só as letras latinas mais comuns. É a de comparar com o MusicBrainz sem palpite, onde juntar
//!   dois títulos diferentes é pior do que não achar.
//!
//! Trocar o resultado de qualquer uma muda chaves gravadas: o teste `chaves_gravadas` não deixa passar.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Minúsculas, sem acento e na forma de compatibilidade ("Águas" → "aguas", "ﬁ" → "fi", "Ａ" → "a"). Letras sem
/// decomposição (ø, ß, æ, ł) ficam como estão.
pub fn dobrar(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Tem alguma letra ou sinal que se vê (não é só espaço e caractere de largura zero)?
pub fn visivel(s: &str) -> bool {
    s.chars().any(|c| {
        !c.is_whitespace()
            && !c.is_control()
            && !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
    })
}

/// Minúsculas, só letras e números; o acento conta.
pub fn so_letras(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// [`dobrar`], só letras e números ("Weird Fishes_ Arpeggi" = "Weird Fishes/Arpeggi").
pub fn so_letras_sem_acento(s: &str) -> String {
    dobrar(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Minúsculas, só letras e números, sem os acentos latinos mais comuns (e ø → o, å → a).
pub fn comparavel(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ý' | 'ÿ' => 'y',
            c => sem_acento_latino(c),
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// A letra minúscula sem o acento. `ý` e `ÿ` ficam: a chave de álbum trocada com o celular nunca os tirou.
pub(crate) fn sem_acento_latino(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        outro => outro,
    }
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

/// As palavras do texto, para comparar (porte do `fold`/`tokens` do Audiophile em Python): "&" vira "and", siglas com
/// ponto viram uma palavra ("T.O.P" → "top") e só ficam letras de a a z e números.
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
    fn dobrar_tira_acentos_e_maiusculas() {
        for (de, para) in [
            ("Águas de Março", "aguas de marco"),
            ("A\u{301}guas de Marc\u{327}o", "aguas de marco"),
            ("BJÖRK — Homogénic", "bjork — homogenic"),
            ("ﬁ ½", "fi 1⁄2"),
            ("ＡＢＣ　１２３", "abc 123"),
            ("坂本龍一", "坂本龍一"),
            // o ponto do İ é um acento; o ı sem ponto e o ß são letras próprias
            ("İSTANBUL ılık", "istanbul ılık"),
            ("Straße", "straße"),
            // o sigma do fim da palavra não se junta com o maiúsculo (mudar é mudar chaves gravadas)
            ("Οδός", "οδος"),
            ("ΟΔΟΣ", "οδοσ"),
            ("Ёлка Й", "елка и"),
            ("مُحَمَّد", "محمد"),
            ("🎵 Música", "🎵 musica"),
        ] {
            assert_eq!(dobrar(de), para, "{de}");
        }
        // o atalho do texto simples dá o mesmo
        let ascii: String = (0..128u8).map(char::from).collect();
        let sem_atalho = dobrar(&format!("{ascii}é"));
        assert_eq!(format!("{}e", dobrar(&ascii)), sem_atalho);
    }

    #[test]
    fn os_dois_graus() {
        assert_eq!(comparavel("Björk & Sigur Rós"), "bjorksigurros");
        assert_eq!(comparavel("Røyksopp Ýmir"), "royksoppymir");
        // sem palpite: em japonês o acento muda a palavra
        assert_ne!(comparavel("が"), comparavel("か"));
        assert_eq!(dobrar("が"), dobrar("か"));
        assert_eq!(so_letras("AC/DC é"), "acdcé");
        assert_eq!(so_letras_sem_acento("AC/DC é"), "acdce");
    }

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
        // sem caber inteira: três de quatro palavras bastam, duas de três não
        assert!(parecido("um dois tres quatro", "um dois tres"));
        assert!(!parecido("um dois tres", "um dois"));
    }

    #[test]
    fn o_que_se_ve() {
        for s in ["a", " é ", "が", "🎵", ".", "\u{200b}x"] {
            assert!(visivel(s), "{s:?}");
        }
        for s in [
            "",
            " \t\n",
            "\u{0}\u{7f}",
            "\u{200b}\u{200e}",
            "\u{ad}",
            "\u{2060} \u{feff}",
        ] {
            assert!(!visivel(s), "{s:?}");
        }
    }
}
