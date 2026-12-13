//! R8.8: procurar uma versão nova do app e baixar o pacote, só quando o usuário pede.
//!
//! O endereço (`[atualizacoes] endereco`) pode ser a API de releases do GitHub
//! (`https://api.github.com/repos/DONO/REPO/releases`) ou um JSON simples
//! `{"version", "url", "sha256", "size", "notes", "prerelease"}`. Vazio = o repositório oficial de lançamentos
//! ([`OFICIAL`], público, só pacotes; questionário R9, item 1). Nada é procurado sem "Procurar versões novas ao
//! abrir" ligado ou o botão "Procurar agora".
//! Só `https://` (ou `http://` para o próprio computador, nos testes). O pacote é um `.zip` com
//! `audiophile-desktop.exe` e `audiophile.exe`; sem SHA-256 publicado ele não é baixado.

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
                .map(|x| Pacote {
                    nome: s(x, "name"),
                    url: s(x, "browser_download_url"),
                    tamanho: x.get("size").and_then(Value::as_u64).unwrap_or(0),
                    sha256: x.get("digest").and_then(Value::as_str).and_then(sha_de),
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
    let mut r = agente()
        .get(endereco)
        .header("Accept", "application/vnd.github+json, application/json")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => i18n::tr!("nenhum lançamento publicado nesse endereço").to_string(),
            outro => outro.to_string(),
        })?;
    let corpo = r
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&corpo).map_err(|e| e.to_string())?;
    Ok(match escolher(ler_feed(&v), atual, pre) {
        Some(l) => Estado::Nova(l),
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
    std::fs::rename(&parte, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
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
        };
        assert!(baixar(&p, &std::env::temp_dir(), |_, _| {}).is_err());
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
