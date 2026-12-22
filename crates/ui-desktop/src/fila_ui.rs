//! R7.8: a fila em blocos. Cada vez que algo entra na fila (tocar um álbum, "tocar a seguir", "pôr na
//! fila", a Rádio) os itens ganham um número de bloco; a interface guarda o nome de cada bloco (de onde
//! veio) e mostra um cabeçalho por bloco, com embaralhar, repetir e tirar o bloco inteiro.

use core_audio::fila::Item;
use gpui_kit::{Context, Window};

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
