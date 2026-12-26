//! Buscar e Explorar (R7.6). Com texto, a busca mostra os resultados em abas sublinhadas (Tudo,
//! Faixas, Álbuns, Artistas, Playlists, Catálogo e Soulseek); vazia, explora a coleção por categorias:
//! Descobrir, Da sua coleção (chegou agora, esquecidas, nunca tocadas), Gêneros e Décadas.

pub(crate) mod desenho;

use crate::registro_ui::Ouvir as _;
use crate::sessao::Sessao;
use core_library::colecao::Colecao;
use gpui_kit::AppContext;
use gpui_kit::Entity;
use gpui_kit::ScrollHandle;
use gpui_kit::Subscription;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Window};

use crate::app::{Casca, Tela};

/// O estado da aba Buscar.
pub struct BuscarUi {
    /// O campo da aba Buscar (R7.2): a aba vira este campo quando está ativa.
    pub campo: Entity<InputState>,
    pub _assinatura: Subscription,
    /// R7.6: a aba de resultado aberta e a categoria do Explorar
    pub aba: usize,
    /// histórico da busca, a mais recente primeiro; `recentes_todas` abre a lista inteira
    pub recentes: Vec<String>,
    pub recentes_todas: bool,
    pub categoria: Option<crate::telas::buscar::Categoria>,
    pub rolagem: ScrollHandle,
}

impl BuscarUi {
    pub fn novo(sessao: &Sessao, window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let busca = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("O que você quer ouvir?")));
        let assinatura_busca = cx.escuta_texto(
            "busca",
            &busca,
            window,
            |this: &mut Casca, campo, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    let q = campo.read(cx).value().to_string();
                    this.lembrar_busca(&q);
                }
                if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    cx.notify();
                }
            },
        );
        Self {
            campo: busca,
            _assinatura: assinatura_busca,
            aba: 0,
            recentes: sessao.buscas.clone(),
            recentes_todas: false,
            categoria: None,
            rolagem: ScrollHandle::new(),
        }
    }
}

/// As abas de resultado, na ordem em que aparecem.
pub const ABAS: [&str; 8] = [
    tr_chave!("Tudo"),
    tr_chave!("Faixas"),
    tr_chave!("Álbuns"),
    tr_chave!("Artistas"),
    tr_chave!("Playlists"),
    tr_chave!("Catálogo"),
    "Soulseek",
    tr_chave!("Plugins"),
];
pub const ABA_CATALOGO: usize = 5;
pub const ABA_SOULSEEK: usize = 6;
pub const ABA_PLUGINS: usize = 7;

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
                let mut l: Vec<usize> = (0..a.len())
                    .filter(|&i| a[i].tocadas > 0 && agora - a[i].tocado_em > ESQUECIDO_S)
                    .collect();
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
    if (1900..2000).contains(&d) {
        format!("{}", d % 100)
    } else {
        d.to_string()
    }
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
    nomes
        .iter()
        .filter(|(_, n)| core_store::dobrar(n).contains(&q))
        .map(|(id, _)| *id)
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoBusca {
    Aba(usize),
    /// abre uma categoria do Explorar (None: volta)
    Categoria(Option<Categoria>),
    /// manda o texto da busca para o Soulseek e abre a tela dele
    Soulseek,
    /// busca de novo um item do histórico
    Recente(String),
    /// tira um item do histórico
    Esquecer(String),
    /// mostra (ou esconde) o histórico inteiro
    HistoricoInteiro(bool),
    LimparHistorico,
}

/// Quantas buscas o histórico guarda (a tela vazia mostra só as 3 últimas).
const HISTORICO_MAX: usize = 50;

/// Põe `q` no topo do histórico, sem repetir (caixa e acento não contam).
pub fn lembrar(historico: &mut Vec<String>, q: &str) -> bool {
    let q = q.trim();
    if q.chars().count() < 2 {
        return false;
    }
    let chave = crate::telas::playlists::dobrar_busca(q);
    historico.retain(|h| crate::telas::playlists::dobrar_busca(h) != chave);
    historico.insert(0, q.to_owned());
    historico.truncate(HISTORICO_MAX);
    true
}

impl Casca {
    pub fn lembrar_busca(&mut self, q: &str) {
        if lembrar(&mut self.buscar.recentes, q) {
            self.sessao_mudou = true;
        }
    }

    /// Busca limpa e com o cursor no campo; o que estava escrito vai para o histórico.
    pub fn busca_nova(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.buscar.campo.read(cx).value().to_string();
        self.lembrar_busca(&q);
        self.buscar.campo.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        self.buscar.aba = 0;
        self.buscar.categoria = None;
        self.buscar.recentes_todas = false;
        self.buscar.rolagem.set_offset(Default::default());
    }

    pub fn executar_busca(&mut self, a: &AcaoBusca, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoBusca::Aba(i) => {
                self.buscar.aba = (*i).min(ABAS.len() - 1);
                self.buscar.rolagem.set_offset(Default::default());
            }
            AcaoBusca::Categoria(k) => {
                self.buscar.categoria = *k;
                self.buscar.rolagem.set_offset(Default::default());
            }
            AcaoBusca::Soulseek => {
                let q = self.buscar.campo.read(cx).value().trim().to_string();
                if q.is_empty() {
                    return;
                }
                self.lembrar_busca(&q);
                self.ir_pela_aba(Tela::Soulseek, window, cx);
                self.executar(
                    &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::BuscarTermo(q)),
                    window,
                    cx,
                );
            }
            AcaoBusca::Recente(q) => {
                self.lembrar_busca(q);
                self.buscar.campo.update(cx, |s, cx| {
                    s.set_value(q.clone(), window, cx);
                    s.focus(window, cx);
                });
                self.buscar.aba = 0;
                self.buscar.rolagem.set_offset(Default::default());
            }
            AcaoBusca::Esquecer(q) => {
                self.buscar.recentes.retain(|h| h != q);
                self.sessao_mudou = true;
            }
            AcaoBusca::HistoricoInteiro(b) => self.buscar.recentes_todas = *b,
            AcaoBusca::LimparHistorico => {
                self.buscar.recentes.clear();
                self.buscar.recentes_todas = false;
                self.sessao_mudou = true;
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

    #[test]
    fn historico_sem_repetir_e_o_mais_novo_primeiro() {
        let mut h = Vec::new();
        assert!(lembrar(&mut h, "toxicity"));
        assert!(lembrar(&mut h, "Radiohead"));
        assert!(lembrar(&mut h, "  Toxicity "));
        assert!(!lembrar(&mut h, " a "));
        assert_eq!(h, vec!["Toxicity", "Radiohead"]);
        for i in 0..60 {
            lembrar(&mut h, &format!("busca {i}"));
        }
        assert_eq!(h.len(), HISTORICO_MAX);
        assert_eq!(h[0], "busca 59");
    }
}
