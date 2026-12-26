//! As telas da coleção (Álbuns, Artistas, Gêneros, Faixas e Pastas): ordem, filtro, seleção, cursor do teclado e o
//! que está aberto por cima da lista.

pub(crate) mod desenho;
pub(crate) mod filtros;

use crate::app::Acao;
use crate::app::Casca;
use crate::app::Detalhe;
use crate::app::Tela;
use crate::app::tipo_de_chave;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use crate::sessao::Sessao;
use core_library::colecao::{ColunaFaixa, OrdemAlbum, TipoArtista};
use gpui_kit::AppContext;
use gpui_kit::Entity;
use gpui_kit::Subscription;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Window};
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

/// O estado das telas da coleção (a coleção em si fica em `Casca::colecao`).
pub struct ColecaoUi {
    pub ordem_albuns: OrdemAlbum,
    pub tipo_artista: TipoArtista,
    pub coluna_faixas: ColunaFaixa,
    pub faixas_desc: bool,
    pub filtro: Entity<InputState>,
    pub filtros: HashMap<Tela, String>,
    pub _assinatura: Subscription,
    /// Filtros da lista de faixas além do texto (artista, álbum, gênero, estrelas, qualidade).
    pub facetas: core_library::facetas::Facetas,
    pub pasta_atual: Option<String>,
    pub menu_ordem: bool,
    pub vistas: Vistas,
    /// A largura da tabela de faixas desenhada agora: diz quantas colunas cabem.
    pub largura_tabela: f32,
    /// colunas das grades no último quadro (para as setas para cima e para baixo)
    pub colunas: HashMap<Tela, usize>,
    /// Faixas selecionadas na lista de faixas (índices da coleção) e a âncora do Shift (posição na lista).
    pub sel: std::collections::BTreeSet<usize>,
    pub ancora: Option<usize>,
    /// rolar a lista até a faixa tocando no próximo quadro
    pub pular_pendente: bool,
    pub grades: HashMap<String, Option<PathBuf>>,
    pub grades_pendentes: HashSet<String>,
    /// Para capturas: posição na grade de álbuns a abrir quando a coleção ficar pronta.
    pub album_inicial: Option<usize>,
    /// capturas: abre o menu de contexto do primeiro álbum quando a coleção chega
    pub menu_inicial: bool,
}

impl ColecaoUi {
    pub fn novo(sessao: &Sessao, window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let filtro = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Filtrar")));
        let assinatura_filtro = cx.escuta_texto(
            "filtro",
            &filtro,
            window,
            |this: &mut Casca, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let q = this.colecao_ui.filtro.read(cx).value().to_string();
                    this.colecao_ui.filtros.insert(this.tela_do_filtro(), q);
                    cx.notify();
                }
            },
        );
        Self {
            ordem_albuns: OrdemAlbum::de_chave(&sessao.ordem_albuns).unwrap_or(OrdemAlbum::Recentes),
            tipo_artista: tipo_de_chave(&sessao.tipo_artista),
            coluna_faixas: ColunaFaixa::de_chave(&sessao.coluna_faixas).unwrap_or(ColunaFaixa::Titulo),
            faixas_desc: sessao.faixas_desc,
            filtro,
            filtros: HashMap::new(),
            _assinatura: assinatura_filtro,
            facetas: Default::default(),
            pasta_atual: None,
            menu_ordem: false,
            vistas: Vistas::default(),
            largura_tabela: f32::MAX,
            colunas: HashMap::new(),
            sel: std::collections::BTreeSet::new(),
            ancora: None,
            pular_pendente: false,
            grades: HashMap::new(),
            grades_pendentes: HashSet::new(),
            album_inicial: None,
            menu_inicial: false,
        }
    }
}

/// Listas já ordenadas e filtradas, refeitas só quando a ordem ou o filtro mudam.
#[derive(Default)]
pub struct Vistas {
    pub albuns: Option<(OrdemAlbum, String, Rc<Vec<usize>>)>,
    pub artistas: Option<(TipoArtista, String, Rc<Vec<usize>>)>,
    pub generos: Option<(String, Rc<Vec<usize>>)>,
    pub faixas: Option<(ChaveFaixas, Rc<Vec<usize>>)>,
}

/// O que decide a lista de faixas: coluna, sentido, texto do filtro e as facetas.
pub type ChaveFaixas = (ColunaFaixa, bool, String, core_library::facetas::Facetas);

impl Casca {
    /// Abre a página do álbum.
    pub fn abrir_album(&mut self, a: usize, window: &mut Window, cx: &mut Context<Self>) {
        // da página Início (ou de outra fora da coleção): abre na tela de álbuns
        if !self.tela.e_colecao() {
            self.ir(Tela::Albuns);
            self.sincronizar_filtro(window, cx);
        }
        self.abrir_detalhe(Detalhe::Album(a));
    }

    /// Toca o álbum inteiro.
    pub fn tocar_album(&mut self, album: usize, aleatorio: bool) {
        if let Some(c) = self.colecao.clone()
            && let Some(a) = c.albuns.get(album)
        {
            let ids: Vec<i64> = a.faixas.iter().map(|&i| c.faixas[i].id).collect();
            self.tocar_ids(&ids, 0, aleatorio);
        }
    }

    /// Escolhe a ordem da grade de álbuns e fecha o menu.
    pub fn ordenar_albuns(&mut self, o: OrdemAlbum) {
        self.colecao_ui.ordem_albuns = o;
        self.colecao_ui.menu_ordem = false;
        self.alvo("menu_ordem", "snappy", 0.0);
        self.rolagens.remove("albuns");
        self.sessao_mudou = true;
    }

    /// Troca a lista de artistas entre os de álbum e os de faixa.
    pub fn mostrar_artistas(&mut self, tp: TipoArtista) {
        self.colecao_ui.tipo_artista = tp;
        self.rolagens.remove("artistas");
        self.sessao_mudou = true;
    }

    /// Ordena a lista de faixas pela coluna; a mesma coluna de novo inverte.
    pub fn ordenar_faixas(&mut self, col: ColunaFaixa) {
        if self.colecao_ui.coluna_faixas == col {
            self.colecao_ui.faixas_desc = !self.colecao_ui.faixas_desc;
        } else {
            self.colecao_ui.coluna_faixas = col;
            self.colecao_ui.faixas_desc = false;
        }
        self.sessao_mudou = true;
    }

    /// Abre ou fecha o menu da ordem dos álbuns.
    pub fn alternar_menu_ordem(&mut self) {
        self.colecao_ui.menu_ordem = !self.colecao_ui.menu_ordem;
        let alvo = if self.colecao_ui.menu_ordem { 1.0 } else { 0.0 };
        self.alvo("menu_ordem", "snappy", alvo);
    }

    /// Vai para o álbum de uma faixa.
    pub fn abrir_album_da_faixa(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.fechar_menu();
        self.tocando.capa_cheia = false;
        if let Some(c) = self.colecao.clone()
            && let Some(&i) = self.por_id.get(&id)
        {
            self.ir(Tela::Albuns);
            self.sincronizar_filtro(window, cx);
            self.abrir_detalhe(Detalhe::Album(c.faixas[i].album_idx));
        }
    }

    /// Vai para a página de um artista pelo nome, se ele está na coleção.
    pub fn abrir_artista_do_nome(&mut self, nome: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.fechar_menu();
        self.tocando.capa_cheia = false;
        if let Some(c) = self.colecao.clone() {
            // sem caixa nem acento ("Vinicius" acha "Vinícius")
            let alvo = crate::telas::playlists::dobrar_busca(nome.trim());
            let achar = |t: TipoArtista| {
                c.artistas(t)
                    .iter()
                    .position(|a| crate::telas::playlists::dobrar_busca(&a.nome) == alvo)
            };
            let (tipo, i) = match achar(TipoArtista::Album) {
                Some(i) => (TipoArtista::Album, Some(i)),
                None => (TipoArtista::Faixa, achar(TipoArtista::Faixa)),
            };
            if let Some(i) = i {
                self.ir(Tela::Artistas);
                self.sincronizar_filtro(window, cx);
                self.abrir_detalhe(Detalhe::Artista(tipo, i));
            }
        }
    }

    /// Mostra na lista de faixas a que está tocando.
    pub fn ir_para_tocando(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.atual.is_none() {
            self.avisar(tr!("Nada tocando agora."), false);
        } else if !self.pular_para_tocando() {
            // fora da lista de faixas, ou filtrada sem ela: vai para a lista inteira
            self.detalhe = None;
            self.colecao_ui.filtros.remove(&Tela::Faixas);
            self.ir(Tela::Faixas);
            self.sincronizar_filtro(window, cx);
            self.colecao_ui.pular_pendente = true;
        }
    }

    pub fn filtro_de(&self, tela: Tela) -> String {
        self.colecao_ui.filtros.get(&tela).cloned().unwrap_or_default()
    }

    pub fn vista_albuns(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Albuns);
        if let Some((o, q, v)) = &self.colecao_ui.vistas.albuns
            && *o == self.colecao_ui.ordem_albuns
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.albuns_em(self.colecao_ui.ordem_albuns, &f));
        self.colecao_ui.vistas.albuns = Some((self.colecao_ui.ordem_albuns, f, v.clone()));
        v
    }

    pub fn vista_artistas(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Artistas);
        if let Some((tp, q, v)) = &self.colecao_ui.vistas.artistas
            && *tp == self.colecao_ui.tipo_artista
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.artistas_em(self.colecao_ui.tipo_artista, &f));
        self.colecao_ui.vistas.artistas = Some((self.colecao_ui.tipo_artista, f, v.clone()));
        v
    }

    pub fn vista_generos(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Generos);
        if let Some((q, v)) = &self.colecao_ui.vistas.generos
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.generos_em(&f));
        self.colecao_ui.vistas.generos = Some((f, v.clone()));
        v
    }

    pub fn vista_faixas(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Faixas);
        if let Some(((col, d, q, fa), v)) = &self.colecao_ui.vistas.faixas
            && *col == self.colecao_ui.coluna_faixas
            && *d == self.colecao_ui.faixas_desc
            && *q == f
            && *fa == self.colecao_ui.facetas
        {
            return v.clone();
        }
        let mut v = c.faixas_em(self.colecao_ui.coluna_faixas, self.colecao_ui.faixas_desc, &f);
        self.colecao_ui.facetas.filtrar(&c.faixas, &mut v);
        let v = Rc::new(v);
        self.colecao_ui.vistas.faixas = Some((
            (
                self.colecao_ui.coluna_faixas,
                self.colecao_ui.faixas_desc,
                f,
                self.colecao_ui.facetas.clone(),
            ),
            v.clone(),
        ));
        v
    }

    /// A lista de faixas só com o texto (sem as facetas): de onde saem as opções dos filtros.
    pub fn faixas_so_texto(&self) -> Vec<usize> {
        let Some(c) = self.colecao.as_ref() else {
            return Vec::new();
        };
        c.faixas_em(
            self.colecao_ui.coluna_faixas,
            self.colecao_ui.faixas_desc,
            &self.filtro_de(Tela::Faixas),
        )
    }

    /// A tela cujo texto o campo de filtro edita: no Início com o chip "Faixas", é a das Faixas (a mesma
    /// lista da biblioteca).
    pub fn tela_do_filtro(&self) -> Tela {
        let inicio = self.tela == Tela::Inicio || (self.tela == Tela::Tocando && self.atual.is_none());
        if inicio && self.inicio.filtro == "faixas" {
            Tela::Faixas
        } else {
            self.tela
        }
    }

    /// Lado mínimo de um cartão das grades, pelo tamanho de capa escolhido.
    pub fn cartao_min(&self) -> f32 {
        match self.motor.config().vista.capa.as_str() {
            "pequena" => 124.0,
            "grande" => 232.0,
            _ => 172.0,
        }
    }

    /// Rola a lista visível até a faixa que está tocando. Devolve se achou.
    pub fn pular_para_tocando(&mut self) -> bool {
        let Some(id) = self.atual.as_ref().map(|a| a.id) else {
            return false;
        };
        let Some(&fi) = self.por_id.get(&id) else {
            return false;
        };
        if self.tela == Tela::Faixas && self.detalhe.is_none() {
            let v = self.vista_faixas();
            if let Some(i) = v.iter().position(|&x| x == fi) {
                self.rolagem("faixas")
                    .scroll_to_item(i, gpui_kit::ScrollStrategy::Center);
                return true;
            }
        }
        false
    }

    /// A miniatura de grade de uma capa. Na primeira vez gera em segundo plano e devolve `None` (o
    /// cartão mostra o esqueleto); quando fica pronta, a tela se redesenha.
    pub fn capa_grade(&mut self, hash: &str, cx: &mut Context<Self>) -> Option<PathBuf> {
        if let Some(r) = self.colecao_ui.grades.get(hash) {
            return r.clone();
        }
        let p = core_library::capas::miniatura_grade(&self.dir_capas, hash);
        if p.exists() {
            self.colecao_ui.grades.insert(hash.to_owned(), Some(p.clone()));
            return Some(p);
        }
        if self.colecao_ui.grades_pendentes.insert(hash.to_owned()) {
            let dir = self.dir_capas.clone();
            let h = hash.to_owned();
            cx.tarefa(async move |this, cx| {
                let h2 = h.clone();
                let r = cx
                    .background_executor()
                    .rodar(async move { core_library::capas::garantir_grade(&dir, &h2) })
                    .await;
                let _ = this.update(cx, |me, cx| {
                    me.colecao_ui.grades_pendentes.remove(&h);
                    me.colecao_ui.grades.insert(h, r);
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }

    pub fn abrir_detalhe(&mut self, d: Detalhe) {
        for k in std::mem::take(&mut self.paginas.historias_sem_rede) {
            self.paginas.historias.remove(&k);
        }
        self.detalhe = Some(d);
        self.colecao_ui.menu_ordem = false;
        if let Some(m) = self.molas.get_mut("detalhe") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
            if self.aparencia.reduzido {
                m.saltar();
            }
        }
        self.rolagens.remove("detalhe");
    }

    /// Onde está o cursor do teclado nesta tela (só quando visível).
    pub fn cursor_de(&self, tela: Tela) -> Option<usize> {
        if self.cursor_visivel && self.tela == tela && self.detalhe.is_none() {
            self.cursor.get(&tela).copied()
        } else {
            None
        }
    }

    /// Pastas e faixas listadas na tela de pastas, na ordem da tela.
    pub fn entradas_pasta(&self) -> (Vec<(String, usize)>, Vec<usize>) {
        let Some(c) = &self.colecao else {
            return (Vec::new(), Vec::new());
        };
        match &self.colecao_ui.pasta_atual {
            None => (
                c.pastas.raizes.iter().map(|r| (r.clone(), c.pastas.total(r))).collect(),
                Vec::new(),
            ),
            Some(d) => (c.pastas.filhas(d), c.pastas.faixas(d).to_vec()),
        }
    }

    fn itens_na_tela(&mut self) -> usize {
        match self.tela {
            Tela::Albuns => self.vista_albuns().len(),
            Tela::Artistas => self.vista_artistas().len(),
            Tela::Generos => self.vista_generos().len(),
            Tela::Faixas => self.vista_faixas().len(),
            Tela::Pastas => {
                let (p, f) = self.entradas_pasta();
                p.len() + f.len()
            }
            _ => 0,
        }
    }

    /// Setas, Home, End, PageUp e PageDown nas listas e grades da coleção. `false` se não for com ela.
    pub fn mover_cursor(&mut self, tecla: &str) -> bool {
        if !self.tela.e_colecao() || self.detalhe.is_some() || self.colecao_ui.menu_ordem || self.menu.is_some() {
            return false;
        }
        let n = self.itens_na_tela();
        if n == 0 {
            return false;
        }
        let grade = matches!(self.tela, Tela::Albuns | Tela::Generos);
        let cols = if grade {
            self.colecao_ui.colunas.get(&self.tela).copied().unwrap_or(1).max(1)
        } else {
            1
        };
        let c = self.cursor.get(&self.tela).copied().unwrap_or(0).min(n - 1);
        let pagina = if grade { cols * 3 } else { 10 };
        let novo = if !self.cursor_visivel {
            c // a primeira tecla só mostra onde o cursor está
        } else {
            match tecla {
                "down" => (c + cols).min(n - 1),
                "up" => c.saturating_sub(cols),
                "right" if grade => (c + 1).min(n - 1),
                "left" if grade => c.saturating_sub(1),
                "home" => 0,
                "end" => n - 1,
                "pagedown" => (c + pagina).min(n - 1),
                "pageup" => c.saturating_sub(pagina),
                _ => return false,
            }
        };
        if !grade && matches!(tecla, "left" | "right") {
            return false;
        }
        self.cursor_visivel = true;
        self.cursor.insert(self.tela, novo);
        let nome = match self.tela {
            Tela::Albuns => "albuns",
            Tela::Artistas => "artistas",
            Tela::Generos => "generos",
            Tela::Faixas => "faixas",
            _ => "pastas",
        };
        self.rolagem(nome)
            .scroll_to_item(novo / cols, gpui_kit::ScrollStrategy::Nearest);
        true
    }

    /// Uma letra (ou algarismo) em Artistas ou Gêneros pula para o primeiro nome que começa com ela,
    /// ignorando "The" e acentos como a ordem faz; repetir a letra anda entre os que começam com
    /// ela (o "zoom semântico" do Dopamine, sem sair da lista).
    pub fn saltar_para_letra(&mut self, tecla: &str) -> bool {
        let mut ch = tecla.chars();
        let (Some(letra), None) = (ch.next(), ch.next()) else {
            return false;
        };
        if !letra.is_alphanumeric() || self.detalhe.is_some() || self.menu.is_some() {
            return false;
        }
        let Some(c) = self.colecao.clone() else {
            return false;
        };
        let prefixos = self.motor.config().biblioteca.prefixos_ordem.clone();
        let (lista, nomes): (Rc<Vec<usize>>, Vec<&str>) = match self.tela {
            Tela::Artistas => {
                let l = self.vista_artistas();
                let a = c.artistas(self.colecao_ui.tipo_artista);
                let n = l.iter().map(|&i| a[i].nome.as_str()).collect();
                (l, n)
            }
            Tela::Generos => {
                let l = self.vista_generos();
                let n = l.iter().map(|&i| c.generos[i].nome.as_str()).collect();
                (l, n)
            }
            _ => return false,
        };
        let alvo = core_store::dobrar(&letra.to_string());
        let comeca = |n: &str| core_store::dobrar(core_library::colecao::sem_prefixo(n, &prefixos)).starts_with(&alvo);
        let atual = self.cursor.get(&self.tela).copied();
        // a partir do item seguinte ao cursor, dando a volta
        let n = lista.len();
        let inicio = match atual {
            Some(a) if self.cursor_visivel && a < n && comeca(nomes[a]) => a + 1,
            _ => 0,
        };
        let Some(k) = (0..n).map(|d| (inicio + d) % n).find(|&i| comeca(nomes[i])) else {
            return true; // nenhuma com a letra: a tecla é desta tela, mas nada muda
        };
        let cols = if self.tela == Tela::Generos {
            self.colecao_ui.colunas.get(&self.tela).copied().unwrap_or(1).max(1)
        } else {
            1
        };
        self.cursor_visivel = true;
        self.cursor.insert(self.tela, k);
        let nome = if self.tela == Tela::Artistas {
            "artistas"
        } else {
            "generos"
        };
        self.rolagem(nome)
            .scroll_to_item(k / cols, gpui_kit::ScrollStrategy::Center);
        true
    }

    /// Enter no item do cursor.
    pub fn ativar_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.cursor_de(self.tela) else {
            return false;
        };
        let acao = match self.tela {
            Tela::Albuns => self.vista_albuns().get(c).map(|&a| Acao::AbrirAlbum(a)),
            Tela::Artistas => self
                .vista_artistas()
                .get(c)
                .map(|&a| Acao::AbrirArtista(self.colecao_ui.tipo_artista, a)),
            Tela::Generos => self.vista_generos().get(c).map(|&g| Acao::AbrirGenero(g)),
            Tela::Faixas => {
                let l = self.vista_faixas();
                self.colecao.as_ref().map(|col| Acao::TocarIds {
                    ids: l.iter().map(|&i| col.faixas[i].id).collect(),
                    inicio: c,
                    aleatorio: false,
                })
            }
            Tela::Pastas => {
                let (p, f) = self.entradas_pasta();
                if c < p.len() {
                    Some(Acao::AbrirPasta(Some(p[c].0.clone())))
                } else {
                    self.colecao.as_ref().map(|col| Acao::TocarIds {
                        ids: f.iter().map(|&i| col.faixas[i].id).collect(),
                        inicio: c - p.len(),
                        aleatorio: false,
                    })
                }
            }
            _ => None,
        };
        let Some(a) = acao else { return false };
        if matches!(a, Acao::AbrirPasta(_)) {
            self.cursor.insert(Tela::Pastas, 0);
        }
        self.executar(&a, window, cx);
        true
    }

    /// Põe no campo de filtro o texto lembrado da tela atual.
    pub fn sincronizar_filtro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.filtro_de(self.tela_do_filtro());
        let ph = match self.tela_do_filtro() {
            Tela::Albuns => tr!("Filtrar álbuns"),
            Tela::Artistas => tr!("Filtrar artistas"),
            Tela::Generos => tr!("Filtrar gêneros"),
            Tela::Faixas => tr!("Filtrar faixas"),
            _ => tr!("Filtrar"),
        };
        self.colecao_ui.filtro.update(cx, |s, cx| {
            s.set_placeholder(ph, window, cx);
            s.set_value(q, window, cx);
        });
    }
}
