//! A ficha de um plugin (`extension.json`, o mesmo formato dos pacotes `.fext`).

use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Tipo {
    /// Traz o arquivo de um link.
    #[default]
    #[serde(rename = "downloader", alias = "baixar")]
    Baixar,
    /// Diz onde mais está a música de um link.
    #[serde(rename = "resolver", alias = "links")]
    Links,
    #[serde(rename = "lyrics", alias = "letras")]
    Letras,
    #[serde(rename = "metadata", alias = "dados")]
    Dados,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Escolha {
    #[serde(rename = "value")]
    pub valor: String,
    #[serde(rename = "label", default)]
    pub rotulo: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opcao {
    #[serde(rename = "key")]
    pub chave: String,
    #[serde(rename = "label", default)]
    pub rotulo: String,
    #[serde(rename = "default", default)]
    pub padrao: String,
    #[serde(rename = "choices")]
    pub escolhas: Vec<Escolha>,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ficha {
    pub id: String,
    #[serde(rename = "name")]
    pub nome: String,
    #[serde(rename = "version")]
    pub versao: String,
    #[serde(rename = "kind", default)]
    pub tipo: Tipo,
    #[serde(rename = "description", default)]
    pub descricao: String,
    #[serde(rename = "services", default)]
    pub servicos: Vec<String>,
    #[serde(rename = "hosts", default)]
    pub sites: Vec<String>,
    #[serde(rename = "executable")]
    pub executavel: BTreeMap<String, String>,
    pub args: Vec<String>,
    #[serde(rename = "options", default)]
    pub opcoes: Vec<Opcao>,
    #[serde(rename = "env", default)]
    pub ambiente: BTreeMap<String, String>,
    /// Extensão nossa: um endereço com `{query}` para o plugin que sabe procurar por palavras.
    #[serde(rename = "search", default, skip_serializing_if = "Option::is_none")]
    pub busca: Option<String>,
    /// Extensão nossa: os argumentos para só listar o que `search` achou, um evento `result` por música.
    #[serde(rename = "list", default, skip_serializing_if = "Option::is_none")]
    pub lista: Option<Vec<String>>,
    /// Precisa do navegador dos plugins.
    #[serde(rename = "browser", default)]
    pub navegador: bool,
    #[serde(default)]
    pub sha256: Option<BTreeMap<String, String>>,
}

pub fn plataforma() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        _ => "outra",
    }
}

/// Caminho relativo que não sai da pasta.
pub fn caminho_seguro(p: &str) -> bool {
    !p.is_empty() && !p.contains([':', '\0']) && Path::new(p).components().all(|c| matches!(c, Component::Normal(_)))
}

pub(super) fn id_valido(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

impl Ficha {
    pub fn ler(json: &str) -> Result<Self, String> {
        let f: Ficha = serde_json::from_str(json).map_err(|e| format!("extension.json: {e}"))?;
        if !id_valido(&f.id) {
            return Err("extension.json: id inválido".into());
        }
        if f.nome.trim().is_empty() {
            return Err("extension.json: sem nome".into());
        }
        if matches!(f.tipo, Tipo::Baixar | Tipo::Links) && f.sites.is_empty() {
            return Err("extension.json: não diz de que sites cuida".into());
        }
        let entrada = f.tipo.entrada();
        if !f.args.iter().any(|a| a.contains(entrada)) {
            return Err(format!("extension.json: os argumentos não usam {entrada}"));
        }
        if f.busca
            .as_deref()
            .is_some_and(|b| !b.starts_with("https://") || !b.contains("{query}"))
        {
            return Err("extension.json: a busca precisa ser um endereço https com {query}".into());
        }
        if f.lista
            .as_ref()
            .is_some_and(|l| f.busca.is_none() || !l.iter().any(|a| a.contains("{url}")))
        {
            return Err("extension.json: a lista precisa de search e de {url} nos argumentos".into());
        }
        if f.executavel.values().any(|p| !caminho_seguro(p)) {
            return Err("extension.json: o programa precisa ficar dentro do pacote".into());
        }
        if f.opcoes
            .iter()
            .any(|o| o.chave.trim().is_empty() || o.escolhas.is_empty())
        {
            return Err("extension.json: opção sem chave ou sem escolhas".into());
        }
        Ok(f)
    }

    pub fn programa(&self) -> Option<&str> {
        self.executavel.get(plataforma()).map(String::as_str)
    }

    #[cfg(test)]
    pub fn de_teste(id: &str) -> Self {
        Ficha {
            id: id.into(),
            nome: id.into(),
            versao: "1.0.0".into(),
            executavel: [(plataforma().to_owned(), "p.exe".to_owned())].into(),
            args: vec!["{url}".into(), "{file}".into()],
            ..Default::default()
        }
    }
}

impl Tipo {
    /// O que o plugin recebe: um link ou um arquivo.
    pub fn entrada(self) -> &'static str {
        match self {
            Tipo::Baixar | Tipo::Links => "{url}",
            Tipo::Letras | Tipo::Dados => "{file}",
        }
    }
}

/// O que entra no lugar de cada `{…}`.
#[derive(Debug, Clone, Default)]
pub struct Valores<'a> {
    pub link: &'a str,
    pub arquivo: &'a str,
    pub saida: &'a str,
    pub dados: &'a str,
    /// a pasta do navegador, só para quem pediu um
    pub navegador: Option<&'a str>,
}

/// Troca as marcas numa passada só: um link que contenha `{output}` fica como está.
pub fn preencher(modelo: &str, v: &Valores<'_>, escolha: Option<&str>) -> String {
    let mut s = String::with_capacity(modelo.len());
    let mut resto = modelo;
    while let Some(i) = resto.find('{') {
        s.push_str(&resto[..i]);
        resto = &resto[i..];
        let Some(f) = resto.find('}') else { break };
        s.push_str(match &resto[1..f] {
            "url" => v.link,
            "file" => v.arquivo,
            "output" => v.saida,
            "data" => v.dados,
            "browser" => v.navegador.unwrap_or(&resto[..=f]),
            "value" => escolha.unwrap_or(&resto[..=f]),
            _ => &resto[..=f],
        });
        resto = &resto[f + 1..];
    }
    s.push_str(resto);
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_ficha_do_fext_e_lida_e_as_ruins_sao_recusadas() {
        let boa = r#"{"id":"rede","name":"Rede","version":"1.0","kind":"downloader","hosts":["rede.example"],
            "executable":{"windows-x64":"rede.exe"},"args":["{url}","--output","{output}"],"novo_campo":1}"#;
        assert_eq!(Ficha::ler(boa).unwrap().tipo, Tipo::Baixar);
        for (de, para) in [
            ("\"rede\"", "\"../x\""),
            ("rede.exe", "../rede.exe"),
            ("rede.exe", "C:/x.exe"),
            ("[\"rede.example\"]", "[]"),
            ("{url}", "fixo"),
        ] {
            assert!(Ficha::ler(&boa.replacen(de, para, 1)).is_err(), "{para}");
        }
    }

    #[test]
    fn um_link_com_marca_dentro_nao_e_trocado_de_novo() {
        let v = Valores {
            link: "https://a.example/{output}",
            saida: "S",
            ..Default::default()
        };
        assert_eq!(
            preencher("{url}|{output}|{outra}|{", &v, None),
            "https://a.example/{output}|S|{outra}|{"
        );
    }
}
