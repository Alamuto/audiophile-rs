//! Uma rodada de verificações: a triagem local primeiro (a faixa que não precisa de plugin sai na hora), depois
//! cada plugin com a sua fila, o seu limite de chamadas juntas e o seu ritmo, os três tipos andando juntos. Um
//! plugin lento não segura os outros; um que pede para esperar (429, "espere") espera, e só ele; um que falha
//! várias vezes seguidas sai da rodada.
//!
//! Só a linha principal grava: as respostas chegam por um canal, os achados e a [`Memoria`] do que já foi
//! verificado vão para o disco em lotes (a cada [`LOTE`] ou ao parar).
//!
//! Toda linha de execução da rodada entra na guarda [`SoPlugins`]: nenhuma fonte aberta nem o Soulseek
//! trabalham nela.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use core_meta::http::sentinela::SoPlugins;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use super::fontes::{Falha, Fonte, Fontes, Limites, Resposta, consulta};
use super::{Faixa, Progresso, Tipo};

/// De quanto em quanto tempo a rodada grava o que achou.
pub const LOTE: Duration = Duration::from_secs(2);
/// Quanto vale um "já verificado": depois disso, pergunta de novo.
pub const IDADE: i64 = 30 * 24 * 3600;

/// Como está um plugin na rodada (a tela mostra os lentos e os que saíram).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EstadoPlugin {
    pub nome: String,
    pub tipo: Option<Tipo>,
    pub chamadas: usize,
    /// a média das respostas
    pub media: Duration,
    /// esperando o serviço (ele pediu para esperar)
    pub esperando: bool,
    /// saiu da rodada (falhou várias vezes seguidas)
    pub fora: bool,
    /// lento: a média passou do limite, ou está esperando
    pub lento: bool,
}

/// A memória do que já foi verificado, por faixa e tipo: a assinatura do arquivo (tamanho e data), o conjunto
/// de plugins (id e versão) e quando. Fica em `verificacoes-feitas.jsonl`, uma linha por verificação (a última
/// vale); grava só no fim de cada lote, então fechar o app ou faltar luz perde no máximo um lote.
pub struct Memoria {
    arquivo: PathBuf,
    mapa: HashMap<String, Linha>,
    novas: Vec<Linha>,
    linhas_no_arquivo: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Linha {
    k: String,
    /// a assinatura do arquivo
    a: String,
    /// os plugins
    p: String,
    q: i64,
}

impl Memoria {
    pub fn abrir(arquivo: PathBuf) -> Self {
        let mut mapa = HashMap::new();
        let mut n = 0;
        if let Ok(t) = std::fs::read_to_string(&arquivo) {
            // uma linha cortada no fim (o app fechou no meio) não vale
            for l in t.lines() {
                n += 1;
                if let Ok(x) = serde_json::from_str::<Linha>(l) {
                    mapa.insert(x.k.clone(), x);
                }
            }
        }
        Memoria {
            arquivo,
            mapa,
            novas: Vec::new(),
            linhas_no_arquivo: n,
        }
    }

    fn chave(t: Tipo, caminho: &str) -> String {
        format!("{}|{caminho}", t.letra())
    }

    /// Esta verificação desta faixa já foi feita com estes plugins, e o arquivo não mudou?
    pub fn feita(&self, t: Tipo, caminho: &str, plugins: &str, agora: i64) -> bool {
        self.mapa.get(&Self::chave(t, caminho)).is_some_and(|x| {
            x.p == plugins && agora - x.q < IDADE && x.q <= agora && x.a == assinatura(Path::new(caminho))
        })
    }

    pub fn marcar(&mut self, t: Tipo, caminho: &str, plugins: &str, agora: i64) {
        let x = Linha {
            k: Self::chave(t, caminho),
            a: assinatura(Path::new(caminho)),
            p: plugins.to_owned(),
            q: agora,
        };
        self.mapa.insert(x.k.clone(), x.clone());
        self.novas.push(x);
    }

    /// Esquece uma verificação desta faixa (a próxima rodada pergunta de novo).
    pub fn esquecer(&mut self, t: Tipo, caminho: &str) {
        let x = Linha {
            k: Self::chave(t, caminho),
            a: String::new(),
            p: String::new(),
            q: 0,
        };
        self.mapa.insert(x.k.clone(), x.clone());
        self.novas.push(x);
    }

    /// Grava as novas no fim do arquivo (e o compacta quando as linhas velhas passam das vivas).
    pub fn gravar(&mut self) {
        if self.novas.is_empty() {
            return;
        }
        let compactar = self.linhas_no_arquivo + self.novas.len() > 2 * self.mapa.len() + 256;
        let r = if compactar {
            let tmp = self.arquivo.with_extension("jsonl.tmp");
            let mut t = String::new();
            for x in self.mapa.values() {
                t.push_str(&serde_json::to_string(x).unwrap_or_default());
                t.push('\n');
            }
            self.linhas_no_arquivo = self.mapa.len();
            std::fs::write(&tmp, t).and_then(|()| std::fs::rename(&tmp, &self.arquivo))
        } else {
            self.linhas_no_arquivo += self.novas.len();
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.arquivo)
                .and_then(|mut f| {
                    let mut t = String::new();
                    for x in &self.novas {
                        t.push_str(&serde_json::to_string(x).unwrap_or_default());
                        t.push('\n');
                    }
                    f.write_all(t.as_bytes())
                })
        };
        if let Err(e) = r {
            warn!("verificações: não deu para gravar a memória: {e}");
        }
        self.novas.clear();
    }
}

/// O tamanho e a data do arquivo: mudou, verifica de novo.
fn assinatura(p: &Path) -> String {
    std::fs::metadata(p).map_or_else(
        |_| String::new(),
        |m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            format!("{}:{t}", m.len())
        },
    )
}

/// Os plugins de uma verificação, como a memória os guarda: "id@versão" em ordem.
pub fn assinatura_dos_plugins(v: &[Fonte]) -> String {
    let mut x: Vec<String> = v.iter().map(|f| format!("{}@{}", f.id, f.versao)).collect();
    x.sort();
    x.join(",")
}

/// Um plugin na rodada: a sua fila e o seu ritmo.
struct Unidade {
    tipo: Tipo,
    fonte: Fonte,
    fila: Mutex<VecDeque<usize>>,
    /// o começo permitido da próxima chamada (o ritmo, e a espera depois de um "espere")
    proxima: Mutex<Instant>,
    espera: Mutex<Duration>,
    falhas: AtomicU32,
    fora: AtomicBool,
    em_voo: AtomicUsize,
    /// o pico de chamadas juntas (os testes conferem o limite)
    pico: AtomicUsize,
    estado: Mutex<EstadoPlugin>,
}

/// Um trabalho: uma verificação de uma faixa, que precisa da resposta de cada plugin do tipo.
pub struct Trabalho {
    pub faixa: usize,
    pub tipo: Tipo,
    faltam: usize,
    pub respostas: Vec<Resposta>,
    /// algum plugin não respondeu (erro, prazo): o trabalho não conta como verificado
    pub erro: bool,
}

/// O que a rodada entrega para julgar e gravar.
pub enum Evento {
    /// um trabalho com todas as respostas
    Pronto(Trabalho),
    /// passou um lote: grave
    Lote,
}

/// Os números de uma rodada (os testes conferem).
#[derive(Debug, Default, Clone)]
pub struct Contas {
    pub chamadas: usize,
    /// respostas reaproveitadas (a mesma procura de outra faixa)
    pub reaproveitadas: usize,
    /// o pico de chamadas juntas, por plugin
    pub pico: HashMap<String, usize>,
    pub pico_total: usize,
    pub fora: Vec<String>,
}

/// Roda os trabalhos: cada plugin com as suas linhas de execução. `ao_evento` roda na linha de quem chamou
/// (é ela que julga e grava). Volta quando acaba ou com `p.cancelar`.
#[allow(clippy::too_many_lines, reason = "a rodada inteira junta")]
pub fn rodar(
    faixas: &[Faixa],
    trabalhos: Vec<(usize, Tipo)>,
    fontes: &dyn Fontes,
    limites: &Limites,
    p: &Progresso,
    vagas: &(dyn Fn() -> usize + Sync),
    mut ao_evento: impl FnMut(Evento),
) -> Contas {
    let por_tipo: HashMap<Tipo, Vec<Fonte>> = Tipo::TODOS.iter().map(|t| (*t, fontes.fontes(*t))).collect();
    let unidades: Vec<Unidade> = por_tipo
        .iter()
        .flat_map(|(t, v)| {
            v.iter().map(|f| Unidade {
                tipo: *t,
                fonte: f.clone(),
                fila: Mutex::new(VecDeque::new()),
                proxima: Mutex::new(Instant::now()),
                espera: Mutex::new(limites.espera),
                falhas: AtomicU32::new(0),
                fora: AtomicBool::new(false),
                em_voo: AtomicUsize::new(0),
                pico: AtomicUsize::new(0),
                estado: Mutex::new(EstadoPlugin {
                    nome: f.nome.clone(),
                    tipo: Some(*t),
                    ..Default::default()
                }),
            })
        })
        .collect();
    let mut lista: Vec<Option<Trabalho>> = Vec::with_capacity(trabalhos.len());
    for (i, (faixa, tipo)) in trabalhos.into_iter().enumerate() {
        let quem: Vec<&Unidade> = unidades.iter().filter(|u| u.tipo == tipo).collect();
        for u in &quem {
            u.fila.lock().unwrap().push_back(i);
        }
        lista.push(Some(Trabalho {
            faixa,
            tipo,
            faltam: quem.len(),
            respostas: Vec::new(),
            erro: false,
        }));
    }
    let total = lista.len();
    let da_faixa: Vec<usize> = lista.iter().map(|t| t.as_ref().map_or(0, |t| t.faixa)).collect();
    p.trabalhos.store(total, Ordering::Relaxed);
    *p.comeco.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    // os sem plugin nenhum (não devia haver: a verificação sem plugin nem entra) saem já
    let mut feitos = 0usize;
    for t in lista.iter_mut() {
        if t.as_ref().is_some_and(|t| t.faltam == 0) {
            ao_evento(Evento::Pronto(t.take().unwrap()));
            feitos += 1;
        }
    }
    let interromper = AtomicBool::new(false);
    let parar = AtomicBool::new(false);
    let em_voo = AtomicUsize::new(0);
    let pico_total = AtomicUsize::new(0);
    let limite = AtomicUsize::new(limites.total.max(1));
    let chamadas = AtomicUsize::new(0);
    let reaproveitadas = AtomicUsize::new(0);
    let memo: Mutex<HashMap<(String, String), Vec<super::qualidade::Oferta>>> = Mutex::new(HashMap::new());
    let (tx, rx) = mpsc::channel::<(usize, Result<Resposta, Falha>)>();
    std::thread::scope(|s| {
        for u in &unidades {
            for _ in 0..limites.por_plugin.max(1) {
                let tx = tx.clone();
                let (interromper, parar, em_voo, limite, memo) = (&interromper, &parar, &em_voo, &limite, &memo);
                let (chamadas, reaproveitadas, pico_total) = (&chamadas, &reaproveitadas, &pico_total);
                let da_faixa = &da_faixa;
                std::thread::Builder::new()
                    .name("verificacoes-plugin".into())
                    .spawn_scoped(s, move || {
                        let _so = SoPlugins::entrar();
                        trabalhar(
                            u,
                            faixas,
                            fontes,
                            limites,
                            da_faixa,
                            p,
                            Vez {
                                interromper,
                                parar,
                                em_voo,
                                limite,
                                pico_total,
                            },
                            memo,
                            chamadas,
                            reaproveitadas,
                            &tx,
                        );
                    })
                    .expect("linha da verificação");
            }
        }
        drop(tx);
        let mut lote = Instant::now();
        let mut mesa = Instant::now() - Duration::from_secs(10);
        while feitos < total {
            if p.cancelar.load(Ordering::Relaxed) {
                break;
            }
            interromper.store(p.pausar.load(Ordering::Relaxed), Ordering::Relaxed);
            if limites.mesa && mesa.elapsed() >= Duration::from_secs(3) {
                mesa = Instant::now();
                let n = vagas().min(limites.total);
                limite.store(n, Ordering::Relaxed);
                p.esperando.store(n == 0, Ordering::Relaxed);
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok((i, r)) => {
                    let Some(t) = lista[i].as_mut() else { continue };
                    match r {
                        Ok(resp) => t.respostas.push(resp),
                        Err(_) => t.erro = true,
                    }
                    t.faltam -= 1;
                    if t.faltam == 0 {
                        feitos += 1;
                        p.trabalhos_feitos.fetch_add(1, Ordering::Relaxed);
                        ao_evento(Evento::Pronto(lista[i].take().unwrap()));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                // todas as linhas saíram (não devia sobrar trabalho)
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if lote.elapsed() >= LOTE {
                lote = Instant::now();
                publicar(&unidades, limites, p);
                ao_evento(Evento::Lote);
            }
        }
        // cancelar: o que está em voo é encerrado; o que não terminou não conta
        interromper.store(true, Ordering::Relaxed);
        parar.store(true, Ordering::Relaxed);
    });
    publicar(&unidades, limites, p);
    ao_evento(Evento::Lote);
    let fora: Vec<String> = unidades
        .iter()
        .filter(|u| u.fora.load(Ordering::Relaxed))
        .map(|u| u.fonte.nome.clone())
        .collect();
    Contas {
        chamadas: chamadas.load(Ordering::Relaxed),
        reaproveitadas: reaproveitadas.load(Ordering::Relaxed),
        pico: unidades
            .iter()
            .map(|u| (format!("{:?}:{}", u.tipo, u.fonte.id), u.pico.load(Ordering::Relaxed)))
            .collect(),
        pico_total: pico_total.load(Ordering::Relaxed),
        fora,
    }
}

/// O que as linhas de um plugin dividem com as outras.
struct Vez<'a> {
    interromper: &'a AtomicBool,
    parar: &'a AtomicBool,
    em_voo: &'a AtomicUsize,
    limite: &'a AtomicUsize,
    pico_total: &'a AtomicUsize,
}

fn publicar(unidades: &[Unidade], limites: &Limites, p: &Progresso) {
    let v: Vec<EstadoPlugin> = unidades
        .iter()
        .map(|u| {
            let mut e = u.estado.lock().unwrap().clone();
            e.fora = u.fora.load(Ordering::Relaxed);
            e.esperando = !e.fora && *u.proxima.lock().unwrap() > Instant::now() + limites.intervalo;
            e.lento = !e.fora && (e.esperando || (e.chamadas > 0 && e.media >= limites.lento));
            e
        })
        .collect();
    *p.plugins.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

#[allow(clippy::too_many_arguments, reason = "o que cada linha precisa")]
fn trabalhar(
    u: &Unidade,
    faixas: &[Faixa],
    fontes: &dyn Fontes,
    limites: &Limites,
    da_faixa: &[usize],
    p: &Progresso,
    vez: Vez<'_>,
    memo: &Mutex<HashMap<(String, String), Vec<super::qualidade::Oferta>>>,
    chamadas: &AtomicUsize,
    reaproveitadas: &AtomicUsize,
    tx: &mpsc::Sender<(usize, Result<Resposta, Falha>)>,
) {
    let devolver = |i: usize| u.fila.lock().unwrap().push_front(i);
    loop {
        if vez.parar.load(Ordering::Relaxed) {
            return;
        }
        if p.pausar.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        let Some(i) = u.fila.lock().unwrap().pop_front() else {
            return;
        };
        let f = &faixas[da_faixa[i]];
        // fora da rodada: as perguntas que sobraram voltam como erro
        if u.fora.load(Ordering::Relaxed) {
            let _ = tx.send((i, Err(Falha::Erro("fora da rodada".into()))));
            continue;
        }
        let chave = (u.tipo == Tipo::Versoes).then(|| (u.fonte.id.clone(), consulta(f)));
        if let Some(c) = &chave
            && let Some(v) = memo.lock().unwrap().get(c).cloned()
        {
            reaproveitadas.fetch_add(1, Ordering::Relaxed);
            let _ = tx.send((i, Ok(Resposta::Ofertas(v))));
            continue;
        }
        // a vez: o ritmo do plugin, o limite dele e o total
        let mut esperou = false;
        loop {
            if vez.parar.load(Ordering::Relaxed) || p.pausar.load(Ordering::Relaxed) {
                devolver(i);
                esperou = true;
                break;
            }
            let mut prox = u.proxima.lock().unwrap();
            let agora = Instant::now();
            if agora < *prox {
                let d = (*prox - agora).min(Duration::from_millis(50));
                drop(prox);
                std::thread::sleep(d);
                continue;
            }
            let n = vez.em_voo.fetch_add(1, Ordering::Relaxed);
            if n >= vez.limite.load(Ordering::Relaxed) {
                vez.em_voo.fetch_sub(1, Ordering::Relaxed);
                drop(prox);
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            vez.pico_total.fetch_max(n + 1, Ordering::Relaxed);
            *prox = agora + limites.intervalo;
            break;
        }
        if esperou {
            continue;
        }
        let deste = u.em_voo.fetch_add(1, Ordering::Relaxed) + 1;
        u.pico.fetch_max(deste, Ordering::Relaxed);
        chamadas.fetch_add(1, Ordering::Relaxed);
        let t0 = Instant::now();
        let r = fontes.perguntar(u.tipo, &u.fonte, f, vez.interromper);
        let levou = t0.elapsed();
        u.em_voo.fetch_sub(1, Ordering::Relaxed);
        vez.em_voo.fetch_sub(1, Ordering::Relaxed);
        {
            let mut e = u.estado.lock().unwrap();
            e.chamadas += 1;
            // média que esquece devagar: um plugin que melhora sai de "lento"
            e.media = if e.chamadas == 1 {
                levou
            } else {
                (e.media * 3 + levou) / 4
            };
        }
        match r {
            Err(Falha::Interrompida) if !vez.parar.load(Ordering::Relaxed) => devolver(i),
            Err(Falha::Interrompida) => {}
            Err(Falha::Limite(msg)) => {
                let mut esp = u.espera.lock().unwrap();
                warn!(plugin = %u.fonte.id, espera = ?*esp, %msg, "o serviço pediu para esperar");
                *u.proxima.lock().unwrap() = Instant::now() + *esp;
                *esp = (*esp * 2).min(limites.espera_max);
                devolver(i);
            }
            Ok(resp) => {
                u.falhas.store(0, Ordering::Relaxed);
                *u.espera.lock().unwrap() = limites.espera;
                if let (Some(c), Resposta::Ofertas(v)) = (chave, &resp) {
                    memo.lock().unwrap().insert(c, v.clone());
                }
                let _ = tx.send((i, Ok(resp)));
            }
            Err(e) => {
                let n = u.falhas.fetch_add(1, Ordering::Relaxed) + 1;
                if n >= limites.falhas_para_sair && !u.fora.swap(true, Ordering::Relaxed) {
                    warn!(plugin = %u.fonte.id, falhas = n, "o plugin saiu da rodada das verificações");
                    info!(plugin = %u.fonte.nome, "fora da rodada");
                }
                let _ = tx.send((i, Err(e)));
            }
        }
    }
}
