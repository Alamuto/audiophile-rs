//! A limpeza na origem: nada pessoal entra no registro, nem no arquivo deste aparelho.
//!
//! Uma linha é escrita em pedaços. O pedaço que mora no próprio programa (o texto do código, o nome de uma variante)
//! não pode ser de ninguém e fica como está. O que nasceu em memória (um nome, um caminho, uma mensagem montada) vira
//! um código, a não ser que seja um número ou uma frase de erro feita só de palavras técnicas conhecidas
//! ([`VOCABULARIO`]). Uma linha nova nasce protegida sem ninguém lembrar dela.

use std::fmt::Write;

use crate::codigo;

/// Palavras de mensagens de erro do sistema, das bibliotecas e do app. Só elas passam de um texto de fora. Em ordem.
const VOCABULARIO: &[&str] = &[
    "aceitou",
    "achei",
    "aparelhos",
    "baixar",
    "caminho",
    "catálogo",
    "celular",
    "código",
    "coleção",
    "computador",
    "contato",
    "convite",
    "dados",
    "downloads",
    "durante",
    "escolha",
    "espaço",
    "esperando",
    "faixa",
    "falta",
    "fila",
    "indisponível",
    "interrompida",
    "leitura",
    "livre",
    "longa",
    "muito",
    "nenhum",
    "nenhuma",
    "pareado",
    "parou",
    "pc",
    "pedido",
    "pedidos",
    "proxy",
    "recusada",
    "rede",
    "responde",
    "sincronia",
    "soulseek",
    "vazia",
    "vazio",
    "aborted",
    "abrir",
    "accept",
    "accepting",
    "access",
    "acesso",
    "address",
    "alcance",
    "aparelho",
    "arquivo",
    "ausente",
    "bad",
    "banco",
    "bloqueado",
    "broken",
    "buffer",
    "busy",
    "bytes",
    "canal",
    "cancelado",
    "cancelled",
    "certificate",
    "chunk",
    "client",
    "close",
    "closed",
    "codec",
    "code",
    "column",
    "conectado",
    "conectar",
    "conexão",
    "connect",
    "connecting",
    "connection",
    "constraint",
    "corrupt",
    "corrupted",
    "database",
    "decode",
    "decoder",
    "decoding",
    "denied",
    "device",
    "dial",
    "directory",
    "disco",
    "disconnected",
    "disk",
    "dns",
    "download",
    "encoder",
    "eof",
    "erro",
    "error",
    "esgotado",
    "estado",
    "exceeded",
    "exists",
    "expected",
    "expirou",
    "failed",
    "failure",
    "falha",
    "falhou",
    "fechada",
    "fechado",
    "fechou",
    "ffmpeg",
    "file",
    "flac",
    "format",
    "formato",
    "forbidden",
    "found",
    "frame",
    "full",
    "gravar",
    "handshake",
    "header",
    "host",
    "http",
    "https",
    "idle",
    "ilegível",
    "inesperada",
    "inesperado",
    "input",
    "internal",
    "internet",
    "interrupted",
    "invalid",
    "inválida",
    "inválido",
    "json",
    "length",
    "limit",
    "limite",
    "line",
    "locked",
    "lost",
    "memory",
    "missing",
    "mp3",
    "negado",
    "network",
    "opus",
    "output",
    "packet",
    "parse",
    "path",
    "pasta",
    "peer",
    "pending",
    "permission",
    "permissão",
    "permitido",
    "pipe",
    "plugin",
    "porta",
    "position",
    "prazo",
    "protocol",
    "quic",
    "read",
    "recusado",
    "recusou",
    "refused",
    "relay",
    "remote",
    "request",
    "reset",
    "resource",
    "respondeu",
    "response",
    "resposta",
    "retry",
    "revogado",
    "rows",
    "schema",
    "serviço",
    "servidor",
    "server",
    "socket",
    "ssl",
    "sqlite",
    "status",
    "stream",
    "syntax",
    "system",
    "table",
    "tempo",
    "temporarily",
    "timeout",
    "timed",
    "tls",
    "token",
    "transport",
    "type",
    "unavailable",
    "unexpected",
    "unique",
    "unknown",
    "unreachable",
    "unsupported",
    "url",
    "utf-8",
    "value",
    "version",
    "versão",
    "write",
    "abort",
    "aborting",
    "acceptable",
    "accepted",
    "ack",
    "action",
    "active",
    "actor",
    "add",
    "addr",
    "addresses",
    "addressing",
    "addrs",
    "advertised",
    "after",
    "alert",
    "alerts",
    "align",
    "aligned",
    "allocation",
    "allowed",
    "alpn",
    "already",
    "api",
    "application",
    "arguments",
    "assignment",
    "attempted",
    "auth",
    "authenticated",
    "authentication",
    "authority",
    "authorization",
    "authorized",
    "available",
    "await",
    "backend",
    "bandwidth",
    "before",
    "bidirectional",
    "bind",
    "bit",
    "bitrate",
    "bits",
    "blob",
    "block",
    "blocked",
    "blocks",
    "body",
    "bound",
    "bounds",
    "buffered",
    "bug",
    "build",
    "builder",
    "byte",
    "cached",
    "callback",
    "called",
    "canceled",
    "canceling",
    "candidate",
    "candidates",
    "capacity",
    "capture",
    "cert",
    "certs",
    "chain",
    "change",
    "changed",
    "channel",
    "channels",
    "char",
    "character",
    "characters",
    "checksum",
    "chunked",
    "chunks",
    "cid",
    "cipher",
    "clear",
    "closing",
    "codebook",
    "coded",
    "coefficients",
    "command",
    "complete",
    "completed",
    "compressed",
    "compression",
    "conflict",
    "connected",
    "connections",
    "connector",
    "content",
    "context",
    "control",
    "convert",
    "couldn't",
    "counter",
    "create",
    "creating",
    "credentials",
    "crypto",
    "custom",
    "datagram",
    "datagrams",
    "datetime",
    "dead",
    "deadline",
    "declared",
    "decoded",
    "decompressed",
    "decryption",
    "default",
    "delayed",
    "delivered",
    "deprecated",
    "descriptor",
    "destination",
    "detected",
    "devices",
    "dimension",
    "direct",
    "disabled",
    "discovery",
    "display",
    "dispatch",
    "doesn't",
    "domain",
    "dropped",
    "driver",
    "drained",
    "draining",
    "dst",
    "due",
    "duplicate",
    "duration",
    "during",
    "early",
    "elapsed",
    "element",
    "empty",
    "enabled",
    "encode",
    "encoded",
    "encoding",
    "encrypted",
    "encryption",
    "end",
    "endpoint",
    "endpoints",
    "enough",
    "entries",
    "entry",
    "errors",
    "established",
    "establishing",
    "exceeds",
    "exclusive",
    "exhausted",
    "exist",
    "exiting",
    "expired",
    "extension",
    "extensions",
    "extra",
    "fallback",
    "fatal",
    "field",
    "fields",
    "finalize",
    "finished",
    "flag",
    "flags",
    "flush",
    "footer",
    "forward",
    "fragment",
    "frames",
    "framing",
    "generated",
    "get",
    "given",
    "gone",
    "graceful",
    "granule",
    "group",
    "handle",
    "handled",
    "handler",
    "handles",
    "has",
    "have",
    "headers",
    "hostname",
    "identifier",
    "identity",
    "ignore",
    "ignored",
    "illegal",
    "implemented",
    "inactive",
    "incoming",
    "incompatible",
    "incomplete",
    "incorrect",
    "index",
    "info",
    "information",
    "init",
    "initial",
    "initialization",
    "initialized",
    "insufficient",
    "integer",
    "integrity",
    "interface",
    "interval",
    "into",
    "ipv",
    "issuer",
    "iterator",
    "keepalive",
    "key",
    "keys",
    "kind",
    "language",
    "large",
    "layer",
    "layout",
    "lengths",
    "library",
    "limiting",
    "limits",
    "listen",
    "listener",
    "local",
    "locally",
    "lookup",
    "malformed",
    "mandatory",
    "mapping",
    "marker",
    "match",
    "matched",
    "max",
    "maximum",
    "media",
    "message",
    "messages",
    "metadata",
    "method",
    "min",
    "minimum",
    "mismatch",
    "mode",
    "monitor",
    "more",
    "must",
    "mute",
    "name",
    "named",
    "nameserver",
    "native",
    "need",
    "negotiated",
    "negotiation",
    "nonce",
    "number",
    "object",
    "offset",
    "offline",
    "only",
    "opcode",
    "open",
    "opened",
    "operation",
    "option",
    "optional",
    "other",
    "overflow",
    "overrun",
    "overspecified",
    "packets",
    "padding",
    "parameter",
    "parameters",
    "parsed",
    "parser",
    "parsing",
    "part",
    "partial",
    "password",
    "paths",
    "payload",
    "peers",
    "per",
    "permitted",
    "ping",
    "platform",
    "poisoned",
    "poll",
    "polled",
    "pong",
    "pool",
    "port",
    "precision",
    "prefix",
    "prematurely",
    "probe",
    "probes",
    "probing",
    "problem",
    "process",
    "processing",
    "properties",
    "property",
    "protection",
    "provided",
    "provider",
    "query",
    "queue",
    "quota",
    "range",
    "ranges",
    "rate",
    "raw",
    "reached",
    "reader",
    "reading",
    "reason",
    "receive",
    "received",
    "receiver",
    "receiving",
    "record",
    "records",
    "recovered",
    "recursion",
    "redirect",
    "redirects",
    "register",
    "registered",
    "registration",
    "rejected",
    "relays",
    "remaining",
    "remove",
    "removed",
    "report",
    "requested",
    "requests",
    "require",
    "required",
    "requires",
    "reserved",
    "resolve",
    "resolved",
    "resolver",
    "resolving",
    "resources",
    "restrictions",
    "result",
    "resumption",
    "retired",
    "retransmit",
    "retries",
    "returned",
    "returning",
    "revoked",
    "round",
    "route",
    "running",
    "runtime",
    "sample",
    "samples",
    "scheme",
    "segment",
    "segments",
    "select",
    "selected",
    "send",
    "sender",
    "sending",
    "sent",
    "sequence",
    "serialize",
    "serialized",
    "servers",
    "service",
    "services",
    "session",
    "set",
    "setting",
    "setup",
    "should",
    "shutdown",
    "shutting",
    "signal",
    "signature",
    "single",
    "size",
    "sized",
    "sockets",
    "specified",
    "spawn",
    "stage",
    "start",
    "started",
    "starting",
    "state",
    "stateless",
    "stop",
    "stopped",
    "storage",
    "store",
    "streams",
    "string",
    "structure",
    "submitted",
    "success",
    "suitable",
    "support",
    "supported",
    "sync",
    "target",
    "task",
    "tasks",
    "terminate",
    "terminated",
    "thread",
    "threads",
    "ticket",
    "timeouts",
    "timer",
    "timestamp",
    "tokens",
    "too",
    "total",
    "track",
    "traffic",
    "trailing",
    "transaction",
    "transfer",
    "transform",
    "traversal",
    "triggered",
    "truncated",
    "trying",
    "ttl",
    "tunnel",
    "types",
    "unable",
    "unencrypted",
    "unhandled",
    "unidirectional",
    "unless",
    "unrecognized",
    "unsafe",
    "unspecified",
    "unterminated",
    "unused",
    "update",
    "updated",
    "updating",
    "upgrade",
    "upgraded",
    "uri",
    "usable",
    "usage",
    "used",
    "user",
    "utf",
    "validated",
    "validation",
    "values",
    "variable",
    "verified",
    "verify",
    "waiting",
    "when",
    "width",
    "window",
    "windows",
    "within",
    "without",
    "worker",
    "writable",
    "writer",
    "writes",
    "writing",
    "wrong",
    "wrote",
    "zero",
];

/// Palavras de ligação: passam só junto das outras.
const LIGACAO: &[&str] = &[
    "a", "as", "ao", "está", "you", "at", "be", "by", "can't", "cannot", "com", "could", "da", "de", "did", "do", "e",
    "em", "for", "from", "foi", "for", "in", "is", "it", "na", "no", "not", "não", "o", "of", "on", "os", "out", "or",
    "por", "properly", "respond", "sem", "such", "the", "this", "to", "um", "uma", "was", "while", "with",
];

/// O pedaço mora no executável (texto do código, nomes gerados pelo compilador)?
fn fixo(t: &str) -> bool {
    let (de, ate) = imagem();
    let p = t.as_ptr() as usize;
    p >= de && p + t.len() <= ate
}

/// Onde este programa (ou biblioteca) está na memória. `(0, 0)`: não se sabe, e então nada é tido como fixo.
fn imagem() -> (usize, usize) {
    static I: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    *I.get_or_init(achar)
}

#[cfg(windows)]
fn achar() -> (usize, usize) {
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetModuleHandleExW(marcas: u32, endereco: *const u8, modulo: *mut usize) -> i32;
    }
    let mut m = 0usize;
    // SAFETY: 4 = achar pelo endereço, 2 = sem segurar o módulo; o endereço é de um texto deste módulo. O cabeçalho
    // de um módulo carregado (DOS e PE) está sempre legível.
    unsafe {
        if GetModuleHandleExW(4 | 2, VOCABULARIO[0].as_ptr(), &mut m) == 0 || m == 0 {
            return (0, 0);
        }
        let pe = m + *((m + 0x3c) as *const u32) as usize;
        // SizeOfImage: 24 do cabeçalho + 56 dentro do opcional
        (m, m + *((pe + 24 + 56) as *const u32) as usize)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn achar() -> (usize, usize) {
    // os trechos deste arquivo em /proc/self/maps que não se escrevem: o texto do código está num deles
    let alvo = VOCABULARIO[0].as_ptr() as usize;
    let Ok(t) = std::fs::read_to_string("/proc/self/maps") else {
        return (0, 0);
    };
    let faixas: Vec<(usize, usize, bool, &str)> = t
        .lines()
        .filter_map(|l| {
            let (faixa, resto) = l.split_once(' ')?;
            let (a, b) = faixa.split_once('-')?;
            Some((
                usize::from_str_radix(a, 16).ok()?,
                usize::from_str_radix(b, 16).ok()?,
                resto.as_bytes().get(1) == Some(&b'w'),
                l.split_whitespace().nth(5).unwrap_or(""),
            ))
        })
        .collect();
    let Some(k) = faixas.iter().position(|f| f.0 <= alvo && alvo < f.1) else {
        return (0, 0);
    };
    let nosso = |i: usize| !faixas[i].2 && faixas[i].3 == faixas[k].3;
    let (mut a, mut b) = (k, k);
    while a > 0 && nosso(a - 1) && faixas[a - 1].1 == faixas[a].0 {
        a -= 1;
    }
    while b + 1 < faixas.len() && nosso(b + 1) && faixas[b + 1].0 == faixas[b].1 {
        b += 1;
    }
    (faixas[a].0, faixas[b].1)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
fn achar() -> (usize, usize) {
    (0, 0)
}

/// Perto do topo da pilha desta linha: é onde o Rust escreve um número antes de entregá-lo.
fn na_pilha(t: &str) -> bool {
    let aqui = 0u8;
    (t.as_ptr() as usize).abs_diff(std::ptr::from_ref(&aqui) as usize) < 64 * 1024
}

/// Escreve uma linha limpa: o fixo como está, o resto por [`de_fora`].
#[derive(Default)]
pub struct Limpo {
    pronto: String,
    /// o que veio de fora, até aparecer um pedaço fixo
    fora: String,
    /// tudo o que está em `fora` foi escrito pelo formatador de números
    numero: bool,
    /// o último nome fixo que o `Debug` escreveu (`faixa: "…"`): diz de que tipo é o código do valor
    tipo: Option<&'static str>,
    /// quem anota disse que é a mensagem de um erro
    erro: bool,
}

/// Tamanho máximo de uma linha montada: um erro com um JSON inteiro para por aqui.
const MAX: usize = 1200;

impl Limpo {
    pub fn novo() -> Self {
        Self::default()
    }

    /// Texto que já é do registro (um código, um rótulo).
    pub fn direto(&mut self, t: &str) {
        self.virar("texto");
        self.pronto.push_str(t);
    }

    fn virar(&mut self, tipo: &'static str) {
        if self.fora.is_empty() {
            return;
        }
        let f = std::mem::take(&mut self.fora);
        // o código de um erro do Windows (`0x80070005`) é escrito em hexadecimal
        let hexa = self.pronto.ends_with("0x") && f.len() <= 8 && f.bytes().all(|c| c.is_ascii_hexdigit());
        if self.numero || hexa {
            self.pronto.push_str(&f);
        } else if let Some(t) = self.tipo.filter(|_| tipo == "texto") {
            let v = f.trim_matches('"').replace("\\\\", "\\");
            let c = if t == "faixa" {
                codigo::faixa(&v)
            } else {
                codigo::de(t, &v)
            };
            let _ = write!(self.pronto, "{c}");
        } else {
            // quanto menos se sabe do texto, mais comprido tem de ser para contar como mensagem: "Timeout" é um nome
            let minimo = match (self.erro, fala_de_erro(&self.pronto)) {
                (true, _) => 1,
                (_, true) => 2,
                _ => 3,
            };
            de_fora(&mut self.pronto, tipo, &f, minimo);
        }
    }

    pub fn fim(mut self) -> String {
        self.virar("texto");
        sem_enderecos(self.pronto)
    }

    /// O fim de um valor que é um só (um campo): o de fora vira código deste tipo.
    fn fim_como(mut self, tipo: &'static str) -> String {
        self.virar(tipo);
        sem_enderecos(self.pronto)
    }
}

impl Write for Limpo {
    fn write_str(&mut self, t: &str) -> std::fmt::Result {
        if t.is_empty() {
            return Ok(());
        }
        if self.pronto.len() + self.fora.len() > MAX {
            self.virar("texto");
            if !self.pronto.ends_with('…') {
                self.pronto.push('…');
            }
            return Err(std::fmt::Error);
        }
        if fixo(t) {
            self.virar("texto");
            self.pronto.push_str(t);
            if t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                self.tipo = tipo_do_campo(t);
            }
        } else {
            let n = na_pilha(t) && t.bytes().all(|c| c.is_ascii_digit() || b"+-.eE".contains(&c));
            self.numero = n && (self.fora.is_empty() || self.numero);
            self.fora.push_str(t);
        }
        Ok(())
    }

    fn write_char(&mut self, c: char) -> std::fmt::Result {
        // a pontuação que o `Debug` põe em volta dos valores
        if c.is_ascii_punctuation() && self.fora.is_empty() {
            self.pronto.push(c);
            return Ok(());
        }
        self.numero &= !self.fora.is_empty() && c.is_ascii_digit();
        self.fora.push(c);
        Ok(())
    }
}

/// Um valor qualquer, limpo.
pub fn limpar(v: impl std::fmt::Display) -> String {
    let mut l = Limpo::novo();
    let _ = write!(l, "{v}");
    l.fim()
}

/// A mensagem de um erro, limpa: aqui até uma curta (`timed out`) pode ser reconhecida.
pub fn erro(v: impl std::fmt::Display) -> String {
    let mut l = Limpo {
        erro: true,
        ..Limpo::default()
    };
    let _ = write!(l, "{v}");
    l.fim()
}

/// O texto fixo que veio antes já diz que o que segue é um erro?
fn fala_de_erro(antes: &str) -> bool {
    let t = antes.to_lowercase();
    [
        "erro",
        "falh",
        "fail",
        "não deu",
        "sem conexão",
        "sem contato",
        "message:",
    ]
    .iter()
    .any(|p| t.contains(p))
}

/// O mesmo pelo `Debug`.
pub fn limpar_debug(v: &(impl std::fmt::Debug + ?Sized)) -> String {
    let mut l = Limpo::novo();
    let _ = write!(l, "{v:?}");
    // as aspas não dizem nada, e a de fechar some quando o texto vira código
    l.fim().replace('"', "")
}

/// De que tipo é o código do valor de um campo com este nome.
fn tipo_do_campo(nome: &str) -> Option<&'static str> {
    Some(match nome {
        "faixa" | "faixas" | "tocando" | "caminho" | "path" | "tracks" => "faixa",
        "arquivo" => "arquivo",
        "album" => "album",
        "artista" => "artista",
        "aparelho" | "device" | "de" => "aparelho",
        "pessoa" | "usuario" | "user" => "pessoa",
        "pedido" | "id" => "pedido",
        "candidato" => "fonte",
        "playlist" => "playlist",
        "pasta" | "destino" | "origem" | "folder" => "pasta",
        "plugin" => "plugin",
        // um nome é sempre código, mesmo quando se parece com uma mensagem
        "nome" | "titulo" | "artistas" | "texto" | "termo" | "busca" | "consulta" | "comentario" | "genero" => "nome",
        _ => return None,
    })
}

/// Um campo de um evento: o nome dele diz de que tipo é o código.
pub(crate) fn campo(nome: &str, v: &dyn std::fmt::Debug) -> String {
    if segredo(nome) {
        return "oculto".into();
    }
    let mut l = Limpo {
        erro: ["erro", "error", "err", "e", "motivo"].contains(&nome),
        ..Limpo::default()
    };
    let _ = write!(l, "{v:?}");
    if nome == "rastro" {
        return rastro_valido(&l);
    }
    let tipo = tipo_do_campo(nome).unwrap_or("texto");
    l.tipo = None;
    if tipo == "faixa" && !l.numero && !l.fora.is_empty() && l.pronto.trim_matches('"').is_empty() {
        // o `Debug` de um texto dobra as barras do caminho
        return codigo::faixa(&l.fora.trim_matches('"').replace("\\\\", "\\")).to_string();
    }
    let s = l.fim_como(tipo);
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map_or(s.clone(), str::to_owned)
}

/// `sessão.número`, o que liga uma chamada do celular à resposta do PC. Vem da rede: só passa se for isso mesmo.
fn rastro_valido(l: &Limpo) -> String {
    let t = format!("{}{}", l.pronto, l.fora);
    let t = t.trim_matches('"');
    if rastro_ok(t) { t.to_owned() } else { "?".into() }
}

pub fn rastro_ok(t: &str) -> bool {
    t.split_once('.').is_some_and(|(a, b)| {
        a.len() == 4
            && a.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && (1..=9).contains(&b.len())
            && b.bytes().all(|c| c.is_ascii_digit())
    })
}

/// Um campo com este nome nunca sai, nem em código.
pub fn segredo(nome: &str) -> bool {
    [
        "senha", "segredo", "token", "chave", "sessao", "password", "secret", "api_key", "cookie",
    ]
    .iter()
    .any(|s| nome.contains(s))
}

/// Um texto que não é do programa: uma mensagem de erro fica com as palavras técnicas; o resto vira código.
fn de_fora(s: &mut String, tipo: &'static str, t: &str, minimo: usize) {
    let t = t.trim();
    if t.is_empty() {
        return;
    }
    let t = &t[..t.floor_char_boundary(2000)];
    if tipo != "texto" {
        let _ = write!(s, "{}", codigo::de(tipo, t));
        return;
    }
    mensagem(s, t, 0, minimo);
}

/// Um código de um texto que podia ser uma mensagem: quanto se perdeu.
fn escondido(s: &mut String, t: &str) {
    let _ = write!(
        s,
        "{}({}l_{}p)",
        codigo::de("texto", t),
        t.chars().count(),
        t.split_whitespace().count()
    );
}

/// Uma mensagem conhecida fica inteira, com código só no que é variável; de outra, ficam as palavras técnicas.
pub(crate) fn mensagem(s: &mut String, t: &str, fundo: u8, minimo: usize) {
    if t.is_empty() {
        return;
    }
    let junto = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if junto.split(' ').count() >= minimo
        && let Some(m) = crate::molde::casar(&junto, fundo)
    {
        s.push_str(&m);
        return;
    }
    let palavras: Vec<(&str, bool)> = t.split_whitespace().map(|p| (p, tecnica(p))).collect();
    // uma ou duas palavras podem ser um nome ("Timeout"); uma mensagem tem mais, e não vem Com Cada Palavra Em
    // Maiúscula, como o nome de uma música
    let maiusculas = palavras
        .iter()
        .filter(|p| nua(p.0).starts_with(char::is_uppercase))
        .count();
    if palavras.iter().filter(|p| p.1).count() < 3 || maiusculas * 2 > palavras.len() {
        escondido(s, t);
        return;
    }
    let mut oculto: Option<usize> = None;
    let mut primeiro = true;
    let mut sai = |s: &mut String, p: &str| {
        if !std::mem::take(&mut primeiro) {
            s.push(' ');
        }
        s.push_str(p);
    };
    let ini = t.as_ptr() as usize;
    for (p, ok) in palavras {
        let onde = p.as_ptr() as usize - ini;
        let nua = nua(p).to_lowercase();
        let curto = nua.len() <= 5 && !nua.is_empty() && nua.bytes().all(|c| c.is_ascii_digit())
            || nua
                .strip_prefix("0x")
                .is_some_and(|h| (1..=8).contains(&h.len()) && h.bytes().all(|c| c.is_ascii_hexdigit()));
        if ok || curto || (oculto.is_none() && LIGACAO.contains(&nua.as_str())) {
            if let Some(de) = oculto.take() {
                sai(s, &codigo::de("texto", t[de..onde].trim()).to_string());
            }
            sai(s, p);
        } else {
            oculto.get_or_insert(onde);
        }
    }
    if let Some(de) = oculto {
        sai(s, &codigo::de("texto", t[de..].trim()).to_string());
    }
}

fn nua(p: &str) -> &str {
    p.trim_matches(|c: char| "()[]{}:;,.!?\"'`<>".contains(c))
}

/// As palavras do protocolo dos aparelhos (códigos de erro, caminhos, nomes de operação) e dos formatos de som.
const PROTOCOLO: &[&str] = &[
    "aac",
    "aceitar",
    "alac",
    "album",
    "amar",
    "amigos",
    "anterior",
    "aparelho",
    "aparelhos",
    "approval",
    "arquivo",
    "audio",
    "bad",
    "biblioteca",
    "busca",
    "buscar",
    "cache",
    "cancelar",
    "candidato",
    "capa",
    "capas",
    "catalogo",
    "celular",
    "colecao",
    "conferir",
    "confirmar",
    "conflict",
    "de",
    "default",
    "defaultdispatcher",
    "diagnostico",
    "direto",
    "dispatcher",
    "escolher",
    "estado",
    "estatisticas",
    "eu",
    "eventos",
    "expired",
    "faltando",
    "flac",
    "fonte",
    "forbidden",
    "found",
    "historico",
    "ja",
    "latm",
    "limited",
    "local",
    "main",
    "manifesto",
    "medir",
    "mismatch",
    "mp4",
    "mp4a",
    "mpeg",
    "nenhum",
    "no",
    "not",
    "novo",
    "ogg",
    "opus",
    "ouvidas",
    "ouvir",
    "para",
    "parear",
    "pausar",
    "pc",
    "pedido",
    "pedidos",
    "pedir",
    "pending",
    "playlists",
    "preparar",
    "previa",
    "proxima",
    "quarentena",
    "rate",
    "receber",
    "recebidos",
    "rede",
    "relay",
    "remocao",
    "revoked",
    "saude",
    "selecao",
    "tenho",
    "tentar",
    "tocando",
    "tocar",
    "trocar",
    "video",
    "volume",
    "vorbis",
    "wav",
    "wishlist",
    "worker",
    "x",
];

/// O texto é uma chave do programa (`soulseek_disconnected`, `audio/opus`, `relay`): cada parte é palavra conhecida
/// ou número. "Uma palavra em minúsculas" não basta: "sade" também é.
pub(crate) fn de_protocolo(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 60
        // quatro números com pontos são um endereço; até três, uma versão
        && (t.bytes().any(|c| c.is_ascii_alphabetic()) || t.split('.').count() < 4)
        && (tipo_de_midia(t) || t.split(['_', '.', '-', '/', '+']).all(|p| {
            !p.is_empty()
                && p.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && (p.len() <= 4 && p.bytes().all(|c| c.is_ascii_digit()) || PROTOCOLO.contains(&p) || tecnica(p))
        }))
}

/// `audio/vnd.dts.hd`: os tipos de mídia do sistema.
fn tipo_de_midia(t: &str) -> bool {
    t.split_once('/').is_some_and(|(a, b)| {
        ["audio", "video", "application"].contains(&a)
            && (2..=30).contains(&b.len())
            && b.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b".-+".contains(&c))
    })
}

fn tecnica(p: &str) -> bool {
    static V: std::sync::OnceLock<std::collections::HashSet<&str>> = std::sync::OnceLock::new();
    let n = nua(p).to_lowercase();
    V.get_or_init(|| VOCABULARIO.iter().copied().collect())
        .contains(n.as_str())
}

/// Um IP ou um identificador montado com pedaços fixos no meio (`192` `.` `168`…).
fn sem_enderecos(t: String) -> String {
    let parece = |b: &[u8]| {
        b.iter().filter(|c| **c == b'.').count() >= 3
            || b.windows(2).any(|w| w == b"::")
            || b.split(|c| !c.is_ascii_alphanumeric()).any(|p| p.len() >= 20)
            || b.contains(&b'@')
            || b.iter().filter(|c| **c == b':').count() >= 4
    };
    if !parece(t.as_bytes()) {
        return t;
    }
    crate::anonimo::enderecos_em_codigo(&t)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O nome do campo no `Debug` de uma operação diz o tipo: a faixa tem o mesmo código do resto do registro.
    #[test]
    fn faixa_dentro_do_debug_tem_o_codigo_dela() {
        #[derive(Debug)]
        #[allow(dead_code)]
        struct Preparar {
            tocando: String,
            de_fora: bool,
            faixas: Vec<String>,
            nome: String,
        }
        let id = format!("{:016x}", 0xfeed_u64);
        let c = codigo::faixa(&id).to_string();
        let t = limpar_debug(&Preparar {
            tocando: id.clone(),
            de_fora: true,
            faixas: vec![id],
            nome: "Zé".to_owned(),
        });
        assert_eq!(t.matches(&c).count(), 2, "{t}");
        assert!(
            t.contains("nome: nome:") && t.contains("de_fora: true") && !t.contains("Zé"),
            "{t}"
        );
    }

    #[test]
    fn codigo_de_erro_do_windows_fica() {
        let t = limpar(format_args!(
            "{} (0x{:08x})",
            "Acesso negado.".to_owned(),
            0x8007_0005_u32
        ));
        assert!(t.ends_with("(0x80070005)") && !t.contains("Acesso"), "{t}");
    }

    /// Um nome feito só de palavras técnicas ainda é um nome.
    #[test]
    fn nome_com_cara_de_erro_vira_codigo() {
        for n in [
            "Connection Lost",
            "Memory Stream Error",
            "The Open Range",
            "Remote Control Signal Lost",
        ] {
            let t = limpar(n.to_owned());
            assert!(t.starts_with("texto:"), "{n} → {t}");
        }
    }

    /// As letras de um código são sorteadas: podem formar um nome curto por acaso.
    fn sem_codigos(t: &str) -> String {
        t.split(':')
            .enumerate()
            .map(|(i, p)| if i > 0 { p.get(6..).unwrap_or("") } else { p })
            .collect()
    }

    #[test]
    fn o_do_programa_fica_e_o_de_fora_vira_codigo() {
        if cfg!(not(any(windows, target_os = "linux"))) {
            return;
        }
        for nome in [
            "Air", "Amor", "1989", "22", "É", "Björk", "東京", "Кино", "Timeout", "Home", "Yes", "a.b", "Erro",
        ] {
            let nome = nome.to_owned();
            for t in [
                limpar(format_args!("tocando {nome} agora")),
                limpar(format_args!("erro ({nome})")),
                limpar_debug(&(1, nome.clone(), "fixo")),
                limpar_debug(&vec![nome.clone()]),
                campo("faixa", &nome),
                campo("qualquer", &nome),
            ] {
                assert!(!sem_codigos(&t).contains(&nome), "{nome} em {t}");
            }
        }
        let t = limpar(format_args!("{} faixas em {:.1} s, {}", 12, 3.5, true));
        assert_eq!(t, "12 faixas em 3.5 s, true");
        assert_eq!(limpar_debug(&Some(42)), "Some(42)");
    }

    #[test]
    fn erro_conhecido_continua_legivel() {
        let e = String::from("connection to srv.exemplo.net refused: timed out (os error 10061)");
        let t = limpar(&e);
        assert!(
            t.contains("connection to") && t.contains("refused: timed out") && t.contains("error 10061"),
            "{t}"
        );
        assert!(!t.contains("exemplo"), "{t}");
        let e = std::io::Error::from_raw_os_error(2);
        let t = limpar(&e);
        assert!(
            t.contains("(os error 2)") || cfg!(not(any(windows, target_os = "linux"))),
            "{t}"
        );
    }

    #[test]
    fn ip_montado_em_pedacos_nao_passa() {
        let ip: std::net::SocketAddr = "192.168.7.31:2234".parse().unwrap();
        let v6: std::net::Ipv6Addr = "2804:14c:1:2:3:4:5:6".parse().unwrap();
        let t = limpar(format_args!("de {ip} e {v6}"));
        assert!(!t.contains("192.168") && !t.contains("2804"), "{t}");
    }

    #[test]
    fn segredo_nem_em_codigo() {
        assert_eq!(campo("senha", &"abc"), "oculto");
        assert_eq!(campo("token_do_site", &"abc"), "oculto");
        assert_eq!(campo("rastro", &"ab12.7".to_owned()), "ab12.7");
        assert_eq!(campo("rastro", &"Elis.7".to_owned()), "?");
    }
}
