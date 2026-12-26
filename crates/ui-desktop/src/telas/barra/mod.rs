//! A barra do player da R7.3: forma de onda de verdade, Rádio local, "+ playlist", letra flutuante e o
//! menu "Mais". O desenho fica em `desenho.rs`; aqui ficam o estado e as ações.

pub(crate) mod dormir;

pub(crate) mod desenho;
pub(crate) mod visual;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use gpui_kit::Bounds;
use gpui_kit::Pixels;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use core_audio::onda::Onda;
use core_library::delimitado::de_delimitado;
use core_library::parecidas::{Evitar, parecidas};
use gpui_kit::{Context, Window};

use crate::app::{Acao, Casca};
use crate::dialogos::ItemSuspenso;

/// O estado da barra do player.
#[derive(Default)]
pub struct BarraUi {
    pub busca_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub arrastando_busca: Option<f32>,
    pub arrastando_volume: bool,
    /// R7.3: a rádio local, a forma de onda da faixa atual (caminho, picos) e a letra flutuante
    pub radio: Option<crate::telas::barra::Radio>,
    pub onda: Option<(String, Option<Arc<core_audio::onda::Onda>>)>,
    pub letra_flutuante: bool,
    /// R7.10: o timer para dormir ligado
    pub dormir: Option<crate::telas::barra::dormir::Dormir>,
    /// R8.9: a parte tocada da linha do tempo e o relógio (`ilhas::Progresso`)
    pub prog_estado: crate::ilhas::ProgCompartilhado,
    pub prog: Option<gpui_kit::WeakEntity<crate::ilhas::Progresso>>,
    /// Bandas do visualizador já suavizadas (sobem rápido, descem devagar) e quando mediram.
    /// R8.9: o visualizador é uma ilha (`ilhas::Visualizador`); a casca só diz onde e como
    pub vis_estado: crate::ilhas::VisCompartilhado,
    pub vis: Option<gpui_kit::WeakEntity<crate::ilhas::Visualizador>>,
}

/// Quantas faixas a rádio põe de cada vez, e com quantas restantes ela renova.
const LOTE: usize = 20;
const RENOVAR_COM: usize = 4;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoBarra {
    /// Liga a rádio a partir da faixa atual (ou desliga, se já estiver ligada).
    Radio,
    /// Pula a faixa e evita o artista dela nesta rádio.
    NaoCurti,
    /// Abre a lista "Adicionar à playlist" para a faixa atual.
    Playlist,
    /// Mostra ou esconde a letra flutuante sobre a barra.
    Letra,
    /// O menu "Mais" (⋯) da faixa atual.
    Mais,
    /// R7.8: copia "Título — Artista" para compartilhar.
    Compartilhar,
    /// R7.8: um atalho da capa cheia: sai dela e faz a ação (Dispositivos, Letra, Fila, Mais).
    DaCapaCheia(AtalhoCheio),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AtalhoCheio {
    Dispositivos,
    Letra,
    Fila,
    Mais,
}

/// A rádio local: a fila se renova sozinha com faixas parecidas com a que está tocando.
#[derive(Debug, Clone)]
pub struct Radio {
    /// "Rádio de <faixa>"
    pub nome: String,
    pub evitar: Evitar,
    pub semente: u64,
    /// R7.8: o bloco da fila onde as faixas da rádio entram
    pub bloco: u32,
}

impl Casca {
    pub fn executar_barra(&mut self, a: &AcaoBarra, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoBarra::Radio => {
                if self.barra.radio.take().is_some() {
                    self.avisar(tr!("Rádio desligada; a fila fica como está"), false);
                } else {
                    self.ligar_radio();
                }
            }
            AcaoBarra::NaoCurti => {
                if let Some(r) = &mut self.barra.radio
                    && let Some(a) = &self.atual
                {
                    for nome in de_delimitado(&a.artistas) {
                        r.evitar.artistas.insert(nome.to_lowercase());
                    }
                    self.avisar(tr!("Certo, menos disso nesta rádio"), false);
                }
                self.executar(&Acao::Proxima, window, cx);
            }
            AcaoBarra::Playlist => {
                let Some(fi) = self.indice_atual() else { return };
                let (x, y) = self.perto_do_cursor(window, 300.0);
                self.menu_da_faixa(fi, Vec::new(), x, y);
                self.listas.pagina_menu = true;
                self.listas.menu_extras = false;
            }
            AcaoBarra::Letra => self.barra.letra_flutuante = !self.barra.letra_flutuante,
            AcaoBarra::Mais => self.menu_mais(window),
            AcaoBarra::Compartilhar => {
                let Some(a) = self.atual.clone() else { return };
                let texto = if a.artistas.is_empty() {
                    a.titulo.clone()
                } else {
                    format!("{} — {}", a.titulo, a.artistas)
                };
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(texto));
                self.avisar(tr!("Copiado: cole onde quiser compartilhar"), false);
            }
            AcaoBarra::DaCapaCheia(x) => {
                if self.tocando.capa_cheia {
                    self.executar(&Acao::AlternarCapaCheia, window, cx);
                }
                match x {
                    AtalhoCheio::Dispositivos => self.executar(&Acao::Ir(crate::app::Tela::Aparelhos), window, cx),
                    AtalhoCheio::Letra => {
                        self.executar(&Acao::Painel(crate::telas::tocando::Painel::Letra), window, cx)
                    }
                    AtalhoCheio::Fila => self.executar(&Acao::Painel(crate::telas::tocando::Painel::Fila), window, cx),
                    AtalhoCheio::Mais => self.menu_mais(window),
                }
            }
        }
        cx.notify();
    }

    /// Índice da faixa atual na coleção.
    pub fn indice_atual(&self) -> Option<usize> {
        let id = self.atual.as_ref()?.id;
        self.por_id.get(&id).copied()
    }

    /// Um ponto perto do canto direito da barra, para menus que sobem dela.
    /// Onde abrir um menu de um botão: junto do cursor (o botão que acabou de ser clicado), alinhado
    /// pela direita. Quem desenha o menu o vira para cima quando não cabe embaixo (retorno R9, item 9:
    /// antes ele abria num canto fixo, longe do botão quando a barra mudava de layout ou na capa cheia).
    fn perto_do_cursor(&self, window: &Window, largura: f32) -> (f32, f32) {
        let m = match self.acesso.botao_do_teclado {
            Some((x, y)) if window.last_input_was_keyboard() => gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y)),
            _ => window.mouse_position(),
        };
        let tam = window.viewport_size();
        let x = (f32::from(m.x) - largura + 20.0).clamp(8.0, (f32::from(tam.width) - largura - 8.0).max(8.0));
        // o cursor pode estar fora da janela (atalho de teclado, mouse em outra tela): o menu se ancora
        // então no alto da barra, de onde ele abre para cima
        let topo_barra = f32::from(tam.height) - crate::render::altura_barra();
        let y = f32::from(m.y) - 14.0;
        (
            x,
            if y < 0.0 || y > f32::from(tam.height) {
                topo_barra
            } else {
                y
            },
        )
    }

    /// R7.10: o menu ⋯ da faixa atual, na ordem do dicionário (seção 4), a mesma da folha de ações do
    /// celular: Amei, playlist, Salvar, a seguir, fila, Baixar (mandar para o celular), Rádio, Timer,
    /// Ocultar, Compartilhar, álbum, artista, Créditos; depois o que é só do computador.
    fn menu_mais(&mut self, window: &Window) {
        use crate::telas::paginas::AcaoPagina;
        let Some(a) = self.atual.clone() else { return };
        let radio = self.barra.radio.is_some();
        let fi = self.indice_atual();
        let caminho = a.caminho.clone();
        let (_, amada) = self.avaliacao_de(&caminho);
        let salva = self
            .id_salvos()
            .is_some_and(|_| self.descobrir.salvas.contains(&caminho));
        let oculta = self.oculta(&caminho);
        let texto = if a.artistas.is_empty() {
            a.titulo.clone()
        } else {
            format!("{} — {}", a.titulo, a.artistas)
        };
        let mut itens = vec![
            ItemSuspenso::novo(
                if amada { "heart-fill" } else { "heart" },
                if amada { tr!("Tirar do Amei") } else { tr!("Amar") },
                Acao::Lista(crate::telas::playlists::AcaoLista::Amar {
                    caminhos: vec![caminho.clone()],
                    amada: !amada,
                }),
            ),
            ItemSuspenso::novo(
                "list-plus",
                tr!("Adicionar à playlist"),
                Acao::Barra(AcaoBarra::Playlist),
            ),
        ];
        if let Some(fi) = fi {
            itens.push(ItemSuspenso::novo(
                if salva { "bookmark-check" } else { "bookmark" },
                if salva { tr!("Salva em Salvos") } else { tr!("Salvar") },
                Acao::Pagina(AcaoPagina::Salvar(vec![fi])),
            ));
        }
        itens
            .push(ItemSuspenso::novo("list-start", tr!("Tocar a seguir"), Acao::TocarEmSeguida(vec![a.id])).separado());
        itens.push(ItemSuspenso::novo(
            "list-end",
            tr!("Adicionar à fila"),
            Acao::AdicionarAFila(vec![a.id]),
        ));
        itens.push(ItemSuspenso::novo(
            "smartphone",
            tr!("Baixar no celular"),
            Acao::Pagina(AcaoPagina::ParaCelular(vec![caminho.clone()])),
        ));
        itens.push(ItemSuspenso::novo(
            "radio-tower",
            if radio {
                tr!("Desligar a rádio")
            } else {
                tr!("Começar rádio")
            },
            Acao::Barra(AcaoBarra::Radio),
        ));
        if radio {
            itens.push(ItemSuspenso::novo(
                "thumbs-down",
                tr!("Não curti (pular e evitar)"),
                Acao::Barra(AcaoBarra::NaoCurti),
            ));
        }
        itens.push(ItemSuspenso::novo("timer", self.rotulo_dormir(), Acao::MenuDormir));
        itens.push(
            ItemSuspenso::novo(
                if oculta { "eye" } else { "eye-off" },
                if oculta {
                    tr!("Mostrar a faixa de novo")
                } else {
                    tr!("Ocultar faixa")
                },
                Acao::Pagina(AcaoPagina::Ocultar(caminho.clone())),
            )
            .separado(),
        );
        itens.push(ItemSuspenso::novo("share-2", tr!("Compartilhar"), Acao::Copiar(texto)));
        itens.push(ItemSuspenso::novo("disc-3", tr!("Ir para o álbum"), Acao::AbrirAlbumDaFaixa(a.id)).separado());
        itens.push(ItemSuspenso::novo(
            "user-round",
            tr!("Ir para o artista"),
            Acao::AbrirArtistaDoNome(de_delimitado(&a.artistas).into_iter().next().unwrap_or_default()),
        ));
        if let Some(fi) = fi {
            itens.push(ItemSuspenso::novo(
                "file-music",
                tr!("Créditos"),
                Acao::Pagina(AcaoPagina::AbrirFaixa(fi)),
            ));
        }
        itens.push(ItemSuspenso::novo("picture-in-picture-2", tr!("Miniplayer"), Acao::AlternarMini).separado());
        itens.push(ItemSuspenso::novo(
            "folder-open",
            tr!("Mostrar na pasta"),
            Acao::MostrarNaPasta(caminho),
        ));
        let largura = 260.0;
        let (x, y) = self.perto_do_cursor(window, largura);
        self.abrir_suspenso(itens, x, y, largura);
    }

    /// R7.10: o submenu do timer para dormir, no mesmo canto da barra.
    pub fn menu_dormir(&mut self, window: &Window) {
        let itens = self.itens_dormir();
        let largura = 240.0;
        let (x, y) = self.perto_do_cursor(window, largura);
        self.abrir_suspenso(itens, x, y, largura);
    }

    /// Liga a rádio: o que vem depois da faixa atual dá lugar às parecidas.
    fn ligar_radio(&mut self) {
        let (Some(fi), Some(a)) = (self.indice_atual(), self.atual.clone()) else {
            self.recusar(tr!("Toque uma faixa da biblioteca para começar uma rádio"));
            return;
        };
        let semente = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let nome = trf!("Rádio de {a0}", a0 = a.titulo);
        let bloco = self.novo_bloco(nome.clone(), "radio");
        let mut radio = Radio {
            nome,
            evitar: Evitar::default(),
            semente,
            bloco,
        };
        radio.evitar.ids.insert(a.id);
        // tira o que vinha depois da atual (de trás para a frente, para os índices não mudarem)
        if let Some(p) = self.tocando.fila_pos {
            for i in (p + 1..self.tocando.fila_itens.len()).rev() {
                self.player.remover_da_fila(i);
            }
        }
        let novas = self.lote_da_radio(fi, &mut radio);
        let n = novas.len();
        if n == 0 {
            self.recusar(tr!("Não achei faixas parecidas na biblioteca"));
            return;
        }
        self.player.adicionar(novas);
        self.avisar(trf!("{a0}: {n} faixas a seguir", a0 = radio.nome, n = n), false);
        self.barra.radio = Some(radio);
    }

    fn lote_da_radio(&self, fi: usize, radio: &mut Radio) -> Vec<core_audio::fila::Item> {
        let Some(c) = &self.colecao else { return Vec::new() };
        radio.semente = radio.semente.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        // as escondidas nunca entram (R7.7)
        radio.evitar.ids.extend(self.ids_ocultos(c));
        let escolhidas = parecidas(c, fi, LOTE, radio.semente, &radio.evitar);
        let ids: Vec<i64> = escolhidas.iter().map(|&i| c.faixas[i].id).collect();
        radio.evitar.ids.extend(&ids);
        Self::no_bloco(self.itens_de_ids(&ids), radio.bloco)
    }

    /// R7.7: começa uma rádio a partir de uma faixa qualquer (a página da faixa): toca ela sozinha e a
    /// rádio completa a fila na troca de faixa.
    pub fn radio_da_faixa(&mut self, fi: usize) {
        let Some(c) = self.colecao.clone() else { return };
        let f = &c.faixas[fi];
        let semente = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let nome = trf!("Rádio de {a0}", a0 = f.titulo_ou_arquivo());
        self.tocar_ids(&[f.id], 0, false);
        let bloco = self.novo_bloco(nome.clone(), "radio");
        let mut radio = Radio {
            nome,
            evitar: Evitar::default(),
            semente,
            bloco,
        };
        radio.evitar.ids.insert(f.id);
        self.barra.radio = Some(radio);
    }

    /// Chamada a cada troca de faixa: com a rádio ligada e a fila no fim, põe mais.
    pub fn renovar_radio(&mut self) {
        let Some(mut r) = self.barra.radio.take() else { return };
        if let Some(a) = &self.atual {
            r.evitar.ids.insert(a.id);
        }
        let restantes = self
            .tocando
            .fila_pos
            .map_or(0, |p| self.tocando.fila_itens.len().saturating_sub(p + 1));
        if restantes < RENOVAR_COM
            && let Some(fi) = self.indice_atual()
        {
            let novas = self.lote_da_radio(fi, &mut r);
            if !novas.is_empty() {
                self.player.adicionar(novas);
            }
        }
        self.barra.radio = Some(r);
    }

    /// Pede a forma de onda da faixa atual (do cache ou analisando fora da linha da interface).
    pub fn carregar_onda(&mut self, cx: &mut Context<Self>) {
        let Some(caminho) = self.atual.as_ref().map(|a| a.caminho.clone()) else {
            self.barra.onda = None;
            return;
        };
        if self.barra.onda.as_ref().is_some_and(|(c, _)| *c == caminho) {
            return;
        }
        self.barra.onda = Some((caminho.clone(), None));
        let cache = self.motor.locais().dados.join("ondas");
        cx.tarefa(async move |this, cx| {
            let c2 = caminho.clone();
            let o = cx
                .background_executor()
                .rodar(async move { core_audio::onda::obter(&cache, Path::new(&c2), &AtomicBool::new(false)).ok() })
                .await;
            let _ = this.update(cx, |me, cx| {
                if me.barra.onda.as_ref().is_some_and(|(c, _)| *c == caminho) {
                    me.barra.onda = Some((caminho, o.map(Arc::new)));
                    me.alvo("onda_real", "gentle", 1.0);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A onda da faixa atual, quando já analisada.
    pub fn onda_atual(&self) -> Option<Arc<Onda>> {
        self.barra.onda.as_ref().and_then(|(_, o)| o.clone())
    }
}
