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

/// A qualidade que um plugin promete trazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Qualidade {
    /// 16 bits
    Cd,
    /// 24 bits
    Hires,
    /// a melhor que houver
    Best,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Escolha {
    #[serde(rename = "value")]
    pub valor: String,
    #[serde(rename = "label", default)]
    pub rotulo: String,
    #[serde(rename = "audio_quality", default, skip_serializing_if = "Option::is_none")]
    pub qualidade: Option<Qualidade>,
    /// Com esta escolha, vale trazer menos que a qualidade pedida.
    #[serde(rename = "allow_lower_quality", default, skip_serializing_if = "std::ops::Not::not")]
    pub aceita_menor: bool,
}

/// Como ler o endereço de status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RespostaStatus {
    /// Responder 2xx basta.
    Health,
    /// O campo precisa ser uma lista com algo dentro.
    NonemptyArray { field: String },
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
    #[serde(rename = "audio_quality", default, skip_serializing_if = "Option::is_none")]
    pub qualidade: Option<Qualidade>,
    /// Serviço → qualidade fixa, que vale sobre as escolhas.
    #[serde(rename = "quality_by_service", default, skip_serializing_if = "BTreeMap::is_empty")]
    pub qualidade_por_servico: BTreeMap<String, Qualidade>,
    /// Argumentos para continuar de onde parou; `{checkpoint}` precisa ser um argumento sozinho.
    #[serde(rename = "resume_args", default, skip_serializing_if = "Vec::is_empty")]
    pub retomar: Vec<String>,
    /// Respeita o limite de velocidade (`AUDIOPHILE_RATE_LIMIT_BPS`).
    #[serde(rename = "speed_limit", default, skip_serializing_if = "std::ops::Not::not")]
    pub limita_velocidade: bool,
    #[serde(rename = "changelog", default, skip_serializing_if = "String::is_empty")]
    pub novidades: String,
    /// Plugin de dados com catálogo próprio.
    #[serde(rename = "catalog", default, skip_serializing_if = "std::ops::Not::not")]
    pub catalogo: bool,
    /// Só o catálogo: não recebe arquivos.
    #[serde(rename = "catalog_only", default, skip_serializing_if = "std::ops::Not::not")]
    pub so_catalogo: bool,
    /// Grava as etiquetas no arquivo que recebe.
    #[serde(rename = "writes_tags", default, skip_serializing_if = "std::ops::Not::not")]
    pub grava_tags: bool,
    /// Os argumentos que o fazem dizer, num evento `services`, o que funciona agora.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub status: Vec<String>,
    /// Ou um endereço https público para conferir.
    #[serde(rename = "status_url", default, skip_serializing_if = "Option::is_none")]
    pub endereco_status: Option<String>,
    #[serde(rename = "status_response", default, skip_serializing_if = "Option::is_none")]
    pub resposta_status: Option<RespostaStatus>,
    /// Programas que ele espera achar no PATH (`ffmpeg`).
    #[serde(rename = "requires", default, skip_serializing_if = "Vec::is_empty")]
    pub requer: Vec<String>,
    /// SHA-256 dos ids que este pacote substitui.
    #[serde(rename = "legacy_fingerprints", default, skip_serializing_if = "Vec::is_empty")]
    pub ids_antigos: Vec<String>,
    #[serde(rename = "legacy_name_fingerprints", default, skip_serializing_if = "Vec::is_empty")]
    pub nomes_antigos: Vec<String>,
    /// Versão do formato do pacote; o app aceita todas.
    #[serde(rename = "package_format", default, skip_serializing_if = "Option::is_none")]
    pub formato: Option<u32>,
}

/// Variáveis que mudam como outro programa carrega ou se conecta: uma ficha não pode defini-las.
const VARIAVEIS_PROIBIDAS: &[&str] = &[
    "PATH",
    "PATHEXT",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "LD_AUDIT",
    "LD_DYNAMIC_WEAK",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
    "DYLD_FRAMEWORK_PATH",
    "DYLD_FORCE_FLAT_NAMESPACE",
    "PYTHONSTARTUP",
    "PYTHONPATH",
    "PYTHONHOME",
    "NODE_OPTIONS",
    "NODE_PATH",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "PERL5OPT",
    "RUBYOPT",
    "BASH_ENV",
    "ENV",
    "COMSPEC",
    "SYSTEMROOT",
    "WINDIR",
    "TEMP",
    "TMP",
    "TMPDIR",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "NODE_EXTRA_CA_CERTS",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
];

pub(super) fn variavel_proibida(k: &str) -> bool {
    let k = k.to_ascii_uppercase();
    k.is_empty()
        || k.contains(['=', '\0'])
        || ["AUDIOPHILE_", "FLACORA_"].iter().any(|p| k.starts_with(p))
        || VARIAVEIS_PROIBIDAS.contains(&k.as_str())
}

/// Um nome de site de verdade: letras, números, `-` e `.`, com pelo menos um ponto.
fn site_valido(s: &str) -> bool {
    s.contains('.')
        && !s.starts_with(['.', '-'])
        && !s.ends_with(['.', '-'])
        && !s.contains("..")
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Um endereço https sem usuário, senha nem `#`.
pub(super) fn https_limpo(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|u| {
        u.scheme() == "https"
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
    })
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A impressão de um id (ou nome) antigo, como no formato `.fext`.
pub fn impressao(id: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(id.trim().to_ascii_lowercase().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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
        let mut f: Ficha = serde_json::from_str(json).map_err(|e| format!("extension.json: {e}"))?;
        if !id_valido(&f.id) {
            return Err("extension.json: id inválido".into());
        }
        if f.nome.trim().is_empty() {
            return Err("extension.json: sem nome".into());
        }
        if matches!(f.tipo, Tipo::Baixar | Tipo::Links) && f.sites.is_empty() {
            return Err("extension.json: não diz de que sites cuida".into());
        }
        if let Some(s) = f.sites.iter().find(|s| !site_valido(s)) {
            return Err(format!("extension.json: site inválido: {s:?}"));
        }
        if f.catalogo && (f.tipo != Tipo::Dados || f.sites.is_empty()) {
            return Err("extension.json: catálogo só em plugin de dados com sites".into());
        }
        if f.so_catalogo && (!f.catalogo || f.grava_tags) {
            return Err("extension.json: catalog_only precisa de catalog e não grava etiquetas".into());
        }
        if f.grava_tags && f.tipo != Tipo::Dados {
            return Err("extension.json: só plugin de dados grava etiquetas".into());
        }
        if f.endereco_status.as_deref().is_some_and(|u| !https_limpo(u)) {
            return Err("extension.json: status_url precisa ser https, sem usuário nem #".into());
        }
        if f.ids_antigos.iter().chain(&f.nomes_antigos).any(|h| !hex64(h)) {
            return Err("extension.json: impressão antiga inválida".into());
        }
        f.ids_antigos
            .iter_mut()
            .chain(&mut f.nomes_antigos)
            .for_each(|h| h.make_ascii_lowercase());
        if let Some(k) = f.ambiente.keys().find(|k| variavel_proibida(k)) {
            return Err(format!("extension.json: env não pode definir {k}"));
        }
        if !f.retomar.is_empty() && !f.retomar.iter().any(|a| a == "{checkpoint}") {
            return Err("extension.json: resume_args sem {checkpoint} sozinho".into());
        }
        if f.requer
            .iter()
            .any(|p| !caminho_seguro(p) || p.contains(['/', '\\']) || p.chars().count() > 64)
        {
            return Err("extension.json: requires só aceita nomes de programas".into());
        }
        let mut chaves = std::collections::BTreeSet::new();
        if f.opcoes.iter().any(|o| !chaves.insert(o.chave.trim())) {
            return Err("extension.json: duas opções com a mesma chave".into());
        }
        let entrada = f.tipo.entrada();
        if !f.so_catalogo && !f.args.iter().any(|a| a.contains(entrada)) {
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

    /// A qualidade pedida com estas escolhas, para este serviço; e se vale trazer menos.
    pub fn qualidade_pedida(&self, escolhas: &[(String, String)], servico: Option<&str>) -> (Option<Qualidade>, bool) {
        let (mut q, mut menor) = (self.qualidade, false);
        for o in &self.opcoes {
            let valor = escolhas
                .iter()
                .find(|(k, v)| *k == o.chave && o.escolhas.iter().any(|e| e.valor == *v))
                .map_or(o.padrao.as_str(), |(_, v)| v.as_str());
            if let Some(e) = o
                .escolhas
                .iter()
                .find(|e| e.valor == valor)
                .or(o.escolhas.first().filter(|_| o.padrao.is_empty()))
            {
                q = e.qualidade.or(q);
                menor |= e.aceita_menor;
            }
        }
        let fixa = servico.and_then(|s| {
            self.qualidade_por_servico
                .iter()
                .find(|(k, _)| k.trim().eq_ignore_ascii_case(s.trim()))
        });
        (fixa.map(|(_, q)| *q).or(q), menor)
    }

    /// Substitui um plugin já instalado com este id ou nome (troca de nome do pacote).
    pub fn substitui(&self, id: &str, nome: &str) -> bool {
        id != self.id && (self.ids_antigos.contains(&impressao(id)) || self.nomes_antigos.contains(&impressao(nome)))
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
