//! Foto e biografia do artista, sem chave: Wikidata (imagem P18 e links para a Wikipédia), Wikimedia
//! Commons (a foto) e o resumo da Wikipédia (em português, ou em inglês se não houver).
//!
//! O Dopamine usa o fanart.tv e o Last.fm, que pedem chave; estes são abertos e dizem a fonte.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo, s};

static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(250));

/// O que o Wikidata sabe do artista.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entidade {
    /// Nome do arquivo da foto no Commons (P18).
    pub imagem: Option<String>,
    /// Título do artigo na Wikipédia em português e em inglês.
    pub wiki_pt: Option<String>,
    pub wiki_en: Option<String>,
    /// Todos os artigos: (código do idioma da Wikipédia, título), por exemplo ("de", "Thundercat").
    pub wikis: Vec<(String, String)>,
    /// A categoria dele no Commons ("Category:…"), com as fotos.
    pub categoria: Option<String>,
}

impl Entidade {
    /// O artigo no idioma `idioma` ("pt-BR" e "pt" dão no mesmo; "zh-Hans" vira "zh").
    pub fn titulo_em(&self, idioma: &str) -> Option<&str> {
        let base = idioma.split(['-', '_']).next().unwrap_or(idioma).to_ascii_lowercase();
        self.wikis.iter().find(|(l, _)| *l == base).map(|(_, t)| t.as_str())
    }

    /// Ordem de tentativa para o resumo: o idioma da interface, inglês e português.
    pub fn ordem_resumo(&self, idioma: &str) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = Vec::new();
        for l in [idioma, "en", "pt"] {
            let base = l.split(['-', '_']).next().unwrap_or(l).to_ascii_lowercase();
            if let Some(t) = self.titulo_em(&base)
                && !v.iter().any(|(x, _)| *x == base)
            {
                v.push((base, t.to_owned()));
            }
        }
        v
    }
}

pub fn entidade(qid: &str) -> Res<Option<Entidade>> {
    if !qid.starts_with('Q') || !qid[1..].bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    RITMO.esperar();
    let r = http::get(
        "https://www.wikidata.org/w/api.php",
        &[
            ("action", "wbgetentities"),
            ("ids", qid),
            ("props", "claims|sitelinks"),
            ("format", "json"),
        ],
        &[],
    )?;
    let v = r.json_ok()?;
    Ok(v.get("entities").and_then(|e| e.get(qid)).map(entidade_de))
}

pub fn entidade_de(e: &Value) -> Entidade {
    let imagem = e
        .get("claims")
        .and_then(|c| c.get("P18"))
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|c| c.pointer("/mainsnak/datavalue/value"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let link = |site: &str| {
        e.get("sitelinks")
            .and_then(|l| l.get(site))
            .map(|l| s(l, "title"))
            .filter(|t| !t.is_empty())
    };
    // só Wikipédias ("xxwiki"), sem Wikiquote, Commons ("commonswiki"), espécies...
    let wikis = e
        .get("sitelinks")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(site, l)| {
                    let lang = site.strip_suffix("wiki")?;
                    let ok = !lang.is_empty()
                        && !matches!(
                            lang,
                            "commons" | "species" | "meta" | "simple" | "wikidata" | "outreach"
                        )
                        && lang.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
                    let t = s(l, "title");
                    (ok && !t.is_empty()).then(|| (lang.replace('_', "-"), t))
                })
                .collect()
        })
        .unwrap_or_default();
    Entidade {
        imagem,
        wiki_pt: link("ptwiki"),
        wiki_en: link("enwiki"),
        wikis,
        categoria: link("commonswiki").filter(|t| t.starts_with("Category:")).or_else(|| {
            e.pointer("/claims/P373/0/mainsnak/datavalue/value")
                .and_then(Value::as_str)
                .map(|c| format!("Category:{c}"))
        }),
    }
}

#[cfg(test)]
mod testes_idioma {
    use super::*;

    #[test]
    fn resumo_no_idioma_da_interface() {
        let e = entidade_de(&serde_json::json!({
            "sitelinks": {
                "enwiki": {"title": "Thundercat (musician)"},
                "ptwiki": {"title": "Thundercat"},
                "dewiki": {"title": "Thundercat (Musiker)"},
                "commonswiki": {"title": "Category:Thundercat"},
                "enwikiquote": {"title": "x"}
            }
        }));
        assert_eq!(e.ordem_resumo("de")[0], ("de".into(), "Thundercat (Musiker)".into()));
        assert_eq!(e.ordem_resumo("en")[0].0, "en");
        assert_eq!(e.ordem_resumo("pt-BR")[0].0, "pt");
        // sem artigo em japonês: inglês antes do português
        let ja: Vec<String> = e.ordem_resumo("ja-JP").into_iter().map(|x| x.0).collect();
        assert_eq!(ja, vec!["en", "pt"]);
        assert!(e.titulo_em("commons").is_none());
        assert_eq!(e.categoria.as_deref(), Some("Category:Thundercat"));
    }
}

/// Endereço da foto no Commons, já reduzida para `largura` px.
pub fn url_imagem(arquivo: &str, largura: u32) -> String {
    let nome = arquivo.replace(' ', "_");
    format!(
        "https://commons.wikimedia.org/wiki/Special:FilePath/{}?width={largura}",
        codificar(&nome)
    )
}

/// Baixa a foto (segue o redirecionamento do Commons).
pub fn baixar_imagem(arquivo: &str, largura: u32) -> Res<Option<Vec<u8>>> {
    RITMO.esperar();
    let r = http::get(&url_imagem(arquivo, largura), &[], &[])?;
    if r.status == 404 {
        return Ok(None);
    }
    if !r.ok() {
        return Err(r.erro());
    }
    if !r.tipo.starts_with("image/jpeg") && !r.tipo.starts_with("image/png") {
        return Ok(None);
    }
    Ok(Some(r.corpo))
}

/// Resumo da Wikipédia.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Resumo {
    pub texto: String,
    pub url: String,
    /// `pt` ou `en`.
    pub idioma: String,
}

pub fn resumo(idioma: &str, titulo: &str) -> Res<Option<Resumo>> {
    RITMO.esperar();
    let t = codificar(&titulo.replace(' ', "_"));
    let r = http::get(
        &format!("https://{idioma}.wikipedia.org/api/rest_v1/page/summary/{t}"),
        &[],
        &[],
    )?;
    if r.status == 404 {
        return Ok(None);
    }
    let v = r.json_ok()?;
    if s(&v, "type") == "disambiguation" {
        return Ok(None);
    }
    let texto = s(&v, "extract");
    if texto.trim().is_empty() {
        return Ok(None);
    }
    let url = v
        .pointer("/content_urls/desktop/page")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(Some(Resumo {
        texto,
        url,
        idioma: idioma.to_owned(),
    }))
}

/// Codificação de URL para um pedaço de caminho.
pub fn codificar(s: &str) -> String {
    let mut r = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'(' | b')' => r.push(b as char),
            _ => r.push_str(&format!("%{b:02X}")),
        }
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_entidade() {
        let e = json!({
            "claims": {"P18": [{"mainsnak": {"datavalue": {"value": "Radiohead 2016.jpg"}}}]},
            "sitelinks": {"enwiki": {"title": "Radiohead"}}
        });
        let x = entidade_de(&e);
        assert_eq!(x.imagem.as_deref(), Some("Radiohead 2016.jpg"));
        assert_eq!(x.wiki_en.as_deref(), Some("Radiohead"));
        assert!(x.wiki_pt.is_none());
        assert_eq!(
            url_imagem("Björk 2007.jpg", 600),
            "https://commons.wikimedia.org/wiki/Special:FilePath/Bj%C3%B6rk_2007.jpg?width=600"
        );
    }
}
