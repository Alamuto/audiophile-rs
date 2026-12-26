//! Repetidas: a mesma música guardada mais de uma vez, e a exportação da coleção.
//!
//! Escolher é um clique, sem pergunta: o grupo se resolve na hora na tela, o trabalho entra numa fila
//! ([`Op`]) e tudo volta com "Desfazer". Só a ação em massa pergunta, uma vez.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use core_library::colecao::{Colecao, PorQue};
use core_library::playlist_io::Formato;
use engine::repetidas::Tirada;
use gpui_kit::{Bounds, Context, Pixels, Point, ScrollHandle, px};
use i18n::{tr, trf};

use crate::app::{Acao, Casca, Tela};
use crate::dialogos::Dialogo;
use crate::sons::Som;
use crate::telas::slsk::{bytes, plural};

/// Grupos por página: a lista cresce quando a pessoa pede mais.
pub const PAGINA: usize = 60;
/// O filtro dos grupos que a pessoa disse que não são repetidas.
pub const IGNORADAS: usize = 3;
/// O espaço entre os cartões.
pub const VAO: f32 = 16.0;
/// O cartão resolvido espera isto, sem o mouse se mexer, antes de sair da lista.
const PAUSA_MS: u128 = 1000;
/// Sem nada novo por este tempo, os Opus das que saíram deixam os prontos (e os aparelhos).
const PRAZO_PRONTOS: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoRepetidas {
    /// 0 todas · 1 no mesmo álbum · 2 em álbuns diferentes · 3 ignoradas
    Filtro(usize),
    MostrarMais,
    /// Fica com a versão (id da faixa) e tira as outras do grupo, na hora.
    Ficar(i64),
    /// "Não são repetidas" (o grupo, por qualquer faixa dele).
    Ignorar(i64),
    /// Um grupo ignorado volta para a lista.
    Voltar(i64),
    /// A pergunta da ação em massa, e a ação.
    Sugeridas,
    SugeridasJa,
    /// Para a ação em massa: o que já foi continua feito.
    Parar,
    /// Desfaz uma escolha (o lote inteiro, se veio dele); `None`: a última.
    Desfazer(Option<u64>),
    /// Abre o grupo no Verificador.
    Comparar(i64),
    Exportar(Formato),
}

/// Um grupo de versões da mesma música.
#[derive(Debug, Clone)]
pub struct Grupo {
    pub ids: Vec<i64>,
    pub sugerida: i64,
    pub porque: PorQue,
    pub mesmo_album: bool,
    pub ignorado: bool,
}

impl Grupo {
    pub fn chave(&self) -> i64 {
        self.ids[0]
    }
}

#[derive(Debug)]
enum Fase {
    NaFila,
    /// `true`: pediram para desfazer enquanto fazia
    Fazendo(bool),
    /// `None`: só foi ignorado, sem arquivos
    Feita(Option<Arc<Tirada>>),
    PedeVolta(Arc<Tirada>),
    Voltando,
}

/// Uma escolha: do clique até o desfazer.
#[derive(Debug)]
struct Op {
    n: u64,
    lote: Option<u64>,
    ids: Vec<i64>,
    titulo: String,
    texto: String,
    fica: PathBuf,
    saem: Vec<PathBuf>,
    nota: Option<(u32, u32)>,
    amada_nova: bool,
    fase: Fase,
    quando: Instant,
    /// os prontos já sabem que as outras saíram
    confirmada: bool,
}

impl Op {
    /// A escolha vale (o grupo não está mais em aberto).
    fn vale(&self) -> bool {
        matches!(self.fase, Fase::NaFila | Fase::Fazendo(false) | Fase::Feita(_))
    }
}

/// A ação em massa em andamento.
#[derive(Debug, Default, Clone)]
pub struct Lote {
    n: u64,
    pub total: usize,
    pub feitas: usize,
    arquivos: usize,
    falhas: Vec<String>,
}

/// Um cartão resolvido que ainda ocupa o lugar dele na lista.
#[derive(Debug, Clone)]
struct Saindo {
    chave: i64,
    n: u64,
    altura: f32,
    desde: Instant,
    fechando: bool,
    /// está acima do que o mouse aponta: o que ele encolhe volta na rolagem
    acima: bool,
    /// a altura do último quadro
    ultima: f32,
}

/// O que a tela desenha no lugar de um grupo.
pub enum Cartao {
    Aberto(Grupo),
    /// chave, a escolha, título, o que foi feito, altura, quanto resta (1 inteiro, 0 sumiu)
    Resolvido(i64, u64, String, String, f32, f32),
}

#[derive(Default)]
pub struct RepetidasUi {
    grupos: Vec<Grupo>,
    /// Só os grupos com arquivos desta pasta (os do mundo falso da bancada não têm arquivo).
    #[cfg(feature = "bancada")]
    pub so_de: Option<String>,
    tamanhos: HashMap<i64, u64>,
    de: Option<Arc<Colecao>>,
    pub filtro: usize,
    pub mostrando: usize,
    ops: Vec<Op>,
    proxima: u64,
    trabalhando: bool,
    pub lote: Option<Lote>,
    /// a coleção na memória ficou para trás desde este momento
    suja: Option<Instant>,
    saindo: Vec<Saindo>,
    /// onde cada cartão foi desenhado no último quadro
    pub limites: Rc<RefCell<HashMap<i64, Bounds<Pixels>>>>,
    /// o mouse sobre a lista, e quando se mexeu
    pub mouse: Option<(Point<Pixels>, Instant)>,
    /// o grupo e a versão escolhidos pelo teclado
    pub cursor: Option<(i64, usize)>,
    pub rolagem: ScrollHandle,
}

/// Os números do que falta, no filtro atual.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Resta {
    pub grupos: usize,
    pub arquivos: usize,
    pub bytes: u64,
}

fn chave_mola(chave: i64) -> String {
    format!("rep_sai_{chave}")
}

impl RepetidasUi {
    /// A escolha que vale para o grupo.
    fn op_do_grupo(&self, g: &Grupo) -> Option<&Op> {
        self.ops
            .iter()
            // os ignorados têm a marca no próprio grupo
            .filter(|o| o.vale() && !matches!(o.fase, Fase::Feita(None)))
            .find(|o| g.ids.iter().filter(|i| o.ids.contains(i)).count() > 1)
    }

    fn no_filtro(&self, g: &Grupo) -> bool {
        match self.filtro {
            IGNORADAS => g.ignorado,
            1 => !g.ignorado && g.mesmo_album,
            2 => !g.ignorado && !g.mesmo_album,
            _ => !g.ignorado,
        }
    }

    /// Dá para desfazer algo?
    pub fn tem_o_que_desfazer(&self) -> bool {
        self.ops.iter().any(Op::vale)
    }

    /// Quantas escolhas esperam a vez (fora a ação em massa).
    pub fn na_fila(&self) -> usize {
        self.ops.iter().filter(|o| !matches!(o.fase, Fase::Feita(_))).count()
    }

    /// A coleção ainda vai ser relida pelo que a fila fez.
    #[cfg(feature = "bancada")]
    pub fn vai_reler(&self) -> bool {
        self.suja.is_some()
    }
}

fn versao_sugerida(g: &Grupo) -> usize {
    g.ids.iter().position(|i| *i == g.sugerida).unwrap_or(0)
}

impl Casca {
    /// Refaz os grupos quando a coleção muda. Com um cartão saindo, espera: a lista não muda de lugar
    /// debaixo do mouse.
    fn preparar_repetidas(&mut self) -> bool {
        let Some(c) = self.colecao.clone() else { return false };
        let u = &mut self.repetidas_ui;
        let velha = u.de.as_ref().is_none_or(|x| !Arc::ptr_eq(x, &c));
        if velha && (u.saindo.is_empty() || u.de.is_none()) {
            let ignoradas = self.motor.repetidas_ignoradas();
            u.grupos = c
                .repetidas()
                .into_iter()
                .filter_map(|g| {
                    let (i, porque) = c.melhor_repetida(&g)?;
                    Some(Grupo {
                        sugerida: c.faixas[i].id,
                        porque,
                        mesmo_album: g.iter().all(|&i| c.faixas[i].album_idx == c.faixas[g[0]].album_idx),
                        ignorado: ignoradas
                            .iter()
                            .any(|x| g.iter().all(|&i| x.contains(&c.faixas[i].caminho))),
                        ids: g.iter().map(|&i| c.faixas[i].id).collect(),
                    })
                })
                .collect();
            #[cfg(feature = "bancada")]
            if let Some(raiz) = &u.so_de {
                let c = &c;
                let da_pasta: std::collections::HashSet<i64> = c
                    .faixas
                    .iter()
                    .filter(|f| f.caminho.starts_with(raiz.as_str()))
                    .map(|f| f.id)
                    .collect();
                u.grupos.retain(|g| da_pasta.contains(&g.chave()));
            }
            let ids: Vec<i64> = u.grupos.iter().flat_map(|g| g.ids.iter().copied()).collect();
            u.tamanhos = self.motor.com_banco(|b| b.tamanhos(&ids)).unwrap_or_default();
            u.de = Some(c);
        }
        true
    }

    /// Os grupos em aberto no filtro atual, na ordem da tela.
    pub fn repetidas(&mut self) -> Option<Vec<Grupo>> {
        if !self.preparar_repetidas() {
            return None;
        }
        let u = &self.repetidas_ui;
        Some(
            u.grupos
                .iter()
                .filter(|g| u.no_filtro(g) && self.grupo_vivo(g) && u.op_do_grupo(g).is_none())
                .cloned()
                .collect(),
        )
    }

    fn grupo_vivo(&self, g: &Grupo) -> bool {
        g.ids.iter().filter(|i| self.por_id.contains_key(i)).count() > 1
    }

    /// O que a tela desenha: os abertos e, nos lugares deles, os que acabaram de se resolver.
    pub fn repetidas_cartoes(&mut self) -> Option<Vec<Cartao>> {
        if !self.preparar_repetidas() {
            return None;
        }
        let u = &self.repetidas_ui;
        let mut v = Vec::new();
        for g in &u.grupos {
            if let Some(s) = u.saindo.iter().find(|s| s.chave == g.chave())
                && let Some(o) = u.ops.iter().find(|o| o.n == s.n)
            {
                // a mesma altura que o `repetidas_quadro` devolveu na rolagem
                let k = if s.fechando { s.ultima / (s.altura + VAO) } else { 1.0 };
                v.push(Cartao::Resolvido(
                    s.chave,
                    s.n,
                    o.titulo.clone(),
                    o.texto.clone(),
                    s.altura,
                    k,
                ));
            } else if u.no_filtro(g) && self.grupo_vivo(g) && u.op_do_grupo(g).is_none() {
                v.push(Cartao::Aberto(g.clone()));
            }
        }
        Some(v)
    }

    pub fn repetidas_resta(&self, abertos: &[Grupo]) -> Resta {
        let t = &self.repetidas_ui.tamanhos;
        let mut r = Resta {
            grupos: abertos.len(),
            ..Default::default()
        };
        for g in abertos {
            for id in g.ids.iter().filter(|i| **i != g.sugerida) {
                r.arquivos += 1;
                r.bytes += t.get(id).copied().unwrap_or(0);
            }
        }
        r
    }

    fn grupo_de(&self, id: i64) -> Option<Grupo> {
        self.repetidas_ui.grupos.iter().find(|g| g.ids.contains(&id)).cloned()
    }

    pub fn executar_repetidas(&mut self, a: &AcaoRepetidas, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        // a cópia que toca pode sair da lista (e da pasta) com qualquer uma destas
        if !matches!(a, AcaoRepetidas::MostrarMais) {
            self.parar_trecho(true);
        }
        match a {
            AcaoRepetidas::Filtro(i) => {
                self.repetidas_ui.filtro = *i;
                self.repetidas_ui.mostrando = PAGINA;
                self.repetidas_ui.cursor = None;
                self.repetidas_fechar_ja();
                self.repetidas_ui.rolagem.set_offset(Default::default());
            }
            AcaoRepetidas::MostrarMais => {
                self.repetidas_ui.mostrando = self.repetidas_ui.mostrando.max(PAGINA) + PAGINA;
            }
            AcaoRepetidas::Comparar(id) => {
                let (Some(g), Some(c)) = (self.grupo_de(*id), self.colecao.clone()) else {
                    return;
                };
                let v = g
                    .ids
                    .iter()
                    .filter_map(|i| self.por_id.get(i))
                    .map(|&i| PathBuf::from(&c.faixas[i].caminho))
                    .collect();
                self.executar(
                    &Acao::Verificador(crate::telas::verificador::AcaoVerificador::Abrir(v)),
                    window,
                    cx,
                );
            }
            AcaoRepetidas::Ficar(id) => {
                if let Some(n) = self.repetidas_escolher(*id, None) {
                    let o = self
                        .repetidas_ui
                        .ops
                        .last()
                        .map(|o| (o.titulo.clone(), o.texto.clone()));
                    if let Some((titulo, texto)) = o {
                        self.avisar_com_desfazer(
                            format!("{titulo}: {texto}"),
                            Acao::Repetidas(AcaoRepetidas::Desfazer(Some(n))),
                        );
                    }
                    self.repetidas_trabalhar(cx);
                }
            }
            AcaoRepetidas::Ignorar(id) => self.repetidas_ignorar(*id),
            AcaoRepetidas::Voltar(id) => {
                if let Some(g) = self.repetidas_ui.grupos.iter_mut().find(|g| g.ids.contains(id)) {
                    g.ignorado = false;
                    self.repetidas_ui
                        .ops
                        .retain(|o| !(matches!(o.fase, Fase::Feita(None)) && o.ids.contains(id)));
                    self.gravar_ignoradas();
                    self.avisar_com_desfazer(
                        tr!("O grupo voltou para a lista"),
                        Acao::Repetidas(AcaoRepetidas::Ignorar(*id)),
                    );
                }
            }
            AcaoRepetidas::Sugeridas => {
                let Some(g) = self.repetidas().filter(|g| !g.is_empty()) else {
                    return;
                };
                let r = self.repetidas_resta(&g);
                self.abrir_dialogo_simples(Dialogo::Fazer {
                    icone: "copy-check",
                    titulo: trf!(
                        "Ficar com a sugerida em {a0}?",
                        a0 = plural(r.grupos, tr!("música"), tr!("músicas"))
                    ),
                    texto: trf!(
                        "{a0} ({a1}) vão para a lixeira do app, que se esvazia em 30 dias. Notas, amei e playlists passam para a que fica. Dá para desfazer tudo de uma vez.",
                        a0 = plural(r.arquivos, tr!("arquivo"), tr!("arquivos")),
                        a1 = bytes(r.bytes)
                    ),
                    botao: tr!("Ficar com as sugeridas").into(),
                    acao: Box::new(Acao::Repetidas(AcaoRepetidas::SugeridasJa)),
                });
            }
            AcaoRepetidas::SugeridasJa => {
                let Some(g) = self.repetidas().filter(|g| !g.is_empty()) else {
                    return;
                };
                if self.repetidas_ui.filtro == IGNORADAS || self.repetidas_ui.lote.is_some() {
                    return;
                }
                self.repetidas_ui.proxima += 1;
                let n = self.repetidas_ui.proxima;
                self.repetidas_ui.lote = Some(Lote {
                    n,
                    total: g.len(),
                    ..Default::default()
                });
                for x in &g {
                    self.repetidas_escolher(x.sugerida, Some(n));
                }
                self.repetidas_ui.rolagem.set_offset(Default::default());
                self.repetidas_trabalhar(cx);
            }
            AcaoRepetidas::Parar => {
                let Some(l) = self.repetidas_ui.lote.as_ref().map(|l| l.n) else {
                    return;
                };
                self.repetidas_ui
                    .ops
                    .retain(|o| o.lote != Some(l) || !matches!(o.fase, Fase::NaFila));
                self.repetidas_trabalhar(cx);
            }
            AcaoRepetidas::Desfazer(n) => self.repetidas_desfazer(*n, cx),
            AcaoRepetidas::Exportar(f) => self.exportar_colecao(*f, cx),
        }
        cx.notify();
    }

    /// Anota a escolha: some da lista já, e o trabalho entra na fila. Devolve o número dela.
    fn repetidas_escolher(&mut self, id: i64, lote: Option<u64>) -> Option<u64> {
        let (g, c, &fi) = (self.grupo_de(id)?, self.colecao.clone()?, self.por_id.get(&id)?);
        if self.repetidas_ui.op_do_grupo(&g).is_some() {
            return None; // o segundo clique de um duplo
        }
        let faixas: Vec<usize> = g.ids.iter().filter_map(|x| self.por_id.get(x).copied()).collect();
        let nota = faixas.iter().map(|&i| c.faixas[i].nota).max().unwrap_or(0);
        let amada = faixas.iter().any(|&i| c.faixas[i].amada);
        let fica = &c.faixas[fi];
        let saem: Vec<PathBuf> = faixas
            .iter()
            .filter(|&&i| i != fi)
            .map(|&i| PathBuf::from(&c.faixas[i].caminho))
            .collect();
        if saem.is_empty() {
            return None;
        }
        let texto = trf!(
            "ficou a versão {a0}, {a1} na lixeira do app",
            a0 = fica.qualidade(),
            a1 = plural(saem.len(), tr!("arquivo"), tr!("arquivos"))
        );
        Some(self.repetidas_anotar(&g, lote, Fase::NaFila, texto, |o| {
            o.fica = PathBuf::from(&fica.caminho);
            o.saem = saem;
            // só grava o que muda na que fica
            o.nota = (nota > fica.nota).then_some((nota, fica.nota));
            o.amada_nova = amada && !fica.amada;
        }))
    }

    fn repetidas_anotar(
        &mut self,
        g: &Grupo,
        lote: Option<u64>,
        fase: Fase,
        texto: String,
        completar: impl FnOnce(&mut Op),
    ) -> u64 {
        // o teclado segue para o grupo de baixo (ou o de cima, no fim da lista)
        if lote.is_none() && self.repetidas_ui.cursor.is_some_and(|(k, _)| k == g.chave()) {
            let v = self.repetidas().unwrap_or_default();
            let i = v.iter().position(|x| x.chave() == g.chave());
            self.repetidas_ui.cursor = i
                .and_then(|i| v.get(i + 1).or_else(|| i.checked_sub(1).and_then(|i| v.get(i))))
                .map(|x| (x.chave(), versao_sugerida(x)));
        }
        let titulo = self
            .colecao
            .as_ref()
            .zip(self.por_id.get(&g.chave()))
            .map(|(c, &i)| c.faixas[i].titulo_ou_arquivo().to_owned())
            .unwrap_or_default();
        let u = &mut self.repetidas_ui;
        u.proxima += 1;
        let n = u.proxima;
        let mut o = Op {
            n,
            lote,
            ids: g.ids.clone(),
            titulo,
            texto,
            fica: PathBuf::new(),
            saem: Vec::new(),
            nota: None,
            amada_nova: false,
            fase,
            quando: Instant::now(),
            confirmada: false,
        };
        completar(&mut o);
        u.ops.push(o);
        if lote.is_none() {
            let altura = u
                .limites
                .borrow()
                .get(&g.chave())
                .map_or(150.0, |b| f32::from(b.size.height));
            u.saindo.push(Saindo {
                chave: g.chave(),
                n,
                altura,
                desde: Instant::now(),
                fechando: false,
                acima: false,
                ultima: altura + VAO,
            });
            let k = chave_mola(g.chave());
            self.molas.remove(&k);
            self.alvo(&k, "smooth", 1.0);
        }
        n
    }

    fn repetidas_ignorar(&mut self, id: i64) {
        let Some(g) = self.grupo_de(id).filter(|g| !g.ignorado) else {
            return;
        };
        if self.repetidas_ui.op_do_grupo(&g).is_some() {
            return;
        }
        let texto = tr!("guardado como “não são repetidas”").to_owned();
        let n = self.repetidas_anotar(&g, None, Fase::Feita(None), texto, |_| {});
        self.marcar_ignorado(&g.ids, true);
        let titulo = self
            .repetidas_ui
            .ops
            .last()
            .map(|o| o.titulo.clone())
            .unwrap_or_default();
        self.avisar_com_desfazer(
            trf!("{titulo}: não aparece mais como repetida", titulo = titulo),
            Acao::Repetidas(AcaoRepetidas::Desfazer(Some(n))),
        );
    }

    fn marcar_ignorado(&mut self, ids: &[i64], ignorado: bool) {
        for g in self.repetidas_ui.grupos.iter_mut().filter(|g| g.ids == ids) {
            g.ignorado = ignorado;
        }
        self.gravar_ignoradas();
    }

    /// Guarda os grupos ignorados. Os que não estão na coleção agora (um disco desligado) continuam.
    fn gravar_ignoradas(&mut self) {
        let Some(c) = self.colecao.clone() else { return };
        let caminhos = |g: &Grupo| -> BTreeSet<String> {
            g.ids
                .iter()
                .filter_map(|i| self.por_id.get(i))
                .map(|&i| c.faixas[i].caminho.clone())
                .collect()
        };
        let grupos = &self.repetidas_ui.grupos;
        let r = self.motor.mudar_repetidas_ignoradas(|v| {
            v.retain(|x| !grupos.iter().any(|g| caminhos(g).is_subset(x)));
            v.extend(grupos.iter().filter(|g| g.ignorado).map(caminhos));
        });
        if let Err(e) = r {
            self.avisar(trf!("Não deu para guardar: {e}", e = e), true);
        }
    }

    fn repetidas_desfazer(&mut self, n: Option<u64>, cx: &mut Context<Self>) {
        let u = &mut self.repetidas_ui;
        let Some(alvo) = (match n {
            Some(n) => u.ops.iter().find(|o| o.n == n),
            None => u.ops.iter().rev().find(|o| o.vale()),
        }) else {
            return;
        };
        let (n, lote) = (alvo.n, alvo.lote);
        let mut ignorados = Vec::new();
        let mut cancelados = 0;
        for mut o in std::mem::take(&mut u.ops) {
            if o.n != n && (lote.is_none() || o.lote != lote) {
                u.ops.push(o);
                continue;
            }
            u.saindo.retain(|s| s.n != o.n);
            o.fase = match o.fase {
                Fase::NaFila => {
                    cancelados += 1;
                    continue;
                }
                Fase::Feita(None) => {
                    ignorados.push(o.ids);
                    continue;
                }
                Fase::Fazendo(_) => Fase::Fazendo(true),
                Fase::Feita(Some(t)) => Fase::PedeVolta(t),
                f => f,
            };
            u.ops.push(o);
        }
        if u.lote.as_ref().is_some_and(|l| Some(l.n) == lote) {
            u.lote = None;
        }
        let ja_voltou = cancelados + ignorados.len();
        for ids in ignorados {
            self.marcar_ignorado(&ids, false);
        }
        if ja_voltou > 0 {
            self.avisar(tr!("Desfeito: está como antes"), false);
        }
        self.repetidas_trabalhar(cx);
    }

    /// Atende a fila, uma escolha por vez, fora da linha da interface. Os "Desfazer" passam na frente.
    fn repetidas_trabalhar(&mut self, cx: &mut Context<Self>) {
        let u = &mut self.repetidas_ui;
        if u.trabalhando {
            return;
        }
        let volta = u.ops.iter().rposition(|o| matches!(o.fase, Fase::PedeVolta(_)));
        let Some(i) = volta.or_else(|| u.ops.iter().position(|o| matches!(o.fase, Fase::NaFila))) else {
            self.repetidas_fim_do_lote();
            return;
        };
        u.trabalhando = true;
        let o = &mut u.ops[i];
        let n = o.n;
        let motor = self.motor.clone();
        if let Fase::PedeVolta(t) = std::mem::replace(&mut o.fase, Fase::Voltando) {
            cx.tarefa(async move |this, cx| {
                let r = cx
                    .background_executor()
                    .rodar(async move { motor.devolver_repetidas(&t).map_err(|e| e.to_string()) })
                    .await;
                let _ = this.update(cx, |me, cx| me.repetidas_voltou(n, r, cx));
            })
            .detach();
            return;
        }
        o.fase = Fase::Fazendo(false);
        let (fica, saem, nota, amada) = (o.fica.clone(), o.saem.clone(), o.nota, o.amada_nova);
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    motor
                        .ficar_com_uma(&fica, &saem, nota, amada, &AtomicBool::new(false))
                        .map_err(|e| e.to_string())
                })
                .await;
            let _ = this.update(cx, |me, cx| me.repetidas_fez(n, r, cx));
        })
        .detach();
    }

    fn repetidas_fez(&mut self, n: u64, r: Result<Tirada, String>, cx: &mut Context<Self>) {
        let u = &mut self.repetidas_ui;
        u.trabalhando = false;
        u.suja = Some(Instant::now());
        let Some(i) = u.ops.iter().position(|o| o.n == n) else {
            return;
        };
        let lote = u.lote.as_mut().filter(|l| Some(l.n) == u.ops[i].lote);
        match r {
            Ok(t) => {
                if let Some(l) = lote {
                    l.feitas += 1;
                    l.arquivos += t.saem.len();
                }
                let o = &mut u.ops[i];
                o.quando = Instant::now();
                o.fase = match o.fase {
                    Fase::Fazendo(true) => Fase::PedeVolta(Arc::new(t)),
                    _ => Fase::Feita(Some(Arc::new(t))),
                };
            }
            Err(e) => {
                // nada foi tirado: o grupo volta para a lista
                let o = u.ops.remove(i);
                u.saindo.retain(|s| s.n != n);
                match lote {
                    Some(l) => {
                        l.feitas += 1;
                        l.falhas.push(format!("{}: {e}", o.titulo));
                    }
                    None => self.avisar(trf!("{titulo}: nada foi tirado, {e}", titulo = o.titulo, e = e), true),
                }
            }
        }
        self.repetidas_trabalhar(cx);
        cx.notify();
    }

    fn repetidas_voltou(&mut self, n: u64, r: Result<(), String>, cx: &mut Context<Self>) {
        let u = &mut self.repetidas_ui;
        u.trabalhando = false;
        u.suja = Some(Instant::now());
        u.ops.retain(|o| o.n != n);
        let resta = u
            .ops
            .iter()
            .any(|o| matches!(o.fase, Fase::PedeVolta(_) | Fase::Fazendo(true)));
        match r {
            Err(e) => self.avisar(trf!("Não deu para desfazer tudo: {e}", e = e), true),
            Ok(()) if !resta => self.avisar(tr!("Desfeito: está como antes"), false),
            Ok(()) => {}
        }
        self.repetidas_trabalhar(cx);
        cx.notify();
    }

    fn repetidas_fim_do_lote(&mut self) {
        let Some(l) = self.repetidas_ui.lote.take() else { return };
        self.tocar_som(Som::Chegou);
        let certas = l.feitas - l.falhas.len();
        if let Some(e) = l.falhas.first() {
            self.avisar_com_detalhe(
                trf!(
                    "{a0} resolvidas, {a1} continuam na lista. {e}",
                    a0 = certas,
                    a1 = l.falhas.len(),
                    e = e
                ),
                Some(l.falhas.join("\n")),
                true,
            );
        } else if certas > 0 {
            self.avisar(
                trf!(
                    "{a0} resolvidas, {a1} na lixeira do app",
                    a0 = plural(certas, tr!("música"), tr!("músicas")),
                    a1 = plural(l.arquivos, tr!("arquivo"), tr!("arquivos"))
                ),
                false,
            );
        }
        let alvo = self.repetidas_ui.ops.iter().find(|o| o.lote == Some(l.n)).map(|o| o.n);
        if let (Some(n), Some(a)) = (alvo, self.aviso.as_mut()) {
            a.desfazer = Some(Acao::Repetidas(AcaoRepetidas::Desfazer(Some(n))));
        }
    }

    // ------------------------------------------------------------------ a lista quieta debaixo do mouse

    /// Os resolvidos saem já, sem esperar (troca de filtro ou de tela).
    fn repetidas_fechar_ja(&mut self) {
        for s in std::mem::take(&mut self.repetidas_ui.saindo) {
            self.molas.remove(&chave_mola(s.chave));
        }
    }

    /// Uma vez por segundo: recolhe os resolvidos, relê a coleção e avisa os prontos.
    pub fn repetidas_tique(&mut self, cx: &mut Context<Self>) -> bool {
        let mut mudou = false;
        if self.tela != Tela::Repetidas {
            self.repetidas_fechar_ja();
            self.repetidas_ui.mouse = None;
        }
        if !self.repetidas_ui.saindo.is_empty() {
            mudou |= self.repetidas_recolher();
        }
        let parada = !self.repetidas_ui.trabalhando;
        if parada
            && !self.carregando
            && self
                .repetidas_ui
                .suja
                .is_some_and(|d| d.elapsed() > Duration::from_millis(800))
        {
            self.repetidas_ui.suja = None;
            self.carregar_colecao(cx);
        }
        let prazo = |o: &Op| o.quando.elapsed() > PRAZO_PRONTOS;
        if parada && self.repetidas_ui.ops.iter().all(prazo) {
            let mut sairam = Vec::new();
            for o in &mut self.repetidas_ui.ops {
                if matches!(o.fase, Fase::Feita(Some(_))) && !o.confirmada {
                    o.confirmada = true;
                    sairam.extend(o.saem.iter().cloned());
                }
            }
            self.motor.confirmar_repetidas(&sairam);
        }
        mudou
    }

    /// Começa a recolher os cartões resolvidos que podem sair sem mexer no que está debaixo do mouse.
    pub fn repetidas_recolher(&mut self) -> bool {
        let u = &self.repetidas_ui;
        let limites = u.limites.borrow().clone();
        // o cartão debaixo do mouse, se for de um grupo em aberto
        let seguro = u.mouse.and_then(|(p, _)| {
            limites
                .iter()
                .find(|(k, b)| b.contains(&p) && !u.saindo.iter().any(|s| s.chave == **k))
                .map(|(_, b)| f32::from(b.origin.y))
        });
        let parado = u.mouse.is_none_or(|(_, q)| q.elapsed().as_millis() >= PAUSA_MS);
        // o que sai de cima do mouse é compensado na rolagem, até onde ela alcança
        let mut folga = -f32::from(u.rolagem.offset().y);
        // os que já encolhem ainda vão gastar a parte deles
        folga -= u
            .saindo
            .iter()
            .filter(|s| s.fechando && s.acima)
            .map(|s| s.ultima)
            .sum::<f32>();
        let mut vao = Vec::new();
        for s in u.saindo.iter().filter(|s| !s.fechando) {
            if s.desde.elapsed().as_millis() < PAUSA_MS {
                continue;
            }
            // sem nada em aberto debaixo do mouse, o que já rolou para fora da vista também não puxa a lista
            let acima = limites.get(&s.chave).is_some_and(|b| match seguro {
                Some(y) => f32::from(b.origin.y) < y,
                None => b.origin.y + b.size.height <= u.rolagem.bounds().origin.y,
            });
            if acima {
                if folga < s.altura + VAO {
                    continue;
                }
                folga -= s.altura + VAO;
            } else if seguro.is_none() && !parado {
                continue;
            }
            vao.push((s.chave, acima));
        }
        for (k, acima) in &vao {
            for s in self.repetidas_ui.saindo.iter_mut().filter(|s| s.chave == *k) {
                (s.fechando, s.acima) = (true, *acima);
            }
            self.alvo(&chave_mola(*k), "smooth", 0.0);
        }
        !vao.is_empty()
    }

    /// A cada quadro da tela: tira os que acabaram de encolher e segura o lugar do que está sob o mouse.
    pub fn repetidas_quadro(&mut self) {
        let mut saindo = std::mem::take(&mut self.repetidas_ui.saindo);
        let mut sobe = 0.0;
        saindo.retain_mut(|s| {
            if !s.fechando {
                return true;
            }
            let nome = chave_mola(s.chave);
            let k = self.v(&nome, 0.0).clamp(0.0, 1.0);
            let k = if k < 0.02 { 0.0 } else { k };
            // em pixels inteiros: a tela arredonda cada cartão, e a soma saía diferente do que volta na rolagem
            let altura = ((s.altura + VAO) * k).round();
            if s.acima {
                sobe += s.ultima - altura;
            }
            s.ultima = altura;
            if k == 0.0 {
                self.molas.remove(&nome);
                self.repetidas_ui.limites.borrow_mut().remove(&s.chave);
            }
            k > 0.0
        });
        self.repetidas_ui.saindo = saindo;
        if sobe != 0.0 {
            let mut o = self.repetidas_ui.rolagem.offset();
            o.y = (o.y + px(sobe)).min(px(0.0));
            self.repetidas_ui.rolagem.set_offset(o);
        }
    }

    // ------------------------------------------------------------------ teclado

    /// ↑ ↓ (ou J K) andam pelos grupos, ← → pelas versões, 1 a 9 ficam com a versão, Enter com a marcada,
    /// I ignora, C compara, P toca, Ctrl Z desfaz a última.
    pub fn repetidas_tecla(
        &mut self,
        tecla: &str,
        ctrl: bool,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use AcaoRepetidas as A;
        if self.tela != Tela::Repetidas {
            return false;
        }
        if ctrl {
            if tecla == "z" && self.repetidas_ui.tem_o_que_desfazer() {
                self.executar(&Acao::Repetidas(A::Desfazer(None)), window, cx);
                return true;
            }
            return false;
        }
        let Some(v) = self.repetidas().filter(|v| !v.is_empty()) else {
            return false;
        };
        let atual = self
            .repetidas_ui
            .cursor
            .and_then(|(k, i)| v.iter().position(|g| g.chave() == k).map(|p| (p, i)));
        let passo = match tecla {
            "down" | "j" => Some(atual.map_or(0, |(p, _)| (p + 1).min(v.len() - 1))),
            "up" | "k" => Some(atual.map_or(0, |(p, _)| p.saturating_sub(1))),
            _ => None,
        };
        if let Some(p) = passo {
            self.repetidas_ui.cursor = Some((v[p].chave(), versao_sugerida(&v[p])));
            self.repetidas_ui.mostrando = self.repetidas_ui.mostrando.max(PAGINA).max(p + 1);
            self.repetidas_mostrar_cursor();
            cx.notify();
            return true;
        }
        let Some((p, i)) = atual else { return false };
        let g = &v[p];
        let ignoradas = self.repetidas_ui.filtro == IGNORADAS;
        let ficar = |i: usize| g.ids.get(i).filter(|_| !ignoradas).map(|id| A::Ficar(*id));
        let acao = match tecla {
            "left" | "right" => {
                let n = g.ids.len();
                let i = if tecla == "right" { i + 1 } else { i + n - 1 } % n;
                self.repetidas_ui.cursor = Some((g.chave(), i));
                cx.notify();
                return true;
            }
            "enter" => ficar(i),
            "i" if ignoradas => Some(A::Voltar(g.chave())),
            "i" => Some(A::Ignorar(g.chave())),
            "c" => Some(A::Comparar(g.chave())),
            "p" => {
                if let Some(a) = self.trecho_da_copia(&g.ids, g.ids[i.min(g.ids.len() - 1)]) {
                    self.executar(&a, window, cx);
                }
                return true;
            }
            n => match n.parse::<usize>() {
                Ok(n) if n > 0 => ficar(n - 1),
                _ => return false,
            },
        };
        if let Some(a) = acao {
            self.executar(&Acao::Repetidas(a), window, cx);
            self.repetidas_mostrar_cursor();
        }
        true
    }

    /// Rola até o grupo do teclado aparecer inteiro.
    fn repetidas_mostrar_cursor(&mut self) {
        let u = &self.repetidas_ui;
        let Some((k, _)) = u.cursor else { return };
        let vista = u.rolagem.bounds();
        let Some(b) = u.limites.borrow().get(&k).copied() else {
            return;
        };
        let folga = px(16.0);
        let mut o = u.rolagem.offset();
        if b.top() < vista.top() + folga {
            o.y += vista.top() + folga - b.top();
        } else if b.bottom() > vista.bottom() - folga {
            o.y -= b.bottom() - vista.bottom() + folga;
        } else {
            return;
        }
        o.y = o.y.min(px(0.0));
        u.rolagem.set_offset(o);
    }

    fn exportar_colecao(&mut self, f: Formato, cx: &mut Context<Self>) {
        let Some(c) = self.colecao.clone().filter(|c| !c.faixas.is_empty()) else {
            self.recusar(tr!("A coleção está vazia"));
            return;
        };
        let nome = format!("audiophile.{}", f.extensao());
        let rx = cx.prompt_for_new_path(&crate::telas::playlists::pasta_de_musica(), Some(&nome));
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let Ok(Ok(Some(mut p))) = rx.await else { return };
            if Formato::do_caminho(&p).is_none() {
                p.set_extension(f.extensao());
            }
            let r = cx
                .background_executor()
                .rodar(async move { motor.exportar_colecao(&c, &p) })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(n) => {
                        me.tocar_som(Som::Enviado);
                        me.avisar(
                            trf!("Coleção exportada: {a0}", a0 = plural(n, tr!("faixa"), tr!("faixas"))),
                            false,
                        );
                    }
                    Err(e) => me.avisar(trf!("Não consegui exportar: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Procura a letra da faixa outra vez, mesmo que já haja uma.
    pub fn letra_de_novo(&mut self, caminho: &str, cx: &mut Context<Self>) {
        let Some(f) = self
            .colecao
            .as_ref()
            .and_then(|c| c.faixas.iter().find(|f| f.caminho == caminho))
        else {
            return;
        };
        let pedido = core_store::servicos::FaixaSemLetra {
            caminho: f.caminho.clone(),
            titulo: f.titulo.clone(),
            artistas: f.artistas_texto(),
            album: f.album.clone(),
            duracao_ms: f.duracao_ms,
        };
        self.motor.pedir(engine::fundo::Pedido::LetraDeNovo(pedido));
        self.letra.pedida = Some((caminho.to_owned(), std::time::Instant::now()));
        self.avisar(tr!("Procurando a letra…"), false);
        cx.notify();
    }

    /// Procura uma letra melhor para a faixa (sincronizada > simples; plugins de letra primeiro, depois o
    /// LRCLIB) e diz o que achou. Guarda no banco, nunca no arquivo.
    pub fn letra_melhor(&mut self, caminho: &str, cx: &mut Context<Self>) {
        let Some(f) = self
            .colecao
            .as_ref()
            .and_then(|c| c.faixas.iter().find(|f| f.caminho == caminho))
        else {
            return;
        };
        let pedido = core_store::servicos::FaixaSemLetra {
            caminho: f.caminho.clone(),
            titulo: f.titulo.clone(),
            artistas: f.artistas_texto(),
            album: f.album.clone(),
            duracao_ms: f.duracao_ms,
        };
        self.avisar(tr!("Procurando uma letra melhor…"), false);
        let motor = self.motor.clone();
        let c = caminho.to_owned();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.melhorar_letra(&pedido, true, &std::sync::atomic::AtomicBool::new(false)) })
                .await;
            let _ = this.update(cx, |me, cx| {
                use engine::letras::Resultado;
                match r {
                    Ok(Resultado::Palavras) => me.avisar_com_desfazer(
                        tr!("A letra agora acende palavra por palavra"),
                        Acao::LetraPorLinha(vec![c.clone()]),
                    ),
                    Ok(Resultado::Sugerida) => me.avisar(
                        tr!("Achei o tempo das palavras, mas ele muda a hora das linhas: confira em Verificações"),
                        false,
                    ),
                    Ok(Resultado::Sincronizada) => me.avisar(tr!("Achei uma letra sincronizada"), false),
                    Ok(Resultado::Simples) => me.avisar(tr!("Achei uma letra (sem tempos)"), false),
                    Ok(Resultado::JaTinha) => me.avisar(tr!("Esta faixa já tem letra sincronizada"), false),
                    Ok(Resultado::Nada) => me.avisar(tr!("Nenhuma letra melhor nos plugins nem no LRCLIB"), false),
                    Err(e) => me.avisar(trf!("Não deu para procurar a letra: {e}", e = e), true),
                }
                // relê a letra da faixa tocando e a da página aberta
                if me.letra.atual.as_ref().is_some_and(|(x, _)| *x == c) {
                    me.letra.atual = None;
                    me.carregar_letra(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Põe a letra que o app achou dentro do arquivo da música.
    pub fn letra_no_arquivo(&mut self, caminho: &str, cx: &mut Context<Self>) {
        let texto = self
            .motor
            .letra_online(caminho)
            .and_then(|g| g.sincronizada.or(g.simples));
        let Some(texto) = texto else {
            self.recusar(tr!("Não há letra baixada para esta faixa"));
            return;
        };
        let (p, caminho) = (PathBuf::from(caminho), caminho.to_owned());
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    let r = core_pipeline::metadados::editor::gravar_letra(&p, &texto);
                    // o `.lrc` ao lado manda na leitura: um antigo esconderia a letra nova
                    let lado = p.with_extension("lrc");
                    if lado.is_file() && std::fs::read_to_string(&lado).ok().as_deref() != Some(texto.as_str()) {
                        std::fs::write(&lado, &texto).map_err(|e| e.to_string())?;
                        return Ok(true);
                    }
                    r
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(true) => {
                        me.avisar(tr!("Letra gravada no arquivo"), false);
                        me.atualizar_colecao_ao_abrir(cx);
                    }
                    Ok(false) => me.avisar(tr!("Já estava assim: nada foi gravado"), false),
                    Err(e) => me.avisar(trf!("Não deu para gravar: {e}", e = e), true),
                }
                // só agora o arquivo tem a letra nova
                if me.atual.as_ref().is_some_and(|a| a.caminho == caminho) {
                    me.letra.atual = None;
                    me.carregar_letra(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
