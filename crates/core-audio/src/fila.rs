//! Fila de reprodução: a ordem dos itens, repetir e aleatório. Lógica pura, sem áudio.

use std::path::PathBuf;

use crate::dsp::ReplayGain;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Identificador da faixa no banco (ou qualquer número, fora da biblioteca).
    pub id: i64,
    pub caminho: PathBuf,
    pub rg: ReplayGain,
}

impl Item {
    pub fn arquivo(caminho: impl Into<PathBuf>) -> Self {
        Self {
            id: 0,
            caminho: caminho.into(),
            rg: ReplayGain::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repetir {
    #[default]
    Desligado,
    /// Volta ao começo no fim da fila.
    Tudo,
    /// Repete a faixa atual (só quando ela termina sozinha; "próxima" avança).
    Uma,
}

/// Gerador pequeno para embaralhar sem dependência (xorshift64*).
#[derive(Debug, Clone)]
struct Sorteio(u64);

impl Sorteio {
    fn proximo(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n as u64) as usize
    }
}

#[derive(Debug, Clone)]
pub struct Fila {
    itens: Vec<Item>,
    /// ordem de tocar: índices em `itens`
    ordem: Vec<usize>,
    /// posição atual em `ordem`
    pos: Option<usize>,
    pub repetir: Repetir,
    aleatorio: bool,
    sorteio: Sorteio,
}

impl Default for Fila {
    fn default() -> Self {
        let semente = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x1234_5678, |d| d.as_nanos() as u64)
            | 1;
        Self {
            itens: Vec::new(),
            ordem: Vec::new(),
            pos: None,
            repetir: Repetir::Desligado,
            aleatorio: false,
            sorteio: Sorteio(semente),
        }
    }
}

impl Fila {
    pub fn com_semente(semente: u64) -> Self {
        Self {
            sorteio: Sorteio(semente | 1),
            ..Self::default()
        }
    }

    pub fn len(&self) -> usize {
        self.itens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.itens.is_empty()
    }

    pub fn aleatorio(&self) -> bool {
        self.aleatorio
    }

    /// Posição atual na ordem de tocar.
    pub fn pos(&self) -> Option<usize> {
        self.pos
    }

    pub fn item_em(&self, pos: usize) -> Option<&Item> {
        self.ordem.get(pos).map(|&i| &self.itens[i])
    }

    pub fn atual(&self) -> Option<&Item> {
        self.item_em(self.pos?)
    }

    /// Itens na ordem em que vão tocar.
    pub fn em_ordem(&self) -> Vec<&Item> {
        self.ordem.iter().map(|&i| &self.itens[i]).collect()
    }

    fn embaralhar_depois(&mut self, de: usize) {
        // Fisher-Yates só da parte que ainda não tocou
        for i in (de + 1..self.ordem.len()).rev() {
            let j = de + self.sorteio.proximo(i - de + 1);
            self.ordem.swap(i, j);
        }
    }

    /// Troca a fila e põe a posição no item `comecar` (índice na lista dada). Com aleatório, esse item
    /// vem primeiro e o resto é sorteado.
    pub fn definir(&mut self, itens: Vec<Item>, comecar: usize) {
        self.itens = itens;
        self.ordem = (0..self.itens.len()).collect();
        if self.itens.is_empty() {
            self.pos = None;
            return;
        }
        let c = comecar.min(self.itens.len() - 1);
        if self.aleatorio {
            self.ordem.swap(0, c);
            self.embaralhar_depois(0);
            self.pos = Some(0);
        } else {
            self.pos = Some(c);
        }
    }

    pub fn ligar_aleatorio(&mut self, ligar: bool) {
        if ligar == self.aleatorio {
            return;
        }
        self.aleatorio = ligar;
        let atual = self.pos.map(|p| self.ordem[p]);
        if ligar {
            // o que toca agora fica onde está e vira o começo; o resto é sorteado
            self.ordem = (0..self.itens.len()).collect();
            if let Some(a) = atual {
                self.ordem.swap(0, a);
                self.embaralhar_depois(0);
                self.pos = Some(0);
            } else {
                self.embaralhar_depois(0);
            }
        } else {
            self.ordem = (0..self.itens.len()).collect();
            self.pos = atual;
        }
    }

    /// A posição que vem depois de `pos`. `sozinha`: a faixa terminou (repetir uma vale); senão o
    /// usuário pediu a próxima.
    pub fn seguinte(&self, pos: usize, sozinha: bool) -> Option<usize> {
        if self.ordem.is_empty() {
            return None;
        }
        if sozinha && self.repetir == Repetir::Uma {
            return Some(pos);
        }
        if pos + 1 < self.ordem.len() {
            Some(pos + 1)
        } else if self.repetir != Repetir::Desligado {
            Some(0)
        } else {
            None
        }
    }

    pub fn anterior_de(&self, pos: usize) -> Option<usize> {
        if pos > 0 {
            Some(pos - 1)
        } else if self.repetir == Repetir::Tudo && !self.ordem.is_empty() {
            Some(self.ordem.len() - 1)
        } else {
            None
        }
    }

    pub fn ir_para(&mut self, pos: usize) -> bool {
        if pos < self.ordem.len() {
            self.pos = Some(pos);
            true
        } else {
            false
        }
    }

    /// No fim da fila.
    pub fn adicionar(&mut self, itens: Vec<Item>) {
        let base = self.itens.len();
        let n = itens.len();
        self.itens.extend(itens);
        let novos: Vec<usize> = (base..base + n).collect();
        let de = self.ordem.len();
        self.ordem.extend(novos);
        if self.aleatorio {
            // sorteados entre o que ainda não tocou
            let p = self.pos.unwrap_or(0).min(de);
            self.embaralhar_depois(p);
        }
        if self.pos.is_none() && !self.ordem.is_empty() {
            self.pos = Some(0);
        }
    }

    /// Logo depois da atual, na ordem dada.
    pub fn em_seguida(&mut self, itens: Vec<Item>) {
        let base = self.itens.len();
        let n = itens.len();
        self.itens.extend(itens);
        let onde = self.pos.map_or(0, |p| p + 1);
        self.ordem.splice(onde..onde, base..base + n);
        if self.pos.is_none() && !self.ordem.is_empty() {
            self.pos = Some(0);
        }
    }

    /// Tira o item da posição `pos` da ordem. Devolve `true` se era o atual.
    pub fn remover(&mut self, pos: usize) -> bool {
        if pos >= self.ordem.len() {
            return false;
        }
        let idx = self.ordem.remove(pos);
        self.itens.remove(idx);
        self.ordem.iter_mut().for_each(|i| {
            if *i > idx {
                *i -= 1;
            }
        });
        let era_atual = self.pos == Some(pos);
        self.pos = match self.pos {
            _ if self.ordem.is_empty() => None,
            Some(p) if p > pos => Some(p - 1),
            Some(p) if p == pos => Some(p.min(self.ordem.len() - 1)),
            outro => outro,
        };
        era_atual
    }

    /// Move um item na ordem de tocar (arrastar na fila).
    pub fn mover(&mut self, de: usize, para: usize) {
        if de >= self.ordem.len() || para >= self.ordem.len() || de == para {
            return;
        }
        let x = self.ordem.remove(de);
        self.ordem.insert(para, x);
        if let Some(p) = self.pos {
            self.pos = Some(if p == de {
                para
            } else if de < p && para >= p {
                p - 1
            } else if de > p && para <= p {
                p + 1
            } else {
                p
            });
        }
    }

    pub fn limpar(&mut self) {
        self.itens.clear();
        self.ordem.clear();
        self.pos = None;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn itens(n: i64) -> Vec<Item> {
        (0..n)
            .map(|i| Item {
                id: i,
                ..Item::arquivo(format!("{i}.flac"))
            })
            .collect()
    }

    fn ids(f: &Fila) -> Vec<i64> {
        f.em_ordem().iter().map(|i| i.id).collect()
    }

    #[test]
    fn ordem_normal_e_repeticoes() {
        let mut f = Fila::default();
        f.definir(itens(3), 1);
        assert_eq!(f.atual().unwrap().id, 1);
        assert_eq!(f.seguinte(1, true), Some(2));
        assert_eq!(f.seguinte(2, true), None);
        f.repetir = Repetir::Tudo;
        assert_eq!(f.seguinte(2, true), Some(0));
        assert_eq!(f.anterior_de(0), Some(2));
        f.repetir = Repetir::Uma;
        assert_eq!(f.seguinte(2, true), Some(2), "terminou sozinha: repete");
        assert_eq!(f.seguinte(1, false), Some(2), "o usuário pediu a próxima: avança");
    }

    #[test]
    fn aleatorio_mantem_a_atual_e_volta_na_ordem() {
        let mut f = Fila::com_semente(42);
        f.definir(itens(20), 7);
        f.ligar_aleatorio(true);
        assert_eq!(f.atual().unwrap().id, 7);
        assert_eq!(f.pos(), Some(0));
        let mut v = ids(&f);
        assert_ne!(v, (0..20).collect::<Vec<_>>());
        v.sort();
        assert_eq!(v, (0..20).collect::<Vec<_>>(), "nenhum item some nem repete");
        f.ir_para(5);
        let atual = f.atual().unwrap().id;
        f.ligar_aleatorio(false);
        assert_eq!(f.atual().unwrap().id, atual);
        assert_eq!(ids(&f), (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn editar_a_fila_tocando() {
        let mut f = Fila::default();
        f.definir(itens(4), 1);
        f.em_seguida(vec![Item {
            id: 99,
            ..Item::arquivo("x")
        }]);
        assert_eq!(ids(&f), [0, 1, 99, 2, 3]);
        assert!(!f.remover(0));
        assert_eq!(f.atual().unwrap().id, 1);
        assert_eq!(f.pos(), Some(0));
        f.mover(0, 3);
        assert_eq!(ids(&f), [99, 2, 3, 1]);
        assert_eq!(f.atual().unwrap().id, 1);
        f.mover(3, 0);
        assert_eq!(f.pos(), Some(0));
        assert!(f.remover(0), "tirar a atual avisa");
        assert_eq!(f.atual().unwrap().id, 99);
        f.adicionar(itens(1));
        assert_eq!(f.len(), 4);
        f.limpar();
        assert!(f.atual().is_none());
    }
}
