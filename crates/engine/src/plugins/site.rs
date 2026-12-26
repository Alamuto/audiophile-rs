//! Baixar do próprio site de um link, quando ele oferece o arquivo: um link direto, uma página com os arquivos
//! para baixar, um feed ou um item do Internet Archive.
//!
//! Só vale o que o site põe à disposição de qualquer visitante. O app não entra em conta, não contorna proteção
//! e não grava o que é só para ouvir no player. As regras (`regras.toml`) valem para o link, para cada arquivo
//! e para onde cada endereço for parar.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

use core_model::texto::tokens;
use core_pipeline::arquivos::{e_fonte, extensao, fica, limpar_nome};
use regex::Regex;
use ureq::ResponseExt;
use ureq::unversioned::transport::DefaultConnector;
use url::Url;

use super::rede_publica;
use super::regras::site_do_link;
use super::rodar::ErroRodar;
use super::usar::{Bancada, livre};
use super::{Efeito, Plugins, Tipo};
use crate::leitura::{PARADO, Partes};

/// Uma página com mais que isto é um acervo ou um programa inteiro, não um disco.
const MAX_ARQUIVOS: usize = 100;
const MAX_PAGINA: u64 = 8 * 1024 * 1024;
/// Quantas vezes um endereço pode mandar para outro.
const MAX_DESVIOS: usize = 8;
/// Por pedido, já descompactado.
const MAX_BYTES: u64 = 12 * 1024 * 1024 * 1024;
/// Do melhor ao pior, quando o site oferece a mesma música em vários formatos.
const ORDEM: [&str; 11] = [
    "flac", "wav", "aiff", "aif", "ape", "wv", "m4a", "opus", "ogg", "aac", "mp3",
];

#[derive(Debug, Clone, PartialEq)]
struct Oferta {
    url: Url,
    nome: String,
}

#[derive(Debug, Default, PartialEq)]
struct Pagina {
    titulo: String,
    ofertas: Vec<Oferta>,
}

fn falha(e: impl std::fmt::Display) -> ErroRodar {
    ErroRodar::Falhou(e.to_string())
}

fn nao_oferece() -> ErroRodar {
    ErroRodar::Falhou(i18n::tr!("o site não oferece o arquivo para baixar").to_owned())
}

/// À parte do cliente do app (`core_meta::http`) por causa do [`SoPublica`](rede_publica::SoPublica): toda conexão
/// daqui, inclusive a que se reaproveita, foi aberta para um endereço público.
fn agente() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(2 * 3600)))
            // quem segue os desvios é o `abrir`, que confere cada parada antes de ir a ela
            .max_redirects(0)
            .user_agent(core_meta::http::USER_AGENT)
            .http_status_as_error(false)
            .build();
        ureq::Agent::with_parts(config, DefaultConnector::default(), rede_publica::SoPublica::default())
    })
}

/// O corpo de uma página ou ficha, até [`MAX_PAGINA`] (o resto é jogado fora).
fn ler_pagina(r: Resposta, cancelar: &AtomicBool) -> Result<Vec<u8>, ErroRodar> {
    let mut partes = Partes::de(r.into_body().into_reader().take(MAX_PAGINA), PARADO);
    let mut corpo = Vec::new();
    while let Some(b) = partes.proxima(Some(cancelar)).map_err(da_leitura)? {
        corpo.extend(b);
    }
    Ok(corpo)
}

fn da_leitura(e: std::io::Error) -> ErroRodar {
    if e.kind() == std::io::ErrorKind::Interrupted {
        ErroRodar::Cancelado
    } else {
        falha(e)
    }
}

fn nome_do(url: &Url) -> String {
    let bruto = url
        .path_segments()
        .and_then(|mut s| s.next_back().map(str::to_owned))
        .unwrap_or_default();
    decodificar(&bruto)
}

/// `%20` → espaço.
fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let par = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match par {
            Some(n) if b[i] == b'%' => {
                out.push(n);
                i += 3;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn e_zip(nome: &str) -> bool {
    extensao(Path::new(nome)) == "zip"
}

fn serve(nome: &str) -> bool {
    e_fonte(Path::new(nome)) || e_zip(nome)
}

fn entidades(s: &str) -> String {
    s.replace("&#38;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// O que uma página (ou um feed) oferece: os links que apontam para um arquivo, na ordem em que aparecem.
fn da_pagina(base: &Url, html: &str) -> Pagina {
    static MARCA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<(?:a|enclosure)\s([^>]*)>").expect("regex"));
    static ENDERECO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)(?:^|\s)(?:href|url)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).expect("regex")
    });
    static TITULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("regex"));
    let mut p = Pagina {
        titulo: TITULO
            .captures(html)
            .map(|c| entidades(&c[1]).split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default(),
        ofertas: Vec::new(),
    };
    for m in MARCA.captures_iter(html) {
        let Some(e) = ENDERECO.captures(&m[1]) else { continue };
        let bruto = e.get(1).or(e.get(2)).or(e.get(3)).map_or("", |x| x.as_str());
        let Ok(mut url) = base.join(entidades(bruto).trim()) else {
            continue;
        };
        url.set_fragment(None);
        let nome = nome_do(&url);
        if matches!(url.scheme(), "http" | "https") && serve(&nome) && !p.ofertas.iter().any(|o| o.url == url) {
            p.ofertas.push(Oferta { url, nome });
        }
    }
    p
}

/// O endereço de um item do Internet Archive → o identificador dele.
fn item_do_archive(u: &Url) -> Option<String> {
    let site = u.host_str()?.trim_start_matches("www.");
    let mut s = u.path_segments()?;
    if site != "archive.org" || s.next()? != "details" {
        return None;
    }
    s.next().filter(|i| !i.is_empty()).map(str::to_owned)
}

/// A ficha pública de um item do Internet Archive. O que o próprio acervo marca como restrito (só para ouvir
/// lá, ou emprestado) fica de fora.
fn do_archive(id: &str, v: &serde_json::Value) -> Pagina {
    let texto = |k: &str| {
        let c = &v["metadata"][k];
        c.as_str().or_else(|| c[0].as_str()).unwrap_or("").trim().to_owned()
    };
    let titulo = [texto("creator"), texto("title")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" - ");
    let restrito = |x: &serde_json::Value| x.as_str() == Some("true") || x.as_bool() == Some(true);
    let mut p = Pagina {
        titulo,
        ofertas: Vec::new(),
    };
    if restrito(&v["metadata"]["access-restricted-item"]) {
        return p;
    }
    for f in v["files"].as_array().into_iter().flatten() {
        let Some(nome) = f["name"].as_str().filter(|n| serve(n)) else {
            continue;
        };
        if restrito(&f["private"]) {
            continue;
        }
        let Ok(mut url) = Url::parse("https://archive.org/download/") else {
            continue;
        };
        if let Ok(mut s) = url.path_segments_mut() {
            s.pop_if_empty().push(id).extend(nome.split('/'));
        }
        p.ofertas.push(Oferta {
            url,
            nome: nome.rsplit('/').next().unwrap_or(nome).to_owned(),
        });
    }
    p
}

/// Fica com uma versão de cada música, a do melhor formato. Um pacote só entra quando não há músicas avulsas.
fn escolher(ofertas: Vec<Oferta>) -> Vec<Oferta> {
    let ordem = |n: &str| {
        let e = extensao(Path::new(n));
        ORDEM.iter().position(|x| *x == e).unwrap_or(ORDEM.len())
    };
    let (zips, soltas): (Vec<_>, Vec<_>) = ofertas.into_iter().partition(|o| e_zip(&o.nome));
    if soltas.is_empty() {
        // vários pacotes costumam ser o mesmo disco em formatos diferentes
        let nota = |o: &Oferta| {
            let n = o.nome.to_lowercase();
            ORDEM.iter().position(|x| n.contains(x)).unwrap_or(ORDEM.len())
        };
        return zips.into_iter().min_by_key(nota).into_iter().collect();
    }
    let mut lugar: HashMap<String, usize> = HashMap::new();
    let mut v: Vec<Oferta> = Vec::new();
    for o in soltas {
        // "01 Sol_vbr.mp3" e "01 Sol.flac" são a mesma música
        let base = Path::new(&o.nome)
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let base = ["_vbr", "_64kb", "_128kb", "_320kb"]
            .iter()
            .find_map(|s| base.strip_suffix(s))
            .unwrap_or(&base);
        // a mesma base em outra pasta (disco 2) é outra música
        let pasta = o.url.path().rsplit_once('/').map_or("", |x| x.0);
        let chave = format!("{pasta}/{base}");
        match lugar.get(&chave) {
            Some(&i) if ordem(&o.nome) < ordem(&v[i].nome) => v[i] = o,
            Some(_) => {}
            None => {
                lugar.insert(chave, v.len());
                v.push(o);
            }
        }
    }
    v
}

/// Pediram uma música e a página tem várias: só serve a que tem o nome dela.
fn so_a_pedida(ofertas: Vec<Oferta>, titulo: &str, pedida: &str) -> Vec<Oferta> {
    let (quero, pagina) = (tokens(pedida), tokens(titulo));
    ofertas
        .into_iter()
        .find(|o| {
            let t = tokens(&o.nome);
            quero.iter().any(|q| t.contains(q)) && quero.iter().all(|q| t.contains(q) || pagina.contains(q))
        })
        .into_iter()
        .collect()
}

/// `attachment; filename="a.flac"` → `a.flac`.
fn nome_do_cabecalho(v: &str) -> Option<String> {
    v.split(';').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        match k.trim().to_ascii_lowercase().as_str() {
            "filename" => Some(v.trim().trim_matches('"').to_owned()),
            "filename*" => Some(decodificar(v.trim().rsplit('\'').next()?)),
            _ => None,
        }
    })
}

type Resposta = ureq::http::Response<ureq::Body>;

fn cabecalho<'a>(r: &'a Resposta, k: &str) -> &'a str {
    r.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// O nome do arquivo, se a resposta for um (e não uma página).
fn arquivo_da(r: &Resposta) -> Option<String> {
    let tipo = cabecalho(r, "content-type").to_ascii_lowercase();
    if ["text/", "html", "xml", "json"].iter().any(|x| tipo.contains(x)) {
        return None;
    }
    let nome = nome_do_cabecalho(cabecalho(r, "content-disposition"))
        .filter(|n| !n.is_empty())
        .or_else(|| Url::parse(&r.get_uri().to_string()).ok().map(|u| nome_do(&u)))?;
    if serve(&nome) {
        return Some(nome);
    }
    // sem extensão no endereço: o tipo diz qual é
    let ext = match tipo.split(';').next().unwrap_or("").trim() {
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/ogg" => "ogg",
        "audio/opus" => "opus",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/wav" | "audio/x-wav" => "wav",
        "application/zip" => "zip",
        _ => return None,
    };
    let base = if nome.trim().is_empty() { "musica" } else { nome.trim() };
    Some(format!("{base}.{ext}"))
}

/// Tira do pacote só o que é de um disco: música, capa, letra. Nenhum caminho sai da pasta.
fn desempacotar(zip: &Path, pasta: &Path, cancelar: &AtomicBool) -> Result<(), ErroRodar> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip).map_err(falha)?).map_err(falha)?;
    let mut total = 0u64;
    for i in 0..z.len() {
        if cancelar.load(Ordering::Relaxed) {
            return Err(ErroRodar::Cancelado);
        }
        let mut f = z.by_index(i).map_err(falha)?;
        let Some(rel) = f.enclosed_name() else { continue };
        if f.is_dir() || !fica(&rel) {
            continue;
        }
        let limpo: PathBuf = rel.iter().map(|c| limpar_nome(&c.to_string_lossy())).collect();
        let alvo = pasta.join(limpo);
        if let Some(p) = alvo.parent() {
            std::fs::create_dir_all(p).map_err(falha)?;
        }
        let mut saida = std::fs::File::create(&alvo).map_err(falha)?;
        total += std::io::copy(&mut (&mut f).take(MAX_BYTES - total + 1), &mut saida).map_err(falha)?;
        if total > MAX_BYTES {
            return Err(falha(i18n::tr!("o pacote é grande demais")));
        }
    }
    Ok(())
}

impl Plugins {
    fn permitido(&self, link: &str) -> Result<(), ErroRodar> {
        let d = self.regras().0.link(Tipo::Baixar, link);
        if d.efeito == Efeito::Recusar {
            return Err(ErroRodar::Recusado(d.frase()));
        }
        Ok(())
    }

    /// Abre um endereço. As regras e a recusa da rede local valem também para cada lugar a que ele levar, e antes
    /// de o app ir lá: pedir já é agir, num roteador ou noutro aparelho da casa.
    fn abrir(&self, a: &ureq::Agent, url: &str) -> Result<Resposta, ErroRodar> {
        let mut url = Url::parse(url).map_err(falha)?;
        let mut desvios = 0;
        let r = loop {
            self.permitido(url.as_str())?;
            rede_publica::conferir(&url)?;
            let r = core_meta::http::medir(url.as_str(), || a.get(url.as_str()).call()).map_err(rede_publica::erro)?;
            if !matches!(r.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                break r;
            }
            desvios += 1;
            if desvios > MAX_DESVIOS {
                return Err(falha(ureq::Error::TooManyRedirects));
            }
            url = url.join(cabecalho(&r, "location")).map_err(falha)?;
            url.set_fragment(None);
        };
        if !r.status().is_success() {
            return Err(ErroRodar::Falhou(i18n::trf!(
                "o site respondeu {a0}",
                a0 = r.status().as_u16()
            )));
        }
        Ok(r)
    }

    /// Baixa do site do link o que ele oferecer, para uma pasta nova dentro dos recebidos (quem confere é a
    /// esteira, como com qualquer arquivo). `nome`: como chamar a pasta; vazio, o título da página.
    /// Devolve a pasta. `contar`: de 0 a 1.
    pub fn baixar_do_site(
        &self,
        link: &str,
        recebidos: &Path,
        nome: &str,
        faixa: bool,
        cancelar: &AtomicBool,
        mut contar: impl FnMut(f32),
    ) -> Result<PathBuf, ErroRodar> {
        self.permitido(link)?;
        let a = agente();
        let u = Url::parse(link.trim()).map_err(falha)?;
        let mut aberta = None;
        let pagina = if let Some(id) = item_do_archive(&u) {
            let r = self.abrir(a, &format!("https://archive.org/metadata/{id}"))?;
            let corpo = ler_pagina(r, cancelar)?;
            do_archive(&id, &serde_json::from_slice(&corpo).map_err(falha)?)
        } else {
            let r = self.abrir(a, u.as_str())?;
            if let Some(n) = arquivo_da(&r) {
                aberta = Some(r);
                let titulo = Path::new(&n).file_stem().map(|s| s.to_string_lossy().into_owned());
                Pagina {
                    titulo: titulo.unwrap_or_default(),
                    ofertas: vec![Oferta { url: u, nome: n }],
                }
            } else {
                let base = Url::parse(&r.get_uri().to_string()).unwrap_or(u);
                let corpo = ler_pagina(r, cancelar)?;
                da_pagina(&base, &String::from_utf8_lossy(&corpo))
            }
        };
        let mut ofertas = escolher(pagina.ofertas);
        if faixa && ofertas.len() > 1 {
            ofertas = so_a_pedida(ofertas, &pagina.titulo, nome);
        }
        if ofertas.is_empty() {
            return Err(nao_oferece());
        }
        if ofertas.len() > MAX_ARQUIVOS {
            return Err(ErroRodar::Falhou(i18n::trf!(
                "a página tem {a0} músicas: use o link de um disco só",
                a0 = ofertas.len()
            )));
        }
        let b = Bancada::em(&recebidos.join(".plugins")).map_err(falha)?;
        let n = ofertas.len() as f32;
        let (mut total, mut veio, mut recusa) = (0u64, 0, None);
        contar(0.0);
        for (i, o) in ofertas.iter().enumerate() {
            let r = match aberta.take() {
                Some(r) => Ok(r),
                None => self.abrir(a, o.url.as_str()),
            };
            let r = match r {
                Ok(r) => r,
                // um arquivo de um lugar recusado não derruba os outros
                Err(e @ ErroRodar::Recusado(_)) => {
                    recusa = Some(e);
                    continue;
                }
                Err(e) => return Err(e),
            };
            // o endereço termina em .ogg mas é uma página sobre o arquivo
            let Some(real) = arquivo_da(&r) else { continue };
            let nome = if serve(&o.nome) { &o.nome } else { &real };
            let alvo = livre_arquivo(&b.0.join(limpar_nome(nome)));
            let tamanho = r.body().content_length().unwrap_or(0);
            let mut f = std::fs::File::create(&alvo).map_err(falha)?;
            let mut partes = Partes::de(r.into_body().into_reader(), PARADO);
            let mut lido = 0u64;
            while let Some(b) = partes.proxima(Some(cancelar)).map_err(da_leitura)? {
                f.write_all(&b).map_err(falha)?;
                lido += b.len() as u64;
                total += b.len() as u64;
                if total > MAX_BYTES {
                    return Err(falha(i18n::tr!("o pacote é grande demais")));
                }
                if tamanho > 0 {
                    contar((i as f32 + (lido as f32 / tamanho as f32).min(1.0)) / n);
                }
            }
            drop(f);
            if e_zip(nome) {
                desempacotar(&alvo, &b.0, cancelar)?;
                std::fs::remove_file(&alvo).map_err(falha)?;
            }
            veio += 1;
        }
        if veio == 0 {
            return Err(recusa.unwrap_or_else(nao_oferece));
        }
        let titulo = match (nome.trim(), pagina.titulo.trim()) {
            ("", "") => site_do_link(link).unwrap_or_default(),
            ("", t) => t.to_owned(),
            (n, _) => n.to_owned(),
        };
        let destino = livre(&recebidos.join(limpar_nome(&titulo)));
        std::fs::rename(&b.0, &destino).map_err(falha)?;
        Ok(destino)
    }
}

/// `a.flac` ou o primeiro `a 2.flac`, `a 3.flac`… livre.
fn livre_arquivo(p: &Path) -> PathBuf {
    let base = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = extensao(p);
    let mut c = p.to_path_buf();
    let mut n = 2;
    while c.exists() {
        c = p.with_file_name(format!("{base} {n}.{ext}"));
        n += 1;
    }
    c
}

#[cfg(test)]
#[path = "site_testes.rs"]
pub(super) mod testes;
