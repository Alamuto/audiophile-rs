//! R7.8: a fila em blocos. Cada vez que algo entra na fila (tocar um álbum, "tocar a seguir", "pôr na
//! fila", a Rádio) os itens ganham um número de bloco; a interface guarda o nome de cada bloco (de onde
//! veio) e mostra um cabeçalho por bloco, com embaralhar, repetir e tirar o bloco inteiro.

pub(crate) mod desenho;

use core_audio::fila::Item;
use core_meta::letras::{Letra, Origem};
use gpui_kit::{Context, Window};
use std::rc::Rc;

use crate::abas::Aba;
use crate::app::Casca;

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
    /// Abre um bloco novo com um nome e devolve o número dele.
    pub fn novo_bloco(&mut self, nome: impl Into<String>, icone: &'static str) -> u32 {
        self.bloco_seq += 1;
        self.blocos.insert(
            self.bloco_seq,
            Bloco {
                nome: nome.into(),
                icone,
            },
        );
        self.bloco_seq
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
        self.blocos.get(&b).map_or_else(
            || (tr!("Na fila").to_owned(), "list-music"),
            |x| (x.nome.clone(), x.icone),
        )
    }

    /// Refaz as linhas do painel depois que a fila mudou (e esquece os blocos que saíram).
    pub fn refazer_linhas_fila(&mut self) {
        self.linhas_fila = montar_linhas(&self.fila_itens);
        let vivos: std::collections::HashSet<u32> = self.fila_itens.iter().map(|i| i.bloco).collect();
        self.blocos.retain(|b, _| vivos.contains(b));
    }

    pub fn executar_fila(&mut self, a: &AcaoFila, _w: &mut Window, _cx: &mut Context<Self>) {
        match a {
            AcaoFila::Tirar(b) => {
                let guardado = self.blocos.get(b).cloned().map(|x| (*b, x));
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
                    self.blocos.insert(*b, x.clone());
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

/// A letra da faixa atual: `None` enquanto lê ou quando não há.
pub type LetraCarregada = Option<Rc<(Letra, Origem)>>;

impl Casca {
    /// Lê a letra da faixa atual fora da linha da interface (`.lrc` ao lado, depois as tags).
    pub fn carregar_letra(&mut self, cx: &mut Context<Self>) {
        let Some(caminho) = self.atual.as_ref().map(|a| a.caminho.clone()) else {
            self.letra = None;
            return;
        };
        if self.letra.as_ref().is_some_and(|(c, _)| *c == caminho) {
            return;
        }
        self.letra = Some((caminho.clone(), None));
        self.letra_manual_ate = None;
        self.rolagem_letra
            .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(0.0)));
        if let Some(m) = self.molas.get_mut("letra_y") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(0.0);
        }
        cx.spawn(async move |this, cx| {
            let c2 = caminho.clone();
            let lida = cx
                .background_executor()
                .spawn(async move { core_meta::letras::ler(std::path::Path::new(&c2)) })
                .await;
            let _ = this.update(cx, |me, cx| {
                if me.letra.as_ref().is_some_and(|(c, _)| *c == caminho) {
                    // a simples das tags perde para uma sincronizada guardada (o `.lrc` ao lado vence tudo)
                    let lida = match lida {
                        Some((l, core_meta::letras::Origem::Tags)) if !l.sincronizada() => {
                            match me.letra_do_banco_ou_pedir(&caminho) {
                                Some(g) if g.0.sincronizada() => Some(g),
                                _ => Some((l, core_meta::letras::Origem::Tags)),
                            }
                        }
                        // nem no arquivo nem ao lado: a baixada, ou um pedido ao LRCLIB
                        lida => lida.or_else(|| me.letra_do_banco_ou_pedir(&caminho)),
                    };
                    me.letra = Some((caminho, lida.map(Rc::new)));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Parado com fila (sessão restaurada): mostra o item da posição atual.
    pub(crate) fn mostrar_da_fila(&mut self, cx: &mut Context<Self>) {
        let (itens, pos) = self.player.fila();
        if let Some(it) = pos.and_then(|p| itens.get(p)) {
            let m = self.meta_de(&it.caminho);
            self.trocar_atual(Some(m), cx);
        }
    }
}
