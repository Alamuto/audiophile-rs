//! As saídas extras da esteira para o que ela não converteu na hora: "Converter o que falta", refazer o que o
//! app gerou com outra qualidade, e "Manter em dia". A conversão é a da esteira (`core_pipeline::saidas`).
//!
//! Uma linha de execução só faz tudo, uma saída de cada vez, em blocos pequenos. O pedido fica em
//! `saidas.json`: fechar o app ou faltar luz no meio não perde nada, porque a retomada confere de novo o que
//! falta (o registro de conversões diz o que já foi) e cada arquivo só ganha o nome final quando está inteiro.

pub mod plano;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use core_model::Event;
use core_model::trava::Trava as _;
use core_pipeline::arquivos::dentro_de;
use core_pipeline::conversao::arquivo::Status;
use core_pipeline::conversao::lote::Aviso;
use core_pipeline::conversao::manifesto::assinatura;
use core_pipeline::conversao::plano::espaco_livre;
use core_pipeline::esteira::SaidaExtra;
use core_pipeline::saidas as motor_saidas;
use i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

pub use plano::{Contagem, Item, Plano};

use crate::Motor;
use crate::config::{Config, SaidaExtraCfg};

/// Por que uma conferência não chegou ao plano.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NaoConferiu {
    /// mandaram parar
    #[error("parado")]
    Parado,
    #[error("{0}")]
    Erro(String),
}

impl From<String> for NaoConferiu {
    fn from(e: String) -> Self {
        Self::Erro(e)
    }
}
/// A coleção tem de ficar quieta este tempo para o "manter em dia" começar.
const CALMA: Duration = Duration::from_secs(90);
/// Sem notícia de mudança (a coleção fora da biblioteca não avisa), confere mesmo assim.
const DE_VEZ_EM_QUANDO: Duration = Duration::from_secs(30 * 60);
/// Sempre sobra isto no disco.
const RESERVA: u64 = 100 * 1024 * 1024;
const BLOCO: usize = 16;
const BLOCO_MAX: usize = 64;

/// A saída da configuração como a esteira a usa.
pub fn da_config(s: &SaidaExtraCfg) -> SaidaExtra {
    SaidaExtra {
        pasta: s.pasta.clone(),
        formato: s.formato.clone(),
        qualidade: s.qualidade.clone(),
        capa_max: s.capa_max,
    }
}

/// Nome curto e estável para o arquivo de uma pasta (FNV-1a).
fn resumo(s: &str) -> String {
    let h = s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

/// Por que uma pasta não serve de saída.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problema {
    Colecao,
    Prontos,
    Recebidos,
    OutraSaida,
    Pessoal,
    SemGravar,
}

impl Problema {
    pub fn texto(self) -> &'static str {
        match self {
            Problema::Colecao => tr!("A saída não pode ficar dentro da coleção, nem a coleção dentro dela"),
            Problema::Prontos => tr!("A saída não pode ficar junto com os prontos do celular"),
            Problema::Recebidos => tr!("A saída não pode ficar na pasta dos downloads: a esteira pegaria as cópias"),
            Problema::OutraSaida => tr!("Outra saída já usa esta pasta, ou uma dentro dela"),
            Problema::Pessoal => tr!("Escolha uma pasta só para as músicas: esta tem outras coisas suas dentro"),
            Problema::SemGravar => tr!("O Windows não deixa gravar nesta pasta"),
        }
    }
}

fn juntas(a: &Path, b: &Path) -> bool {
    !a.as_os_str().is_empty() && !b.as_os_str().is_empty() && (dentro_de(a, b) || dentro_de(b, a))
}

/// A pasta serve para a saída `qual` (`None`: uma nova)? Só pela posição, sem tocar o disco.
pub fn problema(c: &Config, pasta: &Path, qual: Option<usize>) -> Option<Problema> {
    let e = &c.esteira;
    if juntas(pasta, &e.colecao) {
        return Some(Problema::Colecao);
    }
    if juntas(pasta, &e.prontos) {
        return Some(Problema::Prontos);
    }
    // só dentro: os downloads podem morar numa pasta da saída sem voltar por ela
    let recebidos = if e.recebidos.as_os_str().is_empty() {
        &c.soulseek.transferencias.pasta_downloads
    } else {
        &e.recebidos
    };
    if !recebidos.as_os_str().is_empty() && dentro_de(pasta, recebidos) {
        return Some(Problema::Recebidos);
    }
    e.saidas_extras
        .iter()
        .enumerate()
        .any(|(i, s)| Some(i) != qual && juntas(pasta, &s.pasta))
        .then_some(Problema::OutraSaida)
}

/// O mesmo na hora de escolher: também experimenta gravar.
pub fn problema_ao_escolher(c: &Config, pasta: &Path, qual: Option<usize>) -> Option<Problema> {
    problema(c, pasta, qual).or_else(|| {
        crate::colecao::problema(pasta).map(|p| match p {
            crate::colecao::Problema::Pessoal => Problema::Pessoal,
            crate::colecao::Problema::SemGravar => Problema::SemGravar,
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    /// o que falta na saída
    Faltam,
    /// o que o app gerou com outro formato, qualidade ou capa
    Refazer,
    /// o que entrou na coleção depois (sozinho)
    EmDia,
}

/// Um pedido da pessoa que ainda não terminou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trabalho {
    pub tipo: Tipo,
    #[serde(default)]
    pub pausado: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Falha {
    pub motivo: String,
    /// a origem na hora da falha: só se tenta de novo sozinho quando ela muda
    data: i64,
    tamanho: u64,
}

/// O que se guarda de cada saída, pela pasta.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guardado {
    pub contagem: Option<Contagem>,
    /// a pessoa disse que já tem (relativos à coleção)
    pub ja_tenho: BTreeSet<String>,
    /// a pessoa disse que é para converter, apesar da parecida
    pub converter: BTreeSet<String>,
    pub trabalho: Option<Trabalho>,
    /// a última conversão (época, em segundos) e quantas foram
    pub ultima: Option<i64>,
    pub ultima_n: usize,
    pub erro: Option<String>,
    pub falhas: BTreeMap<String, Falha>,
    /// o que já faltava quando o "manter em dia" foi ligado: isso só vai com "Converter o que falta"
    pub de_antes: Option<BTreeSet<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Fase {
    #[default]
    Conferindo,
    Convertendo,
}

/// O andamento de um trabalho, lido pela interface.
#[derive(Debug)]
pub struct Andamento {
    pub tipo: Tipo,
    pub total: AtomicUsize,
    pub feitas: AtomicUsize,
    pub falhas: AtomicUsize,
    bytes: AtomicU64,
    bytes_feitos: AtomicU64,
    parar: AtomicBool,
    pub fase: Mutex<Fase>,
    pub atual: Mutex<String>,
    comeco: Mutex<Option<Instant>>,
}

impl Andamento {
    fn novo(tipo: Tipo) -> Self {
        Andamento {
            tipo,
            total: AtomicUsize::new(0),
            feitas: AtomicUsize::new(0),
            falhas: AtomicUsize::new(0),
            bytes: AtomicU64::new(0),
            bytes_feitos: AtomicU64::new(0),
            parar: AtomicBool::new(false),
            fase: Mutex::default(),
            atual: Mutex::default(),
            comeco: Mutex::default(),
        }
    }

    /// Um andamento parado no meio, para as telas de exemplo.
    pub fn de_exemplo(tipo: Tipo) -> Self {
        let a = Andamento::novo(tipo);
        a.total.store(57, Ordering::Relaxed);
        a.feitas.store(20, Ordering::Relaxed);
        a.bytes.store(57, Ordering::Relaxed);
        a.bytes_feitos.store(20, Ordering::Relaxed);
        *a.fase.trava() = Fase::Convertendo;
        *a.comeco.trava() = Instant::now().checked_sub(Duration::from_secs(120));
        a
    }

    pub fn fracao(&self) -> f32 {
        let t = self.bytes.load(Ordering::Relaxed);
        if t == 0 {
            return 0.0;
        }
        (self.bytes_feitos.load(Ordering::Relaxed) as f32 / t as f32).min(1.0)
    }

    /// O tempo que falta, quando já dá para estimar.
    pub fn falta(&self) -> Option<Duration> {
        let t = self.comeco.trava().as_ref()?.elapsed().as_secs_f64();
        let f = f64::from(self.fracao());
        (t > 3.0 && f > 0.005).then(|| Duration::from_secs_f64((t / f * (1.0 - f)).min(1e7)))
    }
}

/// Uma saída como a tela mostra.
#[derive(Debug, Clone, Default)]
pub struct Situacao {
    pub chave: String,
    pub problema: Option<Problema>,
    pub contagem: Option<Contagem>,
    pub trabalho: Option<Trabalho>,
    pub ultima: Option<i64>,
    pub ultima_n: usize,
    pub erro: Option<String>,
    pub andamento: Option<Arc<Andamento>>,
    /// espera outra saída terminar
    pub na_fila: bool,
}

/// O que o motor guarda em memória das saídas.
#[derive(Default)]
pub struct Painel {
    estado: Mutex<Option<BTreeMap<String, Guardado>>>,
    andamento: Mutex<HashMap<String, Arc<Andamento>>>,
    acordar: Mutex<Option<Sender<()>>>,
    /// uma conferência por vez (duas leriam as mesmas etiquetas)
    conferindo: Mutex<()>,
}

fn agora() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Como um trabalho acabou.
#[derive(Debug, PartialEq, Eq)]
enum Fim {
    Pronto(usize),
    /// a pessoa pausou, cancelou, ou a saída mudou na configuração
    Parado,
    /// a esteira precisa do computador
    Cedeu,
    Erro(String),
}

/// O que um trabalho precisa além da saída (os testes trocam o espaço livre).
struct Jeito<'a> {
    leve: bool,
    livre: &'a dyn Fn(&Path) -> Option<u64>,
    ceder: &'a dyn Fn() -> bool,
}

impl Motor {
    pub(crate) fn saidas_pasta(&self) -> PathBuf {
        self.locais().dados.join("saidas")
    }

    fn saidas_ler<T>(&self, f: impl FnOnce(&BTreeMap<String, Guardado>) -> T) -> T {
        let mut g = self.0.saidas.estado.trava();
        f(g.get_or_insert_with(|| self.saidas_do_disco()))
    }

    fn saidas_do_disco(&self) -> BTreeMap<String, Guardado> {
        std::fs::read(self.locais().dados.join("saidas.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn saida_mexer(&self, chave: &str, f: impl FnOnce(&mut Guardado)) {
        let mut g = self.0.saidas.estado.trava();
        let m = g.get_or_insert_with(|| self.saidas_do_disco());
        let e = m.entry(chave.to_owned()).or_default();
        let antes = e.clone();
        f(e);
        if *e == antes {
            return;
        }
        let caminho = self.locais().dados.join("saidas.json");
        let tmp = caminho.with_extension("json.tmp");
        let r = std::fs::write(&tmp, serde_json::to_vec_pretty(&*m).unwrap_or_default())
            .and_then(|()| std::fs::rename(&tmp, &caminho));
        if let Err(e) = r {
            warn!(erro = %e, "saídas extras: o estado não foi gravado");
        }
    }

    fn saida_da_config(&self, chave: &str) -> Option<SaidaExtraCfg> {
        self.config()
            .esteira
            .saidas_extras
            .clone()
            .into_iter()
            .find(|s| motor_saidas::chave(&s.pasta) == chave)
    }

    /// Como está cada saída da configuração, na ordem dela.
    pub fn saidas_situacao(&self) -> Vec<Situacao> {
        let c = self.config();
        let andando = self.0.saidas.andamento.trava().clone();
        c.esteira
            .saidas_extras
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let chave = motor_saidas::chave(&s.pasta);
                let andamento = andando.get(&chave).cloned();
                let mut x = Situacao {
                    problema: problema(&c, &s.pasta, Some(i)),
                    andamento,
                    ..Default::default()
                };
                // sem copiar as decisões e as falhas: a tela pergunta a cada quadro
                self.saidas_ler(|m| {
                    let Some(g) = m.get(&chave) else { return };
                    x.contagem.clone_from(&g.contagem);
                    x.trabalho.clone_from(&g.trabalho);
                    (x.ultima, x.ultima_n) = (g.ultima, g.ultima_n);
                    x.erro.clone_from(&g.erro);
                });
                x.na_fila = x.andamento.is_none() && x.trabalho.as_ref().is_some_and(|t| !t.pausado);
                x.chave = chave;
                x
            })
            .collect()
    }

    /// Há conversão das saídas agora?
    pub fn saidas_andando(&self) -> bool {
        !self.0.saidas.andamento.trava().is_empty()
    }

    /// A prévia: o que falta, o que está em dúvida e o que dá para refazer. Lê o disco: fora da linha da tela.
    pub fn saida_conferir(
        &self,
        chave: &str,
        parar: &AtomicBool,
        avisar: &(dyn Fn(usize, usize) + Sync),
    ) -> Result<Plano, NaoConferiu> {
        let s = self
            .saida_da_config(chave)
            .ok_or_else(|| tr!("a saída não existe mais").to_owned())?;
        let c = self.config();
        let qual = c.esteira.saidas_extras.iter().position(|x| x.pasta == s.pasta);
        if let Some(p) = problema(&c, &s.pasta, qual) {
            return Err(NaoConferiu::Erro(p.texto().to_owned()));
        }
        let _uma = self.0.saidas.conferindo.trava();
        let g = self.saidas_ler(|m| m.get(chave).cloned()).unwrap_or_default();
        let r = plano::conferir(self, &s, &g, parar, avisar);
        match &r {
            Ok(p) => {
                let do_pedido = self.erro_no_pedido(&s.pasta, g.ultima);
                self.saida_mexer(chave, |g| {
                    g.contagem = Some(p.contagem());
                    if let Some(e) = do_pedido {
                        g.erro = Some(e);
                    }
                });
            }
            Err(NaoConferiu::Erro(e)) => self.saida_mexer(chave, |g| g.erro = Some(e.clone())),
            Err(NaoConferiu::Parado) => {}
        }
        r
    }

    /// O erro que a esteira deixou no laudo do pedido mais novo que passou por esta saída, se foi depois da
    /// última conversão daqui.
    fn erro_no_pedido(&self, pasta: &Path, ultima: Option<i64>) -> Option<String> {
        let nome = pasta.display().to_string();
        let pedidos = self.pedidos(200).ok()?;
        let (quando, titulo, laudo) = pedidos.iter().find_map(|p| {
            let l = p.laudo.get("saidas_extras")?.as_array()?;
            let l = l.iter().find(|x| x["pasta"].as_str() == Some(&nome))?;
            Some((p.atualizado, &p.titulo, l))
        })?;
        if ultima.is_some_and(|u| u * 1000 >= quando) {
            return None;
        }
        let motivo = laudo["erro"].as_str().or_else(|| laudo["motivo"].as_str())?;
        Some(format!("{titulo}: {motivo}"))
    }

    /// Começa (ou retoma) um trabalho.
    pub fn saida_comecar(&self, chave: &str, tipo: Tipo) {
        self.saida_mexer(chave, |g| {
            g.trabalho = Some(Trabalho { tipo, pausado: false });
            g.erro = None;
            g.falhas.clear();
        });
        self.saidas_acordar();
    }

    /// Para agora; o que já foi convertido fica, e a retomada segue dali.
    pub fn saida_pausar(&self, chave: &str) {
        self.saida_mexer(chave, |g| {
            if let Some(t) = &mut g.trabalho {
                t.pausado = true;
            }
        });
        self.saida_parar(chave);
    }

    pub fn saida_retomar(&self, chave: &str) {
        self.saida_mexer(chave, |g| {
            if let Some(t) = &mut g.trabalho {
                t.pausado = false;
            }
            g.erro = None;
        });
        self.saidas_acordar();
    }

    /// Desiste do resto. O que já foi convertido fica.
    pub fn saida_cancelar(&self, chave: &str) {
        self.saida_mexer(chave, |g| g.trabalho = None);
        self.saida_parar(chave);
    }

    fn saida_parar(&self, chave: &str) {
        if let Some(a) = self.0.saidas.andamento.trava().get(chave) {
            a.parar.store(true, Ordering::Relaxed);
        }
    }

    /// `Some(true)`: converter; `Some(false)`: já tenho; `None`: volta ao que o app acha.
    pub fn saida_decidir(&self, chave: &str, rels: &[String], escolha: Option<bool>) {
        self.saida_mexer(chave, |g| {
            for r in rels {
                g.ja_tenho.remove(r);
                g.converter.remove(r);
                match escolha {
                    Some(true) => g.converter.insert(r.clone()),
                    Some(false) => g.ja_tenho.insert(r.clone()),
                    None => false,
                };
            }
        });
    }

    /// Liga ou desliga o "manter em dia". O que já falta agora fica para o "Converter o que falta".
    pub fn saida_manter_em_dia(&self, qual: usize, ligar: bool) -> crate::Res<()> {
        let mut chave = None;
        self.mudar_config(|c| {
            if let Some(s) = c.esteira.saidas_extras.get_mut(qual) {
                s.manter_em_dia = ligar;
                chave = Some(motor_saidas::chave(&s.pasta));
            }
        })?;
        if let Some(k) = chave {
            self.saida_mexer(&k, |g| g.de_antes = None);
            if !ligar
                && self
                    .0
                    .saidas
                    .andamento
                    .trava()
                    .get(&k)
                    .is_some_and(|a| a.tipo == Tipo::EmDia)
            {
                self.saida_parar(&k);
            }
            self.saidas_acordar();
        }
        Ok(())
    }

    fn saidas_acordar(&self) {
        if let Some(tx) = self.0.saidas.acordar.trava().as_ref() {
            let _ = tx.send(());
        }
    }

    /// Liga a linha de execução das saídas (uma vez): retoma o que ficou no meio e cuida do "manter em dia".
    pub fn iniciar_saidas(&self) {
        let mut g = self.0.saidas.acordar.trava();
        if g.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        *g = Some(tx);
        let motor = self.clone();
        std::thread::Builder::new()
            .name("saidas".into())
            .spawn(move || rodar(&motor, &rx))
            .expect("linha de execução das saídas");
    }

    /// Faz o trabalho pendente de uma saída até acabar, parar ou dar errado.
    fn saida_trabalhar(&self, s: &SaidaExtraCfg, tipo: Tipo, jeito: &Jeito<'_>) -> Fim {
        let chave = motor_saidas::chave(&s.pasta);
        let a = Arc::new(Andamento::novo(tipo));
        self.0.saidas.andamento.trava().insert(chave.clone(), a.clone());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.saida_blocos(s, &chave, &a, jeito)))
            .unwrap_or_else(|_| Fim::Erro(tr!("erro inesperado").to_owned()));
        self.0.saidas.andamento.trava().remove(&chave);
        r
    }

    fn saida_blocos(&self, s: &SaidaExtraCfg, chave: &str, a: &Andamento, jeito: &Jeito<'_>) -> Fim {
        // pausado, cancelado, ou a saída mudou de pasta, formato ou qualidade (aí recomeça com a nova)
        let parou = || {
            a.parar.load(Ordering::Relaxed)
                || self.saida_da_config(chave).as_ref() != Some(s)
                || a.tipo != Tipo::EmDia
                    && !self.saidas_ler(|m| {
                        m.get(chave)
                            .and_then(|g| g.trabalho.as_ref())
                            .is_some_and(|t| !t.pausado)
                    })
        };
        let p = match self.saida_conferir(chave, &a.parar, &|_, _| {}) {
            Ok(p) => p,
            Err(NaoConferiu::Parado) => return Fim::Parado,
            Err(NaoConferiu::Erro(e)) => return Fim::Erro(e),
        };
        let itens = match a.tipo {
            Tipo::Faltam => p.itens.into_iter().filter(Item::vai).collect(),
            Tipo::Refazer => p.refazer,
            Tipo::EmDia => match self.saida_novidades(chave, p.itens) {
                Some(v) => v,
                None => return Fim::Pronto(0),
            },
        };
        let c = self.config().esteira.clone();
        let mut op = match motor_saidas::opcoes(&da_config(s), c.recomprimir_com_perdas) {
            Ok(op) => op,
            Err(e) => return Fim::Erro(e),
        };
        op.refazer = a.tipo == Tipo::Refazer;
        a.total.store(itens.len(), Ordering::Relaxed);
        a.bytes.store(itens.iter().map(peso).sum(), Ordering::Relaxed);
        *a.fase.trava() = Fase::Convertendo;
        *a.comeco.trava() = Some(Instant::now());
        let tarefas = if jeito.leve { 1 } else { c.tarefas.clamp(1, 8) };
        let mut ok = 0;
        for bloco in blocos(&itens) {
            if parou() {
                return Fim::Parado;
            }
            if (jeito.ceder)() {
                return Fim::Cedeu;
            }
            let precisa: u64 = bloco.iter().map(|i| i.bytes).sum();
            if (jeito.livre)(&s.pasta).is_some_and(|l| l < precisa + precisa / 10 + RESERVA) {
                return Fim::Erro(sem_espaco());
            }
            let pares: Vec<(PathBuf, PathBuf)> = bloco
                .iter()
                .map(|i| {
                    // o destino de refazer é a saída antiga: a extensão nova quem põe é o formato
                    let mut d = i.destino.clone();
                    if op.refazer {
                        d.set_extension(op.formato.ext.trim_start_matches('.'));
                    }
                    (i.origem.clone(), d)
                })
                .collect();
            let avisar = |x: Aviso<'_>| match x {
                Aviso::Comecou { indice, .. } => a.atual.trava().clone_from(&bloco[indice].titulo),
                Aviso::Terminou { indice, resultado } if resultado.status != Status::Cancelado => {
                    a.feitas.fetch_add(1, Ordering::Relaxed);
                    a.bytes_feitos.fetch_add(peso(&bloco[indice]), Ordering::Relaxed);
                    if resultado.status == Status::Falhou {
                        a.falhas.fetch_add(1, Ordering::Relaxed);
                    }
                }
                _ => {}
            };
            let r = motor_saidas::rodar(
                &pares, &op, &c.colecao, &s.pasta, tarefas, jeito.leve, &a.parar, &avisar,
            );
            ok += r.ok;
            let falhas: Vec<(String, Falha)> = r
                .falhas()
                .map(|x| {
                    let f = assinatura(&x.origem).unwrap_or_default();
                    let falha = Falha {
                        motivo: x.mensagem.clone(),
                        data: i64::try_from(f.0).unwrap_or(i64::MAX),
                        tamanho: f.1,
                    };
                    (plano::relativo(&x.origem, &c.colecao), falha)
                })
                .collect();
            if r.ok > 0 || !falhas.is_empty() {
                self.saida_mexer(chave, |g| {
                    g.ultima = Some(agora());
                    g.ultima_n = ok;
                    for x in r.resultados.iter().filter(|x| x.status == Status::Ok) {
                        let rel = plano::relativo(&x.origem, &c.colecao);
                        g.falhas.remove(&rel);
                        g.converter.remove(&rel);
                    }
                    g.falhas.extend(falhas.iter().cloned());
                });
            }
            if !falhas.is_empty() {
                if (jeito.livre)(&s.pasta).is_some_and(|l| l < RESERVA / 2) {
                    return Fim::Erro(sem_espaco());
                }
                if !s.pasta.is_dir() {
                    return Fim::Erro(tr!("a pasta da saída não está no lugar").to_owned());
                }
            }
        }
        if parou() { Fim::Parado } else { Fim::Pronto(ok) }
    }

    /// O que entrou na coleção depois de ligar o "manter em dia". `None`: acabou de ligar (só anota o que já
    /// faltava).
    fn saida_novidades(&self, chave: &str, itens: Vec<Item>) -> Option<Vec<Item>> {
        let g = self.saidas_ler(|m| m.get(chave).cloned()).unwrap_or_default();
        let Some(antes) = g.de_antes else {
            let rels = itens.iter().map(|i| i.rel.clone()).collect();
            self.saida_mexer(chave, |g| g.de_antes = Some(rels));
            return None;
        };
        let limite = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as i128 - 60_000_000_000);
        let v = itens
            .into_iter()
            .filter(|i| {
                // a que a pessoa apagou da saída não volta sozinha
                if !i.vai() || i.apagada || antes.contains(&i.rel) {
                    return false;
                }
                let Some(a) = assinatura(&i.origem) else { return false };
                let falhou = g
                    .falhas
                    .get(&i.rel)
                    .is_some_and(|f| f.tamanho == a.1 && i128::from(f.data) == a.0.min(i128::from(i64::MAX)));
                // ainda chegando: fica para a próxima
                a.0 <= limite && !falhou
            })
            .collect();
        Some(v)
    }

    /// O fim de um trabalho pedido pela pessoa: guarda, conta de novo e avisa.
    fn saida_acabou(&self, s: &SaidaExtraCfg, chave: &str, tipo: Tipo, fim: &Fim) {
        let nome = s
            .pasta
            .file_name()
            .map_or_else(|| s.pasta.display().to_string(), |n| n.to_string_lossy().into_owned());
        match fim {
            Fim::Pronto(n) => {
                let mut falhas = 0;
                self.saida_mexer(chave, |g| {
                    if tipo != Tipo::EmDia {
                        g.trabalho = None;
                    }
                    falhas = g.falhas.len();
                    g.erro = g
                        .falhas
                        .iter()
                        .next()
                        .map(|(k, f)| trf!("Não converteram: {n}. {k}: {m}", n = falhas, k = k, m = f.motivo));
                });
                if tipo != Tipo::EmDia {
                    self.avisar(Event::Notice {
                        title: trf!("Saída {p}", p = nome),
                        message: if falhas == 0 {
                            trf!("Faixas convertidas: {n}", n = n)
                        } else {
                            trf!("Faixas convertidas: {n}. Não deram certo: {f}", n = n, f = falhas)
                        },
                        warn: falhas > 0,
                        about: core_model::NoticeAbout::Outputs,
                    });
                }
                if *n > 0 {
                    info!("saídas extras: {n} faixas convertidas");
                }
            }
            Fim::Erro(e) => {
                self.saida_mexer(chave, |g| {
                    g.erro = Some(e.clone());
                    // fica pausado: a pessoa resolve e retoma
                    if let Some(t) = &mut g.trabalho {
                        t.pausado = true;
                    }
                });
                if tipo != Tipo::EmDia {
                    self.avisar(Event::Notice {
                        title: trf!("Saída {p}: conversão pausada", p = nome),
                        message: e.clone(),
                        warn: true,
                        about: core_model::NoticeAbout::Outputs,
                    });
                }
            }
            Fim::Parado | Fim::Cedeu => {}
        }
        // a linha mostra a conta certa, não a de antes de começar
        if *fim != Fim::Pronto(0) && !matches!(fim, Fim::Erro(_)) {
            let erro = self.saidas_ler(|m| m.get(chave).and_then(|g| g.erro.clone()));
            let _ = self.saida_conferir(chave, &AtomicBool::new(false), &|_, _| {});
            self.saida_mexer(chave, |g| g.erro = erro);
        }
    }
}

fn sem_espaco() -> String {
    tr!("falta espaço no disco da saída: libere espaço e retome").to_owned()
}

/// O peso de uma faixa no progresso: o que se lê mais o que se grava.
fn peso(i: &Item) -> u64 {
    (i.tamanho + i.bytes).max(1)
}

/// Blocos de álbuns inteiros quando dá (o ganho de álbum quer as faixas juntas), nunca maiores que
/// [`BLOCO_MAX`].
fn blocos(itens: &[Item]) -> Vec<&[Item]> {
    let mut v = Vec::new();
    let mut ini = 0;
    for i in 1..=itens.len() {
        let n = i - ini;
        let fim = i == itens.len() || n >= BLOCO_MAX || {
            n >= BLOCO && itens[i].destino.parent() != itens[i - 1].destino.parent()
        };
        if fim {
            v.push(&itens[ini..i]);
            ini = i;
        }
    }
    v
}

fn rodar(motor: &Motor, rx: &Receiver<()>) {
    // o app abre primeiro
    std::thread::sleep(Duration::from_secs(3));
    let mut ev = motor.assinar();
    // o que mudou com o app fechado
    let mut mudou: Option<Instant> = Some(Instant::now());
    let mut olhada = Instant::now();
    let mut acordado = crate::curadoria::Acordado::default();
    // a primeira olhada do "manter em dia" que não deu certo não se repete a toda hora
    let mut tentou: HashMap<String, Instant> = HashMap::new();
    let pessoa = Jeito {
        leve: false,
        livre: &espaco_livre,
        ceder: &|| false,
    };
    let folga = || motor.esteira_ocupada();
    let sozinho = Jeito {
        leve: true,
        livre: &espaco_livre,
        ceder: &folga,
    };
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(()) => while rx.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        loop {
            match ev.try_recv() {
                Ok(Event::LibraryScanFinished {
                    added,
                    changed,
                    removed,
                    ..
                }) if added + changed + removed > 0 => mudou = Some(Instant::now()),
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => mudou = Some(Instant::now()),
                Err(_) => break,
            }
        }
        // o que a pessoa pediu
        while let Some((s, chave, tipo)) = pendente(motor) {
            acordado.atualizar(motor.config().esteira.manter_acordado);
            let fim = motor.saida_trabalhar(&s, tipo, &pessoa);
            motor.saida_acabou(&s, &chave, tipo, &fim);
        }
        acordado.atualizar(false);
        // manter em dia
        let em_dia: Vec<SaidaExtraCfg> = motor
            .config()
            .esteira
            .saidas_extras
            .clone()
            .into_iter()
            .filter(|s| s.manter_em_dia && s.ligada)
            .collect();
        if em_dia.is_empty() {
            continue;
        }
        let mut recem = HashSet::new();
        for s in &em_dia {
            let k = motor_saidas::chave(&s.pasta);
            if motor.saidas_ler(|m| m.get(&k).is_none_or(|g| g.de_antes.is_none()))
                && tentou.get(&k).is_none_or(|t| t.elapsed() > Duration::from_secs(60))
            {
                tentou.insert(k.clone(), Instant::now());
                recem.insert(k);
            }
        }
        let calma = mudou.is_some_and(|t| t.elapsed() >= CALMA) || olhada.elapsed() >= DE_VEZ_EM_QUANDO;
        if recem.is_empty() && (!calma || motor.esteira_ocupada()) {
            continue;
        }
        let mut cedeu = false;
        for s in em_dia {
            let k = motor_saidas::chave(&s.pasta);
            if !calma && !recem.contains(&k) {
                continue;
            }
            let fim = motor.saida_trabalhar(&s, Tipo::EmDia, &sozinho);
            cedeu |= fim == Fim::Cedeu;
            motor.saida_acabou(&s, &k, Tipo::EmDia, &fim);
        }
        if calma {
            olhada = Instant::now();
            // o que cedeu a vez espera outra calma
            mudou = cedeu.then(Instant::now);
        }
    }
}

/// O próximo trabalho pedido pela pessoa, na ordem da configuração.
fn pendente(motor: &Motor) -> Option<(SaidaExtraCfg, String, Tipo)> {
    let c = motor.config();
    c.esteira.saidas_extras.clone().into_iter().find_map(|s| {
        let k = motor_saidas::chave(&s.pasta);
        let t = motor.saidas_ler(|m| m.get(&k).and_then(|g| g.trabalho.clone()))?;
        (!t.pausado).then_some((s, k, t.tipo))
    })
}

#[cfg(test)]
mod testes;
