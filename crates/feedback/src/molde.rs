//! As mensagens que o registro conhece: as do próprio código (`moldes.txt`, gerado por `tools/dev/moldes.py`), as do
//! sistema e das bibliotecas (`conhecidas.txt`) e as que o sistema dá para cada número de erro.
//!
//! A frase inteira tem de conferir. O que é fixo no molde fica; cada trecho variável vira código, a não ser que o
//! molde diga que ali vem um número, uma classe ou outra mensagem, que passa pela mesma limpeza.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, RwLock};

use crate::codigo;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Vaga {
    /// não se sabe o que é: código
    Nome,
    Mensagem,
    Numero,
    /// o que vem depois de `0x`
    Hexa,
    Classe,
    Variante,
    Coluna,
}

#[derive(Debug)]
enum Parte {
    Fixo(String),
    Vaga(Vaga),
}

type Molde = Vec<Parte>;

#[derive(Default)]
struct Indice {
    /// pelas primeiras letras do começo fixo
    por_comeco: HashMap<String, Vec<Molde>>,
    /// começam por um trecho variável
    soltos: Vec<Molde>,
}

/// Quantas letras do começo fixo servem de chave.
const CHAVE: usize = 3;

fn chave(t: &str) -> String {
    t.chars().take(CHAVE).collect()
}

/// O que vem num trecho do código pelo nome da variável: `{e}`, `{n}`…
fn vaga_do_codigo(nome: &str, antes: &str, fim: bool) -> Vaga {
    let nome = nome.split(':').next().unwrap_or_default();
    match nome {
        "e" | "err" | "erro" | "error" | "motivo" | "message" | "msg" => Vaga::Mensagem,
        "n" | "nn" | "total" | "quantas" | "quantos" | "bits" | "canais" | "hz" | "khz" | "ms" | "mb" | "status"
        | "porta" | "responseCode" | "taxa" => Vaga::Numero,
        "" | "0" | "1" if fim && antes.ends_with(": ") => Vaga::Mensagem,
        _ => Vaga::Nome,
    }
}

fn vaga_escrita(nome: &str, antes: &str) -> Vaga {
    match nome {
        "e" => Vaga::Mensagem,
        "n" => Vaga::Numero,
        "c" => Vaga::Classe,
        "k" => Vaga::Variante,
        "q" => Vaga::Coluna,
        _ if antes.ends_with("0x") => Vaga::Hexa,
        _ => Vaga::Nome,
    }
}

fn ler(l: &str, do_codigo: bool) -> Molde {
    let mut v = Molde::new();
    let mut fixo = String::new();
    let mut r = l;
    while let Some(i) = r.find(['{', '}']) {
        fixo.push_str(&r[..i]);
        let resto = &r[i..];
        if do_codigo && (resto.starts_with("{{") || resto.starts_with("}}")) {
            fixo.push_str(&resto[..1]);
            r = &resto[2..];
            continue;
        }
        let nome = resto.strip_prefix('{').and_then(|x| x.split_once('}')).map(|(n, _)| n);
        // uma chave do próprio texto (`Os { code: …`)
        let Some(nome) = nome.filter(|n| !n.contains([' ', '{', '"'])) else {
            fixo.push_str(&resto[..1]);
            r = &resto[1..];
            continue;
        };
        r = &resto[nome.len() + 2..];
        let vaga = if do_codigo {
            vaga_do_codigo(nome, &fixo, r.trim_end_matches([')', '.']).is_empty())
        } else {
            vaga_escrita(nome, &fixo)
        };
        if !fixo.is_empty() {
            v.push(Parte::Fixo(std::mem::take(&mut fixo)));
        } else if !v.is_empty() {
            // duas vagas coladas: não há como separar
            continue;
        }
        v.push(Parte::Vaga(vaga));
    }
    fixo.push_str(r);
    if !fixo.is_empty() {
        v.push(Parte::Fixo(fixo));
    }
    v
}

fn montar(idioma: &str) -> Indice {
    let mut i = Indice::default();
    let mut vistos = HashSet::new();
    let mut por = |l: &str, do_codigo: bool| {
        // o texto de fora chega com os espaços juntos
        let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() || !vistos.insert(l.clone()) {
            return;
        }
        let m = ler(&l, do_codigo);
        let fixas: usize = m
            .iter()
            .map(|p| if let Parte::Fixo(t) = p { t.trim().len() } else { 0 })
            .sum();
        // quase só variável: conferiria com qualquer coisa
        if fixas < 4 && !matches!(m.first(), Some(Parte::Fixo(_))) {
            return;
        }
        match m.first() {
            Some(Parte::Fixo(t)) => i.por_comeco.entry(chave(t)).or_default().push(m),
            _ => i.soltos.push(m),
        }
    };
    for l in include_str!("conhecidas.txt").lines().filter(|l| !l.starts_with('#')) {
        por(l, false);
    }
    for l in include_str!("moldes.txt").lines() {
        por(l, true);
        if idioma != "pt-BR" {
            let t = i18n::traduzir(l);
            if t != l {
                por(&t, true);
            }
        }
    }
    // o mais específico primeiro
    let peso = |m: &Molde| {
        let fixas: usize = m.iter().map(|p| if let Parte::Fixo(t) = p { t.len() } else { 0 }).sum();
        std::cmp::Reverse(fixas)
    };
    i.por_comeco.values_mut().for_each(|v| v.sort_by_key(peso));
    i.soltos.sort_by_key(peso);
    i
}

fn indice() -> Arc<Indice> {
    static I: RwLock<Option<(&'static str, Arc<Indice>)>> = RwLock::new(None);
    let idioma = i18n::atual();
    // trava-direta: só guarda um índice pronto, e é lida também dentro de uma queda
    let ja = I.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, i)) = ja.as_ref().filter(|(d, _)| *d == idioma) {
        return i.clone();
    }
    drop(ja);
    let novo = Arc::new(montar(idioma));
    // trava-direta: idem
    *I.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((idioma, novo.clone()));
    novo
}

/// Monta o índice já: a primeira falha não espera por ele.
pub(crate) fn preparar() {
    indice();
    do_sistema();
}

/// O texto que o sistema dá para cada número de erro, no idioma dele.
fn do_sistema() -> &'static HashSet<String> {
    static S: OnceLock<HashSet<String>> = OnceLock::new();
    S.get_or_init(|| {
        #[cfg(windows)]
        let codigos = (1..=330)
            .chain(995..=1300)
            .chain(1400..=1470)
            .chain(1700..=1830)
            .chain(10004..=10113)
            .chain(11001..=11031)
            .chain(
                [
                    // COM, DXGI, WASAPI e o acesso ao disco
                    0x8000_4001_u32,
                    0x8000_4002,
                    0x8000_4004,
                    0x8000_4005,
                    0x8000_FFFF,
                    0x8001_0106,
                    0x8001_0108,
                    0x8004_0154,
                    0x8007_0002,
                    0x8007_0003,
                    0x8007_0005,
                    0x8007_0006,
                    0x8007_000E,
                    0x8007_0020,
                    0x8007_0057,
                    0x8007_007E,
                    0x8007_0490,
                    0x887A_0001,
                    0x887A_0002,
                    0x887A_0004,
                    0x887A_0005,
                    0x887A_0006,
                    0x887A_0007,
                    0x887A_0020,
                    0x887A_0022,
                    0x887A_0026,
                    0x887A_002B,
                    0x887A_002D,
                    0x8889_0004,
                    0x8889_0008,
                    0x8889_000A,
                    0x8889_000E,
                    0x8889_0010,
                    0x8889_0019,
                ]
                .map(|c| c as i32),
            );
        #[cfg(not(windows))]
        let codigos = 1..=133;
        codigos
            .filter_map(|c| {
                let t = std::io::Error::from_raw_os_error(c).to_string();
                let t = t
                    .rsplit_once(" (os error ")?
                    .0
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                (!t.is_empty()).then_some(t)
            })
            .collect()
    })
}

/// Os tipos de erro do Rust, como o `Debug` os escreve, e os números de erro do Android.
const VARIANTES: &[&str] = &[
    "NotFound",
    "PermissionDenied",
    "ConnectionRefused",
    "ConnectionReset",
    "HostUnreachable",
    "NetworkUnreachable",
    "ConnectionAborted",
    "NotConnected",
    "AddrInUse",
    "AddrNotAvailable",
    "NetworkDown",
    "BrokenPipe",
    "AlreadyExists",
    "WouldBlock",
    "NotADirectory",
    "IsADirectory",
    "DirectoryNotEmpty",
    "ReadOnlyFilesystem",
    "StaleNetworkFileHandle",
    "InvalidInput",
    "InvalidData",
    "TimedOut",
    "WriteZero",
    "StorageFull",
    "NotSeekable",
    "QuotaExceeded",
    "FileTooLarge",
    "ResourceBusy",
    "Deadlock",
    "CrossesDevices",
    "InvalidFilename",
    "Interrupted",
    "Unsupported",
    "UnexpectedEof",
    "OutOfMemory",
    "Other",
    "Uncategorized",
];

/// Nomes de classe, de método e assinaturas: cada palavra começa por um pacote conhecido ou é um tipo da linguagem.
fn classe(t: &str) -> bool {
    const PACOTES: [&str; 14] = [
        "java.",
        "javax.",
        "kotlin.",
        "kotlinx.",
        "android.",
        "androidx.",
        "app.audiophile.",
        "uniffi.",
        "com.google.",
        "com.android.",
        "dalvik.",
        "libcore.",
        "sun.",
        "org.json.",
    ];
    const TIPOS: [&str; 10] = [
        "void", "int", "long", "boolean", "float", "double", "byte", "char", "short", "null",
    ];
    let mut algum = false;
    let bom = t
        .split([' ', ',', '(', ')', '<', '>'])
        .map(|p| p.trim_end_matches("[]"))
        .filter(|p| !p.is_empty())
        .all(|p| {
            let nosso = PACOTES.iter().any(|k| p.starts_with(k))
                && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"._$-".contains(&c));
            // um pacote sozinho não é uma classe
            algum |= nosso
                && p.split(['.', '$'])
                    .any(|x| x.starts_with(|c: char| c.is_ascii_uppercase()));
            nosso || TIPOS.contains(&p)
        });
    bom && algum
}

fn vaga(tipo: Vaga, t: &str, fundo: u8) -> Option<String> {
    let codigo = |t: &str| {
        if t.is_empty() {
            String::new()
        } else {
            codigo::de("texto", t).to_string()
        }
    };
    match tipo {
        Vaga::Nome => Some(codigo(t)),
        Vaga::Mensagem => {
            let mut s = String::new();
            // o espaço antes da mensagem é do molde
            if t.starts_with(' ') {
                s.push(' ');
            }
            crate::limpo::mensagem(&mut s, t.trim(), fundo + 1, 1);
            Some(s)
        }
        Vaga::Numero => {
            let n = t.strip_prefix('-').unwrap_or(t);
            (!n.is_empty()
                && n.len() <= 20
                && n.bytes().all(|c| c.is_ascii_digit() || c == b'.' || c == b',')
                && n.bytes().filter(|c| !c.is_ascii_digit()).count() <= 1)
                .then(|| t.to_owned())
        }
        Vaga::Hexa => {
            (t.len() <= 16 && !t.is_empty() && t.bytes().all(|c| c.is_ascii_hexdigit())).then(|| t.to_owned())
        }
        Vaga::Classe => classe(t).then(|| t.to_owned()),
        Vaga::Variante => VARIANTES.contains(&t).then(|| t.to_owned()),
        Vaga::Coluna => t
            .split(", ")
            .all(|c| c.contains('.') && c.bytes().all(|b| b.is_ascii_lowercase() || b"_.".contains(&b)))
            .then(|| t.to_owned()),
    }
}

/// Confere `t` com as partes, da esquerda para a direita. `tentativas` limita o vaivém num texto comprido.
fn partes(p: &[Parte], t: &str, fundo: u8, tentativas: &mut u32) -> Option<String> {
    let Some((uma, resto)) = p.split_first() else {
        return t.is_empty().then(String::new);
    };
    match uma {
        Parte::Fixo(f) => {
            let r = partes(resto, t.strip_prefix(f.as_str())?, fundo, tentativas)?;
            Some(format!("{f}{r}"))
        }
        Parte::Vaga(tipo) => {
            let Some(Parte::Fixo(f)) = resto.first() else {
                return vaga(*tipo, t, fundo);
            };
            for (i, _) in t.match_indices(f.as_str()) {
                *tentativas = tentativas.checked_sub(1)?;
                // o resto primeiro: é barato e quase sempre é ele que não confere
                if let Some(r) = partes(resto, &t[i..], fundo, tentativas)
                    && let Some(v) = vaga(*tipo, &t[..i], fundo)
                {
                    return Some(v + &r);
                }
            }
            None
        }
    }
}

fn casar_so(i: &Indice, t: &str, fundo: u8) -> Option<String> {
    let mut tentativas = 50;
    let v = i.por_comeco.get(&chave(t))?;
    v.iter().find_map(|m| partes(m, t, fundo, &mut tentativas))
}

/// A mensagem com a causa legível, se é uma das conhecidas. `t` vem com os espaços juntos.
pub(crate) fn casar(t: &str, fundo: u8) -> Option<String> {
    if fundo > 6 || t.is_empty() {
        return None;
    }
    if do_sistema().contains(t) {
        return Some(t.to_owned());
    }
    // `java.net.SocketTimeoutException: timeout`, e a classe sozinha
    let (c, resto) = t.split_once(": ").unwrap_or((t, ""));
    if !c.contains(' ') && classe(c) {
        return Some(if resto.is_empty() {
            c.to_owned()
        } else {
            format!("{c}: {}", vaga(Vaga::Mensagem, resto, fundo)?)
        });
    }
    let i = indice();
    let mut tentativas = 200;
    // um começo fixo pode ter menos letras que a chave
    let k = chave(t);
    let comeco = k.char_indices().map(|(n, c)| &k[..n + c.len_utf8()]);
    comeco
        .rev()
        .filter_map(|k| i.por_comeco.get(k))
        .flatten()
        .chain(&i.soltos)
        .find_map(|m| partes(m, t, fundo, &mut tentativas))
        .or_else(|| {
            // uma corrente (`o que fazia: por quê: por quê`): o começo tem de ser conhecido
            let (a, b) = t.split_once(": ")?;
            (a.contains(' ')).then_some(())?;
            let a = casar_so(&i, a, fundo)?;
            Some(format!("{a}: {}", vaga(Vaga::Mensagem, b, fundo)?))
        })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::limpo;

    /// As mensagens que os relatos perderam, e outras de cada biblioteca: a causa inteira fica.
    #[test]
    fn a_causa_fica() {
        for t in [
            "shell-induced crash",
            "sem contato com o PC",
            "sem contato com o PC: timed out",
            "sem contato com o PC: canal: connection lost",
            "a faixa não está mais na coleção do PC",
            "o PC não está conectado ao Soulseek",
            "Response code: 404",
            "HTTP 403",
            "java.net.SocketTimeoutException: timeout",
            "client error (Connect): connection error: timed out",
            "I/O error: timed out",
            "timed out",
            "Software caused connection abort",
            "user request after error: Input dispatching timed out (Application does not have a focused window)",
            "called `Result::unwrap()` on an `Err` value: Os { code: 5, kind: PermissionDenied, message: \"timed out\" }",
            "index out of bounds: the len is 3 but the index is 5",
            "UNIQUE constraint failed: playlists.nome",
            "class java.lang.String cannot be cast to class android.os.Parcelable",
            "Attempt to invoke virtual method 'int java.util.List.size()' on a null object reference",
        ] {
            assert_eq!(limpo::erro(t.to_owned()), t);
        }
        #[cfg(windows)]
        for n in [
            5,
            32,
            10_013,
            10_054,
            10_060,
            10_061,
            0x887A_002D_u32 as i32,
            0x8889_0004_u32 as i32,
        ] {
            let e = std::io::Error::from_raw_os_error(n).to_string();
            assert!(!limpo::erro(&e).contains("texto:"), "{} de {e}", limpo::erro(&e));
        }
    }

    /// O trecho variável é sempre código, também quando o nome é um pedaço de molde.
    #[test]
    fn o_variavel_vira_codigo() {
        const NOMES: [&str; 22] = [
            "Zé",
            "Sade",
            "1989",
            "22",
            "U2",
            "夜",
            "Ночь",
            "ليل",
            "Kid A",
            "was already used",
            "\" was already used. If",
            "sem contato",
            "sem contato com o PC",
            "Connection Lost",
            "connection",
            "Timeout",
            "crash",
            "not responding",
            "java.lang",
            "my.song.mp3",
            "o PC",
            "Os { code",
        ];
        for n in NOMES {
            for m in [
                "Key \"@\" was already used. If you are using LazyColumn/Row please make sure you provide a unique key for each item.",
                "Input dispatching timed out (@ is not responding. Waited 5001ms for @)",
                "Unable to resolve host \"@\": No address associated with hostname",
                "@: open failed: ENOENT (No such file or directory)",
                "Expected literal value at character 3 of @",
                "no such table: @",
                "No value for @",
                "byte index 3 is not a char boundary; it is inside 'é' (bytes 2..4) of `@`",
            ] {
                // um arquivo com o nome de uma mensagem inteira nossa: não há como distinguir, nem o que ele diga
                if n == "sem contato com o PC" && m.starts_with('@') {
                    continue;
                }
                let t = limpo::erro(m.replace('@', n));
                let sem = regra_sem_codigos(&t);
                let fixo = m.replace('@', "");
                assert!(!sem.contains(n) || fixo.contains(n), "{n:?} em {t}");
                if fixo.contains(n) {
                    assert_eq!(sem.matches(n).count(), fixo.matches(n).count(), "{n:?} em {t}");
                }
            }
        }
        let t = limpo::erro("Key \"Elis\" was already used. If you are using LazyColumn/Row please make sure you provide a unique key for each item.".to_owned());
        assert!(
            t.starts_with("Key \"texto:") && t.contains("\" was already used. If you are using LazyColumn/Row"),
            "{t}"
        );
    }

    fn regra_sem_codigos(t: &str) -> String {
        t.split(':')
            .enumerate()
            .map(|(i, p)| {
                if i > 0 && !p.starts_with(' ') {
                    p.get(6..).unwrap_or("")
                } else {
                    p
                }
            })
            .collect::<Vec<_>>()
            .join("")
    }

    /// Um texto que não se sabe se é um erro só é reconhecido com três palavras ou mais, e na forma exata.
    #[test]
    fn nome_solto_nao_e_mensagem() {
        for n in [
            "timed out",
            "crash",
            "Timeout",
            "connection lost",
            "Key",
            "sem cache",
            "Broken pipe",
            "Ao mesmo tempo",
        ] {
            let t = limpo::limpar(format_args!("tocando {}", n.to_owned()));
            assert!(t.starts_with("tocando texto:"), "{t}");
        }
        // o que não confere diz ao menos o tamanho
        let t = limpo::erro("Uma Frase De Fora Qualquer".to_owned());
        assert!(t.starts_with("texto:") && t.ends_with("(26l_5p)"), "{t}");
    }

    /// Todo molde do código confere com ele mesmo, com um nome em cada variável.
    #[test]
    fn todo_molde_nosso_e_reconhecido() {
        let mut ruins = Vec::new();
        for l in include_str!("moldes.txt").lines() {
            let mut t = String::new();
            for p in ler(l, true) {
                t.push_str(&match p {
                    Parte::Fixo(f) => f,
                    Parte::Vaga(Vaga::Numero) => "12".into(),
                    Parte::Vaga(_) => "Beltrana".into(),
                });
            }
            let s = limpo::erro(&t);
            if !s.contains(' ') || s.contains("Beltrana") {
                ruins.push(format!("{l} → {s}"));
            }
        }
        assert!(ruins.is_empty(), "{}:\n{}", ruins.len(), ruins.join("\n"));
    }
}
