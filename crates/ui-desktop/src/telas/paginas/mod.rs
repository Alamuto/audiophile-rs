//! As páginas (R7.7): artista com abas (Início, Álbuns, Singles e EPs, Coletâneas, Participações,
//! Sobre) e busca interna; álbum em duas colunas com seleção múltipla e ações em massa; a página da
//! faixa com Letra, Créditos e Parecidas; e "Ocultar faixa" (some das rádios, do Descobrir e do
//! tocar do artista, e é pulada quando a fila chega nela sozinha).

pub(crate) mod desenho;
pub(crate) mod historia;
pub(crate) mod populares;
pub(crate) mod populares_desenho;

use engine::Motor;
use gpui_kit::AppContext;
use gpui_kit::Entity;
use gpui_kit::ScrollHandle;
use gpui_kit::component::input::InputState;
use std::rc::Rc;
use std::sync::Arc;

use core_library::artista::PaginaArtista;
use core_library::colecao::Colecao;
use core_meta::letras::{Letra, Origem};
use gpui_kit::{Context, Window};

use crate::app::{Acao, Casca, Detalhe};

/// O estado das páginas de artista, álbum e faixa.
pub struct PaginasUi {
    /// R7.7: as páginas
    pub artista_aba: usize,
    pub faixa_aba: usize,
    pub rolagem: ScrollHandle,
    pub busca_artista: Entity<InputState>,
    pub cache_artista: Option<crate::telas::paginas::CachePagina>,
    pub info_faixa: Option<Rc<crate::telas::paginas::InfoFaixa>>,
    pub ocultas: std::collections::HashSet<String>,
    /// a faixa escondida que o usuário mandou tocar (essa não é pulada)
    pub tocar_explicito: Option<String>,
    /// retorno R9, item 24: histórias dos álbuns ("artista\u{1f}álbum"; `None`: buscando)
    pub historias: std::collections::HashMap<String, Option<std::rc::Rc<engine::historia::Historia>>>,
    /// As que a rede não deixou buscar: pedidas de novo quando uma página abrir.
    pub historias_sem_rede: Vec<String>,
    /// "Mais tocadas" das páginas de artista (popularidade guardada, pedidos à esteira)
    pub populares: crate::telas::paginas::populares::Populares,
}

impl PaginasUi {
    pub fn novo(motor: &Motor, window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let ocultas_cfg: std::collections::HashSet<String> =
            motor.config().interface.faixas_ocultas.iter().cloned().collect();
        let busca_artista = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar neste artista")));
        Self {
            artista_aba: 0,
            faixa_aba: 0,
            rolagem: ScrollHandle::new(),
            busca_artista,
            cache_artista: None,
            info_faixa: None,
            ocultas: ocultas_cfg,
            tocar_explicito: None,
            historias: Default::default(),
            historias_sem_rede: Vec::new(),
            populares: Default::default(),
        }
    }
}

pub const ABAS_ARTISTA: [&str; 6] = [
    tr_chave!("Início"),
    tr_chave!("Álbuns"),
    tr_chave!("Singles e EPs"),
    tr_chave!("Coletâneas"),
    tr_chave!("Participações"),
    tr_chave!("Sobre"),
];
pub const ABAS_FAIXA: [&str; 3] = [tr_chave!("Letra"), tr_chave!("Créditos"), tr_chave!("Parecidas")];
/// A playlist que junta o que você manda para o celular.
pub const PARA_CELULAR: &str = "Para o celular";
/// Quantas "Suas mais tocadas" a página do artista mostra.
pub const MAIS_TOCADAS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoPagina {
    AbaArtista(usize),
    AbaFaixa(usize),
    /// toca o artista começando pelas suas mais tocadas
    TocarArtista(String),
    AbrirFaixa(usize),
    /// começa uma rádio a partir da faixa
    Radio(usize),
    /// seleção do álbum aberto: soma/tira (Ctrl), estende (Shift) ou limpa
    Selecionar {
        fi: usize,
        ctrl: bool,
        shift: bool,
    },
    LimparSelecao,
    SelecionarAlbum(usize),
    /// põe as faixas na playlist Salvos
    Salvar(Vec<usize>),
    /// esconde (ou mostra de novo) uma faixa pelo caminho
    Ocultar(String),
    /// põe as faixas na playlist "Para o celular" (que o celular sincroniza se estiver na escolha)
    ParaCelular(Vec<String>),
    /// "Mais tocadas": pede à esteira uma que não está na coleção
    BaixarPopular {
        consulta: String,
        titulo: String,
    },
    /// "Baixar todas as que faltam" (consulta, título): pergunta antes
    BaixarFaltando(Vec<(String, String)>),
    /// confirmado: pede à esteira, uma de cada vez
    PedirPopulares(Vec<(String, String)>),
    CancelarPopulares,
    /// O "Desfazer" do pedido de uma só (a consulta dela).
    DesfazerPopular(String),
}

/// A página do artista calculada (guardada enquanto a coleção e o nome não mudam).
pub struct CachePagina {
    pub colecao: usize,
    pub nome: String,
    pub pagina: Rc<PaginaArtista>,
}

/// O que a página da faixa mostra (lido uma vez ao abrir).
pub struct InfoFaixa {
    pub fi: usize,
    pub letra: Option<(Letra, Origem)>,
    pub creditos: Vec<(String, String)>,
    pub parecidas: Vec<usize>,
}

impl Casca {
    pub fn pagina_do_artista(&mut self, nome: &str) -> Option<Rc<PaginaArtista>> {
        let c = self.colecao.clone()?;
        let chave = Arc::as_ptr(&c) as usize;
        if let Some(p) = &self.paginas.cache_artista
            && p.colecao == chave
            && p.nome == nome
        {
            return Some(p.pagina.clone());
        }
        let p = Rc::new(core_library::artista::pagina(&c, nome, MAIS_TOCADAS));
        self.paginas.cache_artista = Some(CachePagina {
            colecao: chave,
            nome: nome.to_owned(),
            pagina: p.clone(),
        });
        Some(p)
    }

    /// A faixa está escondida?
    pub fn oculta(&self, caminho: &str) -> bool {
        self.paginas.ocultas.contains(caminho)
    }

    /// Lê a letra, os créditos e as parecidas da faixa da página (só uma vez por faixa).
    pub fn info_da_faixa(&mut self, fi: usize, cx: &mut Context<Self>) -> Option<Rc<InfoFaixa>> {
        if let Some(i) = &self.paginas.info_faixa
            && i.fi == fi
        {
            return Some(i.clone());
        }
        let c = self.colecao.clone()?;
        let f = c.faixas.get(fi)?;
        let caminho = f.caminho.clone();
        let creditos: Vec<(String, String)> = self
            .motor
            .com_banco(|b| b.creditos(&caminho))
            .unwrap_or_default()
            .into_iter()
            .map(|c| (c.papel, c.nome))
            .collect();
        let evitar = core_library::parecidas::Evitar {
            ids: self.ids_ocultos(&c),
            artistas: Default::default(),
        };
        let parecidas = core_library::parecidas::parecidas(&c, fi, 20, 7, &evitar);
        let lida = core_meta::letras::ler(std::path::Path::new(&caminho));
        // a sincronizada guardada vence a simples das tags (o `.lrc` ao lado vence tudo)
        let simples_das_tags = lida
            .as_ref()
            .is_some_and(|(l, o)| *o == Origem::Tags && !l.sincronizada());
        let guardada_sinc = simples_das_tags
            .then(|| self.motor.letra_online(&caminho))
            .flatten()
            .filter(|g| g.achou)
            .and_then(|g| g.sincronizada.as_deref().and_then(core_meta::letras::interpretar))
            .map(|l| (l, Origem::Lrclib));
        let letra = guardada_sinc.or(lida).or_else(|| {
            let g = self.motor.letra_online(&caminho)?;
            if !g.achou {
                return None;
            }
            if let Some(l) = g.sincronizada.as_deref().and_then(core_meta::letras::interpretar) {
                return Some((l, Origem::Lrclib));
            }
            g.simples
                .map(|t| (Letra::Simples(t.lines().map(str::to_owned).collect()), Origem::Lrclib))
        });
        let i = Rc::new(InfoFaixa {
            fi,
            letra,
            creditos,
            parecidas,
        });
        self.paginas.info_faixa = Some(i.clone());
        cx.notify();
        Some(i)
    }

    /// Os ids das faixas escondidas (para tirar das listas automáticas).
    pub fn ids_ocultos(&self, c: &Colecao) -> std::collections::HashSet<i64> {
        if self.paginas.ocultas.is_empty() {
            return Default::default();
        }
        c.faixas
            .iter()
            .filter(|f| self.paginas.ocultas.contains(&f.caminho))
            .map(|f| f.id)
            .collect()
    }

    /// Tira as escondidas de uma lista de faixas (índices da coleção).
    pub fn sem_ocultas(&self, c: &Colecao, l: Vec<usize>) -> Vec<usize> {
        if self.paginas.ocultas.is_empty() {
            return l;
        }
        l.into_iter()
            .filter(|&i| !self.paginas.ocultas.contains(&c.faixas[i].caminho))
            .collect()
    }

    pub fn executar_pagina(&mut self, a: &AcaoPagina, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoPagina::BaixarPopular { consulta, titulo } => {
                self.pedir_popular(consulta.clone(), titulo, cx);
            }
            AcaoPagina::BaixarFaltando(l) => {
                self.abrir_dialogo_simples(crate::dialogos::Dialogo::Fazer {
                    icone: "download",
                    titulo: trf!(
                        "Baixar {a0} que faltam?",
                        a0 = crate::telas::playlists::plural_faixas(l.len())
                    ),
                    texto: tr!(
                        "Elas vão para a esteira, uma de cada vez: primeiro os plugins, depois o Soulseek, com as mesmas regras de qualidade e a mesma pasta de destino. Dá para cancelar no meio."
                    )
                    .to_owned(),
                    botao: tr!("Baixar todas").to_owned(),
                    acao: Box::new(Acao::Pagina(AcaoPagina::PedirPopulares(l.clone()))),
                });
            }
            AcaoPagina::PedirPopulares(l) => self.pedir_populares(l.clone(), cx),
            AcaoPagina::CancelarPopulares => self.cancelar_populares(),
            AcaoPagina::DesfazerPopular(q) => self.desfazer_popular(q),
            AcaoPagina::AbaArtista(i) => {
                self.paginas.artista_aba = (*i).min(ABAS_ARTISTA.len() - 1);
                self.paginas.rolagem.set_offset(Default::default());
            }
            AcaoPagina::AbaFaixa(i) => self.paginas.faixa_aba = (*i).min(ABAS_FAIXA.len() - 1),
            AcaoPagina::TocarArtista(nome) => {
                let (Some(c), Some(p)) = (self.colecao.clone(), self.pagina_do_artista(nome)) else {
                    return;
                };
                let l = self.sem_ocultas(&c, core_library::artista::ordem_de_tocar(&c, &p, nome));
                let ids = l.iter().map(|&i| c.faixas[i].id).collect();
                self.executar(
                    &Acao::TocarIds {
                        ids,
                        inicio: 0,
                        aleatorio: false,
                    },
                    window,
                    cx,
                );
            }
            AcaoPagina::Radio(fi) => self.radio_da_faixa(*fi),
            AcaoPagina::AbrirFaixa(fi) => {
                self.paginas.faixa_aba = 0;
                self.abrir_detalhe(Detalhe::Faixa(*fi));
            }
            AcaoPagina::Selecionar { fi, ctrl, shift } => {
                let Some(c) = self.colecao.clone() else { return };
                let ordem = c.albuns[c.faixas[*fi].album_idx].faixas.clone();
                let pos = ordem.iter().position(|x| x == fi).unwrap_or(0);
                if *shift {
                    let a = self.colecao_ui.ancora.unwrap_or(pos).min(ordem.len().saturating_sub(1));
                    let (de, ate) = (a.min(pos), a.max(pos));
                    self.colecao_ui.sel = ordem[de..=ate].iter().copied().collect();
                } else if *ctrl {
                    if !self.colecao_ui.sel.remove(fi) {
                        self.colecao_ui.sel.insert(*fi);
                    }
                    self.colecao_ui.ancora = Some(pos);
                } else {
                    self.colecao_ui.sel.clear();
                    self.colecao_ui.sel.insert(*fi);
                    self.colecao_ui.ancora = Some(pos);
                }
            }
            AcaoPagina::LimparSelecao => {
                self.colecao_ui.sel.clear();
                self.colecao_ui.ancora = None;
            }
            AcaoPagina::SelecionarAlbum(ai) => {
                if let Some(c) = &self.colecao {
                    self.colecao_ui.sel = c.albuns[*ai].faixas.iter().copied().collect();
                }
            }
            AcaoPagina::Salvar(l) => {
                let Some(c) = self.colecao.clone() else { return };
                let caminhos: Vec<String> = l.iter().map(|&i| c.faixas[i].caminho.clone()).collect();
                let n = self.salvar_caminhos(&caminhos);
                if n > 0 {
                    self.avisar(
                        trf!(
                            "{a0} em {a1}",
                            a0 = crate::telas::playlists::plural_faixas(n),
                            a1 = crate::telas::descobrir::SALVOS
                        ),
                        false,
                    );
                } else {
                    self.avisar(trf!("Já estavam em {a0}", a0 = crate::telas::descobrir::SALVOS), false);
                }
            }
            AcaoPagina::ParaCelular(caminhos) => {
                let id = match self
                    .listas
                    .playlists
                    .iter()
                    .find(|p| p.nome == PARA_CELULAR && p.regras.trim().is_empty())
                {
                    Some(p) => p.id,
                    None => match self.motor.com_banco(|b| b.criar_playlist(PARA_CELULAR, None, "")) {
                        Ok(id) => id,
                        Err(e) => {
                            self.avisar(trf!("Não deu para criar a lista: {e}", e = e), true);
                            return;
                        }
                    },
                };
                if let Err(e) = self.motor.com_banco(|b| b.adicionar_a_playlist(id, caminhos, true)) {
                    self.avisar(trf!("Não deu: {e}", e = e), true);
                    return;
                }
                self.recarregar_listas();
                self.avisar(
                    trf!("{a0} em \"{PARA_CELULAR}\": marque essa playlist na escolha do aparelho para ela ficar guardada no celular", a0 = crate::telas::playlists::plural_faixas(caminhos.len()), PARA_CELULAR = PARA_CELULAR),
                    false,
                );
            }
            AcaoPagina::Ocultar(caminho) => {
                let agora = !self.paginas.ocultas.contains(caminho);
                if agora {
                    self.paginas.ocultas.insert(caminho.clone());
                } else {
                    self.paginas.ocultas.remove(caminho);
                }
                let lista: Vec<String> = self.paginas.ocultas.iter().cloned().collect();
                let _ = self.motor.mudar_config(|c| c.interface.faixas_ocultas = lista);
                self.avisar(
                    if agora {
                        tr!("Faixa escondida: some das rádios e do Descobrir, e a fila pula ela")
                    } else {
                        tr!("A faixa voltou a aparecer")
                    }
                    .to_owned(),
                    false,
                );
            }
        }
        cx.notify();
    }

    /// As faixas selecionadas do álbum da faixa `fi`, na ordem do disco.
    pub fn selecao_do_album(&self, fi: usize) -> Vec<usize> {
        let Some(c) = &self.colecao else { return Vec::new() };
        c.albuns[c.faixas[fi].album_idx]
            .faixas
            .iter()
            .copied()
            .filter(|i| self.colecao_ui.sel.contains(i))
            .collect()
    }

    /// Se a faixa que começou agora está escondida e a fila chegou nela sozinha, pula.
    pub fn pular_se_oculta(&mut self) {
        let Some(a) = &self.atual else { return };
        if !self.oculta(&a.caminho) {
            return;
        }
        if self.paginas.tocar_explicito.as_deref() == Some(a.caminho.as_str()) {
            return;
        }
        self.player.proxima();
    }
}
