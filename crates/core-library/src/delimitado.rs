//! Campos de várias vozes num texto só, como o Dopamine guarda: `;Artista 1;;Artista 2;`
//! (`DataDelimiter`, com o delimitador `;`).

const D: char = ';';

/// Junta os valores; cada um é aparado, os vazios caem, e um valor com `;` vira vários.
pub fn para_delimitado<S: AsRef<str>>(valores: &[S]) -> String {
    let mut s = String::new();
    for v in valores {
        for parte in v.as_ref().split(D).map(str::trim).filter(|p| !p.is_empty()) {
            s.push(D);
            s.push_str(parte);
            s.push(D);
        }
    }
    s
}

/// Separa de volta. Texto vazio dá `[""]`, como no Dopamine (o "desconhecido").
pub fn de_delimitado(s: &str) -> Vec<String> {
    if s.trim().is_empty() {
        return vec![String::new()];
    }
    s.split(D).filter(|x| !x.is_empty()).map(str::to_owned).collect()
}

/// `true` para nenhum valor ou um valor em branco.
pub fn desconhecido<S: AsRef<str>>(valores: &[S]) -> bool {
    valores.is_empty() || (valores.len() == 1 && valores[0].as_ref().trim().is_empty())
}

#[cfg(test)]
mod testes {
    // casos de data-delimiter.spec.ts do Dopamine
    use super::*;

    #[test]
    fn para_delimitado_como_o_dopamine() {
        assert_eq!(para_delimitado::<&str>(&[]), "");
        assert_eq!(para_delimitado(&["String 1"]), ";String 1;");
        assert_eq!(para_delimitado(&["String 1", "String 2"]), ";String 1;;String 2;");
        assert_eq!(para_delimitado(&[" String 1", "  String 2"]), ";String 1;;String 2;");
        assert_eq!(para_delimitado(&["String 1 ", "String 2   "]), ";String 1;;String 2;");
        assert_eq!(para_delimitado(&["String 1", "", "String 2"]), ";String 1;;String 2;");
        assert_eq!(
            para_delimitado(&["String 1", "String 2", "String 3; String 4"]),
            ";String 1;;String 2;;String 3;;String 4;"
        );
    }

    #[test]
    fn de_delimitado_como_o_dopamine() {
        assert_eq!(de_delimitado(""), [""]);
        assert_eq!(de_delimitado("the string"), ["the string"]);
        assert_eq!(de_delimitado(";the string;"), ["the string"]);
        assert_eq!(
            de_delimitado(";the string 1;;the string 2;"),
            ["the string 1", "the string 2"]
        );
        assert_eq!(
            de_delimitado(";the string 1;the string 2;"),
            ["the string 1", "the string 2"]
        );
    }

    #[test]
    fn valor_desconhecido() {
        assert!(desconhecido::<&str>(&[]));
        assert!(desconhecido(&[""]));
        assert!(desconhecido(&["  "]));
        assert!(!desconhecido(&["a"]));
        assert!(!desconhecido(&["", ""]));
    }
}
