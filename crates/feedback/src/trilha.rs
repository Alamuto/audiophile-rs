//! O registro do app (docs/REGISTRO.md): tudo o que a pessoa faz e tudo o que o app faz, na ordem, sem dizer quem é a
//! pessoa nem o que ela ouve. O mesmo formato no PC e no celular:
//!
//! `25/12 10:02:11.001 PASSO k3f9.1042 faixa.tocar em=albuns de=clique alvo=faixa:7k2mxq pos=3/12 op=17`
//!
//! hora, tipo, sessão.número, o que foi, e campos `nome=valor`. `PASSO` é o que a pessoa fez e `FEITO` o que deu
//! (`res=ok|falhou|ignorada|cancelada`, `ms=`), ligados por `op`. `app`, `AVISO` e `ERRO` são o app sozinho.
//!
//! Passos, resultados, avisos e erros têm memória e arquivo próprios (`passos.txt`), que duram dias; o detalhe
//! (`trilha.txt`) dura horas. Quem registra só enche uma lista em memória: o disco é de outra linha de execução.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt::Write as _;
use std::hash::{Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::Context;

use crate::codigo::{self, Cod};
use crate::limpo;

/// Linhas guardadas em memória: passos, resultados, avisos e erros; e o detalhe.
pub const PASSOS: usize = 6000;
pub const DETALHES: usize = 6000;
/// Uma linha nunca passa disto.
const TAMANHO: usize = 700;
/// Cada arquivo, antes de dar lugar a outro (fica um de antes): ao todo, até 10 MiB de disco.
const PASSOS_MAX: u64 = 2 << 20;
const DETALHES_MAX: u64 = 3 << 20;
/// O alvo dos passos da pessoa no `tracing`.
pub const PASSO: &str = "passo";
/// O alvo do que o app do celular (Kotlin) anota.
pub const CELULAR: &str = "celular";
/// Operações começadas e não terminadas que se lembram (as mais velhas dão lugar).
const ANDANDO: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Passo,
    Feito,
    App,
    Aviso,
    Erro,
}

impl Tipo {
    fn nome(self) -> &'static str {
        match self {
            Tipo::Passo => "PASSO",
            Tipo::Feito => "FEITO",
            Tipo::App => "app",
            Tipo::Aviso => "AVISO",
            Tipo::Erro => "ERRO",
        }
    }
}

/// O valor de um campo. Texto só entra se for do programa (`&'static str`); o resto passa por um código ([`Cod`]) ou
/// pela limpeza ([`Valor::de_fora`]): o compilador recusa uma `String`.
#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Fixo(&'static str),
    Num(i64),
    Dec(f64),
    Cod(Cod),
    /// Já limpo.
    Limpo(String),
}

impl Valor {
    /// Um texto que não é do programa (a mensagem de um erro).
    pub fn de_fora(v: impl std::fmt::Display) -> Self {
        Self::Limpo(limpo::erro(v))
    }

    /// Uma palavra do protocolo (o código de um erro): se não tem jeito disso, é limpa como qualquer texto de fora.
    pub fn chave(t: &str) -> Self {
        if limpo::de_protocolo(t) {
            Self::Limpo(t.to_owned())
        } else {
            Self::de_fora(t)
        }
    }

    pub fn debug(v: &(impl std::fmt::Debug + ?Sized)) -> Self {
        Self::Limpo(limpo::limpar_debug(v))
    }

    /// `3/12`: posição (a partir de 1) e tamanho da lista.
    pub fn pos(i: usize, n: usize) -> Self {
        Self::Limpo(format!("{}/{n}", i + 1))
    }

    /// Só o tamanho de um texto digitado: letras e palavras.
    pub fn tamanho(t: &str) -> Self {
        Self::Limpo(format!("{}l/{}p", t.chars().count(), t.split_whitespace().count()))
    }
}

impl std::fmt::Display for Valor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Valor::Fixo("") => f.write_str("-"),
            Valor::Fixo(t) => f.write_str(t),
            Valor::Num(n) => write!(f, "{n}"),
            Valor::Dec(n) => write!(f, "{n:.2}"),
            Valor::Cod(c) => write!(f, "{c}"),
            Valor::Limpo(t) if t.is_empty() => f.write_str("-"),
            Valor::Limpo(t) => f.write_str(t),
        }
    }
}

macro_rules! num {
    ($($t:ty),*) => {$(impl From<$t> for Valor { fn from(n: $t) -> Self { Valor::Num(i64::try_from(n).unwrap_or(i64::MAX)) } })*};
}
num!(i32, i64, u8, u16, u32, u64, usize);

impl From<&'static str> for Valor {
    fn from(t: &'static str) -> Self {
        Valor::Fixo(t)
    }
}
impl From<bool> for Valor {
    fn from(b: bool) -> Self {
        Valor::Fixo(if b { "sim" } else { "nao" })
    }
}
impl From<f32> for Valor {
    fn from(n: f32) -> Self {
        Valor::Dec(f64::from(n))
    }
}
impl From<f64> for Valor {
    fn from(n: f64) -> Self {
        Valor::Dec(n)
    }
}
impl From<Cod> for Valor {
    fn from(c: Cod) -> Self {
        Valor::Cod(c)
    }
}
impl From<Duration> for Valor {
    fn from(d: Duration) -> Self {
        Valor::Num(i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    }
}
impl<T: Into<Valor>> From<Option<T>> for Valor {
    fn from(v: Option<T>) -> Self {
        v.map_or(Valor::Fixo("-"), Into::into)
    }
}

pub type Campos<'a> = &'a [(&'static str, Valor)];

struct Linha {
    n: u64,
    texto: String,
}

/// Uma operação começada: o nome, quando, e o motivo se algo dela falhou.
struct Andando {
    tipo: Tipo,
    nome: String,
    desde: Instant,
    falha: Option<(&'static str, String)>,
    /// tarefas dela que ainda correm
    pendentes: u32,
    /// o que se fez na hora acabou: com a última tarefa, acaba a ação
    fechada: bool,
}

/// Linhas iguais que se repetem: passadas as primeiras, só a conta.
struct Janela {
    desde: Instant,
    vistas: u32,
    caladas: u32,
    exemplo: String,
}

/// Algo contínuo (rolar, arrastar, volume): uma linha no começo e uma no fim.
struct Continuo {
    desde: Instant,
    ultimo: Instant,
    vezes: u32,
    campos: String,
    op: Option<u32>,
}

#[derive(Default)]
struct Estado {
    passos: VecDeque<Linha>,
    detalhe: VecDeque<Linha>,
    n: u64,
    /// ainda não gravadas: a linha, e se vai também para `passos.txt`
    pendentes: Vec<(String, bool)>,
    /// falhas já gravadas nesta sessão
    quedas: usize,
    pasta: Option<PathBuf>,
    andando: BTreeMap<u32, Andando>,
    janelas: HashMap<u64, Janela>,
    continuos: HashMap<String, Continuo>,
    momento: String,
}

fn estado() -> &'static Mutex<Estado> {
    static E: OnceLock<Mutex<Estado>> = OnceLock::new();
    E.get_or_init(Default::default)
}

fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    // uma linha que entrou em pânico não pode calar a trilha: ela existe para esse momento
    f(&mut estado().trava())
}

/// O código desta abertura do app, sorteado: separa as sessões num registro de dias.
pub fn sessao() -> &'static str {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| {
        let mut b = [0u8; 4];
        let _ = getrandom::fill(&mut b);
        b.iter()
            .map(|x| char::from(b"0123456789bcdfghjkmnpqrstvwxyzkm"[usize::from(x & 31)]))
            .collect()
    })
}

// ------------------------------------------------------------------ registrar

fn montar(nome: &str, campos: Campos<'_>) -> String {
    let mut t = String::with_capacity(96);
    t.push_str(nome);
    for (k, v) in campos {
        let _ = write!(t, " {k}={v}");
    }
    t
}

/// Uma linha qualquer. O nome é do programa: `area.acao`.
pub fn registrar(tipo: Tipo, nome: &'static str, campos: Campos<'_>) {
    anotar(tipo, &com_a_op(montar(nome, campos)));
}

/// Algo que o app fez ou percebeu sozinho.
pub fn evento(nome: &'static str, campos: Campos<'_>) {
    registrar(Tipo::App, nome, campos);
}

/// Algo que saiu errado e vale guardar por dias.
pub fn aviso(nome: &'static str, campos: Campos<'_>) {
    registrar(Tipo::Aviso, nome, campos);
}

/// Um passo sem resultado a esperar (trocou de tela, o app saiu da frente).
pub fn passo(nome: &'static str, campos: Campos<'_>) {
    registrar(Tipo::Passo, nome, campos);
}

/// O que vem pronto do app do celular: o Kotlin não tem texto "do programa" que o compilador garanta, então o nome
/// e as chaves passam por [`nome_valido`] e os valores já chegam como [`Valor`].
pub fn registrar_de_fora(tipo: Tipo, nome: &str, campos: &[(String, Valor)]) {
    anotar(tipo, &com_a_op(montar_de_fora(nome, campos)));
}

fn montar_de_fora(nome: &str, campos: &[(String, Valor)]) -> String {
    let mut t = nome_valido(nome).to_owned();
    for (k, v) in campos {
        let _ = write!(t, " {}={v}", nome_valido(k));
    }
    t
}

/// `area.acao`: letras sem acento, números, ponto e sublinhado. O resto não é nome de ação.
fn nome_valido(n: &str) -> &str {
    let bom = !n.is_empty() && n.len() <= 48 && n.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c));
    if bom { n } else { "nome_invalido" }
}

/// Como [`comecar_acao`], para o celular.
pub fn comecar_de_fora(nome: &str, campos: &[(String, Valor)]) -> u32 {
    comecar_montada(Tipo::Passo, montar_de_fora(nome, campos))
}

/// Como [`terminar`], para o celular.
pub fn terminar_de_fora(op: u32, res: &str, campos: &[(String, Valor)]) {
    terminar_com(op, if res.is_empty() { "" } else { nome_valido(res) }, |t| {
        for (k, v) in campos {
            let _ = write!(t, " {}={v}", nome_valido(k));
        }
    });
}

/// Como [`continuo`], para o celular.
pub fn continuo_de_fora(nome: &str, campos: &[(String, Valor)]) {
    let t = montar_de_fora("x", campos);
    continuo_com(nome_valido(nome).to_owned(), t[1..].to_owned());
}

/// O que se repete depressa (rolar, arrastar, mexer no volume): a primeira vez e o resumo no fim.
pub fn continuo(nome: &'static str, alvo: &'static str, campos: Campos<'_>) {
    let mut resto = String::new();
    for (k, v) in campos {
        let _ = write!(resto, " {k}={v}");
    }
    continuo_com(format!("{nome} {alvo}"), resto);
}

fn continuo_com(chave: String, resto: String) {
    let agora = Instant::now();
    let nova = com(|e| {
        if let Some(c) = e.continuos.get_mut(&chave)
            && c.ultimo.elapsed() < Duration::from_millis(1500)
        {
            c.vezes += 1;
            c.ultimo = agora;
            c.campos = resto;
            return None;
        }
        let velha = e.continuos.insert(
            chave.clone(),
            Continuo {
                desde: agora,
                ultimo: agora,
                vezes: 1,
                campos: resto.clone(),
                op: OP.get(),
            },
        );
        Some((velha.map(|c| fim_do_continuo(&chave, &c)), resto))
    });
    if let Some((velha, resto)) = nova {
        if let Some(v) = velha {
            anotar(Tipo::Feito, &v);
        }
        anotar(Tipo::Passo, &com_a_op(format!("{}{resto}", chave.trim_end())));
    }
}

fn fim_do_continuo(chave: &str, c: &Continuo) -> String {
    let mut t = format!(
        "{}{} vezes={} ms={}",
        chave.trim_end(),
        c.campos,
        c.vezes,
        c.ultimo.duration_since(c.desde).as_millis()
    );
    if let Some(op) = c.op {
        let _ = write!(t, " op={op}");
    }
    t
}

/// O que um `Debug` diz de uma ação: o nome (`Slsk.Buscar`) e os valores, já limpos e curtos. Os textos viram código.
pub fn acao(a: &impl std::fmt::Debug) -> (String, String) {
    /// Para cedo: uma lista de 50 mil faixas não é formatada inteira.
    struct Curto {
        l: limpo::Limpo,
        n: usize,
    }
    impl std::fmt::Write for Curto {
        fn write_str(&mut self, t: &str) -> std::fmt::Result {
            self.n += t.len();
            self.l.write_str(t)?;
            if self.n > 240 { Err(std::fmt::Error) } else { Ok(()) }
        }
        fn write_char(&mut self, c: char) -> std::fmt::Result {
            self.n += 1;
            self.l.write_char(c)
        }
    }
    let mut c = Curto {
        l: limpo::Limpo::novo(),
        n: 0,
    };
    let inteira = write!(c, "{a:?}").is_ok();
    // as aspas não dizem nada, e a de fechar some quando o texto vira código
    let t = c.l.fim().replace('"', "");
    let mut nome = String::new();
    let mut resto = t.as_str();
    loop {
        let fim = resto
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(resto.len());
        let (parte, depois) = resto.split_at(fim);
        if !parte.starts_with(|c: char| c.is_ascii_uppercase()) {
            break;
        }
        if !nome.is_empty() {
            nome.push('.');
        }
        nome.push_str(parte);
        resto = depois;
        match depois.strip_prefix('(') {
            Some(d) => resto = d,
            None => break,
        }
    }
    if nome.is_empty() {
        nome.push('?');
    }
    let mut args = resto
        .trim()
        .trim_end_matches([')', ' '])
        .replace(", ", ",")
        .replace(": ", ":")
        .replace(' ', "");
    if !inteira {
        args.push('…');
    }
    (nome, args)
}

/// O nome de uma ação, sem nada do conteúdo: `Slsk(Buscar("x"))` → `Slsk Buscar`.
pub fn nome_da_acao(a: &impl std::fmt::Debug) -> String {
    acao(a).0.replace('.', " ")
}

// ------------------------------------------------------------------ operações

thread_local! {
    static OP: Cell<Option<u32>> = const { Cell::new(None) };
}

fn com_a_op(mut t: String) -> String {
    if let Some(op) = OP.get() {
        let _ = write!(t, " op={op}");
    }
    t
}

/// A operação desta linha de execução.
pub fn op() -> Option<u32> {
    OP.get()
}

/// `sessão.op`: vai na chamada ao outro aparelho, que o repete no registro dele.
pub fn rastro() -> Option<String> {
    OP.get().map(|o| format!("{}.{o}", sessao()))
}

/// Enquanto vive, o que esta linha de execução registra é desta operação.
pub struct Dentro(Option<u32>);

impl Dentro {
    pub fn de(op: Option<u32>) -> Self {
        Self(OP.replace(op))
    }
}

impl Drop for Dentro {
    fn drop(&mut self) {
        OP.set(self.0);
    }
}

/// Uma tarefa que carrega a operação de quem a começou, em qualquer linha de execução.
pub struct NaOp<F> {
    op: Option<u32>,
    f: Pin<Box<F>>,
}

pub fn na_op<F: Future>(f: F) -> NaOp<F> {
    na_op_de(OP.get(), f)
}

/// Como [`na_op`], de uma operação já sabida.
pub fn na_op_de<F: Future>(op: Option<u32>, f: F) -> NaOp<F> {
    NaOp { op, f: Box::pin(f) }
}

impl<F: Future> Future for NaOp<F> {
    type Output = F::Output;
    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<F::Output> {
        let _d = Dentro::de(self.op);
        self.f.as_mut().poll(cx)
    }
}

/// Uma linha de execução com nome, que carrega a operação de quem a começou e registra o fim e quanto demorou.
pub fn em_fundo<R: Send + 'static>(
    nome: &'static str,
    f: impl FnOnce() -> R + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<R>> {
    let op = OP.get();
    std::thread::Builder::new().name(nome.into()).spawn(move || {
        let _d = Dentro::de(op);
        let t = Instant::now();
        evento("fundo.comeca", &[("tarefa", nome.into())]);
        let r = f();
        evento("fundo.acaba", &[("tarefa", nome.into()), ("ms", t.elapsed().into())]);
        r
    })
}

static PROXIMA: AtomicU32 = AtomicU32::new(1);

fn comecar_op(tipo: Tipo, nome: &str, campos: Campos<'_>) -> u32 {
    comecar_montada(tipo, montar(nome, campos))
}

fn comecar_montada(tipo: Tipo, mut t: String) -> u32 {
    let op = PROXIMA.fetch_add(1, Ordering::Relaxed);
    let _ = write!(t, " op={op}");
    if let Some(mae) = OP.get() {
        let _ = write!(t, " dentro_de={mae}");
    }
    com(|e| {
        if e.andando.len() >= ANDANDO {
            e.andando.pop_first();
        }
        e.andando.insert(
            op,
            Andando {
                tipo,
                nome: t.clone(),
                desde: Instant::now(),
                falha: None,
                pendentes: 0,
                fechada: false,
            },
        );
    });
    anotar(tipo, &t);
    op
}

/// Como [`momento`], para o celular.
pub fn momento_de_fora(campos: &[(String, Valor)]) {
    let t = montar_de_fora("momento", campos);
    com(|e| e.momento = t);
}

/// Começa uma ação da pessoa: a linha `PASSO` e o número que liga o resultado a ela. O nome vem de [`acao`] ou é do
/// programa.
pub fn comecar_acao(nome: &str, campos: Campos<'_>) -> u32 {
    comecar_op(Tipo::Passo, nome, campos)
}

/// Uma ação que outra ação fez: não é a pessoa de novo.
pub fn comecar_dentro(nome: &str, campos: Campos<'_>) -> u32 {
    comecar_op(Tipo::App, nome, campos)
}

/// Algo do app que se quer acompanhar do começo ao fim (uma chamada do celular, uma rodada de sincronia).
pub fn comecar_do_app(nome: &'static str, campos: Campos<'_>) -> u32 {
    comecar_op(Tipo::App, nome, campos)
}

/// A operação de agora não deu no que a pessoa queria: `falhou`, `recusada`, `cancelada`, e o motivo.
pub fn marcar(res: &'static str, motivo: impl Into<Valor>) {
    let Some(op) = OP.get() else { return };
    let m = motivo.into().to_string();
    com(|e| {
        if let Some(a) = e.andando.get_mut(&op) {
            a.falha.get_or_insert((res, m));
        }
    });
}

/// O fim de uma ação. `res` vazio: `ok`, ou o que [`marcar`] disse no caminho.
pub fn terminar(op: u32, res: &'static str, campos: Campos<'_>) {
    terminar_com(op, res, |t| {
        for (k, v) in campos {
            let _ = write!(t, " {k}={v}");
        }
    });
}

/// Uma tarefa da ação de agora: enquanto vive, a ação não terminou.
pub struct Segue(Option<u32>);

pub fn segurar() -> Segue {
    let op = OP.get();
    if let Some(op) = op {
        segurar_de_fora(op);
    }
    Segue(op)
}

/// Mais uma tarefa da ação `op`; no celular, quem segura também solta ([`soltar_de_fora`]).
pub fn segurar_de_fora(op: u32) {
    com(|e| {
        if let Some(a) = e.andando.get_mut(&op) {
            a.pendentes += 1;
        }
    });
}

pub fn soltar_de_fora(op: u32) {
    let acabou = com(|e| {
        e.andando.get_mut(&op).is_some_and(|a| {
            a.pendentes = a.pendentes.saturating_sub(1);
            a.pendentes == 0 && a.fechada
        })
    });
    if acabou {
        terminar(op, "", &[]);
    }
}

/// Como [`marcar`], para o celular.
pub fn marcar_de_fora(op: u32, res: &'static str, motivo: Valor) {
    let _d = Dentro::de(Some(op));
    marcar(res, motivo);
}

impl Segue {
    pub fn op(&self) -> Option<u32> {
        self.0
    }
}

impl Drop for Segue {
    fn drop(&mut self) {
        if let Some(op) = self.0 {
            soltar_de_fora(op);
        }
    }
}

fn terminar_com(op: u32, res: &str, campos: impl FnOnce(&mut String)) {
    // o que ainda corre em segundo plano diz o resultado depois
    let segue = com(|e| {
        let a = e.andando.get_mut(&op).filter(|a| a.pendentes > 0 && res.is_empty())?;
        a.fechada = true;
        let nome = a.nome.split(' ').next().unwrap_or_default();
        Some((a.tipo, format!("{nome} res=andando"), a.desde.elapsed().as_millis()))
    });
    if let Some((tipo, mut t, ms)) = segue {
        campos(&mut t);
        let _ = write!(t, " ms={ms} op={op}");
        anotar(if tipo == Tipo::App { Tipo::App } else { Tipo::Feito }, &t);
        return;
    }
    let Some(a) = com(|e| e.andando.remove(&op)) else {
        return;
    };
    let nome = a.nome.split(' ').next().unwrap_or_default();
    let (res, motivo) = match (res, a.falha) {
        ("", Some((r, m))) => (r, m),
        ("", None) => ("ok", String::new()),
        (r, f) => (r, f.map(|x| x.1).unwrap_or_default()),
    };
    let mut t = format!("{nome} res={res}");
    if !motivo.is_empty() {
        let _ = write!(t, " motivo={motivo}");
    }
    campos(&mut t);
    let _ = write!(t, " ms={} op={op}", a.desde.elapsed().as_millis());
    // o do app sozinho que deu certo é detalhe; o que não deu fica com os passos
    anotar(
        match (a.tipo, res) {
            (Tipo::App, "ok") => Tipo::App,
            (Tipo::App, _) => Tipo::Aviso,
            _ => Tipo::Feito,
        },
        &t,
    );
}

/// A última operação começada e não terminada, para dizer o que travou.
pub fn em_andamento() -> Valor {
    com(|e| e.andando.values().next_back().map(|a| a.nome.replace(' ', ","))).map_or(Valor::Fixo("-"), Valor::Limpo)
}

/// O momento de agora (tela, o que toca, contas), refeito de vez em quando: vai junto numa queda.
pub fn momento(campos: Campos<'_>) {
    let t = montar("momento", campos);
    com(|e| e.momento = t);
}

// ------------------------------------------------------------------ o tracing

/// A camada do `tracing` que enche a trilha.
pub struct Camada;

#[derive(Default)]
struct Visita {
    mensagem: String,
    resto: String,
}

impl Visit for Visita {
    fn record_debug(&mut self, campo: &Field, valor: &dyn std::fmt::Debug) {
        // de onde veio uma linha das bibliotecas que usam o `log`: só o arquivo diz algo
        if campo.name() == "log.file" {
            let f = format!("{valor:?}");
            let f = f.trim_matches('"').rsplit(['/', '\\']).next().unwrap_or_default();
            if f.ends_with(".rs") && f.is_ascii() {
                let _ = write!(self.resto, " em={f}");
            }
        }
        if campo.name().starts_with("log.") {
            return;
        }
        if campo.name() == "message" {
            self.mensagem = limpo::limpar_debug(valor);
        } else {
            let _ = write!(self.resto, " {}={}", campo.name(), limpo::campo(campo.name(), valor));
        }
    }
    fn record_i64(&mut self, campo: &Field, v: i64) {
        let _ = write!(self.resto, " {}={v}", campo.name());
    }
    fn record_u64(&mut self, campo: &Field, v: u64) {
        let nome = campo.name().strip_prefix("log.").unwrap_or(campo.name());
        let _ = write!(self.resto, " {nome}={v}");
    }
    fn record_f64(&mut self, campo: &Field, v: f64) {
        let _ = write!(self.resto, " {}={v:.2}", campo.name());
    }
    fn record_bool(&mut self, campo: &Field, v: bool) {
        let _ = write!(self.resto, " {}={}", campo.name(), if v { "sim" } else { "nao" });
    }
}

/// Uma linha do `tracing` já limpa: o que vai para a trilha e para o arquivo de log do dia.
pub fn limpa(ev: &tracing::Event<'_>) -> String {
    let mut c = Visita::default();
    ev.record(&mut c);
    format!("{}{}", c.mensagem, c.resto)
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Camada {
    fn on_event(&self, ev: &tracing::Event<'_>, _: Context<'_, S>) {
        let m = ev.metadata();
        let tipo = match *m.level() {
            _ if m.target() == PASSO => Tipo::Passo,
            tracing::Level::ERROR => Tipo::Erro,
            tracing::Level::WARN => Tipo::Aviso,
            _ => Tipo::App,
        };
        let t = limpa(ev);
        let t = if tipo == Tipo::Passo {
            t
        } else {
            format!("[{}] {t}", m.target().split("::").next().unwrap_or_default())
        };
        anotar(tipo, &com_a_op(t));
    }
}

/// O que a trilha escuta: o app em detalhe, as bibliotecas de fora só quando avisam de algo.
pub fn filtro() -> tracing_subscriber::filter::Targets {
    use tracing::level_filters::LevelFilter as F;
    const NOSSOS: [&str; 16] = [
        PASSO,
        "engine",
        "sync",
        "slsk_client",
        "slsk_net",
        "slsk_proto",
        "core_audio",
        "core_library",
        "core_meta",
        "core_model",
        "core_pipeline",
        "core_store",
        "audiophile_desktop",
        "feedback",
        "audiophile_nucleo",
        CELULAR,
    ];
    tracing_subscriber::filter::Targets::new()
        .with_default(F::WARN)
        .with_targets(NOSSOS.map(|t| (t, F::DEBUG)))
}

// ------------------------------------------------------------------ guardar

fn hora() -> String {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%d/%m %H:%M:%S%.3f")
        .to_string()
}

/// A forma de uma linha: sem os números e os códigos, que mudam a cada repetição.
fn forma(t: &str) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    let mut codigo = false;
    for p in t.split(' ') {
        let v = p.split_once('=').map_or(p, |(k, v)| {
            k.hash(&mut h);
            v
        });
        // um código (`faixa:7k2mxq`) conta só pelo tipo; vários seguidos, como um
        if let Some((tipo, c)) = v.split_once(':')
            && c.trim_end_matches([')', ',', '.', '"']).len() == 6
        {
            if !std::mem::replace(&mut codigo, true) {
                tipo.hash(&mut h);
            }
            continue;
        }
        codigo = false;
        if !v.bytes().any(|c| c.is_ascii_digit()) {
            v.hash(&mut h);
        }
    }
    h.finish()
}

/// Quantas linhas da mesma forma passam em quanto tempo; o resto vira uma conta. Os passos da pessoa passam todos.
fn folga(tipo: Tipo) -> Option<(u32, Duration)> {
    match tipo {
        Tipo::Passo | Tipo::Feito => None,
        Tipo::App => Some((12, Duration::from_secs(20))),
        Tipo::Aviso => Some((4, Duration::from_secs(120))),
        Tipo::Erro => Some((10, Duration::from_secs(60))),
    }
}

fn anotar(tipo: Tipo, texto: &str) {
    let h = hora();
    com(|e| {
        if let Some((n, tempo)) = folga(tipo) {
            let chave = forma(texto) ^ tipo as u64;
            let agora = Instant::now();
            let j = e.janelas.entry(chave).or_insert_with(|| Janela {
                desde: agora,
                vistas: 0,
                caladas: 0,
                exemplo: String::new(),
            });
            if agora.duration_since(j.desde) > tempo {
                let velha = std::mem::replace(
                    j,
                    Janela {
                        desde: agora,
                        vistas: 0,
                        caladas: 0,
                        exemplo: String::new(),
                    },
                );
                if velha.caladas > 0 {
                    e.por(tipo, &h, &conta(&velha));
                }
            }
            let j = e.janelas.get_mut(&chave).expect("posta acima");
            j.vistas += 1;
            if j.vistas > n {
                j.caladas += 1;
                if j.exemplo.is_empty() {
                    j.exemplo = texto.chars().take(160).collect();
                }
                return;
            }
        }
        e.por(tipo, &h, texto);
    });
}

fn conta(j: &Janela) -> String {
    format!(
        "repetiu vezes={} em_s={} como: {}",
        j.caladas,
        j.desde.elapsed().as_secs(),
        j.exemplo
    )
}

impl Estado {
    fn por(&mut self, tipo: Tipo, hora: &str, texto: &str) {
        self.n += 1;
        let mut l = String::with_capacity(texto.len() + 40);
        let _ = write!(l, "{hora} {} {}.{} ", tipo.nome(), sessao(), self.n);
        l.extend(
            texto
                .chars()
                .take(TAMANHO)
                .map(|c| if c.is_control() { ' ' } else { c }),
        );
        let importa = tipo != Tipo::App;
        let (fila, max) = if importa {
            (&mut self.passos, PASSOS)
        } else {
            (&mut self.detalhe, DETALHES)
        };
        if fila.len() >= max {
            fila.pop_front();
        }
        // sem pasta (testes, a CLI) nada vai ao disco
        if self.pasta.is_some() || self.pendentes.len() < DETALHES {
            self.pendentes.push((l.clone(), importa));
        }
        fila.push_back(Linha { n: self.n, texto: l });
    }

    /// As duas memórias juntas, na ordem.
    fn juntar(&self) -> String {
        let mut s = String::with_capacity(self.passos.iter().chain(&self.detalhe).map(|x| x.texto.len() + 1).sum());
        let (mut a, mut b) = (self.passos.iter().peekable(), self.detalhe.iter().peekable());
        loop {
            let l = match (a.peek(), b.peek()) {
                (Some(x), Some(y)) => {
                    if x.n < y.n {
                        a.next()
                    } else {
                        b.next()
                    }
                }
                (Some(_), None) => a.next(),
                (None, _) => b.next(),
            };
            let Some(l) = l else { return s };
            s.push_str(&l.texto);
            s.push('\n');
        }
    }
}

/// Fecha o que ficou calado ou parado: as repetições de uma janela que acabou e o que era contínuo.
fn fechar_grupos(tudo: bool) {
    let h = hora();
    com(|e| {
        let mut linhas = Vec::new();
        e.janelas.retain(|_, j| {
            let fica = !tudo && j.desde.elapsed() < Duration::from_secs(120);
            if !fica && j.caladas > 0 {
                linhas.push((Tipo::App, conta(j)));
            }
            fica
        });
        e.continuos.retain(|k, c| {
            let fica = !tudo && c.ultimo.elapsed() < Duration::from_millis(1500);
            if !fica && c.vezes > 1 {
                linhas.push((Tipo::Feito, fim_do_continuo(k, c)));
            }
            fica
        });
        for (t, l) in linhas {
            e.por(t, &h, &l);
        }
    });
}

/// A trilha desta sessão.
pub fn texto() -> String {
    com(|e| e.juntar())
}

// ------------------------------------------------------------------ disco

const ARQUIVOS: [(&str, u64); 2] = [("passos.txt", PASSOS_MAX), ("trilha.txt", DETALHES_MAX)];

fn arquivo_queda(pasta: &Path) -> PathBuf {
    pasta.join("queda.txt")
}

fn de_antes(p: &Path) -> PathBuf {
    p.with_extension("1.txt")
}

/// Uma gravação por vez.
static DISCO: Mutex<()> = Mutex::new(());

fn gravar() {
    let _uma = DISCO.trava();
    let Some((p, v)) = com(|e| {
        let p = e.pasta.clone()?;
        let v = std::mem::take(&mut e.pendentes);
        (!v.is_empty()).then_some((p, v))
    }) else {
        return;
    };
    acrescentar(&p, v);
}

fn acrescentar(p: &Path, linhas: impl IntoIterator<Item = (String, bool)>) {
    use std::io::Write as _;
    let v: Vec<_> = linhas.into_iter().collect();
    for (nome, max) in ARQUIVOS {
        let so_passos = nome == "passos.txt";
        let mut t = String::new();
        for (l, importa) in &v {
            if *importa || !so_passos {
                t.push_str(l);
                t.push('\n');
            }
        }
        if t.is_empty() {
            continue;
        }
        let a = p.join(nome);
        if std::fs::metadata(&a).is_ok_and(|m| m.len() > max) {
            let _ = std::fs::rename(&a, de_antes(&a));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&a) {
            let _ = f.write_all(t.as_bytes());
        }
    }
}

/// Uma linha deste formato (as de antes da 2.7 podiam ter nomes: não entram).
fn e_nossa(l: &str) -> bool {
    chave(l).is_some()
}

/// `(sessão, número)` de uma linha.
fn chave(l: &str) -> Option<&str> {
    l.split(' ').nth(3).filter(|k| limpo::rastro_ok(k))
}

fn ler(p: &Path) -> String {
    [de_antes(p), p.to_owned()]
        .iter()
        .filter_map(|x| std::fs::read(x).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect()
}

/// O registro para um relato, no máximo `max` bytes: primeiro os passos e os erros, até de dias atrás, e o detalhe
/// mais novo no que sobra. Tudo na ordem. `queda`: o registro de uma queda (no lugar do que há agora), que
/// termina no rastro dela, sempre inteiro.
pub fn para_relato(max: usize, queda: Option<&str>) -> String {
    fechar_grupos(false);
    gravar();
    if let Some(q) = queda {
        let corte = q
            .lines()
            .scan(0, |i, l| {
                let de = *i;
                *i += l.len() + 1;
                Some((de, l))
            })
            .find(|(_, l)| l.split(' ').nth(2) == Some("QUEDA"))
            .map_or(q.len(), |x| x.0.min(q.len()));
        let (antes, rastro) = q.split_at(corte);
        let rastro = &rastro[..rastro.floor_char_boundary(max / 3)];
        // de um formato antigo, ou montado por quem chama: fica como está, do fim
        if !antes.lines().any(e_nossa) {
            let de = antes.ceil_char_boundary(antes.len().saturating_sub(max - rastro.len()));
            return format!("{}{rastro}", &antes[de..]);
        }
        // os passos de antes desta queda, e nada do que veio depois dela
        let passos = com(|e| e.pasta.clone()).map_or_else(String::new, |p| {
            let _uma = DISCO.trava();
            ler(&p.join("passos.txt"))
        });
        let fim = antes
            .lines()
            .rev()
            .find_map(chave)
            .map(|k| k.split('.').next().unwrap_or(k));
        let ate = passos
            .lines()
            .take_while(|l| chave(l).is_none_or(|k| k.split('.').next() != Some(sessao())))
            .filter(|l| chave(l).and_then(|k| k.split('.').next()) != fim)
            .map(|l| format!("{l}\n"))
            .collect::<String>();
        return format!("{}{rastro}", escolher(&ate, antes, max - rastro.len()));
    }
    let Some(p) = com(|e| e.pasta.clone()) else {
        return escolher("", &texto(), max);
    };
    let (passos, tudo) = {
        let _uma = DISCO.trava();
        (ler(&p.join("passos.txt")), ler(&p.join("trilha.txt")))
    };
    escolher(&passos, &tudo, max)
}

/// Os erros, os avisos e o que não deu certo, juntos pelo que são: quantas vezes e quando foi a última.
pub fn resumo_dos_erros(trilha: &str, quantos: usize) -> Vec<String> {
    let mut v: Vec<(u64, usize, &str, &str, &str)> = Vec::new();
    for l in trilha.lines() {
        let mut p = l.splitn(5, ' ');
        let (Some(d), Some(h), Some(tipo), Some(_), Some(resto)) = (p.next(), p.next(), p.next(), p.next(), p.next())
        else {
            continue;
        };
        let ruim = matches!(tipo, "ERRO" | "AVISO" | "QUEDA")
            || (tipo == "FEITO"
                && resto.contains(" res=")
                && !resto.contains(" res=ok")
                && !resto.contains(" res=andando"));
        if !ruim {
            continue;
        }
        let f = forma(resto) ^ forma(tipo);
        let quando = &l[..d.len() + 1 + h.len().min(8)];
        match v.iter_mut().find(|x| x.0 == f) {
            Some(x) => *x = (f, x.1 + 1, quando, tipo, resto),
            None => v.push((f, 1, quando, tipo, resto)),
        }
    }
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    v.truncate(quantos);
    v.into_iter()
        .map(|(_, n, quando, tipo, r)| {
            let r: String = r.chars().take(200).collect();
            format!("{n}× {tipo} (última {quando}) {r}")
        })
        .collect()
}

/// `passos`: só o que importa, de muito tempo; `tudo`: também o detalhe, de pouco.
fn escolher(passos: &str, tudo: &str, max: usize) -> String {
    let importa = |l: &str| {
        matches!(
            l.split(' ').nth(2),
            Some("PASSO" | "FEITO" | "AVISO" | "ERRO" | "QUEDA")
        )
    };
    let tudo: Vec<&str> = tudo.lines().filter(|l| e_nossa(l)).collect();
    let recentes: std::collections::HashSet<&str> = tudo.iter().filter_map(|l| chave(l)).collect();
    // os passos que o arquivo do detalhe já não tem vêm antes de tudo
    let mut v: Vec<&str> = passos
        .lines()
        .filter(|l| chave(l).is_some_and(|k| !recentes.contains(k)))
        .collect();
    v.extend(&tudo);
    let mut fica = vec![false; v.len()];
    let mut gasto = 0;
    // até dois terços para os passos; o detalhe leva o resto, e o que ele não usar volta para os passos
    for (so_passos, teto) in [(true, max / 3 * 2), (false, max), (true, max)] {
        for i in (0..v.len()).rev() {
            if fica[i] || importa(v[i]) != so_passos {
                continue;
            }
            if gasto + v[i].len() + 1 > teto {
                break;
            }
            gasto += v[i].len() + 1;
            fica[i] = true;
        }
    }
    let mut s = String::with_capacity(gasto);
    for (l, _) in v.iter().zip(&fica).filter(|(_, f)| **f) {
        s.push_str(l);
        s.push('\n');
    }
    s
}

/// Os próximos relatos começam daqui (a pessoa trocou o código da instalação). O de antes fica guardado até o app
/// fechar, para o "Desfazer".
pub fn cortar() {
    gravar();
    let _uma = DISCO.trava();
    com(|e| {
        e.passos.clear();
        e.detalhe.clear();
        e.pendentes.clear();
        if let Some(p) = &e.pasta {
            for (nome, _) in ARQUIVOS {
                let a = p.join(nome);
                let _ = std::fs::write(a.with_extension("antes"), ler(&a));
                let _ = std::fs::remove_file(de_antes(&a));
                let _ = std::fs::remove_file(&a);
            }
        }
    });
}

/// Desfaz o [`cortar`].
pub fn descortar() {
    gravar();
    let _uma = DISCO.trava();
    let Some(p) = com(|e| e.pasta.clone()) else { return };
    for (nome, _) in ARQUIVOS {
        let a = p.join(nome);
        let antes = a.with_extension("antes");
        if let Ok(mut t) = std::fs::read_to_string(&antes) {
            t.push_str(&ler(&a));
            let _ = std::fs::write(&a, t);
            let _ = std::fs::remove_file(antes);
        }
    }
}

/// Passa a gravar a trilha nesta pasta e devolve a queda da sessão anterior, se houve uma: a trilha e o rastro.
/// Só uma falha do app conta: desligar o PC ou encerrar pelo Gerenciador de Tarefas não deixa rastro.
pub fn ligar(pasta: &Path) -> Option<String> {
    let queda = comecar(pasta);
    static UMA: std::sync::Once = std::sync::Once::new();
    UMA.call_once(|| {
        let antes = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            let t = std::thread::current();
            registrar_queda(&format!(
                "{}\nna linha {}\n{}",
                limpo::erro(i),
                t.name().unwrap_or("?"),
                pilha()
            ));
            antes(i);
        }));
        #[cfg(windows)]
        nativa::ligar();
    });
    queda
}

/// A pilha de agora: a do Rust, e no Windows também as posições dentro do programa (o executável publicado não leva
/// os nomes; com o `.pdb` da mesma versão elas viram arquivo e linha).
fn pilha() -> String {
    let mut s = String::new();
    #[cfg(windows)]
    {
        s.push_str("posições:");
        for x in nativa::posicoes() {
            let _ = write!(s, " {x}");
        }
        s.push('\n');
    }
    let _ = write!(s, "{}", std::backtrace::Backtrace::force_capture());
    s
}

/// Como [`ligar`], para o celular: devolve também o fim da trilha da sessão anterior (o Android conta depois se ela
/// acabou num travamento). Um pânico do núcleo não derruba o app lá (vira um erro no Kotlin), então só é anotado; a
/// queda quem registra é o Kotlin.
pub fn ligar_no_celular(pasta: &Path) -> (Option<String>, String) {
    let anterior = ler(&pasta.join("trilha.txt"));
    let anterior = anterior
        .lines()
        .filter(|l| e_nossa(l))
        .map(|l| format!("{l}\n"))
        .collect::<String>();
    let corte = anterior.len().saturating_sub(300 * 1024);
    let corte = anterior.ceil_char_boundary(corte);
    let anterior = anterior[corte..].to_owned();
    let queda = comecar(pasta);
    static UMA: std::sync::Once = std::sync::Once::new();
    UMA.call_once(|| {
        let antes = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            registrar(
                Tipo::Erro,
                "nucleo.panico",
                &[
                    ("o_que", Valor::de_fora(i)),
                    ("pilha", Valor::Limpo(pilha().replace('\n', " "))),
                ],
            );
            antes(i);
        }));
    });
    (queda, anterior)
}

fn comecar(pasta: &Path) -> Option<String> {
    let _ = std::fs::create_dir_all(pasta);
    codigo::ligar(pasta);
    let q = arquivo_queda(pasta);
    let queda = std::fs::read(&q).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    let _ = std::fs::remove_file(&q);
    for (nome, _) in ARQUIVOS {
        let a = pasta.join(nome);
        let _ = std::fs::remove_file(a.with_extension("antes"));
        // o formato de antes da 2.7 podia ter nomes: não fica
        if std::fs::read(&a).is_ok_and(|b| String::from_utf8_lossy(&b).lines().next().is_some_and(|l| !e_nossa(l))) {
            let _ = std::fs::remove_file(&a);
        }
    }
    com(|e| e.pasta = Some(pasta.to_owned()));
    static UMA: std::sync::Once = std::sync::Once::new();
    UMA.call_once(|| {
        let _ = std::thread::Builder::new().name("trilha".into()).spawn(|| {
            crate::molde::preparar();
            loop {
                std::thread::sleep(Duration::from_secs(3));
                fechar_grupos(false);
                gravar();
            }
        });
    });
    queda.filter(|q| !q.trim().is_empty())
}

/// Falhas que não passam pelo pânico do Rust (acesso inválido num driver de vídeo ou de som).
#[cfg(windows)]
mod nativa {
    #[repr(C)]
    struct Registro {
        codigo: u32,
        marcas: u32,
        anterior: *const Registro,
        endereco: usize,
    }
    #[repr(C)]
    struct Ponteiros {
        registro: *const Registro,
        contexto: *const core::ffi::c_void,
    }
    type Filtro = unsafe extern "system" fn(*const Ponteiros) -> i32;

    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(f: Option<Filtro>) -> Option<Filtro>;
        fn RtlCaptureStackBackTrace(pular: u32, n: u32, quadros: *mut usize, resumo: *mut u32) -> u16;
        fn GetModuleHandleExW(marcas: u32, endereco: *const u8, modulo: *mut usize) -> i32;
        fn GetModuleFileNameW(modulo: usize, nome: *mut u16, n: u32) -> u32;
    }

    /// `programa.exe+0x1a2b`: o módulo (só o nome do arquivo) e a posição nele.
    fn posicao(endereco: usize) -> String {
        let mut m = 0usize;
        let mut nome = [0u16; 512];
        // SAFETY: 4 = pelo endereço, 2 = sem segurar o módulo; o tamanho do vetor vai junto
        let n = unsafe {
            if GetModuleHandleExW(4 | 2, endereco as *const u8, &mut m) == 0 {
                return format!("?+{endereco:#x}");
            }
            GetModuleFileNameW(m, nome.as_mut_ptr(), nome.len() as u32) as usize
        };
        let nome = String::from_utf16_lossy(&nome[..n.min(nome.len())]);
        let nome = nome.rsplit(['\\', '/']).next().unwrap_or("?");
        format!("{nome}+{:#x}", endereco - m)
    }

    pub fn posicoes() -> Vec<String> {
        let mut q = [0usize; 60];
        // SAFETY: o tamanho do vetor vai junto; o resumo é opcional
        let n = unsafe { RtlCaptureStackBackTrace(2, q.len() as u32, q.as_mut_ptr(), std::ptr::null_mut()) };
        q[..usize::from(n)].iter().map(|x| posicao(*x)).collect()
    }

    unsafe extern "system" fn ao_cair(p: *const Ponteiros) -> i32 {
        // SAFETY: o Windows entrega ponteiros válidos durante a chamada (conferidos contra nulo)
        let (codigo, endereco) = unsafe {
            p.as_ref()
                .and_then(|p| p.registro.as_ref())
                .map_or((0, 0), |r| (r.codigo, r.endereco))
        };
        super::registrar_queda(&format!(
            "exceção do Windows {codigo:#010x} em {}\nposições: {}",
            posicao(endereco),
            posicoes().join(" ")
        ));
        // 0: segue o caminho de sempre (o relatório de erros do Windows)
        0
    }

    pub fn ligar() {
        // SAFETY: a função vive o programa inteiro
        unsafe { SetUnhandledExceptionFilter(Some(ao_cair)) };
    }
}

/// Grava o rastro da falha com a trilha, o momento e o que estava em andamento. Se o app sobreviver (a falha foi numa
/// linha à parte), [`encerrar`] tira.
pub fn registrar_queda(rastro: &str) {
    // a falha pode vir de quem segura a trava: aí não dá para saber a pasta, e esperar travaria a saída
    let mut e = match estado().try_lock() {
        Ok(e) => e,
        // trava-direta: aqui não se registra nada (é a própria queda)
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        // trava-direta: idem
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let Some(p) = e.pasta.as_deref().map(arquivo_queda) else {
        return;
    };
    if e.quedas == 0 {
        let h = hora();
        let mut t = e.juntar();
        let mut n = e.n;
        let mut mais = |l: String| {
            n += 1;
            let _ = writeln!(t, "{h} app {}.{n} {l}", sessao());
        };
        if !e.momento.is_empty() {
            mais(format!("na queda: {}", e.momento));
        }
        for a in e.andando.values().rev().take(20) {
            mais(format!(
                "em andamento ha_ms={}: {}",
                a.desde.elapsed().as_millis(),
                a.nome
            ));
        }
        // o motivo de um pânico vem na segunda linha: junto com a primeira, aparece também nos passos
        let queda = format!("{h} QUEDA {}.{} {}", sessao(), n + 1, rastro.replacen('\n', " ", 1));
        let _ = std::fs::write(p, format!("{t}{queda}\n"));
        // e no registro de sempre, com o que ainda estava na memória: outro relato, dias depois, também conta esta
        let v = std::mem::take(&mut e.pendentes);
        if let Some(p) = e.pasta.clone() {
            let uma = queda.lines().next().unwrap_or_default().to_owned();
            acrescentar(&p, v.into_iter().chain([(uma, true)]));
        }
    } else if e.quedas < 20 {
        // uma falha puxa outra (o pânico dentro de uma função do Windows derruba o app com um segundo): a
        // primeira é a causa e nunca é coberta; das seguintes vai só o começo
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(p) {
            let curto: Vec<&str> = rastro.lines().take(3).collect();
            let _ = writeln!(f, "{} QUEDA {}.0 {}", hora(), sessao(), curto.join(" "));
        }
    }
    e.quedas += 1;
}

/// Conta agora as linhas caladas até aqui e recomeça a contagem. A bancada chama entre um caso e outro: o que se repetiu
/// num não pode aparecer no seguinte.
pub fn fechar_repetidas() {
    fechar_grupos(true);
}

/// Grava já o que está em memória (o celular pode ser encerrado a qualquer momento).
pub fn gravar_ja() {
    fechar_grupos(true);
    gravar();
}

/// O app fechou pela vontade da pessoa: não houve queda.
pub fn encerrar() {
    passo("app.fechou", &[]);
    fechar_grupos(true);
    gravar();
    if let Some(p) = com(|e| {
        e.quedas = 0;
        e.pasta.clone()
    }) {
        let _ = std::fs::remove_file(arquivo_queda(&p));
    }
}

/// O caminho até o problema numa linha, para ler de relance: os últimos passos, o que não deu certo, e erros e avisos
/// no meio (os iguais, uma vez só).
pub fn linha_do_tempo(trilha: &str, quantos: usize) -> String {
    let mut v: Vec<String> = Vec::new();
    let mut vistos: HashMap<u64, usize> = HashMap::new();
    for l in trilha.lines().rev().filter(|l| !l.starts_with("# ")) {
        // "dd/mm HH:MM:SS.mmm TIPO sessão.n texto"; o número não existia até a 2.6
        let mut p = l.splitn(4, ' ');
        let (Some(_), Some(h), Some(tipo), Some(resto)) = (p.next(), p.next(), p.next(), p.next()) else {
            continue;
        };
        let resto = match resto.split_once(' ') {
            Some((k, r)) if limpo::rastro_ok(k) => r,
            _ => resto,
        };
        let deu_certo = resto.contains(" res=ok") || resto.contains(" res=andando") || !resto.contains(" res=");
        if !matches!(tipo, "PASSO" | "ERRO" | "AVISO" | "QUEDA" | "FEITO") || (tipo == "FEITO" && deu_certo) {
            continue;
        }
        if matches!(tipo, "ERRO" | "AVISO") {
            let n = vistos.entry(forma(resto)).or_default();
            *n += 1;
            // o passo é o que interessa aqui: um aviso que se repete não o empurra para fora
            if *n > 1 {
                continue;
            }
        }
        let h = h.split('.').next().unwrap_or(h);
        let curto: String = resto.chars().take(120).collect();
        v.push(match tipo {
            "PASSO" => format!("{h} {curto}"),
            "FEITO" => format!("{h} → {curto}"),
            _ => format!("{h} {tipo} {curto}"),
        });
        if v.len() >= quantos {
            break;
        }
    }
    v.reverse();
    v.join(" › ")
}

/// `arquivo.rs:linha` de quem chamou.
pub fn onde(l: &'static std::panic::Location<'static>) -> Valor {
    let mut p = l.file().rsplit(['/', '\\']);
    let (arquivo, pasta) = (p.next().unwrap_or("?"), p.next().unwrap_or(""));
    // "mod.rs" sozinho não diz qual
    Valor::Limpo(if matches!(arquivo, "mod.rs" | "lib.rs" | "desenho.rs") {
        format!("{pasta}/{arquivo}:{}", l.line())
    } else {
        format!("{arquivo}:{}", l.line())
    })
}

/// O código de algo daqui; atalho de [`codigo::de`].
pub fn cod(tipo: &'static str, valor: &str) -> Cod {
    codigo::de(tipo, valor)
}

/// Os testes que mexem na trilha do processo, um por vez.
#[cfg(test)]
pub(crate) static UM: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    enum A {
        Slsk(B),
        Ir(B),
        Tocar { ids: Vec<u8>, aleatorio: bool },
        Nome(String),
    }
    #[derive(Debug)]
    #[allow(dead_code)]
    enum B {
        Buscar(String),
        Config,
    }

    #[test]
    fn a_acao_diz_o_nome_e_os_valores_sem_texto_de_fora() {
        for (a, n) in [
            (A::Slsk(B::Buscar("segredo".into())), "Slsk Buscar"),
            (A::Ir(B::Config), "Ir Config"),
            (
                A::Tocar {
                    ids: vec![1, 2],
                    aleatorio: true,
                },
                "Tocar",
            ),
            (A::Nome("Segredo".into()), "Nome"),
        ] {
            assert_eq!(nome_da_acao(&a), n);
        }
        if cfg!(any(windows, target_os = "linux")) {
            let (_, v) = acao(&A::Tocar {
                ids: vec![1, 2],
                aleatorio: true,
            });
            assert!(v.contains("[1,2]") && v.contains("aleatorio:true"), "{v}");
        }
        let (n, v) = acao(&A::Slsk(B::Buscar("Elis Regina".into())));
        assert_eq!(n, "Slsk.Buscar");
        assert!(!v.contains("Elis") && !v.contains("Regina"), "{v}");
        let (_, v) = acao(&(0..100_000).collect::<Vec<i32>>());
        assert!(v.len() < 400 && v.ends_with('…'), "{v}");
    }

    #[test]
    fn linha_do_tempo_na_ordem() {
        let t = "18/12 10:02:11.001 PASSO abriu Soulseek\n18/12 10:02:12.000 app [slsk_client] detalhe\n\
                 18/12 10:02:40.000 AVISO [engine] sem resposta\nlixo\n18/12 10:02:41.000 PASSO Slsk Entrar\n";
        assert_eq!(
            linha_do_tempo(t, 10),
            "10:02:11 abriu Soulseek › 10:02:40 AVISO [engine] sem resposta › 10:02:41 Slsk Entrar"
        );
        assert_eq!(linha_do_tempo(t, 1), "10:02:41 Slsk Entrar");
        // o de agora: o resultado só aparece quando não foi "ok", e o aviso repetido uma vez
        let t = "18/12 10:02:11.001 PASSO ab12.1 faixa.tocar op=1\n18/12 10:02:11.002 FEITO ab12.2 faixa.tocar res=ok ms=1 op=1\n\
                 18/12 10:02:12.001 AVISO ab12.3 [sync] caiu 1\n18/12 10:02:13.001 AVISO ab12.4 [sync] caiu 2\n\
                 18/12 10:02:14.001 FEITO ab12.5 pedido.enviar res=falhou op=2\n";
        assert_eq!(
            linha_do_tempo(t, 10),
            "10:02:11 faixa.tocar op=1 › 10:02:13 AVISO [sync] caiu 2 › 10:02:14 → pedido.enviar res=falhou op=2"
        );
    }

    #[test]
    fn os_passos_antigos_ganham_do_detalhe_novo() {
        let mut passos = String::new();
        let mut tudo = String::new();
        for i in 0..200 {
            passos += &format!("01/12 10:00:00.000 PASSO ab12.{i} tela\n");
        }
        for i in 200..3000 {
            let l = format!(
                "02/12 10:00:00.000 {} ab12.{i} x\n",
                if i % 100 == 0 { "ERRO" } else { "app" }
            );
            tudo += &l;
            if i % 100 == 0 {
                passos += &l;
            }
        }
        let s = escolher(&passos, &tudo, 20_000);
        assert!(s.len() <= 20_000 && s.len() > 19_000, "{}", s.len());
        assert_eq!(s.matches("PASSO").count(), 200);
        assert_eq!(s.matches("ERRO").count(), 28);
        assert!(s.lines().last().unwrap().contains("ab12.2999") && s.contains(" app "));
        // pouco espaço: só passos e erros, os mais novos
        let s = escolher(&passos, &tudo, 1200);
        assert!(s.contains("ERRO") && s.len() <= 1200);
    }

    /// A trilha é uma só no processo: tudo o que mexe nela fica neste teste.
    #[test]
    fn guarda_o_fim_e_conta_a_queda() {
        let _so_este = UM.trava();
        use tracing_subscriber::Layer as _;
        use tracing_subscriber::prelude::*;
        let d = std::env::temp_dir().join(format!("trilha_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // o arquivo do formato antigo podia ter nomes: some
        std::fs::write(d.join("trilha.txt"), "18/12 10:02:11.001 app [x] Elis Regina\n").unwrap();
        assert_eq!(ligar(&d), None);
        assert!(!d.join("trilha.txt").exists());
        let nome = String::from("Ruído Particular");
        let sub = tracing_subscriber::registry().with(Camada.with_filter(filtro()));
        tracing::subscriber::with_default(sub, || {
            passo("primeiro.passo", &[]);
            for i in 0..3000 {
                tracing::debug!(target: "engine", numero = i, faixa = %nome, "detalhe {nome}");
            }
            tracing::info!(target: "iroh", "conversa de fora");
            for _ in 0..500 {
                tracing::warn!(target: "iroh", "aviso de fora");
            }
            passo("abriu.soulseek", &[("alvo", cod("faixa", &nome).into())]);
        });
        for i in 0..50 {
            continuo("volume.mudar", "", &[("para", i.into())]);
        }
        let op = comecar_acao("pedido.enviar", &[]);
        {
            let _d = Dentro::de(Some(op));
            marcar("falhou", Valor::de_fora(String::from("Ruído Particular")));
            evento("rede.chamada", &[("ms", 12.into())]);
        }
        terminar(op, "", &[]);
        gravar_ja();
        let t = texto();
        assert!(!t.contains("Ruído") && !t.contains("Particular"), "{t}");
        assert!(t.contains("primeiro.passo") && !t.contains("conversa de fora"));
        assert_eq!(t.matches("aviso de fora").count(), 5, "quatro e a conta: {t}");
        assert!(
            t.contains("repetiu vezes=496") && t.contains("repetiu vezes=2988"),
            "{t}"
        );
        assert!(t.contains("volume.mudar para=49 vezes=50"), "{t}");
        assert!(t.contains(&format!("rede.chamada ms=12 op={op}")), "{t}");
        assert!(t.contains("pedido.enviar res=falhou motivo=texto:"), "{t}");
        assert_eq!(para_relato(1 << 20, None), t, "o disco tem o mesmo que a memória");

        comecar_acao("album.abrir", &[]);
        momento(&[("tela", "albuns".into())]);
        registrar_queda("índice fora do vetor");
        registrar_queda("panic in a function that cannot unwind");
        let q = ligar(&d).expect("a queda da sessão anterior");
        assert!(q.contains("abriu.soulseek") && q.contains("índice fora do vetor"));
        assert!(
            q.contains("na queda: momento tela=albuns") && q.contains("album.abrir"),
            "{q}"
        );
        assert!(q.contains("panic in a function"), "a causa e a consequência");
        let r = para_relato(1 << 20, Some(&q));
        assert!(r.contains("abriu.soulseek") && r.ends_with("unwind\n"), "{r}");
        assert!(
            resumo_dos_erros(&r, 9)
                .iter()
                .any(|l| l.contains("QUEDA") && l.contains("índice fora"))
        );
        assert!(
            resumo_dos_erros(&r, 9)
                .iter()
                .any(|l| l.contains("pedido.enviar res=falhou"))
        );
        assert_eq!(ligar(&d), None, "contada uma vez");
        encerrar();
        registrar_queda("numa linha à parte");
        encerrar();
        assert_eq!(ligar(&d), None, "fechou direito: não é queda");
        let (queda, anterior) = ligar_no_celular(&d);
        assert!(queda.is_none() && anterior.contains("abriu.soulseek"));

        cortar();
        passo("depois.do.corte", &[]);
        let r = para_relato(1 << 20, None);
        assert!(r.contains("depois.do.corte") && !r.contains("abriu.soulseek"), "{r}");
        descortar();
        let r = para_relato(1 << 20, None);
        assert!(r.contains("depois.do.corte") && r.contains("abriu.soulseek"), "{r}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_operacao_vai_com_a_tarefa_para_outra_linha() {
        let d = Dentro::de(Some(77));
        let f = na_op(async { op() });
        drop(d);
        let mut f = Box::pin(f);
        let r = std::thread::spawn(move || {
            let w = std::task::Waker::noop();
            f.as_mut().poll(&mut std::task::Context::from_waker(w))
        })
        .join()
        .unwrap();
        assert_eq!(r, std::task::Poll::Ready(Some(77)));
        assert_eq!(op(), None);
    }
}
