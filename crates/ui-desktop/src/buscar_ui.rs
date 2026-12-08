//! Buscar e Explorar (R7.6). Com texto, a busca mostra os resultados em abas sublinhadas (Tudo,
//! Faixas, Álbuns, Artistas, Playlists e Soulseek); vazia, explora a coleção por categorias:
//! Descobrir, Da sua coleção (chegou agora, esquecidas, nunca tocadas), Gêneros e Décadas.

use core_library::colecao::Colecao;
use gpui_kit::{Context, Window};

use crate::app::{Casca, Tela};

/// As abas de resultado, na ordem em que aparecem.
pub const ABAS: [&str; 6] = [tr_chave!("Tudo"), tr_chave!("Faixas"), tr_chave!("Álbuns"), tr_chave!("Artistas"), tr_chave!("Playlists"), "Soulseek"];
pub const ABA_SOULSEEK: usize = 5;

/// Quantos meses sem tocar fazem um álbum "esquecido".
const ESQUECIDO_S: i64 = 180 * 86_400;
/// O máximo de álbuns numa categoria (a grade não precisa de mais).
const MAX: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Categoria {
    Chegou,
    Esquecidas,
    Nunca,
    /// o ano em que a década começa (1970, 1980...)
    Decada(u32),
}

impl Categoria {
    pub fn titulo(self) -> String {
        match self {
            Categoria::Chegou => tr!("Chegou agora").into(),
            Categoria::Esquecidas => tr!("Esquecidas").into(),
            Categoria::Nunca => tr!("Nunca tocadas").into(),
            Categoria::Decada(d) => trf!("Anos {a0}", a0 = nome_decada(d)),
        }
    }

    pub fn subtitulo(self) -> &'static str {
        match self {
            Categoria::Chegou => tr!("Os álbuns que entraram por último na coleção"),
            Categoria::Esquecidas => tr!("Você ouvia, mas faz mais de seis meses que não toca"),
            Categoria::Nunca => tr!("Na coleção e nunca tocados"),
            Categoria::Decada(_) => tr!("Pelo ano do álbum, os mais ouvidos primeiro"),
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Categoria::Chegou => "sparkles",
            Categoria::Esquecidas => "history",
            Categoria::Nunca => "disc-3",
            Categoria::Decada(_) => "calendar",
        }
    }

    /// Os álbuns da categoria, já na ordem.
    pub fn albuns(self, c: &Colecao, agora: i64) -> Vec<usize> {
        let a = &c.albuns;
        let mut l: Vec<usize> = match self {
            Categoria::Chegou => {
                let mut l: Vec<usize> = (0..a.len()).collect();
                l.sort_by_key(|&i| std::cmp::Reverse(a[i].adicionado));
                l
            }
            Categoria::Esquecidas => {
                let mut l: Vec<usize> =
                    (0..a.len()).filter(|&i| a[i].tocadas > 0 && agora - a[i].tocado_em > ESQUECIDO_S).collect();
                // os que você mais ouvia antes
                l.sort_by_key(|&i| (std::cmp::Reverse(a[i].tocadas), a[i].tocado_em));
                l
            }
            Categoria::Nunca => {
                let mut l: Vec<usize> = (0..a.len()).filter(|&i| a[i].tocadas == 0).collect();
                l.sort_by_key(|&i| std::cmp::Reverse(a[i].adicionado));
                l
            }
            Categoria::Decada(d) => {
                let mut l: Vec<usize> = (0..a.len()).filter(|&i| a[i].ano >= d && a[i].ano < d + 10).collect();
                l.sort_by_key(|&i| (std::cmp::Reverse(a[i].tocadas), a[i].ano));
                l
            }
        };
        l.truncate(MAX);
        l
    }
}

/// "70", "80", "2000", "2010": como se fala.
pub fn nome_decada(d: u32) -> String {
    if (1900..2000).contains(&d) { format!("{}", d % 100) } else { d.to_string() }
}

/// As décadas que têm álbuns na coleção (com quantos), da mais antiga para a mais nova. Anos
/// absurdos (0, ou antes de 1900) ficam de fora.
pub fn decadas(c: &Colecao) -> Vec<(u32, usize)> {
    let mut m: std::collections::BTreeMap<u32, usize> = Default::default();
    for a in &c.albuns {
        if (1900..=2100).contains(&a.ano) {
            *m.entry(a.ano / 10 * 10).or_default() += 1;
        }
    }
    m.into_iter().collect()
}

/// As playlists cujo nome casa com o texto (sem diferenciar maiúsculas e acentos).
pub fn playlists_que_casam(nomes: &[(i64, String)], q: &str) -> Vec<i64> {
    let q = core_store::dobrar(q);
    nomes.iter().filter(|(_, n)| core_store::dobrar(n).contains(&q)).map(|(id, _)| *id).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoBusca {
    Aba(usize),
    /// abre uma categoria do Explorar (None: volta)
    Categoria(Option<Categoria>),
    /// manda o texto da busca para o Soulseek e abre a tela dele
    Soulseek,
}

impl Casca {
    pub fn executar_busca(&mut self, a: &AcaoBusca, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoBusca::Aba(i) => {
                self.busca_aba = (*i).min(ABAS.len() - 1);
                self.rolagem_busca.set_offset(Default::default());
            }
            AcaoBusca::Categoria(k) => {
                self.busca_categoria = *k;
                self.rolagem_busca.set_offset(Default::default());
            }
            AcaoBusca::Soulseek => {
                let q = self.busca.read(cx).value().trim().to_string();
                if q.is_empty() {
                    return;
                }
                self.ir_pela_aba(Tela::Soulseek, window, cx);
                self.executar_slsk(&crate::slsk_ui::AcaoSlsk::BuscarTermo(q), window, cx);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn decadas_falam_como_gente() {
        assert_eq!(nome_decada(1970), "70");
        assert_eq!(nome_decada(2010), "2010");
    }

    #[test]
    fn playlists_ignoram_acento_e_caixa() {
        let l = vec![(1, "Músicas de Verão".to_owned()), (2, "Trabalho".to_owned())];
        assert_eq!(playlists_que_casam(&l, "verao"), vec![1]);
        assert_eq!(playlists_que_casam(&l, "TRAB"), vec![2]);
    }
}
