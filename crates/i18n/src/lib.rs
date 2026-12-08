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
pub const IDIOMAS: &[(&str, &str, &str)] = &[
    ("pt-BR", "Português (Brasil)", ""),
    ("en", "English", include_str!("../catalogos/en.ftl")),
];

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
    RwLock::new(Estado { codigo: "pt-BR", bundle: None, cache: HashMap::new() })
});

/// O idioma do sistema, entre os oferecidos (senão português).
pub fn do_sistema() -> &'static str {
    let loc = sys_locale::get_locale().unwrap_or_default();
    escolher(&loc)
}

/// O melhor dos oferecidos para um código qualquer ("en-US" → "en", "pt-PT" → "pt-BR").
pub fn escolher(codigo: &str) -> &'static str {
    let c = codigo.replace('_', "-").to_ascii_lowercase();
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
    let alvo = if codigo.is_empty() || codigo == "sistema" { do_sistema() } else { escolher(codigo) };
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

/// Uma frase sem variáveis.
pub fn tr(pt: &'static str) -> &'static str {
    let k = chave_u32(pt);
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
    let mut s = pt.to_owned();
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
        assert_eq!(escolher("pt_PT"), "pt-BR");
        assert_eq!(escolher("xx"), "pt-BR");
    }

    #[test]
    fn catalogos_carregam_inteiros() {
        for (k, _, ftl) in IDIOMAS.iter().filter(|(_, _, f)| !f.is_empty()) {
            let res = FluentResource::try_new((*ftl).to_owned()).unwrap_or_else(|(_, e)| panic!("{k}: {e:?}"));
            let n = ftl.lines().filter(|l| l.starts_with("t-")).count();
            let mut b = FluentBundle::new_concurrent(vec![k.parse::<unic_langid::LanguageIdentifier>().unwrap()]);
            b.add_resource(res).unwrap_or_else(|e| panic!("{k}: {e:?}"));
            let lidas = ftl.lines().filter_map(|l| l.split_once(" = ")).filter(|(id, _)| b.has_message(id)).count();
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
