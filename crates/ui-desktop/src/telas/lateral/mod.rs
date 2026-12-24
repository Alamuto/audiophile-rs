//! R7.9: arrastar e soltar na Biblioteca. Uma playlist arrastada vai para uma pasta (ou para a raiz);
//! qualquer item (playlist, álbum, artista, gênero) solto nos Fixados fica fixado, e um fixado solto
//! sobre outro muda de lugar entre eles.

pub(crate) mod desenho;

use crate::app::Casca;
use crate::sessao::Sessao;
use core_library::colecao::TipoArtista;
use gpui_kit::Context;
use gpui_kit::FocusHandle;
use std::sync::Arc;

/// O estado da barra lateral.
pub struct LateralUi {
    /// O título "Sua biblioteca" da lateral (um botão que leva ao Início, alcançável pelo Tab).
    pub foco_biblioteca: FocusHandle,
    /// Só mudam com a coleção (as estrelas e o "amei" não mexem nelas), ao contrário de `vistas`.
    pub ordens: Option<Arc<crate::telas::lateral::desenho::OrdensLateral>>,
    /// Onde está cada fixado na coleção: (tipo de artista, os fixados, índices).
    pub fixados: Option<(TipoArtista, Vec<String>, Vec<Option<usize>>)>,
    /// retorno R9, item 22: a lateral arrastada (largura) e o arrasto em curso (x e largura no começo)
    pub largura: Option<f32>,
    pub arrastando: Option<(f32, f32)>,
}

impl LateralUi {
    pub fn novo(sessao: &Sessao, cx: &mut Context<Casca>) -> Self {
        Self {
            foco_biblioteca: cx.focus_handle(),
            ordens: None,
            fixados: None,
            largura: sessao.largura_lateral,
            arrastando: None,
        }
    }
}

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
    /// Fixa na lateral, ou solta o que já estava fixado.
    pub fn fixar(&mut self, k: &str) {
        let k = k.to_owned();
        let _ = self.motor.mudar_config(|c| {
            let f = &mut c.interface.fixados;
            if let Some(i) = f.iter().position(|x| *x == k) {
                f.remove(i);
            } else {
                f.insert(0, k);
            }
        });
    }

    /// Recolhe uma seção da lateral, ou abre a recolhida.
    pub fn recolher_secao(&mut self, s: &str) {
        let s = s.to_owned();
        let _ = self.motor.mudar_config(|c| {
            let r = &mut c.interface.secoes_recolhidas;
            if let Some(i) = r.iter().position(|x| *x == s) {
                r.remove(i);
            } else {
                r.push(s);
            }
        });
    }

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
