//! Fila de reprodução: a ordem dos itens, repetir e aleatório. Lógica pura, sem áudio.

use std::path::PathBuf;

use crate::dsp::ReplayGain;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Identificador da faixa no banco (ou qualquer número, fora da biblioteca).
    pub id: i64,
    pub caminho: PathBuf,
    pub rg: ReplayGain,
    /// De que bloco da fila o item veio (R7.8: a fila se agrupa pela origem; 0 = sem bloco). Quem
    /// sabe o nome de cada bloco é a interface.
    pub bloco: u32,
}

impl Item {
    pub fn arquivo(caminho: impl Into<PathBuf>) -> Self {
        Self {
            id: 0,
            caminho: caminho.into(),
            rg: ReplayGain::default(),
            bloco: 0,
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
    /// R7.8: repetir só este bloco (ao chegar ao fim dele, volta ao primeiro item dele).
    pub repetir_bloco: Option<u32>,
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
            repetir_bloco: None,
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

    /// Sorteia a ordem da posição `de` em diante (Fisher-Yates). A que toca fica de fora: `de` é a seguinte a ela.
    fn embaralhar_desde(&mut self, de: usize) {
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
            self.embaralhar_desde(1);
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
                self.embaralhar_desde(1);
                self.pos = Some(0);
            } else {
                self.embaralhar_desde(0);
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
        if let Some(b) = self.repetir_bloco {
            let do_bloco = |p: usize| self.ordem.get(p).is_some_and(|&i| self.itens[i].bloco == b);
            if do_bloco(pos) && !do_bloco(pos + 1) {
                // fim do bloco: volta ao começo dele
                let mut ini = pos;
                while ini > 0 && do_bloco(ini - 1) {
                    ini -= 1;
                }
                return Some(ini);
            }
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
        self.ordem.extend(novos);
        if self.aleatorio {
            // sorteados entre o que ainda não tocou
            self.embaralhar_desde(self.pos.map_or(0, |p| p + 1));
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

    /// Depois de um pânico no meio de uma mudança: se a ordem não bate com os itens, volta à ordem da lista.
    pub(crate) fn consertar(&mut self) {
        let n = self.itens.len();
        let mut vistos = vec![false; n];
        let certa = self.ordem.len() == n
            && self
                .ordem
                .iter()
                .all(|&i| i < n && !std::mem::replace(&mut vistos[i], true));
        if !certa {
            self.ordem = (0..n).collect();
        }
        self.pos = self.pos.filter(|_| n > 0).map(|p| p.min(n - 1));
    }

    /// Como um pânico no meio de uma mudança deixaria: a ordem aponta para um item que não existe.
    #[cfg(test)]
    pub(crate) fn quebrar(&mut self) {
        self.itens.pop();
        self.pos = Some(self.ordem.len());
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

    /// Tira de uma vez tudo o que vem depois da atual (sem atual, nada sai). Devolve quantos saíram.
    pub fn cortar_depois(&mut self) -> usize {
        let Some(p) = self.pos else { return 0 };
        let fora = self.ordem.split_off((p + 1).min(self.ordem.len()));
        if fora.is_empty() {
            return 0;
        }
        let mut fica = vec![true; self.itens.len()];
        fora.iter().for_each(|&i| fica[i] = false);
        // o lugar novo de cada item que fica: quantos ficam antes dele
        let mut novo = Vec::with_capacity(fica.len());
        let mut k = 0;
        for &f in &fica {
            novo.push(k);
            k += usize::from(f);
        }
        self.ordem.iter_mut().for_each(|i| *i = novo[*i]);
        let mut f = fica.iter();
        self.itens.retain(|_| f.next().copied().unwrap_or(true));
        fora.len()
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
        self.repetir_bloco = None;
    }

    /// R7.8: tira da fila todos os itens do bloco `bloco` que ainda não tocaram (o que toca agora
    /// fica). Devolve quantos saíram.
    pub fn remover_bloco(&mut self, bloco: u32) -> usize {
        self.remover_bloco_guardando(bloco).len()
    }

    /// Como `remover_bloco`, mas devolve o que saiu (a posição na ordem de tocar e o item, da
    /// primeira para a última), para o "Desfazer" pôr de volta com `devolver`.
    pub fn remover_bloco_guardando(&mut self, bloco: u32) -> Vec<(usize, Item)> {
        let atual = self.pos;
        let alvo: Vec<usize> = (0..self.ordem.len())
            .rev()
            .filter(|&p| Some(p) != atual && atual.is_none_or(|a| p > a) && self.itens[self.ordem[p]].bloco == bloco)
            .collect();
        let mut fora = Vec::with_capacity(alvo.len());
        for &p in &alvo {
            fora.push((p, self.itens[self.ordem[p]].clone()));
            self.remover(p);
        }
        if self.repetir_bloco == Some(bloco) {
            self.repetir_bloco = None;
        }
        fora.reverse();
        fora
    }

    /// Põe de volta o que `remover_bloco_guardando` tirou, cada item na posição em que estava
    /// (ou no fim, se a fila encurtou desde então).
    pub fn devolver(&mut self, fora: Vec<(usize, Item)>) {
        for (p, item) in fora {
            let idx = self.itens.len();
            self.itens.push(item);
            let p = p.min(self.ordem.len());
            self.ordem.insert(p, idx);
            match self.pos {
                Some(a) if a >= p => self.pos = Some(a + 1),
                None => self.pos = Some(0),
                _ => {}
            }
        }
    }

    /// R7.8: sorteia de novo a ordem dos itens do bloco que ainda vão tocar (as posições do bloco
    /// ficam as mesmas; só trocam entre si).
    pub fn embaralhar_bloco(&mut self, bloco: u32) {
        let de = self.pos.map_or(0, |p| p + 1);
        let posicoes: Vec<usize> = (de..self.ordem.len())
            .filter(|&p| self.itens[self.ordem[p]].bloco == bloco)
            .collect();
        for k in (1..posicoes.len()).rev() {
            let j = self.sorteio.proximo(k + 1);
            self.ordem.swap(posicoes[k], posicoes[j]);
        }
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
    fn cortar_depois_tira_o_resto_de_uma_vez() {
        let mut f = Fila::default();
        f.definir(itens(8), 2);
        // fora da ordem dos itens, como no embaralhado
        f.mover(3, 7);
        f.mover(0, 5);
        let p = f.pos().unwrap();
        let esperado = ids(&f)[..=p].to_vec();
        assert_eq!(f.cortar_depois(), 7 - p);
        assert_eq!((ids(&f), f.pos()), (esperado, Some(p)));
        assert_eq!(f.cortar_depois(), 0);
        assert_eq!(Fila::default().cortar_depois(), 0);
        // a fila inteira de uma biblioteca enorme: tirar uma por uma congelava a tela por minutos
        f.definir(itens(500_000), 0);
        let t = std::time::Instant::now();
        assert_eq!(f.cortar_depois(), 499_999);
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    }

    #[test]
    fn devolver_poe_o_bloco_de_volta_no_mesmo_lugar() {
        let mut f = Fila::default();
        let mut v = itens(6);
        for (i, it) in v.iter_mut().enumerate() {
            it.bloco = if i % 2 == 1 { 7 } else { 0 };
        }
        f.definir(v, 0);
        let antes = ids(&f);
        let fora = f.remover_bloco_guardando(7);
        assert_eq!(fora.len(), 3);
        assert_eq!(ids(&f), [0, 2, 4]);
        f.devolver(fora);
        assert_eq!(ids(&f), antes);
        assert_eq!(f.atual().unwrap().id, 0);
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
    fn blocos_tirar_embaralhar_e_repetir() {
        let mut f = Fila::com_semente(7);
        let mut v = itens(10);
        for (k, it) in v.iter_mut().enumerate() {
            it.bloco = if k < 4 {
                1
            } else if k < 7 {
                2
            } else {
                3
            };
        }
        f.definir(v, 1);
        // repetir o bloco 1: do fim dele (pos 3) volta ao começo (pos 0)
        f.repetir_bloco = Some(1);
        assert_eq!(f.seguinte(3, true), Some(0));
        assert_eq!(f.seguinte(2, false), Some(3));
        // embaralhar o bloco 2 não mexe nos outros
        f.embaralhar_bloco(2);
        let o = ids(&f);
        assert_eq!(&o[..4], &[0, 1, 2, 3]);
        assert_eq!(&o[7..], &[7, 8, 9]);
        let mut meio = o[4..7].to_vec();
        meio.sort();
        assert_eq!(meio, [4, 5, 6]);
        // tirar o bloco 1: o que toca (id 1) e o que já tocou (id 0) ficam
        assert_eq!(f.remover_bloco(1), 2);
        assert_eq!(f.atual().unwrap().id, 1);
        assert_eq!(f.len(), 8);
        assert_eq!(f.repetir_bloco, None);
        assert_eq!(f.remover_bloco(3), 3);
        assert_eq!(f.len(), 5);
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

    #[test]
    fn a_semente_decide_o_sorteio() {
        let sorteada = |semente| {
            let mut f = Fila::com_semente(semente);
            f.definir(itens(20), 0);
            f.ligar_aleatorio(true);
            ids(&f)
        };
        assert_eq!(sorteada(42), sorteada(42));
        assert_ne!(sorteada(42), sorteada(44));
    }

    #[test]
    fn devolver_depois_de_avancar_nao_troca_a_que_toca() {
        let mut f = Fila::default();
        let mut v = itens(6);
        v[2].bloco = 7;
        v[3].bloco = 7;
        f.definir(v, 0);
        let fora = f.remover_bloco_guardando(7);
        f.ir_para(2);
        assert_eq!(f.atual().unwrap().id, 4);
        f.devolver(fora.clone());
        assert_eq!((ids(&f), f.pos()), (vec![0, 1, 2, 3, 4, 5], Some(4)));
        // a fila foi esvaziada antes do Desfazer
        f.limpar();
        f.devolver(fora);
        assert_eq!((ids(&f), f.pos()), (vec![2, 3], Some(0)));
    }

    #[test]
    fn consertar_so_mexe_no_que_quebrou() {
        let casos = [
            // (ordem, posição) e como fica, com 3 itens
            (vec![2, 0, 1], Some(1), vec![2, 0, 1], Some(1)),
            (vec![2, 0, 1], Some(9), vec![2, 0, 1], Some(2)),
            (vec![2, 0], Some(1), vec![0, 1, 2], Some(1)),
            (vec![2, 0, 0], None, vec![0, 1, 2], None),
            (vec![2, 0, 3], Some(0), vec![0, 1, 2], Some(0)),
            (vec![2, 0, 1, 1], Some(3), vec![0, 1, 2], Some(2)),
        ];
        for (ordem, pos, certa, certo) in casos {
            let mut f = Fila::default();
            f.definir(itens(3), 0);
            (f.ordem, f.pos) = (ordem, pos);
            f.consertar();
            assert_eq!((f.ordem, f.pos), (certa, certo));
        }
        let mut vazia = Fila {
            pos: Some(0),
            ..Fila::default()
        };
        vazia.consertar();
        assert_eq!(vazia.pos, None);
    }
}
