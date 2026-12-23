//! O proxy local do celular (R11.3): o player pede `http://127.0.0.1:<porta>/<senha>/<faixa>?q=<qualidade>` como
//! um arquivo comum da internet, com intervalos de bytes, e aqui cada pedido vira um `ouvir` pelo canal do PC.
//!
//! - Atende só em 127.0.0.1, e só a quem sabe a senha (nova a cada sessão): outro app do celular não ouve nem
//!   gasta a rede por aqui.
//! - Se o canal cai no meio (Wi-Fi → 4G), reconecta e continua do byte em que parou. O player só fica sabendo se
//!   passar de [`INSISTIR`].
//! - A velocidade é medida no próprio fluxo, só enquanto o player ainda está pedindo mais.

use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use iroh::endpoint::RecvStream;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::celular::Celular;
use crate::protocolo::{ErroRemoto, Operacao, Qualidade, codigos};

/// Por quanto tempo uma faixa interrompida tenta voltar antes de o player receber o erro.
pub const INSISTIR: Duration = Duration::from_secs(45);
/// Sem um byte por este tempo, o fluxo é refeito (o prazo das baixadas, de 60 s, é longo demais para música).
const SEM_BYTES: Duration = Duration::from_secs(8);
const CABECALHO_MAX: usize = 8 * 1024;
/// No relay público, nunca mais que isto (R11 3.8).
pub const TETO_DO_RELAY: Qualidade = Qualidade::Opus96;
/// O caminho caiu para o relay com uma faixa mais pesada que o teto no meio: espera a volta do direto por este tempo,
/// sem gastar o relay, e então larga o pedido. O player tem música guardada e reabre a faixa numa qualidade que cabe.
const ESPERA_DO_DIRETO: Duration = Duration::from_secs(5);
/// O caminho melhor tem de durar isto para valer refazer o que já estava preparado.
const FIRME: Duration = Duration::from_secs(8);
/// E uma troca só por este tempo: um caminho que oscila não pode ficar reabrindo as faixas.
const ENTRE_TROCAS: Duration = Duration::from_secs(60);

/// Os números da sessão, para a escolha da qualidade e o diagnóstico.
#[derive(Debug, Default)]
struct Medidas {
    /// kbit/s, suavizada; 0: ainda não se sabe.
    velocidade: AtomicU32,
    /// Por qual caminho ela foi medida ([`posto`]): a do relay nada diz do direto.
    velocidade_por: AtomicU8,
    bytes_relay: AtomicU64,
    bytes_diretos: AtomicU64,
    retomadas: AtomicU32,
    falhas: AtomicU32,
    /// Do pedido do player ao primeiro byte, na última faixa que começou do zero.
    ultimo_inicio_ms: AtomicU32,
}

/// Uma foto das [`Medidas`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numeros {
    pub velocidade_kbps: u32,
    pub bytes_relay: u64,
    pub bytes_diretos: u64,
    pub retomadas: u32,
    pub falhas: u32,
    pub ultimo_inicio_ms: u32,
}

struct Dentro {
    cel: Arc<Celular>,
    senha: String,
    m: Medidas,
    insistir: Duration,
}

/// O proxy ligado. Ao sair de escopo, para de atender.
pub struct Proxy {
    porta: u16,
    d: Arc<Dentro>,
    tarefa: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // sem a senha
        f.debug_struct("Proxy")
            .field("porta", &self.porta)
            .finish_non_exhaustive()
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

impl Proxy {
    pub async fn iniciar(cel: Arc<Celular>) -> std::io::Result<Self> {
        Self::iniciar_com(cel, INSISTIR).await
    }

    /// Com outro prazo para insistir (testes).
    pub async fn iniciar_com(cel: Arc<Celular>, insistir: Duration) -> std::io::Result<Self> {
        let l = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let porta = l.local_addr()?.port();
        let senha: String = iroh::SecretKey::generate().to_bytes()[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let d = Arc::new(Dentro {
            cel,
            senha,
            m: Medidas::default(),
            insistir,
        });
        let d2 = d.clone();
        let tarefa = tokio::spawn(async move {
            // os pedidos em andamento param junto com o proxy
            let mut filhos = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    r = l.accept() => match r {
                        Ok((s, _)) => { filhos.spawn(atender(d2.clone(), s)); }
                        Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                    },
                    _ = filhos.join_next(), if !filhos.is_empty() => {}
                }
            }
        });
        Ok(Self { porta, d, tarefa })
    }

    /// O começo dos endereços: `<base>/<faixa>?q=<qualidade>`.
    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}/{}", self.porta, self.d.senha)
    }

    pub fn numeros(&self) -> Numeros {
        let m = &self.d.m;
        Numeros {
            velocidade_kbps: m.velocidade.load(Relaxed),
            bytes_relay: m.bytes_relay.load(Relaxed),
            bytes_diretos: m.bytes_diretos.load(Relaxed),
            retomadas: m.retomadas.load(Relaxed),
            falhas: m.falhas.load(Relaxed),
            ultimo_inicio_ms: m.ultimo_inicio_ms.load(Relaxed),
        }
    }

    /// A velocidade medida neste caminho; 0: ainda não se sabe.
    pub fn velocidade_por(&self, lugar: &str) -> u32 {
        let m = &self.d.m;
        if m.velocidade_por.load(Relaxed) == posto(lugar) {
            m.velocidade.load(Relaxed)
        } else {
            0
        }
    }

    /// A rede mudou: a velocidade medida na outra não vale mais.
    pub fn esquecer_velocidade(&self) {
        self.d.m.velocidade.store(0, Relaxed);
    }
}

/// Um pedido HTTP, só com o que interessa.
#[derive(Debug, PartialEq, Eq)]
struct Pedido {
    so_cabecalho: bool,
    senha: String,
    faixa: String,
    qualidade: Qualidade,
    de: u64,
    /// Inclusive.
    ate: Option<u64>,
    intervalo: bool,
}

/// Lê o cabeçalho. `Err`: o código HTTP do erro.
fn interpretar(cab: &str) -> Result<Pedido, u16> {
    let mut linhas = cab.split("\r\n");
    let mut p = linhas.next().unwrap_or("").split(' ');
    let so_cabecalho = match p.next() {
        Some("GET") => false,
        Some("HEAD") => true,
        _ => return Err(405),
    };
    let alvo = p.next().ok_or(400u16)?;
    let (caminho, consulta) = alvo.split_once('?').unwrap_or((alvo, ""));
    let mut partes = caminho.trim_start_matches('/').split('/');
    let (senha, faixa) = (partes.next().unwrap_or(""), partes.next().unwrap_or(""));
    if partes.next().is_some() {
        return Err(404);
    }
    // só IDs do catálogo: nada que pareça um caminho chega ao PC
    if faixa.is_empty() || faixa.len() > 64 || !faixa.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(404);
    }
    let mut qualidade = Qualidade::default();
    for par in consulta.split('&') {
        if let Some(q) = par.strip_prefix("q=") {
            qualidade = Qualidade::de(q).ok_or(400u16)?;
        }
    }
    let (mut de, mut ate, mut intervalo) = (0, None, false);
    for l in linhas {
        let Some((nome, valor)) = l.split_once(':') else {
            continue;
        };
        if nome.eq_ignore_ascii_case("range") {
            // o player só pede "bytes=a-" e "bytes=a-b"
            let v = valor.trim().strip_prefix("bytes=").ok_or(416u16)?;
            let (a, b) = v.split_once('-').ok_or(416u16)?;
            de = a.parse().map_err(|_| 416u16)?;
            ate = match b {
                "" => None,
                b => Some(b.parse::<u64>().map_err(|_| 416u16)?),
            };
            if ate.is_some_and(|b| b < de) {
                return Err(416);
            }
            intervalo = true;
        }
    }
    Ok(Pedido {
        so_cabecalho,
        senha: senha.to_owned(),
        faixa: faixa.to_owned(),
        qualidade,
        de,
        ate,
        intervalo,
    })
}

fn motivo(codigo: u16) -> &'static str {
    match codigo {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        416 => "Range Not Satisfiable",
        _ => "Service Unavailable",
    }
}

/// O código HTTP de um erro do canal.
fn http_de(e: &ErroRemoto) -> u16 {
    match e.codigo.as_str() {
        codigos::NAO_ACHADO => 404,
        codigos::PEDIDO_INVALIDO => 416,
        codigos::CONFLITO => 409,
        codigos::PROIBIDO | codigos::REVOGADO | codigos::DESCONHECIDO | codigos::NAO_APROVADO => 403,
        _ => 503,
    }
}

async fn recusar(s: &mut TcpStream, codigo: u16) {
    let r = format!(
        "HTTP/1.1 {codigo} {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        motivo(codigo)
    );
    let _ = s.write_all(r.as_bytes()).await;
}

async fn ler_cabecalho(s: &mut TcpStream) -> Option<String> {
    let mut b = Vec::with_capacity(1024);
    let mut buf = [0u8; 1024];
    loop {
        let n = s.read(&mut buf).await.ok()?;
        if n == 0 {
            return None;
        }
        b.extend_from_slice(&buf[..n]);
        if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") {
            b.truncate(i);
            return String::from_utf8(b).ok();
        }
        if b.len() > CABECALHO_MAX {
            return None;
        }
    }
}

/// Compara sem parar na primeira diferença (o tempo não conta quantas letras acertaram).
fn mesma_senha(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |r, (x, y)| r | (x ^ y)) == 0
}

/// A faixa aberta no canal.
struct Aberta {
    fluxo: RecvStream,
    tamanho: Option<u64>,
    tipo: String,
    rev: String,
}

async fn abrir(d: &Dentro, p: &Pedido, desde: u64, rev: &str) -> Result<Aberta, ErroRemoto> {
    let op = Operacao::Ouvir {
        faixa: p.faixa.clone(),
        qualidade: p.qualidade,
        desde,
        rev: rev.to_owned(),
    };
    let (v, fluxo) = d.cel.cliente().abrir_fluxo(op).await?;
    let texto = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    // vai no cabeçalho HTTP: nada de quebra de linha vinda de fora
    let tipo: String = texto("tipo").chars().filter(|c| !c.is_control()).collect();
    Ok(Aberta {
        tamanho: v.get("tamanho").and_then(Value::as_u64),
        tipo,
        rev: texto("rev"),
        fluxo,
    })
}

/// Abre insistindo enquanto o PC não responder, até `prazo`.
async fn abrir_insistindo(d: &Dentro, p: &Pedido, desde: u64, rev: &str, prazo: Instant) -> Result<Aberta, ErroRemoto> {
    let mut espera = Duration::from_millis(200);
    loop {
        match abrir(d, p, desde, rev).await {
            Ok(a) => return Ok(a),
            Err(e) if e.repetir && Instant::now() + espera < prazo => {
                tokio::time::sleep(espera).await;
                espera = (espera * 2).min(Duration::from_secs(3));
            }
            Err(e) => return Err(e),
        }
    }
}

async fn atender(d: Arc<Dentro>, mut s: TcpStream) {
    let _ = s.set_nodelay(true);
    let Ok(Some(cab)) = tokio::time::timeout(Duration::from_secs(10), ler_cabecalho(&mut s)).await else {
        return;
    };
    let p = match interpretar(&cab) {
        Ok(p) if mesma_senha(&p.senha, &d.senha) => p,
        Ok(_) => return recusar(&mut s, 403).await,
        Err(c) => return recusar(&mut s, c).await,
    };
    let t0 = Instant::now();
    // o player desistiu (pulou a faixa) enquanto o canal reconectava: para já
    let a = {
        let mut um = [0u8; 1];
        tokio::select! {
            r = abrir_insistindo(&d, &p, p.de, "", t0 + d.insistir) => r,
            _ = s.peek(&mut um) => return,
        }
    };
    let a = match a {
        Ok(a) => a,
        Err(e) => {
            d.m.falhas.fetch_add(1, Relaxed);
            tracing::info!("ouvir {}: {e}", p.faixa);
            return recusar(&mut s, http_de(&e)).await;
        }
    };
    let fim = match (a.tamanho, p.ate) {
        (Some(t), Some(b)) => Some((b + 1).min(t)),
        (Some(t), None) => Some(t),
        (None, Some(b)) => Some(b + 1),
        (None, None) => None,
    };
    if a.tamanho.is_some_and(|t| p.de >= t && p.de > 0) {
        return recusar(&mut s, 416).await;
    }
    let mut r = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nETag: \"{}\"\r\nConnection: close\r\n",
        if p.intervalo { 206 } else { 200 },
        motivo(if p.intervalo { 206 } else { 200 }),
        a.tipo,
        a.rev,
    );
    // sem o tamanho (ainda convertendo), em pedaços: o fim de verdade se distingue de uma queda
    let em_pedacos = a.tamanho.is_none();
    if let (Some(t), Some(f)) = (a.tamanho, fim) {
        r.push_str(&format!("Accept-Ranges: bytes\r\nContent-Length: {}\r\n", f - p.de));
        if p.intervalo {
            r.push_str(&format!(
                "Content-Range: bytes {}-{}/{t}\r\n",
                p.de,
                f.saturating_sub(1)
            ));
        }
    } else {
        r.push_str("Transfer-Encoding: chunked\r\n");
    }
    r.push_str("\r\n");
    if s.write_all(r.as_bytes()).await.is_err() || p.so_cabecalho {
        return;
    }
    if p.de == 0 {
        d.m.ultimo_inicio_ms.store(t0.elapsed().as_millis() as u32, Relaxed);
    }
    copiar(&d, &p, &mut s, a, fim, em_pedacos).await;
}

/// Mede a velocidade enquanto o player aceita tudo na hora; quando ele enche, o canal passa a esperar por ele.
struct Medidor {
    t0: Instant,
    bytes: u64,
    vale: bool,
}

impl Medidor {
    fn novo() -> Self {
        Self {
            t0: Instant::now(),
            bytes: 0,
            vale: true,
        }
    }

    fn somar(&mut self, n: usize, escrita: Duration, lugar: &str, m: &Medidas) {
        if !self.vale {
            return;
        }
        self.bytes += n as u64;
        if escrita > Duration::from_millis(60) {
            self.vale = false;
        }
        let t = self.t0.elapsed().as_secs_f64();
        if self.bytes >= 96 * 1024 && t > 0.05 || (t > 4.0 && self.bytes > 0) {
            let kbps = (self.bytes as f64 * 8.0 / 1000.0 / t).min(1e6) as u32;
            let mesmo = m.velocidade_por.swap(posto(lugar), Relaxed) == posto(lugar);
            let antes = if mesmo { m.velocidade.load(Relaxed) } else { 0 };
            let nova = if antes == 0 { kbps } else { (antes * 2 + kbps) / 3 };
            m.velocidade.store(nova.max(1), Relaxed);
            *self = Self::novo();
        }
    }
}

/// `false`: o caminho é o relay, esta qualidade é demais para ele, e o direto não voltou a tempo (ou o player desistiu).
async fn cabe_no_caminho(d: &Dentro, p: &Pedido, s: &TcpStream) -> bool {
    let demais = || p.qualidade < TETO_DO_RELAY && d.cel.cliente().lugar() == "relay";
    let t = Instant::now();
    let mut um = [0u8; 1];
    while demais() {
        if t.elapsed() >= ESPERA_DO_DIRETO {
            tracing::info!("ouvir {}: {} não vai pelo relay", p.faixa, p.qualidade.nome());
            return false;
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(200)) => {}
            _ = s.peek(&mut um) => return false,
        }
    }
    true
}

async fn copiar(d: &Dentro, p: &Pedido, s: &mut TcpStream, mut a: Aberta, fim: Option<u64>, em_pedacos: bool) {
    let mut em = p.de;
    let mut buf = vec![0u8; 32 * 1024];
    let mut med = Medidor::novo();
    let mut caiu: Option<Instant> = None;
    loop {
        if fim.is_some_and(|f| em >= f) {
            break;
        }
        if !cabe_no_caminho(d, p, s).await {
            let _ = a.fluxo.stop(0u32.into());
            return; // sem o resto: o player reabre, e a qualidade se decide de novo
        }
        let max = fim.map_or(buf.len(), |f| (f - em).min(buf.len() as u64) as usize);
        let lido = tokio::time::timeout(SEM_BYTES, a.fluxo.read(&mut buf[..max])).await;
        match lido {
            Ok(Ok(Some(n))) => {
                caiu = None;
                em += n as u64;
                let lugar = d.cel.cliente().lugar();
                let c = if lugar == "relay" {
                    &d.m.bytes_relay
                } else {
                    &d.m.bytes_diretos
                };
                c.fetch_add(n as u64, Relaxed);
                let t = Instant::now();
                let ok = if em_pedacos {
                    let cab = format!("{n:x}\r\n");
                    s.write_all(cab.as_bytes()).await.is_ok()
                        && s.write_all(&buf[..n]).await.is_ok()
                        && s.write_all(b"\r\n").await.is_ok()
                } else {
                    s.write_all(&buf[..n]).await.is_ok()
                };
                if !ok {
                    // o player fechou (trocou de faixa, buscou outra posição)
                    let _ = a.fluxo.stop(0u32.into());
                    return;
                }
                med.somar(n, t.elapsed(), lugar, &d.m);
                continue;
            }
            // o fim de verdade, quando não se sabia o tamanho
            Ok(Ok(None)) if fim.is_none() => break,
            _ => {}
        }
        // o canal caiu ou parou: continua do byte em que estava
        let desde = *caiu.get_or_insert_with(Instant::now);
        let _ = a.fluxo.stop(0u32.into());
        if desde.elapsed() >= d.insistir {
            d.m.falhas.fetch_add(1, Relaxed);
            return; // sem o resto: o player vê a queda
        }
        d.m.retomadas.fetch_add(1, Relaxed);
        let rev = a.rev.clone();
        let mut um = [0u8; 1];
        let nova = tokio::select! {
            r = abrir_insistindo(d, p, em, &rev, desde + d.insistir) => r,
            _ = s.peek(&mut um) => return,
        };
        match nova {
            Ok(n) => a = n,
            Err(e) => {
                d.m.falhas.fetch_add(1, Relaxed);
                tracing::info!("ouvir {}: não voltou do byte {em}: {e}", p.faixa);
                return;
            }
        }
        med = Medidor::novo();
    }
    if em_pedacos {
        let _ = s.write_all(b"0\r\n\r\n").await;
    }
    let _ = s.flush().await;
    let _ = s.shutdown().await;
}

/// O que a pessoa escolheu, para [`escolher_qualidade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferencia {
    /// Na rede de casa.
    pub em_casa: Qualidade,
    /// O máximo pela internet (direto).
    pub fora: Qualidade,
    /// "Economia de dados" ligada e o celular nos dados móveis.
    pub economizar: bool,
}

impl Default for Preferencia {
    fn default() -> Self {
        Self {
            em_casa: Qualidade::Original,
            fora: Qualidade::Opus160,
            economizar: false,
        }
    }
}

/// A qualidade de uma faixa que vai começar. `lugar`: "local", "direto" ou "relay"; `kbps`: a velocidade medida (0:
/// não se sabe); `pausas`: quantas vezes o som parou para carregar há pouco (cada uma desce um nível).
pub fn escolher_qualidade(lugar: &str, kbps: u32, pausas: u32, p: &Preferencia) -> Qualidade {
    if p.economizar {
        return Qualidade::Opus64;
    }
    let mut q = match lugar {
        "local" => p.em_casa,
        "direto" => p.fora,
        // no relay público, nunca mais que 96k (3.8)
        "relay" => p.fora.max(TETO_DO_RELAY),
        // sem conexão ainda: o meio-termo
        _ => p.fora.max(Qualidade::Opus160),
    };
    if kbps > 0 {
        // o dobro do que a faixa pede (o FLAC varia: 1,2 Mbit/s é o comum em 16/44)
        let precisa = |q: Qualidade| {
            if q == Qualidade::Original {
                2_500
            } else {
                q.bits() / 1000 * 2
            }
        };
        while q != Qualidade::Opus64 && kbps < precisa(q) {
            q = q.abaixo();
        }
    }
    for _ in 0..pausas.min(4) {
        q = q.abaixo();
    }
    q
}

/// Quanto o caminho aguenta, para comparar dois.
fn posto(lugar: &str) -> u8 {
    match lugar {
        "relay" => 1,
        "direto" => 2,
        "local" => 3,
        _ => 0,
    }
}

#[derive(Debug, Clone)]
struct Escolhida {
    faixa: String,
    qualidade: Qualidade,
    /// Por onde se ia quando ela foi escolhida.
    lugar: u8,
}

#[derive(Debug, Default)]
struct Decisoes {
    v: Vec<Escolhida>,
    /// O caminho visto por último em [`Escolhidas::vale_refazer`], e desde quando.
    visto: Option<(u8, Instant)>,
    trocou: Option<Instant>,
}

/// Guarda a qualidade de cada faixa enquanto ela toca: um pedido de outro trecho da mesma faixa tem de sair do
/// mesmo arquivo. Só duas coisas mudam isso: a faixa começar de novo ([`Self::esquecer`]) e o caminho cair para o relay
/// com uma qualidade que ele não pode levar.
#[derive(Debug, Default)]
pub struct Escolhidas(Mutex<Decisoes>);

impl Escolhidas {
    pub fn de(&self, faixa: &str, lugar: &str, escolher: impl FnOnce() -> Qualidade) -> Qualidade {
        let v = &mut self.0.trava().v;
        if let Some(i) = v.iter().position(|e| e.faixa == faixa) {
            if lugar != "relay" || v[i].qualidade >= TETO_DO_RELAY {
                return v[i].qualidade;
            }
            v.remove(i);
        }
        let qualidade = escolher();
        if v.len() >= 32 {
            v.remove(0);
        }
        v.push(Escolhida {
            faixa: faixa.to_owned(),
            qualidade,
            lugar: posto(lugar),
        });
        qualidade
    }

    /// A faixa vai começar de novo: escolhe outra vez.
    pub fn esquecer(&self, faixa: &str) {
        self.0.trava().v.retain(|e| e.faixa != faixa);
    }

    /// Esta faixa foi aberta por um caminho pior que o de agora, e `melhor` (a qualidade que ela teria se começasse já) é
    /// mais alta: vale reabrir? `retomando`: a pessoa mandou continuar, e a música está parada mesmo; senão, só com o
    /// caminho firme. Um "sim" conta como troca, e o próximo demora.
    pub fn vale_refazer(&self, faixa: &str, lugar: &str, melhor: Qualidade, retomando: bool, agora: Instant) -> bool {
        let mut g = self.0.trava();
        let p = posto(lugar);
        let desde = match g.visto {
            Some((v, t)) if v == p => t,
            _ => agora,
        };
        g.visto = Some((p, desde));
        let passou = |t: Instant, quanto| agora.saturating_duration_since(t) >= quanto;
        let vale =
            g.v.iter()
                .any(|e| e.faixa == faixa && p > e.lugar && melhor < e.qualidade)
                && (retomando || passou(desde, FIRME))
                && g.trocou.is_none_or(|t| passou(t, ENTRE_TROCAS));
        if vale {
            g.trocou = Some(agora);
        }
        vale
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pedidos_http() {
        let p = interpretar("GET /abc/0123abcd?q=opus96 HTTP/1.1\r\nHost: x\r\nRange: bytes=100-").unwrap();
        assert_eq!((p.de, p.ate, p.intervalo), (100, None, true));
        assert_eq!((p.senha.as_str(), p.faixa.as_str()), ("abc", "0123abcd"));
        assert_eq!(p.qualidade, Qualidade::Opus96);
        let p = interpretar("HEAD /abc/0123 HTTP/1.1\r\nrange: bytes=5-9").unwrap();
        assert!(p.so_cabecalho && p.ate == Some(9) && p.qualidade == Qualidade::Opus160);
        for (cab, c) in [
            ("POST /a/b HTTP/1.1", 405),
            ("GET /a/..%2F..%2Fsegredo HTTP/1.1", 404),
            ("GET /a/b/c HTTP/1.1", 404),
            ("GET /a HTTP/1.1", 404),
            ("GET /a/b?q=mp3 HTTP/1.1", 400),
            ("GET /a/b HTTP/1.1\r\nRange: bytes=9-5", 416),
            ("GET /a/b HTTP/1.1\r\nRange: bytes=-5", 416),
        ] {
            assert_eq!(interpretar(cab), Err(c), "{cab}");
        }
    }

    #[test]
    fn qualidade_por_caminho_e_velocidade() {
        let p = Preferencia::default();
        use Qualidade::*;
        assert_eq!(escolher_qualidade("local", 0, 0, &p), Original);
        assert_eq!(
            escolher_qualidade("local", 900, 0, &p),
            Opus256,
            "Wi-Fi ruim não aguenta o FLAC"
        );
        assert_eq!(escolher_qualidade("direto", 0, 0, &p), Opus160);
        assert_eq!(
            escolher_qualidade("direto", 5_000, 1, &p),
            Opus96,
            "parou para carregar: um nível abaixo"
        );
        assert_eq!(escolher_qualidade("relay", 0, 0, &p), Opus96);
        assert_eq!(
            escolher_qualidade("relay", 100_000, 0, &p),
            Opus96,
            "nunca mais que 96k no relay"
        );
        assert_eq!(escolher_qualidade("relay", 150, 0, &p), Opus64);
        assert_eq!(escolher_qualidade("relay", 0, 9, &p), Opus64);
        let e = Preferencia { economizar: true, ..p };
        assert_eq!(escolher_qualidade("local", 0, 0, &e), Opus64);
        let alto = Preferencia { fora: Original, ..p };
        assert_eq!(
            escolher_qualidade("direto", 0, 0, &alto),
            Original,
            "o que a pessoa escolheu"
        );
        assert_eq!(
            escolher_qualidade("direto", 1_000, 0, &alto),
            Opus256,
            "a rede não deu conta"
        );
        assert_eq!(
            escolher_qualidade("direto", 50_000, 1, &alto),
            Opus256,
            "parou para carregar"
        );
        assert_eq!(escolher_qualidade("relay", 50_000, 0, &alto), Opus96);
        assert_eq!(escolher_qualidade("", 0, 0, &alto), Opus160, "sem saber o caminho");
    }

    #[test]
    fn a_faixa_nao_muda_de_qualidade_no_meio() {
        let e = Escolhidas::default();
        assert_eq!(e.de("a", "local", || Qualidade::Original), Qualidade::Original);
        assert_eq!(e.de("a", "local", || Qualidade::Opus64), Qualidade::Original);
        assert_eq!(
            e.de("a", "", || Qualidade::Opus64),
            Qualidade::Original,
            "sem conexão agora"
        );
        e.esquecer("a");
        assert_eq!(e.de("a", "direto", || Qualidade::Opus64), Qualidade::Opus64);
    }

    #[test]
    fn caiu_para_o_relay_no_meio_a_qualidade_desce_ao_teto() {
        let (e, p) = (Escolhidas::default(), Preferencia::default());
        let de = |lugar: &str| e.de("a", lugar, || escolher_qualidade(lugar, 0, 0, &p));
        assert_eq!(de("direto"), Qualidade::Opus160);
        assert_eq!(de("relay"), Qualidade::Opus96);
        assert_eq!(de("direto"), Qualidade::Opus96, "e não fica subindo e descendo");
    }

    #[test]
    fn o_caminho_melhorou_vale_reabrir_sem_oscilar() {
        let (e, p) = (Escolhidas::default(), Preferencia::default());
        let q = |lugar: &str| escolher_qualidade(lugar, 0, 0, &p);
        let t = Instant::now();
        let vale =
            |f: &str, lugar: &str, parada, s| e.vale_refazer(f, lugar, q(lugar), parada, t + Duration::from_secs(s));
        // a conexão nasceu no relay, e a próxima da fila já foi preparada assim
        for f in ["a", "b"] {
            assert_eq!(e.de(f, "relay", || q("relay")), Qualidade::Opus96);
        }
        assert!(!vale("a", "relay", false, 0));
        assert!(!vale("a", "direto", false, 10), "acabou de melhorar");
        assert!(!vale("a", "relay", false, 20), "e já caiu de novo");
        assert!(!vale("a", "direto", false, 30));
        assert!(vale("a", "direto", false, 40), "firme há 10 s");
        e.esquecer("a");
        assert_eq!(e.de("a", "direto", || q("direto")), Qualidade::Opus160);
        assert!(!vale("a", "direto", false, 200), "já está na qualidade deste caminho");
        assert!(!vale("b", "direto", true, 60), "uma troca por minuto");
        assert!(vale("b", "direto", true, 110), "a pausada decide de novo ao continuar");
        assert!(!vale("nunca aberta", "local", true, 900));
        // melhor caminho sem ganho de som (a pessoa limitou): deixa como está
        e.de("c", "relay", || Qualidade::Opus64);
        assert!(!e.vale_refazer("c", "local", Qualidade::Opus64, true, t + Duration::from_secs(999)));
    }

    #[test]
    fn a_velocidade_do_relay_nao_segura_o_direto() {
        let m = Medidas::default();
        let mede = |lugar: &str, kbytes: usize| {
            let mut x = Medidor::novo();
            x.t0 = Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
            x.somar(kbytes * 1024, Duration::ZERO, lugar, &m);
            m.velocidade.load(Relaxed)
        };
        let r = mede("relay", 100);
        assert!((100..200).contains(&r), "{r}");
        let d = mede("direto", 10_000);
        assert!(d > 15_000, "sem a média com a do relay: {d}");
    }
}
