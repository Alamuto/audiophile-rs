//! Idiomas (R7.12). O texto em português fica no código, como sempre esteve: `tr!("Completar o álbum")`.
//! A chave do catálogo é gerada dele (`t-` + FNV-1a de 32 bits em hexadecimal), então mudar uma frase em
//! português cria uma chave nova e a tradução antiga aparece como faltando — de propósito.
//!
//! Os catálogos são arquivos Fluent (`catalogos/<idioma>.ftl`) embutidos no binário, gerados e mantidos por
//! `tools/i18n/extrair.py`, que varre o Rust e o Kotlin atrás de `tr!`/`trf!`/`tr(`/`trf(`. Variáveis
//! vão entre chaves no português (`{nome}`) e viram `{ $nome }` no Fluent. Sem tradução, vale o
//! português. O celular usa os mesmos catálogos pelo núcleo (`mobile-ffi`).

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};

/// Os idiomas que o app oferece: código BCP 47, nome no próprio idioma, catálogo.
/// R8.10: além de português e inglês, os 23 outros idiomas do Dopamine, traduzidos por máquina e marcados
/// "a revisar" (o topo de cada `.ftl` diz isso; `a_revisar` diz quais são).
pub const IDIOMAS: &[(&str, &str, &str)] = &[
    ("pt-BR", "Português (Brasil)", ""),
    ("en", "English", include_str!("../catalogos/en.ftl")),
    ("ar", "العربية", include_str!("../catalogos/ar.ftl")),
    ("bg", "Български", include_str!("../catalogos/bg.ftl")),
    ("cs", "Čeština", include_str!("../catalogos/cs.ftl")),
    ("de", "Deutsch", include_str!("../catalogos/de.ftl")),
    ("el", "Ελληνικά", include_str!("../catalogos/el.ftl")),
    ("es", "Español", include_str!("../catalogos/es.ftl")),
    ("fa", "فارسی", include_str!("../catalogos/fa.ftl")),
    ("fr", "Français", include_str!("../catalogos/fr.ftl")),
    ("he", "עברית", include_str!("../catalogos/he.ftl")),
    ("hr", "Hrvatski", include_str!("../catalogos/hr.ftl")),
    ("it", "Italiano", include_str!("../catalogos/it.ftl")),
    ("ja-JP", "日本語", include_str!("../catalogos/ja-JP.ftl")),
    ("ko", "한국어", include_str!("../catalogos/ko.ftl")),
    ("ku", "Kurdî", include_str!("../catalogos/ku.ftl")),
    ("nl", "Nederlands", include_str!("../catalogos/nl.ftl")),
    ("pl", "Polski", include_str!("../catalogos/pl.ftl")),
    ("pt-PT", "Português (Portugal)", include_str!("../catalogos/pt-PT.ftl")),
    ("ru", "Русский", include_str!("../catalogos/ru.ftl")),
    ("sv", "Svenska", include_str!("../catalogos/sv.ftl")),
    ("tr", "Türkçe", include_str!("../catalogos/tr.ftl")),
    ("vi", "Tiếng Việt", include_str!("../catalogos/vi.ftl")),
    ("zh-CN", "简体中文", include_str!("../catalogos/zh-CN.ftl")),
    ("zh-TW", "繁體中文", include_str!("../catalogos/zh-TW.ftl")),
];

/// Os idiomas cuja tradução ninguém revisou ainda (o seletor mostra isso ao lado do nome).
pub fn a_revisar(codigo: &str) -> bool {
    !matches!(codigo, "pt-BR" | "en")
}

/// Os que se escrevem da direita para a esquerda.
pub fn da_direita(codigo: &str) -> bool {
    matches!(codigo, "ar" | "fa" | "he")
}

static SEM_DIREITA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// R8.10: o GPUI ainda não ordena texto da direita para a esquerda (as letras saem em ordem invertida), então
/// o PC chama isto no começo e esses idiomas somem do seletor e da escolha automática (questionário da R8,
/// item 11). O celular mostra os três normalmente.
pub fn sem_escrita_da_direita() {
    SEM_DIREITA.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Os idiomas que este app oferece (`IDIOMAS` menos os que ele não consegue mostrar).
pub fn oferecidos() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    let sem = SEM_DIREITA.load(std::sync::atomic::Ordering::Relaxed);
    IDIOMAS.iter().filter(move |(k, ..)| !(sem && da_direita(k)))
}

/// A chave de uma frase em português.
pub const fn chave_u32(pt: &str) -> u32 {
    let b = pt.as_bytes();
    let mut h: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < b.len() {
        h ^= b[i] as u32;
        h = h.wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

pub fn chave(pt: &str) -> String {
    format!("t-{:08x}", chave_u32(pt))
}

struct Estado {
    codigo: &'static str,
    bundle: Option<FluentBundle<FluentResource>>,
    /// traduções simples já resolvidas, vazadas uma vez por frase e idioma (`&'static str` serve em
    /// qualquer lugar onde o português servia)
    cache: HashMap<u32, &'static str>,
}

static ESTADO: LazyLock<RwLock<Estado>> = LazyLock::new(|| {
    RwLock::new(Estado {
        codigo: "pt-BR",
        bundle: None,
        cache: HashMap::new(),
    })
});

/// O idioma do sistema, entre os oferecidos (senão português).
pub fn do_sistema() -> &'static str {
    let loc = sys_locale::get_locale().unwrap_or_default();
    escolher(&loc)
}

/// O melhor dos oferecidos para um código qualquer ("en-US" → "en", "pt" → "pt-BR"); um idioma que este app
/// não mostra vira inglês.
pub fn escolher(codigo: &str) -> &'static str {
    let k = escolher_entre_todos(codigo);
    if da_direita(k) && SEM_DIREITA.load(std::sync::atomic::Ordering::Relaxed) {
        "en"
    } else {
        k
    }
}

fn escolher_entre_todos(codigo: &str) -> &'static str {
    let c = codigo.replace('_', "-").to_ascii_lowercase();
    // chinês: tradicional em Taiwan, Hong Kong, Macau e quando o código diz "Hant"; senão simplificado
    if c == "zh" || c.starts_with("zh-") {
        let trad = ["-tw", "-hk", "-mo", "-hant"].iter().any(|s| c.contains(s));
        return if trad { "zh-TW" } else { "zh-CN" };
    }
    if let Some((k, ..)) = IDIOMAS.iter().find(|(k, ..)| k.to_ascii_lowercase() == c) {
        return k;
    }
    let base = c.split('-').next().unwrap_or("");
    IDIOMAS
        .iter()
        .find(|(k, ..)| k.split('-').next().is_some_and(|b| b.eq_ignore_ascii_case(base)))
        .map_or("pt-BR", |(k, ..)| k)
}

/// Troca o idioma ("sistema" segue o do aparelho). Devolve o código em uso.
pub fn definir(codigo: &str) -> &'static str {
    let alvo = if codigo.is_empty() || codigo == "sistema" {
        do_sistema()
    } else {
        escolher(codigo)
    };
    let mut e = ESTADO.write().unwrap_or_else(|p| p.into_inner());
    if e.codigo == alvo && (alvo == "pt-BR" || e.bundle.is_some()) {
        return alvo;
    }
    e.codigo = alvo;
    e.cache.clear();
    e.bundle = IDIOMAS.iter().find(|(k, ..)| *k == alvo).and_then(|(k, _, ftl)| {
        if ftl.is_empty() {
            return None;
        }
        let lang: unic_langid::LanguageIdentifier = k.parse().ok()?;
        let res = FluentResource::try_new((*ftl).to_owned()).unwrap_or_else(|(r, _)| r);
        let mut b = FluentBundle::new_concurrent(vec![lang]);
        b.set_use_isolating(false);
        let _ = b.add_resource(res);
        Some(b)
    });
    alvo
}

pub fn atual() -> &'static str {
    ESTADO.read().unwrap_or_else(|p| p.into_inner()).codigo
}

/// Os idiomas que escrevem números como o inglês: 1,234.5
fn numeros_ingleses(codigo: &str) -> bool {
    let base = codigo.split(['-', '_']).next().unwrap_or(codigo);
    matches!(base, "en" | "ja" | "ko" | "zh" | "he" | "ar" | "fa" | "ku")
}

/// Os que separam os milhares com espaço (fino, que não quebra): 1 234,5
fn milhar_com_espaco(codigo: &str) -> bool {
    let base = codigo.split(['-', '_']).next().unwrap_or(codigo);
    matches!(base, "fr" | "cs" | "pl" | "ru" | "sv" | "bg" | "uk")
}

/// A vírgula decimal do idioma atual ("," no português, "." no inglês).
pub fn virgula() -> &'static str {
    if numeros_ingleses(atual()) { "." } else { "," }
}

/// O separador de milhar do idioma atual ("." no português, "," no inglês, espaço fino no francês).
pub fn separador_milhar() -> &'static str {
    let c = atual();
    if numeros_ingleses(c) {
        ","
    } else if milhar_com_espaco(c) {
        "\u{202F}"
    } else {
        "."
    }
}

/// Um inteiro com o separador de milhar do idioma (4827 → "4.827" / "4,827").
pub fn milhar(n: u64) -> String {
    let s = n.to_string();
    let sep = separador_milhar();
    let mut out = String::with_capacity(s.len() + s.len() / 3 * sep.len());
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(ch);
    }
    out
}

static LONGO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bancada de testes: o pseudo-idioma longo. Cada frase sai uns 40% maior, com letras acentuadas e entre
/// `⟦` e `⟧`, para a varredura achar o texto que não cabe (sem o `⟧` no fim, o texto foi cortado).
#[cfg(feature = "bancada")]
pub fn pseudo_longo(sim: bool) {
    LONGO.store(sim, std::sync::atomic::Ordering::Relaxed);
    ESTADO.write().unwrap_or_else(|p| p.into_inner()).cache.clear();
}

/// Se o pseudo-idioma longo está ligado (sempre falso sem a feature `bancada`).
fn longo() -> bool {
    cfg!(feature = "bancada") && LONGO.load(std::sync::atomic::Ordering::Relaxed)
}

/// O texto no pseudo-idioma longo (veja [`pseudo_longo`]).
pub fn alongar(s: &str) -> String {
    // um texto já alongado (traduzido duas vezes, como faz o `tr` de um rótulo que já veio traduzido)
    // fica como está: no idioma de verdade a segunda tradução também não muda nada
    if s.starts_with('⟦') {
        return s.to_owned();
    }
    let mut o = String::with_capacity(s.len() * 2 + 8);
    o.push('⟦');
    let mut letras = 0usize;
    let mut chave = 0usize;
    for c in s.chars() {
        // as variáveis `{x}` ficam como estão
        match c {
            '{' => chave += 1,
            '}' => chave = chave.saturating_sub(1),
            _ => {}
        }
        if chave == 0 && c.is_alphabetic() {
            letras += 1;
        }
        o.push(if chave > 0 {
            c
        } else {
            match c {
                'a' => 'á',
                'e' => 'ê',
                'i' => 'ï',
                'o' => 'ö',
                'u' => 'ü',
                'A' => 'Å',
                'E' => 'É',
                'O' => 'Ø',
                c => c,
            }
        });
    }
    for i in 0..letras * 2 / 5 {
        o.push(if i % 2 == 0 { 'x' } else { 'w' });
    }
    o.push('⟧');
    o
}

/// Uma frase sem variáveis.
pub fn tr(pt: &'static str) -> &'static str {
    let k = chave_u32(pt);
    if longo() {
        let mut e = ESTADO.write().unwrap_or_else(|p| p.into_inner());
        if let Some(s) = e.cache.get(&k) {
            return s;
        }
        let feito: &'static str = Box::leak(alongar(pt).into_boxed_str());
        e.cache.insert(k, feito);
        return feito;
    }
    {
        let e = ESTADO.read().unwrap_or_else(|p| p.into_inner());
        if e.bundle.is_none() {
            return pt;
        }
        if let Some(s) = e.cache.get(&k) {
            return s;
        }
    }
    let mut e = ESTADO.write().unwrap_or_else(|p| p.into_inner());
    let feito = formatar(&e, k, None).map_or(pt, |s| &*Box::leak(s.into_boxed_str()));
    e.cache.insert(k, feito);
    feito
}

/// Uma frase vinda de fora do código (o celular): o mesmo que `tr`, mas devolve `String`.
pub fn traduzir(pt: &str) -> String {
    if longo() {
        return alongar(pt);
    }
    let e = ESTADO.read().unwrap_or_else(|p| p.into_inner());
    match formatar(&e, chave_u32(pt), None) {
        // sem argumentos o Fluent escreve `{$x}`: volta ao `{x}` do português
        Some(s) => s.replace("{$", "{"),
        None => pt.to_owned(),
    }
}

/// Uma frase com variáveis: `trf("Completar a discografia de {a}", &[("a", &nome)])`.
pub fn trf(pt: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let e = ESTADO.read().unwrap_or_else(|p| p.into_inner());
    let mut fa = FluentArgs::new();
    for (n, v) in args {
        // sempre texto: o número já vem formatado do jeito do app ("007", "3,5"), e o Fluent o reescreveria
        fa.set(*n, FluentValue::from(v.to_string()));
    }
    if let Some(s) = formatar(&e, chave_u32(pt), Some(&fa)) {
        return s;
    }
    // sem tradução: o próprio português, com as variáveis no lugar
    let mut s = if longo() { alongar(pt) } else { pt.to_owned() };
    for (n, v) in args {
        s = s.replace(&format!("{{{n}}}"), &v.to_string());
    }
    s
}

fn formatar(e: &Estado, k: u32, args: Option<&FluentArgs>) -> Option<String> {
    let b = e.bundle.as_ref()?;
    let id = format!("t-{k:08x}");
    let m = b.get_message(&id)?;
    let p = m.value()?;
    let mut erros = Vec::new();
    let s = b.format_pattern(p, args, &mut erros);
    Some(s.into_owned())
}

/// `tr!("texto")` → `&'static str` no idioma atual.
#[macro_export]
macro_rules! tr {
    ($pt:literal) => {
        $crate::tr($pt)
    };
}

/// Marca uma frase para o catálogo sem traduzir agora (valor que também é comparado); traduza na hora de
/// mostrar com `i18n::tr(x)`.
#[macro_export]
macro_rules! tr_chave {
    ($pt:literal) => {
        $pt
    };
}

/// `trf!("Completar a discografia de {a}", a = nome)` → `String`.
#[macro_export]
macro_rules! trf {
    ($pt:literal $(, $n:ident = $v:expr)* $(,)?) => {
        $crate::trf($pt, &[$((stringify!($n), &$v as &dyn ::std::fmt::Display)),*])
    };
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chave_estavel() {
        assert_eq!(chave(""), "t-811c9dc5");
        assert_eq!(chave("a"), "t-e40c292c");
    }

    #[test]
    fn escolhe_o_mais_perto() {
        assert_eq!(escolher("en-US"), "en");
        assert_eq!(escolher("pt_PT"), "pt-PT");
        assert_eq!(escolher("pt"), "pt-BR");
        assert_eq!(escolher("ja"), "ja-JP");
        assert_eq!(escolher("zh-Hant-HK"), "zh-TW");
        assert_eq!(escolher("zh_CN"), "zh-CN");
        assert_eq!(escolher("de-AT"), "de");
        assert_eq!(escolher("xx"), "pt-BR");
    }

    #[test]
    fn catalogos_carregam_inteiros() {
        for (k, _, ftl) in IDIOMAS.iter().filter(|(_, _, f)| !f.is_empty()) {
            let res = FluentResource::try_new((*ftl).to_owned()).unwrap_or_else(|(_, e)| panic!("{k}: {e:?}"));
            let n = ftl.lines().filter(|l| l.starts_with("t-")).count();
            let mut b = FluentBundle::new_concurrent(vec![k.parse::<unic_langid::LanguageIdentifier>().unwrap()]);
            b.add_resource(res).unwrap_or_else(|e| panic!("{k}: {e:?}"));
            let lidas = ftl
                .lines()
                .filter_map(|l| l.split_once(" = "))
                .filter(|(id, _)| b.has_message(id))
                .count();
            assert_eq!(n, lidas, "{k}");
        }
    }

    #[test]
    fn ingles_e_portugues() {
        definir("en");
        assert_eq!(tr("Fila"), "Queue");
        assert_eq!(trf("Fila · {a0}", &[("a0", &"007")]), "Queue · 007");
        assert_eq!(trf(" · faltam {a0}", &[("a0", &"3 min")]), " · 3 min left");
        definir("pt-BR");
        assert_eq!(tr("Fila"), "Fila");
        // sem tradução vale o português (no mesmo teste: o idioma é global)
        assert_eq!(tr("Frase que não existe"), "Frase que não existe");
        assert_eq!(trf("Olá, {nome}", &[("nome", &"Ana")]), "Olá, Ana");
    }
}
