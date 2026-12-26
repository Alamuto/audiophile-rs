//! Abas estilo navegador na barra de cima (R7.2, o dicionário de design).
//!
//! Três abas fixas (Início, Descobrir, Buscar) e as que o usuário abre: Ctrl+clique num álbum, artista,
//! gênero ou playlist, "Abrir em nova aba" no menu, ou uma ferramenta (Soulseek, Esteira, Comunidade,
//! Aparelhos, Configurações), que abre uma aba só dela. Cada aba lembra onde está e tem o próprio
//! "voltar". A navegação de sempre (`ir`, `abrir_detalhe`, `voltar`) não sabe das abas: a casca compara o
//! lugar a cada quadro ([`Abas::seguir`]) e a aba ativa acompanha.

use crate::app::{Detalhe, Tela};

/// Onde uma aba está: a tela, o detalhe aberto por cima e a playlist escolhida.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lugar {
    pub tela: Tela,
    pub detalhe: Option<Detalhe>,
    pub playlist: Option<i64>,
}

impl Lugar {
    pub fn de(tela: Tela) -> Self {
        Lugar {
            tela,
            detalhe: None,
            playlist: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Aba {
    pub lugar: Lugar,
    /// A raiz de uma aba fixa (Início, Soulseek, Buscar); `None` nas abertas pelo usuário.
    pub fixa: Option<Tela>,
    /// Para onde o "voltar" leva, do mais antigo ao mais recente.
    pub atras: Vec<Lugar>,
}

/// As telas que são ferramentas: abrem numa aba só delas (e voltam a ela se já estiver aberta).
pub fn e_ferramenta(t: Tela) -> bool {
    matches!(
        t,
        Tela::Descobrir
            | Tela::Comunidade
            | Tela::Esteira
            | Tela::Aparelhos
            | Tela::Estatisticas
            | Tela::Feedback
            | Tela::Spotify
            | Tela::Verificador
            | Tela::Plugins
            | Tela::Repetidas
            | Tela::Verificacoes
            | Tela::Notificacoes
            | Tela::Guia
            | Tela::Config
    )
}

/// As raízes das abas fixas, na ordem da barra.
pub const FIXAS: [Tela; 3] = [Tela::Inicio, Tela::Soulseek, Tela::Buscar];

/// Quantos lugares o "voltar" de uma aba guarda.
const MAX_ATRAS: usize = 50;

#[derive(Debug, Clone)]
pub struct Abas {
    pub lista: Vec<Aba>,
    pub ativa: usize,
    /// As fechadas, para Ctrl+Shift+T.
    pub fechadas: Vec<Aba>,
    /// O próximo [`Abas::seguir`] troca o lugar da aba sem guardar no "voltar" (troca de aba, voltar).
    pub sem_historico: bool,
}

impl Default for Abas {
    fn default() -> Self {
        Abas {
            lista: FIXAS
                .iter()
                .map(|t| Aba {
                    lugar: Lugar::de(*t),
                    fixa: Some(*t),
                    atras: Vec::new(),
                })
                .collect(),
            ativa: 0,
            fechadas: Vec::new(),
            sem_historico: false,
        }
    }
}

/// O que a casca precisa fazer depois de uma operação nas abas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Efeito {
    /// Nada muda na tela.
    Nada,
    /// Ir para este lugar (sem guardar no "voltar").
    Ir(Lugar),
}

impl Abas {
    /// As abas guardadas na sessão (tela e playlist das abertas pelo usuário; os detalhes não voltam,
    /// porque os índices mudam a cada varredura). A ativa começa em `tela` (a da sessão ou a pedida).
    pub fn da_sessao(abertas: &[(String, i64)], ativa: usize, tela: Tela) -> Self {
        let mut a = Abas::default();
        for (k, pl) in abertas {
            // uma aba guardada de uma tela que hoje é fixa (o Soulseek, antes da troca) não duplica
            if let Some(t) = Tela::de_chave(k).filter(|t| !FIXAS.contains(t) || *pl > 0) {
                a.lista.push(Aba {
                    lugar: Lugar {
                        tela: t,
                        detalhe: None,
                        playlist: (*pl > 0).then_some(*pl),
                    },
                    fixa: None,
                    atras: Vec::new(),
                });
            }
        }
        a.ativa = ativa.min(a.lista.len() - 1);
        // a tela pedida (ou a da sessão) manda: a raiz de uma fixa ativa a fixa; uma ferramenta, a aba dela
        if let Some(i) = FIXAS.iter().position(|f| *f == tela) {
            a.ativa = i;
        } else if e_ferramenta(tela) {
            let _ = a.ferramenta(tela);
        }
        a.lista[a.ativa].lugar.tela = tela;
        a.sem_repetidas();
        a.sem_historico = true;
        a
    }

    pub fn atual(&self) -> &Aba {
        &self.lista[self.ativa]
    }

    /// O lugar na tela mudou: a aba ativa acompanha. Com `nova_aba` (Ctrl+clique), o lugar novo vai para
    /// uma aba nova e a ativa fica onde estava; a casca então volta a tela para lá (o efeito diz para onde).
    pub fn seguir(&mut self, agora: Lugar, nova_aba: bool) -> Efeito {
        let antes = self.lista[self.ativa].lugar;
        if antes == agora {
            self.sem_historico = false;
            return Efeito::Nada;
        }
        if nova_aba && !matches!(agora.tela, Tela::Tocando) {
            self.abrir(agora);
            return Efeito::Ir(agora);
        }
        // a raiz de uma aba fixa (Soulseek, Buscar…) ou uma ferramenta (Configurações, Esteira…) aberta por
        // outro caminho (atalho, lateral, a bancada) vai para a aba dela, nunca para dentro da aba ativa:
        // senão a aba "Início" ficava marcada mostrando o Soulseek
        if !nova_aba && agora.detalhe.is_none() && antes.tela != agora.tela {
            if let Some(i) = FIXAS.iter().position(|f| *f == agora.tela)
                && i != self.ativa
            {
                self.ativa = i;
                self.lista[i].lugar = agora;
                self.sem_historico = false;
                return Efeito::Nada;
            }
            if e_ferramenta(agora.tela) {
                match self
                    .lista
                    .iter()
                    .position(|a| a.fixa.is_none() && a.lugar.tela == agora.tela)
                {
                    Some(i) => {
                        self.ativa = i;
                        self.lista[i].lugar = agora;
                    }
                    None => {
                        self.abrir(agora);
                    }
                }
                self.sem_historico = false;
                return Efeito::Nada;
            }
        }
        if std::mem::take(&mut self.sem_historico) {
            self.lista[self.ativa].lugar = agora;
            return Efeito::Nada;
        }
        let a = &mut self.lista[self.ativa];
        a.atras.push(antes);
        if a.atras.len() > MAX_ATRAS {
            a.atras.remove(0);
        }
        a.lugar = agora;
        Efeito::Nada
    }

    /// Abre `lugar` numa aba nova logo depois da ativa (as fixas ficam sempre juntas, à esquerda) e
    /// vai para ela.
    pub fn abrir(&mut self, lugar: Lugar) -> Efeito {
        let i = (self.ativa + 1).max(FIXAS.len());
        self.lista.insert(
            i,
            Aba {
                lugar,
                fixa: None,
                atras: Vec::new(),
            },
        );
        self.ativa = i;
        self.sem_historico = true;
        Efeito::Ir(lugar)
    }

    /// Uma ferramenta: a aba que já mostra essa tela, ou uma nova.
    pub fn ferramenta(&mut self, t: Tela) -> Efeito {
        if let Some(i) = self.lista.iter().position(|a| a.fixa.is_none() && a.lugar.tela == t) {
            return self.ativar(i);
        }
        self.abrir(Lugar::de(t))
    }

    /// Vai para a aba `i`. Clicar na aba fixa que já está ativa volta para a raiz dela.
    pub fn ativar(&mut self, i: usize) -> Efeito {
        if i >= self.lista.len() {
            return Efeito::Nada;
        }
        if i == self.ativa {
            let a = &mut self.lista[i];
            return match a.fixa {
                Some(raiz) if a.lugar != Lugar::de(raiz) => {
                    a.atras.clear();
                    a.lugar = Lugar::de(raiz);
                    self.sem_historico = true;
                    Efeito::Ir(a.lugar)
                }
                _ => Efeito::Nada,
            };
        }
        self.ativa = i;
        self.sem_historico = true;
        // retorno R9, item 5: a Busca não guarda onde parou (como num navegador); volta sempre ao começo
        let a = &mut self.lista[i];
        if a.fixa == Some(Tela::Buscar) {
            a.atras.clear();
            a.lugar = Lugar::de(Tela::Buscar);
        }
        Efeito::Ir(self.lista[i].lugar)
    }

    /// Fecha a aba `i` (as fixas não fecham). Indo embora da ativa, a da esquerda assume.
    pub fn fechar(&mut self, i: usize) -> Efeito {
        if i >= self.lista.len() || self.lista[i].fixa.is_some() {
            return Efeito::Nada;
        }
        let a = self.lista.remove(i);
        self.fechadas.push(a);
        if self.fechadas.len() > 20 {
            self.fechadas.remove(0);
        }
        if i < self.ativa {
            self.ativa -= 1;
            Efeito::Nada
        } else if i == self.ativa {
            self.ativa = i.saturating_sub(1).min(self.lista.len() - 1);
            self.sem_historico = true;
            Efeito::Ir(self.lista[self.ativa].lugar)
        } else {
            Efeito::Nada
        }
    }

    /// Ctrl+Shift+T: reabre a última fechada.
    pub fn reabrir(&mut self) -> Efeito {
        match self.fechadas.pop() {
            Some(a) => {
                let i = (self.ativa + 1).max(FIXAS.len()).min(self.lista.len());
                let lugar = a.lugar;
                self.lista.insert(i, a);
                self.ativa = i;
                self.sem_historico = true;
                Efeito::Ir(lugar)
            }
            None => Efeito::Nada,
        }
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab.
    pub fn proxima(&mut self, passo: isize) -> Efeito {
        let n = self.lista.len() as isize;
        let i = (self.ativa as isize + passo).rem_euclid(n) as usize;
        self.ativar(i)
    }

    /// O "voltar" da aba ativa.
    pub fn voltar(&mut self) -> Efeito {
        let a = &mut self.lista[self.ativa];
        match a.atras.pop() {
            Some(l) => {
                a.lugar = l;
                self.sem_historico = true;
                Efeito::Ir(l)
            }
            None => Efeito::Nada,
        }
    }

    /// O "Tocando agora" e as ferramentas ficam numa aba só, a ativa de preferência. Uma aba de trás que virou
    /// "Tocando agora" volta para onde estava antes; sem ter para onde voltar, ou repetida, ela sai.
    pub fn sem_repetidas(&mut self) {
        let unica = |t: Tela| t == Tela::Tocando || e_ferramenta(t);
        if self.lista[self.ativa].lugar.tela == Tela::Tocando {
            for (i, a) in self.lista.iter_mut().enumerate() {
                while i != self.ativa
                    && a.lugar.tela == Tela::Tocando
                    && let Some(l) = a.atras.pop().or(a.fixa.map(Lugar::de))
                {
                    a.lugar = l;
                }
            }
        }
        let mut vistas = vec![self.lista[self.ativa].lugar.tela];
        let mut i = 0;
        while i < self.lista.len() {
            let a = &self.lista[i];
            let t = a.lugar.tela;
            if i != self.ativa && a.fixa.is_none() && unica(t) {
                if vistas.contains(&t) {
                    self.lista.remove(i);
                    if i < self.ativa {
                        self.ativa -= 1;
                    }
                    continue;
                }
                vistas.push(t);
            }
            i += 1;
        }
    }

    /// Para a sessão: os lugares das abas abertas pelo usuário (as fixas sempre existem).
    pub fn abertas(&self) -> impl Iterator<Item = &Aba> {
        self.lista.iter().filter(|a| a.fixa.is_none())
    }
}

// ------------------------------------------------------------------ a casca

use std::time::{Duration, Instant};

use gpui_kit::{Context, Window};

use crate::app::{AcaoAba, Casca};

impl Casca {
    /// Onde a tela está agora.
    pub fn lugar_atual(&self) -> Lugar {
        Lugar {
            tela: self.tela,
            detalhe: self.detalhe,
            playlist: if self.tela == Tela::Playlists {
                self.listas.sel
            } else {
                None
            },
        }
    }

    /// Leva a tela para `l` (troca de aba, voltar, abrir da lateral).
    pub fn ir_lugar(&mut self, l: Lugar, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = l.playlist
            && self.listas.sel != Some(id)
        {
            self.listas.sel = Some(id);
            self.recalcular_itens();
        }
        self.ir(l.tela);
        self.sincronizar_filtro(window, cx);
        match l.detalhe {
            Some(d) if self.detalhe != Some(d) => self.abrir_detalhe(d),
            Some(_) => {}
            None => self.detalhe = None,
        }
    }

    /// A cada quadro: a aba ativa acompanha o lugar; um Ctrl+clique que navegou abre aba nova.
    pub fn seguir_abas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let agora = self.lugar_atual();
        let ctrl = self
            .ctrl_clique
            .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
        let mudou = self.abas.atual().lugar != agora;
        if mudou
            || self
                .ctrl_clique
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(1500))
        {
            self.ctrl_clique = None;
        }
        if !mudou {
            self.abas.sem_historico = false;
            return;
        }
        // com Ctrl, `seguir` abre a aba nova já com o lugar que está na tela (a de antes fica onde
        // estava); sem Ctrl, a ativa acompanha
        let _ = self.abas.seguir(agora, ctrl);
        self.abas.sem_repetidas();
        self.abas.sem_historico = false;
        self.sessao_mudou = true;
        let _ = (window, cx);
    }

    pub fn executar_aba(&mut self, a: &AcaoAba, window: &mut Window, cx: &mut Context<Self>) {
        let antes = self.tela;
        self.executar_aba_(a, window, cx);
        // retorno R9, item 5: entrar na Busca é começar uma busca nova (a anterior vai para o histórico)
        if self.tela == Tela::Buscar && antes != Tela::Buscar {
            self.busca_nova(window, cx);
        }
    }

    fn executar_aba_(&mut self, a: &AcaoAba, window: &mut Window, cx: &mut Context<Self>) {
        let ef = match a {
            AcaoAba::Ativar(i) => self.abas.ativar(*i),
            AcaoAba::Fechar(i) => self.abas.fechar(*i),
            AcaoAba::Reabrir => self.abas.reabrir(),
            AcaoAba::Passo(p) => self.abas.proxima(*p),
            AcaoAba::Nova(l) => self.abas.abrir(*l),
            AcaoAba::Ferramenta(t) => self.abas.ferramenta(*t),
        };
        self.abas.sem_repetidas();
        if let Efeito::Ir(l) = ef {
            self.ir_lugar(l, window, cx);
        }
        self.sessao_mudou = true;
    }

    /// "Voltar" da aba (depois de fechar menus e detalhes, que o `voltar` de sempre já trata).
    pub fn voltar_na_aba(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.abas.voltar() {
            Efeito::Ir(l) => {
                self.abas.sem_repetidas();
                self.ir_lugar(l, window, cx);
                true
            }
            Efeito::Nada => false,
        }
    }

    /// Esc / Alt+←: fecha o que está por cima (menu, seleção, capa cheia); senão volta na aba; senão
    /// o `voltar` de sempre (detalhe, pasta de cima).
    pub fn voltar_completo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let por_cima = self.menu.is_some()
            || self.colecao_ui.sel.len() > 1
            || self.tocando.capa_cheia
            || self.colecao_ui.menu_ordem;
        if !por_cima && !self.abas.atual().atras.is_empty() {
            return self.voltar_na_aba(window, cx);
        }
        self.voltar()
    }

    /// Ir para uma tela pelo jeito das abas: as fixas trocam de aba, as ferramentas abrem a delas, o
    /// resto navega na aba ativa.
    pub fn ir_pela_aba(&mut self, t: Tela, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = FIXAS.iter().position(|f| *f == t) {
            // outra aba, ou a mesma fixa longe da raiz: `Ativar` leva para lá
            if self.abas.ativa != i || self.tela != t {
                self.executar(&crate::app::Acao::Aba(AcaoAba::Ativar(i)), window, cx);
            }
        } else if e_ferramenta(t) {
            self.executar(&crate::app::Acao::Aba(AcaoAba::Ferramenta(t)), window, cx);
        } else {
            self.ir(t);
            self.sincronizar_filtro(window, cx);
        }
    }

    /// A lista "Amei" da lateral: a inteligente que só pede "amada"; criada do modelo na primeira vez.
    pub fn abrir_amei(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use core_library::inteligente::{Campo, Regras};
        let e_amei =
            |r: &str| Regras::de_json(r).is_some_and(|g| g.regras.len() == 1 && g.regras[0].campo == Campo::Amada);
        let id = match self.id_amei() {
            Some(id) => id,
            None => {
                let Some((nome, regras)) = Regras::modelos().into_iter().find(|(_, r)| e_amei(&r.para_json())) else {
                    return;
                };
                match self
                    .motor
                    .com_banco(|b| b.criar_playlist(nome, None, &regras.para_json()))
                {
                    Ok(id) => {
                        self.recarregar_listas();
                        id
                    }
                    Err(e) => {
                        self.avisar(trf!("Não deu para criar a lista Amei: {e}", e = e), true);
                        return;
                    }
                }
            }
        };
        self.executar(
            &crate::app::Acao::Lista(crate::telas::playlists::AcaoLista::Selecionar(id)),
            window,
            cx,
        );
    }

    /// A playlist inteligente "Amei", se existir.
    pub fn id_amei(&self) -> Option<i64> {
        use core_library::inteligente::{Campo, Regras};
        self.listas
            .playlists
            .iter()
            .find(|p| {
                Regras::de_json(&p.regras).is_some_and(|g| g.regras.len() == 1 && g.regras[0].campo == Campo::Amada)
            })
            .map(|p| p.id)
    }

    /// Ctrl no clique: marca para a navegação que vier abrir aba nova.
    pub fn marcar_ctrl_clique(&mut self, ctrl: bool) {
        self.ctrl_clique = ctrl.then(Instant::now);
    }

    /// O título e o ícone de uma aba.
    pub fn rotulo_da_aba(&self, a: &Aba) -> (String, &'static str) {
        let l = a.lugar;
        if let Some(t) = a.fixa
            && (l.tela == t || l.tela == Tela::Tocando || t == Tela::Buscar)
            && l.detalhe.is_none()
        {
            return (t.nome().to_owned(), t.icone());
        }
        let c = self.colecao.as_ref();
        match l.detalhe {
            Some(crate::app::Detalhe::Album(i)) => {
                if let Some(al) = c.and_then(|c| c.albuns.get(i)) {
                    return (
                        visivel_ou(&al.titulo, core_library::colecao::ALBUM_DESCONHECIDO),
                        "disc-3",
                    );
                }
            }
            Some(crate::app::Detalhe::Artista(tp, i)) => {
                if let Some(ar) = c.and_then(|c| c.artistas(tp).get(i)) {
                    return (visivel_ou(&ar.nome, "Artista desconhecido"), "mic-vocal");
                }
            }
            Some(crate::app::Detalhe::Genero(i)) => {
                if let Some(g) = c.and_then(|c| c.generos.get(i)) {
                    return (visivel_ou(&g.nome, core_library::colecao::GENERO_DESCONHECIDO), "tags");
                }
            }
            Some(crate::app::Detalhe::Faixa(i)) => {
                if let Some(f) = c.and_then(|c| c.faixas.get(i)) {
                    return (f.titulo_ou_arquivo().to_owned(), "file-music");
                }
            }
            None => {}
        }
        if l.tela == Tela::Playlists
            && let Some(p) = l.playlist.and_then(|id| self.listas.playlist(id))
        {
            return (visivel_ou(&p.nome, l.tela.nome()), "list-music");
        }
        // a mesma tela traz do YouTube
        if l.tela == Tela::Spotify
            && self.spotify.youtube
            && self.spotify.fase() != crate::telas::spotify::Fase::Andamento
        {
            return (tr!("Trazer do YouTube").to_owned(), "link");
        }
        (l.tela.nome().to_owned(), l.tela.icone())
    }
}

/// O nome, ou `vazio` (traduzido) se ele não tem nada que se veja: uma aba sem texto não diz o que é.
fn visivel_ou(nome: &str, vazio: &'static str) -> String {
    if core_model::texto::visivel(nome) {
        nome.to_owned()
    } else {
        i18n::tr(vazio).to_owned()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aba_de_nome_invisivel_diz_o_que_e() {
        assert_eq!(visivel_ou("Azul", "Álbum desconhecido"), "Azul");
        for n in ["", "  ", "\u{200B}", "\u{FEFF} "] {
            assert_eq!(
                visivel_ou(n, "Álbum desconhecido"),
                i18n::tr("Álbum desconhecido"),
                "{n:?}"
            );
        }
    }

    fn album(i: usize) -> Lugar {
        Lugar {
            tela: Tela::Albuns,
            detalhe: Some(Detalhe::Album(i)),
            playlist: None,
        }
    }

    #[test]
    fn navegar_guarda_o_voltar_e_ctrl_clique_abre_aba() {
        let mut a = Abas::default();
        assert_eq!(a.lista.len(), 3);
        assert_eq!(a.seguir(album(1), false), Efeito::Nada);
        assert_eq!(a.atual().atras, vec![Lugar::de(Tela::Inicio)]);
        // Ctrl+clique: aba nova com o álbum 2, a ativa passa a ser ela
        assert_eq!(a.seguir(album(2), true), Efeito::Ir(album(2)));
        assert_eq!(a.ativa, 3);
        assert_eq!(a.lista[0].lugar, album(1));
        // a casca vai para lá; o quadro seguinte não guarda histórico
        assert_eq!(a.seguir(album(2), false), Efeito::Nada);
        assert!(a.atual().atras.is_empty());
        // voltar na aba 0
        assert_eq!(a.ativar(0), Efeito::Ir(album(1)));
        assert_eq!(a.seguir(album(1), false), Efeito::Nada);
        assert_eq!(a.voltar(), Efeito::Ir(Lugar::de(Tela::Inicio)));
    }

    #[test]
    fn fixa_e_ferramenta_abertas_por_fora_vao_para_a_aba_delas() {
        let mut a = Abas::default();
        // o Soulseek aberto pela lateral ou por atalho: a aba Soulseek fica ativa, o Início continua onde estava
        assert_eq!(a.seguir(Lugar::de(Tela::Soulseek), false), Efeito::Nada);
        assert_eq!(a.ativa, 1);
        assert_eq!(a.lista[0].lugar, Lugar::de(Tela::Inicio));
        // as Configurações abertas direto: aba própria, e só uma
        a.seguir(Lugar::de(Tela::Config), false);
        assert_eq!(a.atual().lugar.tela, Tela::Config);
        assert!(a.atual().fixa.is_none());
        a.ativar(0);
        a.seguir(Lugar::de(Tela::Inicio), false);
        a.seguir(Lugar::de(Tela::Config), false);
        assert_eq!(a.lista.iter().filter(|x| x.lugar.tela == Tela::Config).count(), 1);
        assert_eq!(a.atual().lugar.tela, Tela::Config);
        // a biblioteca continua dentro da aba ativa
        a.ativar(0);
        a.seguir(Lugar::de(Tela::Inicio), false);
        a.seguir(Lugar::de(Tela::Albuns), false);
        assert_eq!(a.ativa, 0);
        assert_eq!(a.lista[0].lugar.tela, Tela::Albuns);
    }

    #[test]
    fn fixa_ativa_clicada_volta_para_a_raiz_e_nao_fecha() {
        let mut a = Abas::default();
        a.seguir(album(1), false);
        assert_eq!(a.ativar(0), Efeito::Ir(Lugar::de(Tela::Inicio)));
        assert!(a.atual().atras.is_empty());
        assert_eq!(a.fechar(0), Efeito::Nada);
        assert_eq!(a.lista.len(), 3);
    }

    #[test]
    fn busca_volta_sempre_ao_comeco() {
        let mut a = Abas::default();
        let b = FIXAS.iter().position(|f| *f == Tela::Buscar).unwrap();
        a.ativar(b);
        a.seguir(album(7), false);
        a.ativar(0);
        assert_eq!(a.ativar(b), Efeito::Ir(Lugar::de(Tela::Buscar)));
        assert!(a.atual().atras.is_empty());
    }

    #[test]
    fn tocando_agora_nunca_se_repete() {
        let toc = Lugar::de(Tela::Tocando);
        let conta = |a: &Abas, t: Tela| a.lista.iter().filter(|x| x.lugar.tela == t).count();
        let mut a = Abas::default();
        for _ in 0..3 {
            // em cada volta: abre a ferramenta e vai dela ao que está tocando
            a.ferramenta(Tela::Config);
            a.sem_historico = false;
            a.sem_repetidas();
            a.seguir(toc, false);
            a.sem_repetidas();
        }
        assert_eq!((conta(&a, Tela::Tocando), conta(&a, Tela::Config)), (1, 1));
        assert_eq!(a.atual().lugar, toc);
        assert_eq!(a.lista.len(), 5);
        // uma sessão antiga, já cheia de repetidas, abre limpa; dois álbuns abertos de propósito ficam
        let s = ["tocando", "config", "tocando", "tocando", "albuns", "albuns"].map(|k| (k.to_owned(), 0));
        let a = Abas::da_sessao(&s, 6, Tela::Tocando);
        assert_eq!((conta(&a, Tela::Tocando), conta(&a, Tela::Config)), (1, 1));
        assert_eq!(conta(&a, Tela::Albuns), 2);
        assert_eq!(a.atual().lugar, toc);
    }

    #[test]
    fn ferramenta_reusa_a_aba_e_fechar_reabrir() {
        let mut a = Abas::default();
        assert_eq!(a.ferramenta(Tela::Comunidade), Efeito::Ir(Lugar::de(Tela::Comunidade)));
        let i = a.ativa;
        a.ativar(0);
        assert_eq!(a.ferramenta(Tela::Comunidade), Efeito::Ir(Lugar::de(Tela::Comunidade)));
        assert_eq!(a.ativa, i);
        assert_eq!(a.lista.len(), 4);
        assert_eq!(i, 3);
        assert_eq!(a.fechar(i), Efeito::Ir(Lugar::de(Tela::Buscar)));
        assert_eq!(a.lista.len(), 3);
        assert_eq!(a.reabrir(), Efeito::Ir(Lugar::de(Tela::Comunidade)));
        assert_eq!(a.lista.len(), 4);
        assert_eq!(a.proxima(1), Efeito::Ir(Lugar::de(Tela::Inicio)));
    }
}
