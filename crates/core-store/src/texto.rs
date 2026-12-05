//! Texto para busca: minúsculo e sem acento ("Águas de Março" → "aguas de marco").

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Dobra o texto para comparação: decompõe (NFKD), tira as marcas de acento e passa para minúsculo.
/// Letras sem decomposição (ø, ß, æ) ficam como estão; escritas sem acento (japonês) também.
pub fn dobrar(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod testes {
    use super::dobrar;

    #[test]
    fn tira_acentos_e_maiusculas() {
        assert_eq!(dobrar("Águas de Março"), "aguas de marco");
        assert_eq!(dobrar("BJÖRK — Homogénic"), "bjork — homogenic");
        assert_eq!(dobrar("ﬁ ½"), "fi 1⁄2"); // compatibilidade (NFKD)
        assert_eq!(dobrar("坂本龍一"), "坂本龍一");
        assert_eq!(dobrar("Sigur Rós"), "sigur ros");
    }
}
