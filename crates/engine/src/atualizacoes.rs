//! R8.8: procurar uma versão nova do app e baixar o pacote, só quando o usuário pede.
//!
//! O endereço (`[atualizacoes] endereco`) pode ser a API de releases do GitHub
//! (`https://api.github.com/repos/DONO/REPO/releases`) ou um JSON simples
//! `{"version", "url", "sha256", "size", "notes", "prerelease"}`. Vazio = o repositório oficial de lançamentos
//! ([`OFICIAL`], público, só pacotes; questionário R9, item 1). Nada é procurado sem "Procurar versões novas ao
//! abrir" ligado ou o botão "Procurar agora".
//! Só `https://` (ou `http://` para o próprio computador, nos testes). O pacote é um `.zip` com
//! `audiophile-desktop.exe` e `audiophile.exe`; sem SHA-256 publicado ele não é baixado.
//!
//! Do repositório oficial, o pacote também precisa de uma **assinatura Ed25519** (`<pacote>.sig`) da
//! chave de quem publica ([`CHAVE_PUBLICA`], embutida aqui). O SHA-256 vem do mesmo lugar que o
//! pacote, então só pega arquivo estragado; a assinatura pega pacote trocado mesmo com a conta do
//! GitHub comprometida. A mensagem assinada leva a versão, e só versão maior que a atual é oferecida:
//! um pacote antigo não volta disfarçado de novo. Quando a API do GitHub recusa (limite de 60
//! consultas por hora por IP), segue o `releases/latest` da página, como o app do celular.

use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

/// A versão deste programa.
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
/// O fim do nome do pacote para este sistema.
pub const SUFIXO_PACOTE: &str = "-windows-x64.zip";
/// O que vai dentro do pacote (e da pasta instalada).
pub const ARQUIVOS: &[&str] = &["audiophile-desktop.exe", "audiophile.exe"];

/// Versão no estilo semver: `1.2.3`, `v1.2.3-beta.2`. Pré-lançamento vem antes do lançamento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versao {
    nums: [u64; 3],
    pre: Vec<Parte>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Parte {
    Num(u64),
    Txt(String),
}

impl Ord for Parte {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self, o) {
            (Parte::Num(a), Parte::Num(b)) => a.cmp(b),
            (Parte::Num(_), Parte::Txt(_)) => Ordering::Less,
            (Parte::Txt(_), Parte::Num(_)) => Ordering::Greater,
            (Parte::Txt(a), Parte::Txt(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Parte {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Versao {
    pub fn ler(t: &str) -> Option<Versao> {
        let t = t.trim().trim_start_matches(['v', 'V']);
        let t = t.split('+').next().unwrap_or(t);
        let (base, pre) = match t.split_once('-') {
            Some((b, p)) => (b, Some(p)),
            None => (t, None),
        };
        let mut nums = [0u64; 3];
        let mut partes = base.split('.');
        for n in nums.iter_mut() {
            match partes.next() {
                Some(p) => *n = p.parse().ok()?,
                None => break,
            }
        }
        if partes.next().is_some() || base.is_empty() {
            return None;
        }
        let pre = pre
            .map(|p| {
                p.split('.')
                    .filter(|x| !x.is_empty())
                    .map(|x| {
                        x.parse()
                            .map(Parte::Num)
                            .unwrap_or_else(|_| Parte::Txt(x.to_lowercase()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Versao { nums, pre })
    }

    pub fn e_pre(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for Versao {
    fn cmp(&self, o: &Self) -> Ordering {
        self.nums
            .cmp(&o.nums)
            .then_with(|| match (self.pre.is_empty(), o.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&o.pre),
            })
    }
}

impl PartialOrd for Versao {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// O arquivo para baixar.
#[derive(Debug, Clone, PartialEq)]
pub struct Pacote {
    pub nome: String,
    pub url: String,
    pub tamanho: u64,
    /// em hexadecimal minúsculo
    pub sha256: Option<String>,
    /// a versão do lançamento (vai na mensagem assinada)
    pub versao: String,
    /// endereço da assinatura (`<pacote>.sig`), quando publicada
    pub assinatura: Option<String>,
    /// sem assinatura válida, não instala (o repositório oficial)
    pub exige_assinatura: bool,
}

/// Um lançamento publicado.
#[derive(Debug, Clone, PartialEq)]
pub struct Lancamento {
    pub versao: String,
    pub pre: bool,
    /// a página do lançamento (notas completas)
    pub pagina: String,
    pub notas: String,
    pub pacote: Option<Pacote>,
}

/// O que a verificação achou.
#[derive(Debug, Clone, PartialEq)]
// um valor por verificação (raro): o tamanho não importa
#[allow(clippy::large_enum_variant)]
pub enum Estado {
    /// sem endereço configurado: nada foi acessado
    Desligado,
    EmDia,
    Nova(Lancamento),
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn sha_de(t: &str) -> Option<String> {
    let t = t.trim().trim_start_matches("sha256:").to_lowercase();
    (t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit())).then_some(t)
}

/// Lê a resposta: lista de releases do GitHub, um release só, ou o JSON simples.
pub fn ler_feed(v: &Value) -> Vec<Lancamento> {
    match v {
        Value::Array(a) => a.iter().filter_map(ler_um).collect(),
        Value::Object(_) => ler_um(v).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn ler_um(v: &Value) -> Option<Lancamento> {
    if v.get("draft").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    // GitHub
    if let Some(tag) = v.get("tag_name").and_then(Value::as_str) {
        let pacote = v.get("assets").and_then(Value::as_array).and_then(|a| {
            a.iter()
                .find(|x| s(x, "name").to_lowercase().ends_with(SUFIXO_PACOTE))
                .map(|x| {
                    let nome = s(x, "name");
                    let sig = format!("{nome}.sig");
                    Pacote {
                        assinatura: a
                            .iter()
                            .find(|y| s(y, "name") == sig)
                            .map(|y| s(y, "browser_download_url")),
                        nome,
                        url: s(x, "browser_download_url"),
                        tamanho: x.get("size").and_then(Value::as_u64).unwrap_or(0),
                        sha256: x.get("digest").and_then(Value::as_str).and_then(sha_de),
                        versao: tag.trim_start_matches(['v', 'V']).to_string(),
                        exige_assinatura: false,
                    }
                })
        });
        let pre = v.get("prerelease").and_then(Value::as_bool).unwrap_or(false);
        let versao = tag.trim_start_matches(['v', 'V']).to_string();
        Versao::ler(&versao)?;
        return Some(Lancamento {
            pre: pre || Versao::ler(&versao).is_some_and(|x| x.e_pre()),
            versao,
            pagina: s(v, "html_url"),
            notas: s(v, "body"),
            pacote,
        });
    }
    // JSON simples
    let versao = s(v, "version").trim_start_matches(['v', 'V']).to_string();
    let ver = Versao::ler(&versao)?;
    let url = s(v, "url");
    let pacote = (!url.is_empty()).then(|| Pacote {
        nome: url.rsplit('/').next().unwrap_or_default().to_string(),
        url: url.clone(),
        tamanho: v.get("size").and_then(Value::as_u64).unwrap_or(0),
        sha256: sha_de(&s(v, "sha256")),
        versao: versao.clone(),
        assinatura: Some(s(v, "sig")).filter(|x| !x.is_empty()),
        exige_assinatura: false,
    });
    Some(Lancamento {
        pre: v.get("prerelease").and_then(Value::as_bool).unwrap_or(false) || ver.e_pre(),
        versao,
        pagina: s(v, "page"),
        notas: s(v, "notes"),
        pacote,
    })
}

/// O lançamento mais novo que a versão atual (pré-lançamentos só se pedidos).
pub fn escolher(lista: Vec<Lancamento>, atual: &str, pre: bool) -> Option<Lancamento> {
    let atual = Versao::ler(atual)?;
    lista
        .into_iter()
        .filter(|l| pre || !l.pre)
        .filter_map(|l| Versao::ler(&l.versao).map(|v| (v, l)))
        .filter(|(v, _)| *v > atual)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, l)| l)
}

/// `https://` sempre; `http://` só para este computador (testes).
pub fn endereco_valido(url: &str) -> bool {
    let u = url.trim().to_lowercase();
    u.starts_with("https://")
        || u.starts_with("http://127.0.0.1")
        || u.starts_with("http://localhost")
        || u.starts_with("http://[::1]")
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .user_agent(concat!("Audiophile/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// O repositório público só de lançamentos (sem código).
pub const OFICIAL: &str = "https://api.github.com/repos/Alamuto/audiophile-releases/releases";
/// A página do último lançamento: redireciona para `…/releases/tag/vX.Y.Z` (sem o limite da API).
const ULTIMA: &str = "https://github.com/Alamuto/audiophile-releases/releases/latest";
const DOWNLOADS: &str = "https://github.com/Alamuto/audiophile-releases/releases/download";

/// A chave pública Ed25519 de quem publica (`tools/assinar`; a privada fica fora do repositório).
pub const CHAVE_PUBLICA: &str = "4397173e5e40348d69164b7b402894fb6243800bab449c6f429224e7d01249d4";

/// O que a assinatura cobre: o nome do pacote, a versão e o SHA-256 (o mesmo texto do `tools/assinar`).
pub fn mensagem_assinada(nome: &str, versao: &str, sha256: &str) -> String {
    format!("audiophile-atualizacao-1\n{nome}\n{versao}\n{sha256}\n")
}

fn de_hex<const N: usize>(t: &str) -> Option<[u8; N]> {
    let t = t.trim();
    if t.len() != 2 * N {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(t.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Confere a assinatura (hex de 64 bytes) com a chave pública (hex de 32 bytes).
pub fn assinatura_confere(chave_hex: &str, nome: &str, versao: &str, sha256: &str, assinatura_hex: &str) -> bool {
    use ed25519_dalek::{Signature, VerifyingKey};
    let (Some(k), Some(a)) = (de_hex::<32>(chave_hex), de_hex::<64>(assinatura_hex)) else {
        return false;
    };
    let Ok(k) = VerifyingKey::from_bytes(&k) else {
        return false;
    };
    k.verify_strict(
        mensagem_assinada(nome, versao, sha256).as_bytes(),
        &Signature::from_bytes(&a),
    )
    .is_ok()
}

fn texto_curto(url: &str) -> Result<String, String> {
    let mut r = agente().get(url).call().map_err(|e| e.to_string())?;
    r.body_mut()
        .with_config()
        .limit(16 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// Sem a API (recusou por limite): o último lançamento pelo redirecionamento da página, com o
/// SHA-256 do `.sha256` publicado ao lado e a assinatura do `.sig`.
fn pela_pagina(atual: &str) -> Result<Estado, String> {
    use ureq::ResponseExt as _;
    let r = agente().get(ULTIMA).call().map_err(|e| e.to_string())?;
    let fim = r.get_uri().to_string();
    let tag = fim
        .split_once("/releases/tag/")
        .map(|(_, t)| t.trim_matches('/').to_string())
        .filter(|t| !t.is_empty() && !t.contains('/'))
        .ok_or_else(|| i18n::tr!("nenhum lançamento publicado nesse endereço").to_string())?;
    let versao = tag.trim_start_matches(['v', 'V']).to_string();
    if Versao::ler(&versao).is_none() {
        return Err(i18n::tr!("nenhum lançamento publicado nesse endereço").to_string());
    }
    let nome = format!("Audiophile-{versao}{SUFIXO_PACOTE}");
    let url = format!("{DOWNLOADS}/{tag}/{nome}");
    let sha256 = texto_curto(&format!("{url}.sha256"))
        .ok()
        .and_then(|t| t.split_whitespace().next().and_then(sha_de));
    let l = Lancamento {
        versao: versao.clone(),
        pre: false,
        pagina: fim,
        notas: String::new(),
        pacote: Some(Pacote {
            assinatura: Some(format!("{url}.sig")),
            nome,
            url,
            tamanho: 0,
            sha256,
            versao,
            exige_assinatura: true,
        }),
    };
    Ok(match escolher(vec![l], atual, false) {
        Some(l) => Estado::Nova(l),
        None => Estado::EmDia,
    })
}

/// O endereço que vale: o configurado ou, vazio, o [`OFICIAL`].
pub fn efetivo(configurado: &str) -> &str {
    match configurado.trim() {
        "" => OFICIAL,
        e => e,
    }
}

/// Procura (bloqueia; chame fora da linha da interface). Vazio = o [`OFICIAL`].
pub fn verificar(endereco: &str, pre: bool) -> Result<Estado, String> {
    verificar_contra(efetivo(endereco), VERSAO, pre)
}

pub fn verificar_contra(endereco: &str, atual: &str, pre: bool) -> Result<Estado, String> {
    let endereco = endereco.trim();
    if endereco.is_empty() {
        return Ok(Estado::Desligado);
    }
    if !endereco_valido(endereco) {
        return Err(i18n::tr!("o endereço das atualizações precisa ser https://").to_string());
    }
    let oficial = endereco == OFICIAL;
    let mut r = match agente()
        .get(endereco)
        .header("Accept", "application/vnd.github+json, application/json")
        .call()
    {
        Ok(r) => r,
        // a API do GitHub limita a 60 consultas por hora por IP (403/429): vai pela página
        Err(ureq::Error::StatusCode(403 | 429)) if oficial => return pela_pagina(atual),
        Err(ureq::Error::StatusCode(404)) => {
            return Err(i18n::tr!("nenhum lançamento publicado nesse endereço").to_string());
        }
        Err(e) => return Err(e.to_string()),
    };
    let corpo = r
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&corpo).map_err(|e| e.to_string())?;
    Ok(match escolher(ler_feed(&v), atual, pre) {
        Some(mut l) => {
            if let Some(p) = l.pacote.as_mut() {
                p.exige_assinatura = oficial;
            }
            Estado::Nova(l)
        }
        None => Estado::EmDia,
    })
}

/// Baixa o pacote para `pasta`, conferindo o tamanho e o SHA-256. `progresso(baixado, total)`.
pub fn baixar(p: &Pacote, pasta: &Path, mut progresso: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let Some(esperado) = p.sha256.clone() else {
        return Err(i18n::tr!("o lançamento não publicou o SHA-256 do pacote; baixe pela página").to_string());
    };
    if !endereco_valido(&p.url) {
        return Err(i18n::tr!("o endereço do pacote precisa ser https://").to_string());
    }
    let nome: String = p
        .nome
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    let nome = if nome.to_lowercase().ends_with(".zip") {
        nome
    } else {
        format!("Audiophile{SUFIXO_PACOTE}")
    };
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let destino = pasta.join(&nome);
    let parte = pasta.join(format!("{nome}.parte"));
    let mut r = agente().get(&p.url).call().map_err(|e| e.to_string())?;
    let total = r.body().content_length().unwrap_or(p.tamanho);
    let mut leitor = r.body_mut().with_config().limit(1024 * 1024 * 1024).reader();
    let mut f = std::fs::File::create(&parte).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut feito = 0u64;
    loop {
        let n = leitor.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        feito += n as u64;
        progresso(feito, total);
    }
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    let achado: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if achado != esperado || (p.tamanho > 0 && feito != p.tamanho) {
        let _ = std::fs::remove_file(&parte);
        return Err(i18n::tr!("o pacote baixado não confere (SHA-256 diferente); nada foi instalado").to_string());
    }
    if let Err(e) = conferir_assinatura_do(p, &achado) {
        let _ = std::fs::remove_file(&parte);
        return Err(e);
    }
    std::fs::rename(&parte, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

/// A assinatura do pacote, quando publicada (e obrigatória no repositório oficial).
fn conferir_assinatura_do(p: &Pacote, sha256: &str) -> Result<(), String> {
    let sem = || i18n::tr!("o pacote não tem uma assinatura válida de quem publica; nada foi instalado").to_string();
    let Some(url) = p.assinatura.as_deref().filter(|u| endereco_valido(u)) else {
        return if p.exige_assinatura { Err(sem()) } else { Ok(()) };
    };
    match texto_curto(url) {
        Ok(t) if assinatura_confere(CHAVE_PUBLICA, &p.nome, &p.versao, sha256, &t) => Ok(()),
        Ok(_) => Err(sem()),
        // assinatura publicada mas inalcançável: no oficial não instala; fora dele, segue o SHA-256
        Err(_) if !p.exige_assinatura => Ok(()),
        Err(e) => Err(format!("{}: {e}", sem())),
    }
}

/// Tira do `.zip` só os arquivos esperados (pelo nome, sem pastas) para `pasta`. Devolve o
/// `audiophile-desktop.exe` extraído.
pub fn extrair(zip: &Path, pasta: &Path) -> Result<PathBuf, String> {
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let mut achados = Vec::new();
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        if e.is_dir() {
            continue;
        }
        let nome = e
            .name()
            .map_err(|e| e.to_string())?
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_lowercase();
        if !ARQUIVOS.contains(&nome.as_str()) {
            continue;
        }
        let mut out = std::fs::File::create(pasta.join(&nome)).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut out).map_err(|e| e.to_string())?;
        achados.push(nome);
    }
    if !achados.iter().any(|n| n == ARQUIVOS[0]) {
        return Err(i18n::tr!("o pacote não tem o audiophile-desktop.exe").to_string());
    }
    Ok(pasta.join(ARQUIVOS[0]))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn versoes() {
        let v = |t| Versao::ler(t).unwrap();
        assert!(v("1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.10") > v("1.0.0-rc.2"));
        assert!(v("1.0.0-beta") < v("1.0.0-rc"));
        assert!(v("v0.10.0") > v("0.9.9"));
        assert_eq!(v("1.2"), v("1.2.0"));
        assert!(Versao::ler("abc").is_none());
        assert!(Versao::ler("1.2.3.4").is_none());
    }

    fn github() -> Value {
        let ativo = |ver: &str| {
            json!([{"name": format!("Audiophile-{ver}-windows-x64.zip"), "browser_download_url": format!("https://x/{ver}.zip"),
                    "size": 10, "digest": format!("sha256:{}", "a".repeat(64))}])
        };
        json!([
            {"tag_name": "v0.3.0-beta.1", "prerelease": true, "draft": false, "html_url": "https://x/p3", "body": "b", "assets": ativo("0.3.0-beta.1")},
            {"tag_name": "v0.2.0", "prerelease": false, "draft": false, "html_url": "https://x/p2", "body": "notas", "assets": ativo("0.2.0")},
            {"tag_name": "v0.9.0", "prerelease": false, "draft": true, "assets": []},
            {"tag_name": "v0.0.1", "prerelease": false, "draft": false, "assets": []}
        ])
    }

    #[test]
    fn escolhe_do_github() {
        let l = ler_feed(&github());
        assert_eq!(l.len(), 3, "rascunho fica de fora");
        let n = escolher(l.clone(), "0.0.1", false).unwrap();
        assert_eq!(n.versao, "0.2.0");
        let p = n.pacote.unwrap();
        assert_eq!(p.sha256.as_deref(), Some("a".repeat(64).as_str()));
        assert_eq!(escolher(l.clone(), "0.0.1", true).unwrap().versao, "0.3.0-beta.1");
        assert!(escolher(l.clone(), "0.2.0", false).is_none());
        assert!(escolher(l, "1.0.0", true).is_none());
    }

    #[test]
    fn json_simples() {
        let v = json!({"version": "2.0.0", "url": "https://x/Audiophile-2.0.0-windows-x64.zip", "sha256": "B".repeat(64), "notes": "n"});
        let l = escolher(ler_feed(&v), "1.0.0", false).unwrap();
        assert_eq!(l.pacote.unwrap().sha256.unwrap(), "b".repeat(64));
        assert!(!l.pre);
    }

    #[test]
    fn enderecos() {
        assert!(endereco_valido("https://api.github.com/repos/a/b/releases"));
        assert!(endereco_valido("http://127.0.0.1:8000/feed.json"));
        assert!(!endereco_valido("http://exemplo.com/feed.json"));
        assert_eq!(verificar_contra("", "0.0.1", false), Ok(Estado::Desligado));
        assert_eq!(efetivo("  "), OFICIAL);
        assert!(endereco_valido(OFICIAL));
        assert_eq!(efetivo("https://x.io/a.json"), "https://x.io/a.json");
        assert!(verificar_contra("http://exemplo.com", "0.0.1", false).is_err());
    }

    #[test]
    fn sem_sha_nao_baixa() {
        let p = Pacote {
            nome: "a.zip".into(),
            url: "https://x/a.zip".into(),
            tamanho: 1,
            sha256: None,
            versao: "1.0.0".into(),
            assinatura: None,
            exige_assinatura: false,
        };
        assert!(baixar(&p, &std::env::temp_dir(), |_, _| {}).is_err());
    }

    #[test]
    fn assinatura_cobre_nome_versao_e_sha() {
        use ed25519_dalek::{Signer, SigningKey};
        let k = SigningKey::from_bytes(&[7u8; 32]);
        let pubhex: String = k
            .verifying_key()
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let sha = "ab".repeat(32);
        let nome = "Audiophile-1.2.0-windows-x64.zip";
        let sig: String = k
            .sign(mensagem_assinada(nome, "1.2.0", &sha).as_bytes())
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(assinatura_confere(&pubhex, nome, "1.2.0", &sha, &sig));
        assert!(assinatura_confere(&pubhex, nome, "1.2.0", &sha, &format!("{sig}\n")));
        // pacote trocado, versão trocada (antigo como novo), outro nome ou outra chave: não
        assert!(!assinatura_confere(&pubhex, nome, "1.2.0", &"cd".repeat(32), &sig));
        assert!(!assinatura_confere(&pubhex, nome, "1.3.0", &sha, &sig));
        assert!(!assinatura_confere(&pubhex, "outro.zip", "1.2.0", &sha, &sig));
        assert!(!assinatura_confere(CHAVE_PUBLICA, nome, "1.2.0", &sha, &sig));
        assert!(!assinatura_confere(&pubhex, nome, "1.2.0", &sha, "zz"));
    }

    /// `AUDIOPHILE_PACOTE=<arquivo assinado> AUDIOPHILE_VERSAO=x cargo test … -- --ignored`: confere um
    /// pacote assinado pelo `tools/assinar` com a chave embutida (antes de publicar).
    #[test]
    #[ignore]
    fn zz_pacote_assinado_confere() {
        let arq = std::path::PathBuf::from(std::env::var("AUDIOPHILE_PACOTE").unwrap());
        let versao = std::env::var("AUDIOPHILE_VERSAO").unwrap();
        let sha: String = Sha256::digest(std::fs::read(&arq).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let sig = std::fs::read_to_string(format!("{}.sig", arq.display())).unwrap();
        let nome = arq.file_name().unwrap().to_string_lossy();
        assert!(assinatura_confere(CHAVE_PUBLICA, &nome, &versao, &sha, &sig));
    }

    #[test]
    fn oficial_sem_assinatura_nao_instala() {
        let mut p = Pacote {
            nome: "a.zip".into(),
            url: "https://x/a.zip".into(),
            tamanho: 1,
            sha256: Some("a".repeat(64)),
            versao: "9.0.0".into(),
            assinatura: None,
            exige_assinatura: true,
        };
        assert!(conferir_assinatura_do(&p, &"a".repeat(64)).is_err());
        p.exige_assinatura = false;
        assert!(conferir_assinatura_do(&p, &"a".repeat(64)).is_ok());
    }

    #[test]
    fn github_acha_a_assinatura_ao_lado() {
        let v = json!([{"tag_name": "v2.0.0", "html_url": "h", "body": "", "assets": [
            {"name": "Audiophile-2.0.0-windows-x64.zip", "browser_download_url": "https://x/z.zip", "size": 10,
             "digest": format!("sha256:{}", "a".repeat(64))},
            {"name": "Audiophile-2.0.0-windows-x64.zip.sig", "browser_download_url": "https://x/z.zip.sig", "size": 129}]}]);
        let p = ler_feed(&v).remove(0).pacote.unwrap();
        assert_eq!(p.assinatura.as_deref(), Some("https://x/z.zip.sig"));
        assert_eq!(p.versao, "2.0.0");
    }

    #[test]
    fn extrai_so_os_esperados() {
        let d = std::env::temp_dir().join(format!("audiophile-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let z = d.join("p.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            for (n, c) in [
                ("Audiophile/audiophile-desktop.exe", "app"),
                ("Audiophile/audiophile.exe", "cli"),
                ("../../mal.exe", "x"),
                ("leia.txt", "t"),
            ] {
                w.start_file(n, o).unwrap();
                w.write_all(c.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let exe = extrair(&z, &d.join("x")).unwrap();
        assert_eq!(std::fs::read_to_string(exe).unwrap(), "app");
        assert_eq!(std::fs::read_dir(d.join("x")).unwrap().count(), 2);
        assert!(!d.join("mal.exe").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
