//! A fila contra um modelo simples: sequências sorteadas (repetíveis pela semente), e a que falha sai encurtada.
//!
//! `FILA_MODELO=SEQUENCIAS cargo test -p core-audio --test fila_modelo` roda mais do que o normal.

use core_audio::fila::{Fila, Item, Repetir};

#[derive(Debug, Clone, PartialEq)]
enum Op {
    Definir(usize, usize),
    Adicionar(usize),
    EmSeguida(usize),
    Remover(usize),
    Mover(usize, usize),
    Limpar,
    Proxima,
    Acabou,
    Anterior,
    IrPara(usize),
    Aleatorio(bool),
    Repetir(Repetir),
    RepetirBloco(Option<u32>),
    TirarBloco(u32),
    TirarEDevolver(u32),
    EmbaralharBloco(u32),
    CortarDepois,
}

struct Sorte(u64);

impl Sorte {
    /// De 0 a `n - 1` (splitmix64).
    fn ate(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

fn sortear(s: &mut Sorte) -> Op {
    // as posições passam um pouco do fim de propósito: pedir a que não existe não pode mexer na fila
    match s.ate(22) {
        0 => Op::Definir(s.ate(9), s.ate(10)),
        1 | 2 => Op::Adicionar(s.ate(4)),
        3 | 4 => Op::EmSeguida(s.ate(4)),
        5 | 6 => Op::Remover(s.ate(12)),
        7 | 8 => Op::Mover(s.ate(12), s.ate(12)),
        9 => {
            if s.ate(4) == 0 {
                Op::Limpar
            } else {
                Op::CortarDepois
            }
        }
        10 | 11 => Op::Proxima,
        12 => Op::Acabou,
        13 => Op::Anterior,
        14 => Op::IrPara(s.ate(12)),
        15 | 16 => Op::Aleatorio(s.ate(2) == 0),
        17 => Op::Repetir([Repetir::Desligado, Repetir::Tudo, Repetir::Uma][s.ate(3)]),
        18 => Op::RepetirBloco([None, Some(1), Some(2)][s.ate(3)]),
        19 => Op::TirarBloco(1 + s.ate(3) as u32),
        20 => Op::TirarEDevolver(1 + s.ate(3) as u32),
        _ => Op::EmbaralharBloco(1 + s.ate(3) as u32),
    }
}

/// O que a fila deveria ser: a ordem de tocar, a da lista (para onde o aleatório volta) e a que toca, pelo número.
#[derive(Default)]
struct Modelo {
    ordem: Vec<(i64, u32)>,
    lista: Vec<(i64, u32)>,
    atual: Option<i64>,
    aleatorio: bool,
    repetir: Repetir,
    repetir_bloco: Option<u32>,
    proximo_id: i64,
}

impl Modelo {
    fn novas(&mut self, n: usize) -> Vec<(i64, u32)> {
        // cada pedido é um bloco, como na interface; os números nunca se repetem
        let b = 1 + (self.proximo_id % 3) as u32;
        let v = (0..n as i64).map(|k| (self.proximo_id + k, b)).collect();
        self.proximo_id += n as i64;
        v
    }

    fn pos(&self) -> Option<usize> {
        let a = self.atual?;
        self.ordem.iter().position(|x| x.0 == a)
    }

    fn seguinte(&self, sozinha: bool) -> Option<usize> {
        let p = self.pos()?;
        if sozinha && self.repetir == Repetir::Uma {
            return Some(p);
        }
        let n = self.ordem.len();
        let fim_do_bloco = self
            .repetir_bloco
            .filter(|b| self.ordem[p].1 == *b && self.ordem.get(p + 1).is_none_or(|x| x.1 != *b));
        if let Some(b) = fim_do_bloco {
            return Some(self.ordem[..p].iter().rposition(|x| x.1 != b).map_or(0, |i| i + 1));
        }
        match (p + 1 < n, self.repetir) {
            (true, _) => Some(p + 1),
            (false, Repetir::Desligado) => None,
            _ => Some(0),
        }
    }

    fn tirar(&mut self, ids: &[i64]) {
        self.ordem.retain(|x| !ids.contains(&x.0));
        self.lista.retain(|x| !ids.contains(&x.0));
    }

    /// Os do bloco que ainda não tocaram, com a posição de cada um.
    fn por_tocar(&self, b: u32) -> Vec<(usize, (i64, u32))> {
        let de = self.pos().map_or(0, |p| p + 1);
        let v = self.ordem.iter().copied().enumerate().skip(de);
        v.filter(|(_, x)| x.1 == b).collect()
    }
}

fn itens(v: &[(i64, u32)]) -> Vec<Item> {
    v.iter()
        .map(|&(id, bloco)| Item {
            id,
            bloco,
            ..Item::arquivo(format!("{id}.flac"))
        })
        .collect()
}

fn ordem_de(f: &Fila) -> Vec<(i64, u32)> {
    f.em_ordem().iter().map(|i| (i.id, i.bloco)).collect()
}

/// O sorteio é da fila: o modelo aceita qualquer ordem em que só mudou de lugar o que podia (`livres`).
fn aceitar_sorteio(m: &mut Modelo, f: &Fila, livres: impl Fn(usize) -> bool) -> Result<(), String> {
    let nova = ordem_de(f);
    if nova.len() != m.ordem.len() {
        return Err(format!("o sorteio mudou o tamanho: {nova:?}"));
    }
    if let Some(p) = (0..nova.len()).find(|&p| !livres(p) && nova[p] != m.ordem[p]) {
        return Err(format!("o sorteio mexeu na posição {p}: {:?} virou {nova:?}", m.ordem));
    }
    let (mut a, mut b) = (nova.clone(), m.ordem.clone());
    a.sort();
    b.sort();
    if a != b {
        return Err(format!("o sorteio perdeu ou repetiu: {nova:?}"));
    }
    m.ordem = nova;
    Ok(())
}

fn aplicar(m: &mut Modelo, f: &mut Fila, op: &Op) -> Result<(), String> {
    match *op {
        Op::Definir(n, comecar) => {
            let v = m.novas(n);
            f.definir(itens(&v), comecar);
            m.lista = v.clone();
            m.ordem = v;
            m.atual = n.checked_sub(1).map(|u| m.ordem[comecar.min(u)].0);
            if m.aleatorio && n > 0 {
                m.ordem.swap(0, comecar.min(n - 1));
                aceitar_sorteio(m, f, |p| p > 0)?;
            }
        }
        Op::Adicionar(n) => {
            let v = m.novas(n);
            f.adicionar(itens(&v));
            m.lista.extend(&v);
            m.ordem.extend(&v);
            let tocada = m.pos();
            if m.aleatorio {
                aceitar_sorteio(m, f, |p| tocada.is_none_or(|t| p > t))?;
            }
            m.atual = m.atual.or(m.ordem.first().map(|x| x.0));
        }
        Op::EmSeguida(n) => {
            let v = m.novas(n);
            f.em_seguida(itens(&v));
            m.lista.extend(&v);
            let p = m.pos().map_or(0, |p| p + 1);
            m.ordem.splice(p..p, v);
            m.atual = m.atual.or(m.ordem.first().map(|x| x.0));
        }
        Op::Remover(p) => {
            let era = p < m.ordem.len() && m.pos() == Some(p);
            if f.remover(p) != era {
                return Err(format!("disse {} ao tirar a posição {p}", !era));
            }
            if p < m.ordem.len() {
                let id = m.ordem[p].0;
                m.tirar(&[id]);
                if era {
                    m.atual = m.ordem.get(p).or(m.ordem.last()).map(|x| x.0);
                }
            }
        }
        Op::Mover(de, para) => {
            f.mover(de, para);
            if de.max(para) < m.ordem.len() {
                let x = m.ordem.remove(de);
                m.ordem.insert(para, x);
            }
        }
        Op::Limpar => {
            f.limpar();
            m.tirar(&m.ordem.iter().map(|x| x.0).collect::<Vec<_>>());
            m.atual = None;
            m.repetir_bloco = None;
        }
        Op::Proxima | Op::Acabou => {
            let sozinha = *op == Op::Acabou;
            let veio = f.pos().and_then(|p| f.seguinte(p, sozinha));
            let certo = m.seguinte(sozinha);
            if veio != certo {
                return Err(format!("a próxima é {certo:?} e a fila disse {veio:?}"));
            }
            if let Some(p) = certo {
                f.ir_para(p);
                m.atual = Some(m.ordem[p].0);
            }
        }
        Op::Anterior => {
            let veio = f.pos().and_then(|p| f.anterior_de(p));
            let volta = (m.repetir == Repetir::Tudo).then(|| m.ordem.len().wrapping_sub(1));
            let certo = m.pos().and_then(|p| p.checked_sub(1).or(volta));
            if veio != certo {
                return Err(format!("a anterior é {certo:?} e a fila disse {veio:?}"));
            }
            if let Some(p) = certo {
                f.ir_para(p);
                m.atual = Some(m.ordem[p].0);
            }
        }
        Op::IrPara(p) => {
            if f.ir_para(p) != (p < m.ordem.len()) {
                return Err(format!("respondeu errado a ir para {p}"));
            }
            m.atual = m.ordem.get(p).map(|x| x.0).or(m.atual);
        }
        Op::Aleatorio(l) => {
            f.ligar_aleatorio(l);
            if l && !m.aleatorio {
                // a que toca vira o começo; o resto é sorteado
                m.ordem = m.lista.clone();
                if let Some(p) = m.pos() {
                    m.ordem.swap(0, p);
                }
                let toca = m.atual.is_some();
                aceitar_sorteio(m, f, |p| p > 0 || !toca)?;
            } else if !l && m.aleatorio {
                m.ordem = m.lista.clone();
            }
            m.aleatorio = l;
        }
        Op::Repetir(r) => (f.repetir, m.repetir) = (r, r),
        Op::RepetirBloco(b) => (f.repetir_bloco, m.repetir_bloco) = (b, b),
        Op::TirarBloco(b) | Op::TirarEDevolver(b) => {
            let fora = m.por_tocar(b);
            let saiu = f.remover_bloco_guardando(b);
            let vistos: Vec<_> = saiu.iter().map(|(p, i)| (*p, (i.id, i.bloco))).collect();
            if vistos != fora {
                return Err(format!("do bloco {b} deviam sair {fora:?} e saíram {vistos:?}"));
            }
            let antes = m.ordem.clone();
            m.tirar(&fora.iter().map(|(_, x)| x.0).collect::<Vec<_>>());
            if m.repetir_bloco == Some(b) {
                m.repetir_bloco = None;
            }
            if matches!(op, Op::TirarEDevolver(_)) {
                f.devolver(saiu);
                m.lista.extend(fora.iter().map(|x| x.1));
                m.ordem = antes;
                m.atual = m.atual.or(m.ordem.first().map(|x| x.0));
            }
        }
        Op::EmbaralharBloco(b) => {
            f.embaralhar_bloco(b);
            let livres: Vec<usize> = m.por_tocar(b).iter().map(|x| x.0).collect();
            aceitar_sorteio(m, f, |p| livres.contains(&p))?;
        }
        Op::CortarDepois => {
            let fora: Vec<i64> = m
                .pos()
                .map_or(vec![], |p| m.ordem[p + 1..].iter().map(|x| x.0).collect());
            if f.cortar_depois() != fora.len() {
                return Err("cortou outra quantidade".into());
            }
            m.tirar(&fora);
        }
    }
    let veio = ordem_de(f);
    if veio != m.ordem {
        return Err(format!("a ordem devia ser {:?} e é {veio:?}", m.ordem));
    }
    let toca = f.atual().map(|i| i.id);
    if toca != m.atual {
        return Err(format!("devia tocar {:?} e toca {toca:?}", m.atual));
    }
    if f.len() != m.lista.len() || f.is_empty() != m.lista.is_empty() || f.aleatorio() != m.aleatorio {
        return Err("tamanho ou aleatório errado".into());
    }
    if f.repetir_bloco != m.repetir_bloco {
        return Err(format!(
            "repete o bloco {:?} e devia {:?}",
            f.repetir_bloco, m.repetir_bloco
        ));
    }
    Ok(())
}

/// Roda tudo; na primeira diferença, diz em que passo e qual foi.
fn rodar(semente: u64, ops: &[Op]) -> Option<(usize, String)> {
    let mut m = Modelo::default();
    let mut f = Fila::com_semente(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    ops.iter().enumerate().find_map(|(i, op)| {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| aplicar(&mut m, &mut f, op)));
        match r {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some((i, e)),
            Err(_) => Some((i, "pânico".into())),
        }
    })
}

/// Tira pedaços, depois passo a passo, enquanto ainda falhar.
fn encolher(semente: u64, mut ops: Vec<Op>) -> Vec<Op> {
    let mut tam = ops.len() / 2;
    while tam > 0 {
        let mut i = 0;
        while i + tam <= ops.len() {
            let mut menos = ops.clone();
            menos.drain(i..i + tam);
            match rodar(semente, &menos) {
                Some((k, _)) => {
                    menos.truncate(k + 1);
                    ops = menos;
                }
                None => i += tam,
            }
        }
        tam /= 2;
    }
    ops
}

#[test]
fn a_fila_faz_o_que_o_modelo_diz() {
    let quantas = std::env::var("FILA_MODELO")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20_000u64);
    for semente in 1..=quantas {
        let mut s = Sorte(semente);
        let ops: Vec<Op> = (0..5 + s.ate(56)).map(|_| sortear(&mut s)).collect();
        if let Some((k, _)) = rodar(semente, &ops) {
            let ops = encolher(semente, ops[..=k].to_vec());
            let e = rodar(semente, &ops).map(|x| x.1);
            panic!(
                "semente {semente}, {} passos: {ops:?}\n{}",
                ops.len(),
                e.unwrap_or_default()
            );
        }
    }
}

/// Cada música tem a mesma chance em cada lugar: sem isto, um sorteio que não sorteia passaria pelo modelo.
fn por_igual(mut sorteada: impl FnMut() -> Vec<(i64, u32)>) {
    const N: usize = 5;
    const VEZES: usize = 20_000;
    let mut conta = [[0usize; N]; N];
    for _ in 0..VEZES {
        // a posição 0 é a que toca, sempre a de número 0
        for (lugar, (id, _)) in sorteada()[1..].iter().enumerate() {
            conta[lugar][*id as usize - 1] += 1;
        }
    }
    let certo = VEZES / N;
    assert!(
        conta.iter().flatten().all(|&n| n.abs_diff(certo) < certo / 10),
        "{conta:?}"
    );
}

#[test]
fn o_aleatorio_sorteia_por_igual() {
    let v: Vec<_> = (0..6).map(|i| (i, 0)).collect();
    let mut f = Fila::com_semente(1);
    por_igual(|| {
        f.ligar_aleatorio(false);
        f.definir(itens(&v), 0);
        f.ligar_aleatorio(true);
        ordem_de(&f)
    });
}

#[test]
fn embaralhar_o_bloco_sorteia_por_igual() {
    let v: Vec<_> = (0..6).map(|i| (i, 1)).collect();
    let mut f = Fila::com_semente(1);
    por_igual(|| {
        f.definir(itens(&v), 0);
        f.embaralhar_bloco(1);
        ordem_de(&f)
    });
}
