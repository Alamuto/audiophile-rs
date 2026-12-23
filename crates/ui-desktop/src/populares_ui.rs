//! "Mais tocadas" da página do artista: as gravações mais ouvidas dele (ListenBrainz, guardadas no banco)
//! juntas com as suas reproduções. As que estão na coleção tocam; as que faltam podem ser pedidas à esteira
//! (o mesmo caminho do "Pedir": plugins primeiro, depois o Soulseek, com as regras de qualidade e de destino).

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use core_library::colecao::{Colecao, Faixa};
use core_pipeline::busca::Tipo;
use core_store::populares::Popular;
use engine::esteira::Comando;
use gpui_kit::Context;

use crate::app::{Acao, Casca};
use crate::paginas_ui::AcaoPagina;

/// Quantas a seção mostra.
pub const MOSTRAR: usize = 10;
/// O peso das suas reproduções frente à popularidade (as duas vão de 0 a 1).
const PESO_SUAS: f64 = 0.6;
/// Entre um pedido e o próximo do "Baixar todas" (a esteira recebe um de cada vez).
const ENTRE_PEDIDOS: Duration = Duration::from_millis(1200);

/// Uma linha da seção.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemPopular {
    /// está na coleção (o índice da faixa); `escutas`: as do ListenBrainz, se ela é popular lá
    Tem { fi: usize, escutas: u64 },
    /// popular mas não está na coleção
    Falta(Popular),
}

/// O que se pede à esteira por uma que falta.
pub fn consulta(artista: &str, p: &Popular) -> String {
    format!("{artista} {}", p.titulo)
}

/// A chave de comparação de um título: sem caixa nem acento, sem o que vem entre parênteses ou colchetes
/// no fim ("(Remastered 2011)", "[Ao Vivo]").
pub fn chave_titulo(t: &str) -> String {
    let d = core_store::dobrar(t);
    let mut s = d.trim();
    while s.ends_with([')', ']']) {
        let Some(i) = s.rfind(['(', '[']) else { break };
        let resto = s[..i].trim_end();
        if resto.is_empty() {
            break;
        }
        s = resto;
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn melhor(a: &Faixa, b: &Faixa) -> bool {
    let q = |f: &Faixa| (f.tocada_vezes, core_library::facetas::sem_perdas(f), f.nota_qualidade());
    q(a) > q(b)
}

/// Junta a popularidade com as suas reproduções. `faixas`: as do artista na coleção. Uma linha por música
/// (a cópia mais tocada, depois a de melhor qualidade), na ordem de `popularidade + 0,6 × suas`.
pub fn juntar(pop: &[Popular], faixas: &[usize], c: &Colecao, limite: usize) -> Vec<ItemPopular> {
    // a melhor cópia de cada música do artista
    let mut por_chave: HashMap<String, usize> = HashMap::new();
    for &fi in faixas {
        let f = &c.faixas[fi];
        if f.copia_de.is_some() {
            continue;
        }
        let k = chave_titulo(f.titulo_ou_arquivo());
        match por_chave.get(&k) {
            Some(&o) if !melhor(f, &c.faixas[o]) => {}
            _ => {
                por_chave.insert(k, fi);
            }
        }
    }
    let max_pop = pop.iter().map(|p| p.escutas).max().unwrap_or(0).max(1) as f64;
    let max_suas = por_chave
        .values()
        .map(|&fi| c.faixas[fi].tocada_vezes)
        .max()
        .unwrap_or(0)
        .max(1) as f64;
    let mut usadas: HashSet<usize> = HashSet::new();
    let mut vistas: HashSet<String> = HashSet::new();
    let mut l: Vec<(f64, ItemPopular)> = Vec::new();
    for (i, p) in pop.iter().enumerate() {
        let k = chave_titulo(&p.titulo);
        if k.is_empty() || !vistas.insert(k.clone()) {
            continue;
        }
        // a ordem do ListenBrainz desempata (escutas iguais)
        let pp = p.escutas as f64 / max_pop - i as f64 * 1e-6;
        match por_chave.get(&k) {
            Some(&fi) => {
                usadas.insert(fi);
                let suas = f64::from(c.faixas[fi].tocada_vezes) / max_suas;
                l.push((pp + PESO_SUAS * suas, ItemPopular::Tem { fi, escutas: p.escutas }));
            }
            None => l.push((pp, ItemPopular::Falta(p.clone()))),
        }
    }
    // as que você toca e o ListenBrainz não lista
    for &fi in por_chave.values() {
        let n = c.faixas[fi].tocada_vezes;
        if n > 0 && !usadas.contains(&fi) {
            l.push((PESO_SUAS * f64::from(n) / max_suas, ItemPopular::Tem { fi, escutas: 0 }));
        }
    }
    // empate: a tocada por último, depois o título e a faixa. Sem isto, as que vêm da tabela (sem ordem) trocavam
    // de lugar a cada quadro, com a linha mudando debaixo do mouse
    let empate = |i: &ItemPopular| match i {
        ItemPopular::Tem { fi, .. } => {
            let f = &c.faixas[*fi];
            (Reverse(f.tocada_em), chave_titulo(f.titulo_ou_arquivo()), *fi)
        }
        ItemPopular::Falta(p) => (Reverse(0), chave_titulo(&p.titulo), usize::MAX),
    };
    l.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| empate(&a.1).cmp(&empate(&b.1))));
    l.into_iter().take(limite).map(|(_, i)| i).collect()
}

/// O "Baixar todas as que faltam" em andamento.
#[derive(Debug, Default)]
pub struct Lote {
    pub fila: VecDeque<(String, String)>,
    pub total: usize,
    pub feitas: usize,
}

#[derive(Default)]
pub struct Populares {
    /// por chave do artista
    pub listas: HashMap<String, Rc<Vec<Popular>>>,
    pub buscando: HashSet<String>,
    /// as consultas já pedidas à esteira nesta sessão
    pub pedidas: HashSet<String>,
    /// consulta → o ID do pedido, quando a esteira responde
    pub ids: HashMap<String, String>,
    /// desfeitas antes de o pedido existir: são canceladas ao chegar
    pub desistidas: HashSet<String>,
    pub lote: Option<Lote>,
}

impl Casca {
    /// A lista do artista se já chegou; senão pede (uma vez) e volta `None` por enquanto.
    pub fn populares_de(&mut self, nome: &str, cx: &mut Context<Self>) -> Option<Rc<Vec<Popular>>> {
        let chave = engine::fundo::chave_do_artista(nome);
        if let Some(l) = self.populares.listas.get(&chave) {
            return Some(l.clone());
        }
        if self.populares.buscando.insert(chave.clone()) {
            let motor = self.motor.clone();
            let nome = nome.to_owned();
            cx.spawn(async move |this, cx| {
                let r = cx
                    .background_executor()
                    .spawn(async move { motor.populares_do_artista(&nome) })
                    .await;
                let _ = this.update(cx, |me, cx| {
                    me.populares.buscando.remove(&chave);
                    // sem rede: lista vazia (a seção fica só com as suas), tenta de novo na próxima abertura
                    if let Err(e) = &r {
                        tracing::debug!(erro = %e, "mais tocadas do artista");
                    }
                    me.populares.listas.insert(chave, Rc::new(r.unwrap_or_default()));
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }

    /// Pede à esteira as faixas (consulta, título), uma de cada vez; uma só vai na hora.
    pub fn pedir_populares(&mut self, pedidos: Vec<(String, String)>, cx: &mut Context<Self>) {
        let pedidos: Vec<_> = pedidos
            .into_iter()
            .filter(|(q, _)| !self.populares.pedidas.contains(q))
            .collect();
        if pedidos.is_empty() || self.populares.lote.is_some() {
            return;
        }
        if let [(q, titulo)] = pedidos.as_slice() {
            return self.pedir_popular(q.clone(), titulo, cx);
        }
        self.populares.lote = Some(Lote {
            total: pedidos.len(),
            fila: pedidos.into(),
            feitas: 0,
        });
        cx.spawn(async move |this, cx| {
            loop {
                let seguir = this
                    .update(cx, |me, cx| {
                        let Some(lote) = me.populares.lote.as_mut() else {
                            return false;
                        };
                        let Some((q, _)) = lote.fila.pop_front() else {
                            let n = lote.feitas;
                            me.populares.lote = None;
                            me.avisar(
                                trf!(
                                    "{a0} pedidas: a esteira busca e baixa",
                                    a0 = crate::listas::plural_faixas(n)
                                ),
                                false,
                            );
                            cx.notify();
                            return false;
                        };
                        if !me.esteira_pedir(q.clone(), Tipo::Faixa, true, cx) {
                            // a esteira desligada ou sem Soulseek e sem plugin: o aviso já disse o motivo
                            me.populares.lote = None;
                            cx.notify();
                            return false;
                        }
                        me.populares.pedidas.insert(q);
                        if let Some(l) = me.populares.lote.as_mut() {
                            l.feitas += 1;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !seguir {
                    break;
                }
                cx.background_executor().timer(ENTRE_PEDIDOS).await;
            }
        })
        .detach();
    }

    /// Para o "Baixar todas": o que já foi pedido continua na esteira.
    /// Pede uma só, na hora, com "Desfazer".
    pub fn pedir_popular(&mut self, q: String, titulo: &str, cx: &mut Context<Self>) {
        if self.populares.pedidas.contains(&q) || !self.esteira_pedir(q.clone(), Tipo::Faixa, true, cx) {
            return;
        }
        self.populares.desistidas.remove(&q);
        self.populares.pedidas.insert(q.clone());
        self.avisar_com_desfazer(
            trf!("“{titulo}” pedido: a esteira busca e baixa", titulo = titulo),
            Acao::Pagina(AcaoPagina::DesfazerPopular(q)),
        );
    }

    pub fn desfazer_popular(&mut self, q: &str) {
        self.populares.pedidas.remove(q);
        match self.populares.ids.remove(q) {
            Some(id) => {
                self.motor.esteira(Comando::Cancelar(id));
            }
            None => {
                self.populares.desistidas.insert(q.to_owned());
            }
        }
        self.avisar(tr!("Pedido cancelado"), false);
    }

    /// A esteira criou o pedido desta consulta.
    pub fn popular_chegou(&mut self, q: &str, id: &str) {
        if self.populares.desistidas.remove(q) {
            self.motor.esteira(Comando::Cancelar(id.to_owned()));
        } else if self.populares.pedidas.contains(q) {
            self.populares.ids.insert(q.to_owned(), id.to_owned());
        }
    }

    pub fn cancelar_populares(&mut self) {
        if let Some(l) = self.populares.lote.take() {
            self.avisar(trf!("Parado: {a0} de {a1} pedidas", a0 = l.feitas, a1 = l.total), false);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chave_sem_o_que_vem_entre_parenteses() {
        assert_eq!(chave_titulo("Canção (Remastered 2011)"), "cancao");
        assert_eq!(chave_titulo("Canção [Ao Vivo]"), "cancao");
        assert_eq!(chave_titulo("25 Anos - Transcontinental"), "25 anos - transcontinental");
        assert_eq!(chave_titulo("(Intro)"), "(intro)", "só parênteses: fica tudo");
    }

    fn colecao(faixas: Vec<Faixa>) -> Colecao {
        let mut c = Colecao::default();
        c.faixas = faixas;
        c
    }

    fn fx(titulo: &str, vezes: u32, formato: &str, bits: u32) -> Faixa {
        Faixa {
            titulo: titulo.into(),
            tocada_vezes: vezes,
            formato: formato.into(),
            bits,
            ..Default::default()
        }
    }

    fn pop(titulo: &str, escutas: u64) -> Popular {
        Popular {
            titulo: titulo.into(),
            escutas,
            ..Default::default()
        }
    }

    /// A página do artista refaz a lista a cada quadro: com o mesmo número de reproduções, a ordem não pode mudar.
    #[test]
    fn empatadas_ficam_no_lugar() {
        let titulos = ["Wave", "Sabiá", "Garota", "Chega", "Samba", "Águas"];
        let mut faixas: Vec<Faixa> = titulos.iter().map(|t| fx(t, 1, "flac", 16)).collect();
        faixas[0].tocada_vezes = 2;
        faixas[4].tocada_em = 20;
        faixas[2].tocada_em = 10;
        let c = colecao(faixas);
        for _ in 0..100 {
            let ordem: Vec<&str> = juntar(&[], &[0, 1, 2, 3, 4, 5], &c, 10)
                .iter()
                .map(|i| match i {
                    ItemPopular::Tem { fi, .. } => titulos[*fi],
                    ItemPopular::Falta(_) => "falta",
                })
                .collect();
            assert_eq!(ordem, ["Wave", "Samba", "Garota", "Águas", "Chega", "Sabiá"]);
        }
    }

    #[test]
    fn junta_popularidade_e_suas() {
        let c = colecao(vec![
            fx("Hit", 0, "mp3", 0),
            fx("Hit (Remastered)", 0, "flac", 24),
            fx("Lado B", 50, "flac", 16),
            fx("Esquecida", 0, "flac", 16),
        ]);
        let p = [pop("Hit", 1000), pop("Falta Aqui", 900), pop("Lado B", 10)];
        let l = juntar(&p, &[0, 1, 2, 3], &c, 10);
        assert_eq!(
            l[0],
            ItemPopular::Tem { fi: 1, escutas: 1000 },
            "a mais popular, na melhor cópia"
        );
        assert!(matches!(&l[1], ItemPopular::Falta(x) if x.titulo == "Falta Aqui"));
        // Lado B: pouca popularidade, mas é a que você mais toca
        assert_eq!(l[2], ItemPopular::Tem { fi: 2, escutas: 10 });
        assert_eq!(l.len(), 3, "a nunca tocada e sem popularidade não entra");
    }

    #[test]
    fn suas_sobem_e_sem_rede_fica_so_com_as_suas() {
        let c = colecao(vec![fx("A", 100, "flac", 16), fx("B", 1, "flac", 16)]);
        let p = [pop("B", 100), pop("A", 60)];
        let l = juntar(&p, &[0, 1], &c, 10);
        assert_eq!(l[0], ItemPopular::Tem { fi: 0, escutas: 60 }, "0,6 + 0,6 > 1 + 0,006");
        let l = juntar(&[], &[0, 1], &c, 10);
        assert_eq!(
            l,
            vec![
                ItemPopular::Tem { fi: 0, escutas: 0 },
                ItemPopular::Tem { fi: 1, escutas: 0 }
            ]
        );
        assert_eq!(juntar(&p, &[0, 1], &c, 1).len(), 1, "o limite vale");
    }
}
