//! A memória de bordo (AFAZERES, 2c): os últimos passos da pessoa e do app, na ordem, para um relato mostrar o
//! caminho até o problema. Fica em memória num nível mais detalhado que o arquivo de log, vai para
//! `logs/trilha.txt` a cada poucos segundos e, quando o app cai, junto com o rastro para `logs/queda.txt`.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use core_model::trava::Trava as _;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::Context;

/// Linhas guardadas em memória.
pub const LINHAS: usize = 2000;
/// Uma linha nunca passa disto (um erro com um JSON inteiro não toma a trilha).
const TAMANHO: usize = 600;
/// O alvo dos passos da pessoa (telas e ações), que abrem a linha do tempo de um relato.
pub const PASSO: &str = "passo";
/// O alvo do que o app do celular (Kotlin) anota.
pub const CELULAR: &str = "celular";

#[derive(Default)]
struct Estado {
    linhas: VecDeque<String>,
    sujo: bool,
    /// falhas já gravadas nesta sessão
    quedas: usize,
    pasta: Option<PathBuf>,
}

fn estado() -> &'static Mutex<Estado> {
    static E: OnceLock<Mutex<Estado>> = OnceLock::new();
    E.get_or_init(Default::default)
}

fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    // uma linha que entrou em pânico não pode calar a trilha: ela existe para esse momento
    f(&mut estado().trava())
}

/// Anota um passo: `passo("abriu Soulseek")`. Só nomes de telas e ações, nunca o que foi digitado.
pub fn passo(texto: &str) {
    tracing::info!(target: PASSO, "{texto}");
}

/// O nome de uma ação a partir do `Debug` dela, sem nada do conteúdo: `Slsk(Buscar("x"))` → `Slsk Buscar`.
/// Para de formatar assim que o nome acaba (uma lista de 50 mil faixas não custa nada).
pub fn nome_da_acao(a: &impl std::fmt::Debug) -> String {
    struct Nome {
        s: String,
        /// o que vier agora pode ser o nome de outra variante
        inicio: bool,
    }
    impl std::fmt::Write for Nome {
        fn write_str(&mut self, t: &str) -> std::fmt::Result {
            for c in t.chars() {
                if self.inicio {
                    if !c.is_ascii_uppercase() {
                        return Err(std::fmt::Error);
                    }
                    if !self.s.is_empty() {
                        self.s.push(' ');
                    }
                    self.s.push(c);
                    self.inicio = false;
                } else if c.is_ascii_alphanumeric() || c == '_' {
                    self.s.push(c);
                } else if c == '(' {
                    self.inicio = true;
                } else {
                    return Err(std::fmt::Error);
                }
            }
            Ok(())
        }
    }
    let mut n = Nome {
        s: String::new(),
        inicio: true,
    };
    let _ = write!(n, "{a:?}");
    n.s
}

/// A camada do `tracing` que enche a trilha.
pub struct Camada;

#[derive(Default)]
struct Campos {
    mensagem: String,
    resto: String,
}

impl Visit for Campos {
    fn record_debug(&mut self, campo: &Field, valor: &dyn std::fmt::Debug) {
        // de onde veio uma linha das bibliotecas que usam o `log`: só enche a trilha
        if campo.name().starts_with("log.") {
            return;
        }
        let _ = if campo.name() == "message" {
            write!(self.mensagem, "{valor:?}")
        } else {
            write!(self.resto, " {}={valor:?}", campo.name())
        };
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Camada {
    fn on_event(&self, ev: &tracing::Event<'_>, _: Context<'_, S>) {
        let mut c = Campos::default();
        ev.record(&mut c);
        let m = ev.metadata();
        let tipo = match *m.level() {
            _ if m.target() == PASSO => "PASSO",
            tracing::Level::ERROR => "ERRO",
            tracing::Level::WARN => "AVISO",
            _ => "app",
        };
        let parte = if tipo == "PASSO" {
            String::new()
        } else {
            format!(" [{}]", m.target().split("::").next().unwrap_or_default())
        };
        anotar(&format!("{tipo}{parte} {}{}", c.mensagem, c.resto));
    }
}

/// O que a trilha escuta: o app em detalhe, as bibliotecas de fora só quando avisam de algo.
pub fn filtro() -> tracing_subscriber::filter::Targets {
    use tracing::level_filters::LevelFilter as F;
    const NOSSOS: [&str; 15] = [
        PASSO,
        "engine",
        "sync",
        "slsk_client",
        "slsk_net",
        "slsk_proto",
        "core_audio",
        "core_library",
        "core_meta",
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

fn hora() -> String {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%d/%m %H:%M:%S%.3f")
        .to_string()
}

fn anotar(texto: &str) {
    let mut l = format!("{} ", hora());
    l.extend(
        texto
            .chars()
            .take(TAMANHO)
            .map(|c| if c.is_control() { ' ' } else { c }),
    );
    com(|e| {
        if e.linhas.len() >= LINHAS {
            e.linhas.pop_front();
        }
        e.linhas.push_back(l);
        e.sujo = true;
    });
}

/// A trilha desta sessão.
pub fn texto() -> String {
    com(|e| juntar(&e.linhas))
}

fn juntar(l: &VecDeque<String>) -> String {
    let mut s = String::with_capacity(l.iter().map(|x| x.len() + 1).sum());
    for x in l {
        s.push_str(x);
        s.push('\n');
    }
    s
}

fn arquivo_queda(pasta: &Path) -> PathBuf {
    pasta.join("queda.txt")
}

fn gravar() {
    let Some((p, t)) = com(|e| {
        let p = e.pasta.clone()?;
        std::mem::take(&mut e.sujo).then(|| (p, juntar(&e.linhas)))
    }) else {
        return;
    };
    let tmp = p.join("trilha.tmp");
    if std::fs::write(&tmp, t).is_ok() {
        let _ = std::fs::rename(&tmp, p.join("trilha.txt"));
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
            let rastro = std::backtrace::Backtrace::force_capture();
            registrar_queda(&format!("{i}\nna linha {}\n{rastro}", t.name().unwrap_or("?")));
            antes(i);
        }));
        #[cfg(windows)]
        nativa::ligar();
    });
    queda
}

/// Como [`ligar`], para o celular: devolve também a trilha da sessão anterior (o Android conta depois se ela acabou
/// num travamento). Um pânico do núcleo não derruba o app lá (vira um erro no Kotlin), então só é anotado; a queda
/// quem registra é o Kotlin.
pub fn ligar_no_celular(pasta: &Path) -> (Option<String>, String) {
    let anterior = std::fs::read(pasta.join("trilha.txt"))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let queda = comecar(pasta);
    static UMA: std::sync::Once = std::sync::Once::new();
    UMA.call_once(|| {
        let antes = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            tracing::error!("pânico no núcleo: {i}");
            antes(i);
        }));
    });
    (queda, anterior)
}

fn comecar(pasta: &Path) -> Option<String> {
    let _ = std::fs::create_dir_all(pasta);
    let q = arquivo_queda(pasta);
    let queda = std::fs::read(&q).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
    let _ = std::fs::remove_file(&q);
    com(|e| e.pasta = Some(pasta.to_owned()));
    static UMA: std::sync::Once = std::sync::Once::new();
    UMA.call_once(|| {
        let _ = std::thread::Builder::new().name("trilha".into()).spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(3));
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
    }

    unsafe extern "system" fn ao_cair(p: *const Ponteiros) -> i32 {
        // SAFETY: o Windows entrega ponteiros válidos durante a chamada (conferidos contra nulo)
        let (codigo, endereco) = unsafe {
            p.as_ref()
                .and_then(|p| p.registro.as_ref())
                .map_or((0, 0), |r| (r.codigo, r.endereco))
        };
        super::registrar_queda(&format!("exceção do Windows {codigo:#010x} em {endereco:#x}"));
        // 0: segue o caminho de sempre (o relatório de erros do Windows)
        0
    }

    pub fn ligar() {
        // SAFETY: a função vive o programa inteiro
        unsafe { SetUnhandledExceptionFilter(Some(ao_cair)) };
    }
}

/// Grava o rastro da falha com a trilha. Se o app sobreviver (a falha foi numa linha à parte), [`encerrar`] tira.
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
        let _ = std::fs::write(p, format!("{}{} QUEDA {rastro}\n", juntar(&e.linhas), hora()));
    } else if e.quedas < 20 {
        // uma falha puxa outra (o pânico dentro de uma função do Windows derruba o app com um segundo): a
        // primeira é a causa e nunca é coberta; das seguintes vai só o começo
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(p) {
            let curto: Vec<&str> = rastro.lines().take(3).collect();
            let _ = writeln!(f, "{} QUEDA {}", hora(), curto.join(" "));
        }
    }
    e.quedas += 1;
}

/// Grava já o que está em memória (o celular pode ser encerrado a qualquer momento).
pub fn gravar_ja() {
    gravar();
}

/// O app fechou pela vontade da pessoa: não houve queda.
pub fn encerrar() {
    gravar();
    if let Some(p) = com(|e| {
        e.quedas = 0;
        e.pasta.clone()
    }) {
        let _ = std::fs::remove_file(arquivo_queda(&p));
    }
}

/// O caminho até o problema numa linha: os últimos passos, com erros e avisos no meio.
pub fn linha_do_tempo(trilha: &str, quantos: usize) -> String {
    let mut v: Vec<String> = Vec::new();
    for l in trilha.lines().rev() {
        // "dd/mm HH:MM:SS.mmm TIPO texto"
        let mut p = l.splitn(4, ' ');
        let (Some(_), Some(h), Some(tipo), Some(resto)) = (p.next(), p.next(), p.next(), p.next()) else {
            continue;
        };
        if !matches!(tipo, "PASSO" | "ERRO" | "AVISO" | "QUEDA") {
            continue;
        }
        let h = h.split('.').next().unwrap_or(h);
        let curto: String = resto.chars().take(120).collect();
        v.push(if tipo == "PASSO" {
            format!("{h} {curto}")
        } else {
            format!("{h} {tipo} {curto}")
        });
        if v.len() >= quantos {
            break;
        }
    }
    v.reverse();
    v.join(" › ")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    enum A {
        Slsk(B),
        Ir(B),
        Tocar { ids: Vec<u8> },
        Nome(String),
    }
    #[derive(Debug)]
    #[allow(dead_code)]
    enum B {
        Buscar(String),
        Config,
    }

    #[test]
    fn a_acao_vai_so_com_o_nome() {
        for (a, n) in [
            (A::Slsk(B::Buscar("segredo".into())), "Slsk Buscar"),
            (A::Ir(B::Config), "Ir Config"),
            (A::Tocar { ids: vec![1, 2] }, "Tocar"),
            (A::Nome("Segredo".into()), "Nome"),
        ] {
            assert_eq!(nome_da_acao(&a), n);
        }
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
    }

    /// A trilha é uma só no processo: tudo o que mexe nela fica neste teste.
    #[test]
    fn guarda_o_fim_e_conta_a_queda() {
        use tracing_subscriber::Layer as _;
        use tracing_subscriber::prelude::*;
        let d = std::env::temp_dir().join(format!("trilha_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let sub = tracing_subscriber::registry().with(Camada.with_filter(filtro()));
        tracing::subscriber::with_default(sub, || {
            passo("primeiro de todos");
            for i in 0..LINHAS + 5 {
                tracing::debug!(target: "engine", numero = i, "detalhe");
            }
            tracing::info!(target: "iroh", "conversa de fora");
            tracing::warn!(target: "iroh", "aviso de fora");
            passo("abriu\nSoulseek");
        });
        let t = texto();
        assert_eq!(t.lines().count(), LINHAS);
        assert!(!t.contains("primeiro de todos") && !t.contains("conversa de fora"));
        assert!(t.contains("AVISO [iroh] aviso de fora") && t.contains("PASSO abriu Soulseek"));

        assert_eq!(ligar(&d), None);
        registrar_queda("índice fora do vetor");
        registrar_queda("panic in a function that cannot unwind");
        let q = ligar(&d).expect("a queda da sessão anterior");
        assert!(q.contains("PASSO abriu Soulseek") && q.contains("QUEDA índice fora do vetor"));
        assert!(q.contains("QUEDA panic in a function"), "a causa e a consequência");
        assert_eq!(ligar(&d), None, "contada uma vez");
        encerrar();
        registrar_queda("numa linha à parte");
        encerrar();
        assert_eq!(ligar(&d), None, "fechou direito: não é queda");
        let (queda, anterior) = ligar_no_celular(&d);
        assert!(queda.is_none() && anterior.contains("PASSO abriu Soulseek"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
