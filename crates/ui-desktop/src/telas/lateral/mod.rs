//! R7.9: arrastar e soltar na Biblioteca. Uma playlist arrastada vai para uma pasta (ou para a raiz);
//! qualquer item (playlist, álbum, artista, gênero) solto nos Fixados fica fixado, e um fixado solto
//! sobre outro muda de lugar entre eles.

pub(crate) mod desenho;

use crate::app::Casca;

/// Põe `chave` nos fixados antes de `antes` (ou no fim); se já estava, só muda de lugar.
pub fn fixar_em(fixados: &mut Vec<String>, chave: &str, antes: Option<&str>) {
    if antes == Some(chave) {
        return;
    }
    fixados.retain(|x| x != chave);
    let onde = antes
        .and_then(|a| fixados.iter().position(|x| x == a))
        .unwrap_or(fixados.len());
    fixados.insert(onde, chave.to_owned());
}

impl Casca {
    pub fn fixar_em(&mut self, chave: &str, antes: Option<&str>) {
        let novo = !self.motor.config().interface.fixados.iter().any(|x| x == chave);
        let _ = self
            .motor
            .mudar_config(|c| fixar_em(&mut c.interface.fixados, chave, antes));
        if novo {
            self.avisar(tr!("Fixado na Biblioteca"), false);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fixar_e_reordenar() {
        let mut f: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        fixar_em(&mut f, "d", None);
        assert_eq!(f, ["a", "b", "c", "d"]);
        fixar_em(&mut f, "d", Some("b"));
        assert_eq!(f, ["a", "d", "b", "c"]);
        fixar_em(&mut f, "a", Some("c"));
        assert_eq!(f, ["d", "b", "a", "c"]);
        fixar_em(&mut f, "c", Some("c"));
        assert_eq!(f, ["d", "b", "a", "c"]);
        fixar_em(&mut f, "x", Some("nao-existe"));
        assert_eq!(f.last().unwrap(), "x");
    }
}
