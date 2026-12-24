//! R7.8: a fila em blocos. Cada vez que algo entra na fila (tocar um álbum, "tocar a seguir", "pôr na
//! fila", a Rádio) os itens ganham um número de bloco; a interface guarda o nome de cada bloco (de onde
//! veio) e mostra um cabeçalho por bloco, com embaralhar, repetir e tirar o bloco inteiro.

pub(crate) mod desenho;
pub(crate) mod letra;
pub(crate) mod letra_desenho;

use crate::app::Acao;
use crate::app::Tela;
use crate::sessao::Sessao;
use crate::sons::Som;
use core_audio::fila::Item;
use gpui_kit::Bounds;
use gpui_kit::Pixels;
use gpui_kit::{Context, Window};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::abas::Aba;
use crate::app::Casca;

/// O estado do "Tocando agora" e da fila.
pub struct TocandoUi {
    // R2.4
    pub painel: Painel,
    pub fila_itens: Vec<Item>,
    pub fila_pos: Option<usize>,
    pub fila_len: usize,
    /// R7.8: o nome de cada bloco da fila, o último número dado e as linhas do painel
    pub blocos: HashMap<u32, crate::telas::tocando::Bloco>,
    pub bloco_seq: u32,
    pub linhas_fila: Vec<crate::telas::tocando::LinhaFila>,
    pub capa_cheia: bool,
    /// último movimento do mouse na capa cheia (os controles somem depois de um tempo parado)
    pub capa_cheia_mov: std::time::Instant,
    pub tique_agendado: bool,
    /// onde a capa estava no último quadro, na barra e no "Tocando agora" (para a capa voar entre elas)
    pub caixa_capa_barra: Rc<Cell<Bounds<Pixels>>>,
    pub caixa_capa_toc: Rc<Cell<Bounds<Pixels>>>,
    /// capa voando: `Some(true)` da barra para o "Tocando agora", `Some(false)` de volta
    pub voo: Option<bool>,
}

impl TocandoUi {
    pub fn novo(sessao: &Sessao) -> Self {
        Self {
            painel: Painel::de_chave(&sessao.painel),
            fila_itens: Vec::new(),
            fila_pos: None,
            fila_len: 0,
            blocos: HashMap::new(),
            bloco_seq: 0,
            linhas_fila: Vec::new(),
            capa_cheia: false,
            capa_cheia_mov: std::time::Instant::now(),
            tique_agendado: false,
            caixa_capa_barra: Rc::default(),
            caixa_capa_toc: Rc::default(),
            voo: None,
        }
    }
}

/// Uma linha do painel da fila: o cabeçalho de um bloco ou um item (índice na ordem de tocar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LinhaFila {
    Cabeca { bloco: u32, inicio: usize, n: usize },
    Item(usize),
}

/// O que o cabeçalho de um bloco faz.
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoFila {
    Tirar(u32),
    /// O "Desfazer" do aviso: põe de volta o que saiu (posição na ordem e item) e o bloco dele.
    Devolver(Vec<(usize, Item)>, Option<(u32, Bloco)>),
    Embaralhar(u32),
    Repetir(u32),
}

/// Um bloco da fila: o nome (de onde veio) e o ícone.
#[derive(Debug, Clone, PartialEq)]
pub struct Bloco {
    pub nome: String,
    pub icone: &'static str,
}

/// As linhas do painel: um cabeçalho onde o bloco muda (blocos que se repetem separados viram dois).
pub fn montar_linhas(itens: &[Item]) -> Vec<LinhaFila> {
    let mut l = Vec::with_capacity(itens.len() + 4);
    let mut i = 0;
    while i < itens.len() {
        let b = itens[i].bloco;
        let mut fim = i + 1;
        while fim < itens.len() && itens[fim].bloco == b {
            fim += 1;
        }
        l.push(LinhaFila::Cabeca {
            bloco: b,
            inicio: i,
            n: fim - i,
        });
        l.extend((i..fim).map(LinhaFila::Item));
        i = fim;
    }
    l
}

/// A linha onde está o item `pos` (para rolar até ele).
pub fn linha_do_item(linhas: &[LinhaFila], pos: usize) -> usize {
    linhas.iter().position(|l| *l == LinhaFila::Item(pos)).unwrap_or(0)
}

/// Em que ponto da fila o bloco está, para o rótulo do cabeçalho.
pub fn momento(inicio: usize, n: usize, pos: Option<usize>) -> &'static str {
    match pos {
        Some(p) if p >= inicio && p < inicio + n => tr_chave!("TOCANDO DE"),
        Some(p) if p >= inicio + n => tr_chave!("JÁ TOCOU"),
        _ => tr_chave!("A SEGUIR"),
    }
}

impl Casca {
    /// Mostra a letra ou a fila no "Tocando agora".
    pub fn mostrar_painel(&mut self, p: Painel) {
        self.tocando.painel = p;
        self.sessao_mudou = true;
        if self.tela != Tela::Tocando {
            self.ir(Tela::Tocando);
        }
        match p {
            Painel::Letra => self.letra.manual_ate = None,
            Painel::Fila => {
                if let Some(pos) = self.tocando.fila_pos {
                    let l = crate::telas::tocando::linha_do_item(&self.tocando.linhas_fila, pos);
                    self.rolagem("fila")
                        .scroll_to_item(l.saturating_sub(1), gpui_kit::ScrollStrategy::Top);
                }
            }
        }
    }

    /// Tira um item da fila, com desfazer.
    pub fn remover_da_fila(&mut self, pos: usize) {
        let item = self.tocando.fila_itens.get(pos).cloned();
        self.player.remover_da_fila(pos);
        if let Some(it) = item {
            let (nome, ..) = self.rotulo_do_item(&it);
            self.avisar_com_desfazer(
                trf!("“{nome}” fora da fila", nome = nome),
                Acao::Fila(crate::telas::tocando::AcaoFila::Devolver(vec![(pos, it)], None)),
            );
        }
    }

    /// Põe as faixas logo depois da que toca.
    pub fn tocar_em_seguida(&mut self, ids: &[i64]) {
        let bloco = self.novo_bloco(tr!("Tocar a seguir"), "list-start");
        let it = Self::no_bloco(self.itens_de_ids(ids), bloco);
        let n = it.len();
        if self.tocando.fila_itens.is_empty() {
            self.integracao.icone_playlist = None;
            self.listas.tocando = None;
            self.player.tocar_fila(it, 0);
        } else {
            self.player.tocar_em_seguida(it);
        }
        self.fechar_menu();
        self.avisar(
            format!(
                "{n} {} a seguir",
                if n == 1 { tr!("faixa toca") } else { tr!("faixas tocam") }
            ),
            false,
        );
        self.tocar_som(Som::Enviado);
    }

    /// Põe as faixas no fim da fila.
    pub fn adicionar_a_fila(&mut self, ids: &[i64]) {
        let bloco = self.novo_bloco(tr!("Postas na fila"), "list-end");
        let it = Self::no_bloco(self.itens_de_ids(ids), bloco);
        let n = it.len();
        if self.tocando.fila_itens.is_empty() {
            self.integracao.icone_playlist = None;
            self.listas.tocando = None;
            self.player.tocar_fila(it, 0);
        } else {
            self.player.adicionar(it);
        }
        self.fechar_menu();
        self.avisar(
            trf!(
                "{n} {a0} no fim da fila",
                n = n,
                a0 = if n == 1 { tr!("faixa") } else { tr!("faixas") }
            ),
            false,
        );
        self.tocar_som(Som::Enviado);
    }

    /// Abre ou fecha a capa em tela cheia.
    pub fn alternar_capa_cheia(&mut self) {
        self.tocando.capa_cheia = !self.tocando.capa_cheia;
        self.tocando.capa_cheia_mov = std::time::Instant::now();
        let alvo = if self.tocando.capa_cheia { 1.0 } else { 0.0 };
        self.alvo("capa_cheia", "smooth", alvo);
    }

    /// Abre um bloco novo com um nome e devolve o número dele.
    pub fn novo_bloco(&mut self, nome: impl Into<String>, icone: &'static str) -> u32 {
        self.tocando.bloco_seq += 1;
        self.tocando.blocos.insert(
            self.tocando.bloco_seq,
            Bloco {
                nome: nome.into(),
                icone,
            },
        );
        self.tocando.bloco_seq
    }

    /// Um bloco com o nome de onde a tela está (o álbum, o artista, a playlist, a tela).
    pub fn bloco_daqui(&mut self) -> u32 {
        let aba = Aba {
            lugar: self.lugar_atual(),
            fixa: None,
            atras: Vec::new(),
        };
        let (nome, icone) = self.rotulo_da_aba(&aba);
        self.novo_bloco(nome, icone)
    }

    /// Marca os itens com o bloco.
    pub fn no_bloco(itens: Vec<Item>, bloco: u32) -> Vec<Item> {
        itens.into_iter().map(|it| Item { bloco, ..it }).collect()
    }

    /// O nome e o ícone de um bloco (o 0 e os perdidos, como os da sessão restaurada, são "Na fila").
    pub fn bloco(&self, b: u32) -> (String, &'static str) {
        self.tocando.blocos.get(&b).map_or_else(
            || (tr!("Na fila").to_owned(), "list-music"),
            |x| (x.nome.clone(), x.icone),
        )
    }

    /// Refaz as linhas do painel depois que a fila mudou (e esquece os blocos que saíram).
    pub fn refazer_linhas_fila(&mut self) {
        self.tocando.linhas_fila = montar_linhas(&self.tocando.fila_itens);
        let vivos: std::collections::HashSet<u32> = self.tocando.fila_itens.iter().map(|i| i.bloco).collect();
        self.tocando.blocos.retain(|b, _| vivos.contains(b));
    }

    pub fn executar_fila(&mut self, a: &AcaoFila, _w: &mut Window, _cx: &mut Context<Self>) {
        match a {
            AcaoFila::Tirar(b) => {
                let guardado = self.tocando.blocos.get(b).cloned().map(|x| (*b, x));
                let fora = self.player.remover_bloco_guardando(*b);
                let n = fora.len();
                let (nome, _) = self.bloco(*b);
                if n > 0 {
                    self.avisar_com_desfazer(
                        trf!(
                            "{n} {a0} de \"{nome}\" fora da fila",
                            n = n,
                            a0 = if n == 1 { tr!("faixa") } else { tr!("faixas") },
                            nome = nome
                        ),
                        crate::app::Acao::Fila(AcaoFila::Devolver(fora, guardado)),
                    );
                }
            }
            AcaoFila::Devolver(fora, bloco) => {
                if let Some((b, x)) = bloco {
                    self.tocando.blocos.insert(*b, x.clone());
                }
                self.player.devolver(fora.clone());
                self.avisar(tr!("De volta à fila"), false);
            }
            AcaoFila::Embaralhar(b) => self.player.embaralhar_bloco(*b),
            AcaoFila::Repetir(b) => {
                let novo = if self.inst.repetir_bloco == Some(*b) {
                    None
                } else {
                    Some(*b)
                };
                self.player.repetir_bloco(novo);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn it(bloco: u32) -> Item {
        Item {
            bloco,
            ..Item::arquivo("x.flac")
        }
    }

    #[test]
    fn um_cabecalho_por_bloco_e_o_momento() {
        let itens = [it(1), it(1), it(2), it(1)];
        let l = montar_linhas(&itens);
        assert_eq!(
            l,
            [
                LinhaFila::Cabeca {
                    bloco: 1,
                    inicio: 0,
                    n: 2
                },
                LinhaFila::Item(0),
                LinhaFila::Item(1),
                LinhaFila::Cabeca {
                    bloco: 2,
                    inicio: 2,
                    n: 1
                },
                LinhaFila::Item(2),
                LinhaFila::Cabeca {
                    bloco: 1,
                    inicio: 3,
                    n: 1
                },
                LinhaFila::Item(3),
            ]
        );
        assert_eq!(linha_do_item(&l, 2), 4);
        assert_eq!(momento(0, 2, Some(1)), "TOCANDO DE");
        assert_eq!(momento(0, 2, Some(3)), "JÁ TOCOU");
        assert_eq!(momento(2, 1, Some(1)), "A SEGUIR");
        assert!(montar_linhas(&[]).is_empty());
    }
}

/// O painel da direita no "Tocando agora".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Painel {
    Letra,
    Fila,
}

impl Painel {
    pub fn chave(self) -> &'static str {
        match self {
            Painel::Letra => "letra",
            Painel::Fila => "fila",
        }
    }

    pub fn de_chave(s: &str) -> Self {
        if s == "fila" { Painel::Fila } else { Painel::Letra }
    }
}

impl Casca {
    /// Parado com fila (sessão restaurada): mostra o item da posição atual.
    pub(crate) fn mostrar_da_fila(&mut self, cx: &mut Context<Self>) {
        let (itens, pos) = self.player.fila();
        if let Some(it) = pos.and_then(|p| itens.get(p)) {
            let m = self.meta_de(&it.caminho);
            self.trocar_atual(Some(m), cx);
        }
    }
}
