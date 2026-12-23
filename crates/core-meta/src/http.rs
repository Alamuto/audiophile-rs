//! HTTP para os serviços externos: um agente só (conexões reaproveitadas), identificação honesta e
//! ritmo por serviço (o MusicBrainz pede no máximo uma requisição por segundo).
//!
//! Nada aqui manda dados pessoais além do que o próprio serviço precisa (artista, título, a chave que o
//! usuário colou). O identificador do programa não leva nome nem e-mail de ninguém.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use serde_json::Value;

/// Como o programa se apresenta aos serviços.
pub const USER_AGENT: &str = concat!(
    "Audiophile/",
    env!("CARGO_PKG_VERSION"),
    " (reprodutor de musica para computador)"
);

#[derive(Debug, thiserror::Error)]
pub enum ErroRede {
    /// Sem internet, servidor fora, tempo esgotado: vale tentar de novo depois.
    #[error("sem conexão: {0}")]
    Conexao(String),
    /// O serviço respondeu com erro HTTP.
    #[error("o serviço respondeu {0}")]
    Status(u16, String),
    /// A resposta veio num formato inesperado.
    #[error("resposta inesperada: {0}")]
    Formato(String),
}

impl ErroRede {
    /// Vale tentar de novo mais tarde (rede, 429, 5xx).
    pub fn passageiro(&self) -> bool {
        match self {
            ErroRede::Conexao(_) => true,
            ErroRede::Status(c, _) => *c == 429 || *c >= 500,
            ErroRede::Formato(_) => false,
        }
    }
}

impl From<ureq::Error> for ErroRede {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(c) => ErroRede::Status(c, String::new()),
            ureq::Error::Json(j) => ErroRede::Formato(j.to_string()),
            outro => ErroRede::Conexao(outro.to_string()),
        }
    }
}

pub type Res<T> = Result<T, ErroRede>;

fn agente() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(USER_AGENT)
            // o corpo dos erros diz o motivo (Last.fm, ListenBrainz): lemos o status à mão
            .http_status_as_error(false)
            .build()
            .new_agent()
    })
}

/// Intervalo mínimo entre requisições a um mesmo serviço, entre todas as linhas de execução.
pub struct Ritmo {
    intervalo: Duration,
    ultima: Mutex<Option<Instant>>,
}

impl Ritmo {
    pub const fn novo(intervalo: Duration) -> Self {
        Self {
            intervalo,
            ultima: Mutex::new(None),
        }
    }

    /// Espera a vez (dorme o necessário) e marca a requisição.
    pub fn esperar(&self) {
        let mut u = self.ultima.trava();
        if let Some(t) = *u {
            let passou = t.elapsed();
            if passou < self.intervalo {
                std::thread::sleep(self.intervalo - passou);
            }
        }
        *u = Some(Instant::now());
    }
}

/// Resposta lida: status e corpo.
pub struct Resposta {
    pub status: u16,
    pub corpo: Vec<u8>,
    pub tipo: String,
}

impl Resposta {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn json(&self) -> Res<Value> {
        serde_json::from_slice(&self.corpo).map_err(|e| ErroRede::Formato(e.to_string()))
    }

    pub fn texto(&self) -> String {
        String::from_utf8_lossy(&self.corpo).into_owned()
    }

    /// Erro com o começo do corpo (é onde os serviços explicam o motivo).
    pub fn erro(&self) -> ErroRede {
        let mut t = self.texto();
        t.truncate(t.floor_char_boundary(300));
        ErroRede::Status(self.status, t)
    }

    /// JSON se 2xx; senão, erro com o motivo.
    pub fn json_ok(&self) -> Res<Value> {
        if self.ok() { self.json() } else { Err(self.erro()) }
    }
}

const LIMITE: u64 = 20 * 1024 * 1024;

/// A guarda do "só plugins": as verificações automáticas da biblioteca rodam numa linha de execução marcada, e
/// nela nenhuma fonte aberta (MusicBrainz, LRCLIB, as consultas públicas dos sites) nem o Soulseek pode ser
/// usada. Quem tentar recebe erro, e a tentativa fica contada (o teste do "só plugins" confere a conta).
pub mod sentinela {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    thread_local! {
        static SO_PLUGINS: Cell<bool> = const { Cell::new(false) };
        static TOQUES_AQUI: Cell<usize> = const { Cell::new(0) };
    }
    static TOQUES: AtomicUsize = AtomicUsize::new(0);

    /// Enquanto vive, esta linha de execução só usa plugins.
    pub struct SoPlugins(bool);

    impl SoPlugins {
        pub fn entrar() -> Self {
            SoPlugins(SO_PLUGINS.with(|c| c.replace(true)))
        }
    }

    impl Drop for SoPlugins {
        fn drop(&mut self) {
            let antes = self.0;
            SO_PLUGINS.with(|c| c.set(antes));
        }
    }

    /// Esta linha de execução está no modo só plugins?
    pub fn ativa() -> bool {
        SO_PLUGINS.with(Cell::get)
    }

    /// Uma fonte fora dos plugins quer trabalhar: no modo só plugins, conta e recusa (`false`).
    pub fn pode(fonte: &str) -> bool {
        if ativa() {
            TOQUES.fetch_add(1, Ordering::Relaxed);
            TOQUES_AQUI.with(|c| c.set(c.get() + 1));
            tracing::warn!(fonte, "fonte fora dos plugins recusada no modo só plugins");
            return false;
        }
        true
    }

    /// Quantas vezes, desde que o programa abriu, uma fonte fora dos plugins foi recusada.
    pub fn toques() -> usize {
        TOQUES.load(Ordering::Relaxed)
    }

    /// O mesmo, só nesta linha de execução (para os testes, que rodam em paralelo).
    pub fn toques_aqui() -> usize {
        TOQUES_AQUI.with(Cell::get)
    }
}

fn guarda(url: &str) -> Res<()> {
    if sentinela::pode(url.split('/').nth(2).unwrap_or("http")) {
        Ok(())
    } else {
        Err(ErroRede::Conexao("só plugins".into()))
    }
}

fn ler(mut r: ureq::http::Response<ureq::Body>) -> Res<Resposta> {
    let status = r.status().as_u16();
    let tipo = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let corpo = r.body_mut().with_config().limit(LIMITE).read_to_vec()?;
    Ok(Resposta { status, corpo, tipo })
}

pub fn get(url: &str, consulta: &[(&str, &str)], cabecalhos: &[(&str, &str)]) -> Res<Resposta> {
    guarda(url)?;
    let mut req = agente().get(url).query_pairs(consulta.iter().copied());
    for (k, v) in cabecalhos {
        req = req.header(*k, *v);
    }
    ler(req.call()?)
}

/// GET esperando a vez do serviço.
pub fn get_com_ritmo(ritmo: &Ritmo, url: &str, consulta: &[(&str, &str)]) -> Res<Resposta> {
    guarda(url)?;
    ritmo.esperar();
    get(url, consulta, &[])
}

pub fn post_form(url: &str, form: &[(&str, &str)]) -> Res<Resposta> {
    guarda(url)?;
    ler(agente().post(url).send_form(form.iter().copied())?)
}

pub fn post_json(url: &str, cabecalhos: &[(&str, &str)], corpo: &Value) -> Res<Resposta> {
    guarda(url)?;
    let mut req = agente().post(url);
    for (k, v) in cabecalhos {
        req = req.header(*k, *v);
    }
    ler(req.send_json(corpo)?)
}

/// Texto de um campo JSON (vazio se não houver).
pub fn s(v: &Value, chave: &str) -> String {
    v.get(chave).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Onde está `marca` (só ASCII) em `t`, sem diferenciar maiúsculas. O índice vale para o próprio `t`: o da versão
/// em minúsculas não vale, porque `to_lowercase` muda o tamanho de alguns caracteres (`İ`, `K` do Kelvin).
pub(crate) fn achar_sem_caixa(t: &str, marca: &str) -> Option<usize> {
    debug_assert!(marca.is_ascii() && !marca.is_empty());
    t.as_bytes()
        .windows(marca.len())
        .position(|j| j.eq_ignore_ascii_case(marca.as_bytes()))
}

/// Título sem os enfeites que atrapalham a busca nos serviços: "(Remastered 2011)", "[Live]",
/// " - 2011 Remaster", "feat. X".
pub fn limpar_titulo(t: &str) -> String {
    let mut r = String::with_capacity(t.len());
    let mut fundo = 0i32;
    for c in t.chars() {
        match c {
            '(' | '[' => fundo += 1,
            ')' | ']' => fundo = (fundo - 1).max(0),
            _ if fundo == 0 => r.push(c),
            _ => {}
        }
    }
    let mut corte = r.len();
    for marca in [" - ", " feat. ", " feat ", " ft. ", " featuring "] {
        if let Some(i) = achar_sem_caixa(&r, marca) {
            corte = corte.min(i);
        }
    }
    let r = r[..corte].trim().to_owned();
    if r.is_empty() { t.trim().to_owned() } else { r }
}

/// Primeiro artista de um campo delimitado (`;a;;b;`) ou simples.
pub fn primeiro_artista(campo: &str) -> String {
    campo
        .split(';')
        .map(str::trim)
        .find(|x| !x.is_empty())
        .unwrap_or_default()
        .to_owned()
}

/// Para comparar nomes: minúsculas, sem acento, só letras e números.
pub fn dobrar(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(sem_acento)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ý' | 'ÿ' => 'y',
        outro => outro,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn titulo_limpo() {
        assert_eq!(limpar_titulo("Heroes (Remastered 2017)"), "Heroes");
        assert_eq!(limpar_titulo("Song - 2011 Remaster"), "Song");
        assert_eq!(limpar_titulo("Track [Live] feat. Someone"), "Track");
        assert_eq!(limpar_titulo("(Untitled)"), "(Untitled)");
        assert_eq!(primeiro_artista(";Björk;;Thom Yorke;"), "Björk");
        assert_eq!(dobrar("Björk & Sigur Rós"), "bjorksigurros");
    }

    #[test]
    fn erro_com_acento_no_corte_nao_derruba() {
        for (corpo, sobra) in [
            (format!("{}é e mais", "a".repeat(299)).into_bytes(), 299),
            // bytes inválidos viram U+FFFD, de 3 bytes
            ([vec![b'a'; 298], vec![0xff; 5]].concat(), 298),
            (vec![b'a'; 400], 300),
            ("curto é".as_bytes().to_vec(), 8),
        ] {
            let r = Resposta {
                status: 503,
                corpo,
                tipo: String::new(),
            };
            let ErroRede::Status(503, t) = r.erro() else {
                panic!("devia ser o status")
            };
            assert_eq!(t.len(), sobra);
        }
    }

    #[test]
    fn titulo_que_muda_de_tamanho_em_minusculas() {
        assert_eq!(limpar_titulo("İİİİ - 日本"), "İİİİ");
        assert_eq!(limpar_titulo("\u{212a}\u{212a}é FEAT. Alguém"), "\u{212a}\u{212a}é");
    }

    #[test]
    fn ritmo_espera() {
        let r = Ritmo::novo(Duration::from_millis(60));
        let t = Instant::now();
        r.esperar();
        r.esperar();
        assert!(t.elapsed() >= Duration::from_millis(55));
    }
}
