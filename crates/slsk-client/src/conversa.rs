//! Histórico das conversas em arquivo, no formato do Nicotine+ (`aaaa-mm-dd hh:mm:ss [autor] texto`,
//! ou `* autor texto` para o `/me`), uma conversa por arquivo: `conversas/salas/<sala>.log` e
//! `conversas/privadas/<usuário>.log`. Também as regras pequenas do chat: ação, menção.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::download::limpar_nome;

/// De que conversa é o histórico.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Conversa {
    Sala(String),
    Privada(String),
}

impl Conversa {
    pub fn nome(&self) -> &str {
        match self {
            Self::Sala(n) | Self::Privada(n) => n,
        }
    }

    /// Arquivo do histórico dentro da pasta de dados do cliente.
    pub fn arquivo(&self, pasta: &Path) -> PathBuf {
        let (sub, nome) = match self {
            Self::Sala(n) => ("salas", n),
            Self::Privada(n) => ("privadas", n),
        };
        let mut base = limpar_nome(nome);
        if base.is_empty() {
            base = "_".into();
        }
        pasta.join("conversas").join(sub).join(format!("{base}.log"))
    }
}

/// Alguém numa sala.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembroSala {
    pub nome: String,
    /// `tipos::status`
    pub status: u32,
    /// bytes/s
    pub velocidade: u32,
    pub arquivos: u32,
}

/// O que mudou numa sala privada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MudancaSala {
    Membros(Vec<String>),
    Operadores(Vec<String>),
    MembroEntrou(String),
    MembroSaiu(String),
    OperadorEntrou(String),
    OperadorSaiu(String),
    /// nós ganhamos (`true`) ou perdemos acesso à sala
    Membro(bool),
    /// nós viramos (ou deixamos de ser) operadores
    Operador(bool),
}

/// Uma linha lida do histórico. Linhas fora do formato vêm inteiras em `texto`, sem autor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linha {
    /// como está no arquivo (hora local)
    pub quando: String,
    pub autor: String,
    pub texto: String,
    pub acao: bool,
}

/// O texto de um `/me`, se for um.
pub fn acao(texto: &str) -> Option<&str> {
    texto.strip_prefix("/me ")
}

/// A mensagem cita nosso nome ou uma das palavras vigiadas (sem diferença de maiúsculas, palavra
/// inteira).
pub fn mencao(texto: &str, nosso: &str, palavras: &[String]) -> bool {
    let t = texto.to_lowercase();
    std::iter::once(nosso)
        .chain(palavras.iter().map(String::as_str))
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .any(|p| tem_palavra(&t, &p))
}

fn tem_palavra(texto: &str, palavra: &str) -> bool {
    let separa = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
    texto
        .match_indices(palavra)
        .any(|(i, _)| separa(texto[..i].chars().next_back()) && separa(texto[i + palavra.len()..].chars().next()))
}

/// Hora local de um instante (segundos desde 1970) no formato do `strftime`.
pub fn hora_local(quando: u64, formato: &str) -> String {
    i64::try_from(quando)
        .ok()
        .and_then(|s| jiff::Timestamp::from_second(s).ok())
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime(formato)
                .to_string()
        })
        .unwrap_or_default()
}

/// A linha como vai para o arquivo (sem a quebra). `quando`: segundos desde 1970.
pub fn formatar(quando: u64, autor: &str, texto: &str) -> String {
    let hora = hora_local(quando, "%Y-%m-%d %H:%M:%S");
    // quebras de linha viram espaço: uma mensagem, uma linha
    let limpo: String = texto
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    match acao(&limpo) {
        Some(a) => format!("{hora} * {autor} {a}"),
        None => format!("{hora} [{autor}] {limpo}"),
    }
}

/// Acrescenta uma mensagem ao histórico.
pub fn gravar(arquivo: &Path, quando: u64, autor: &str, texto: &str) -> std::io::Result<()> {
    if let Some(p) = arquivo.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(arquivo)?;
    writeln!(f, "{}", formatar(quando, autor, texto))
}

/// As últimas `n` linhas do histórico (vazio se não existe). Lê só o fim de arquivos grandes.
pub fn ler(arquivo: &Path, n: usize) -> Vec<Linha> {
    if n == 0 {
        return Vec::new();
    }
    let Ok(mut f) = std::fs::File::open(arquivo) else {
        return Vec::new();
    };
    let tamanho = f.metadata().map_or(0, |m| m.len());
    // 1 KiB por linha é folga de sobra para o chat
    let janela = (n as u64).saturating_mul(1024).min(tamanho);
    if f.seek(SeekFrom::Start(tamanho - janela)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if f.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let texto = String::from_utf8_lossy(&bytes);
    let mut linhas: Vec<&str> = texto.lines().collect();
    if janela < tamanho && !linhas.is_empty() {
        // a primeira pode ter vindo cortada
        linhas.remove(0);
    }
    let inicio = linhas.len().saturating_sub(n);
    linhas[inicio..]
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| ler_linha(l))
        .collect()
}

fn ler_linha(l: &str) -> Linha {
    let cru = || Linha {
        quando: String::new(),
        autor: String::new(),
        texto: l.to_owned(),
        acao: false,
    };
    // "aaaa-mm-dd hh:mm:ss " tem 20 bytes
    let (Some(quando), Some(resto)) = (l.get(..19), l.get(20..)) else {
        return cru();
    };
    let b = quando.as_bytes();
    let formato = b.len() == 19 && b[4] == b'-' && b[10] == b' ' && b[13] == b':' && b[16] == b':';
    if !formato {
        return cru();
    }
    if let Some(r) = resto.strip_prefix('[')
        && let Some((autor, texto)) = r.split_once("] ")
    {
        return Linha {
            quando: quando.to_owned(),
            autor: autor.to_owned(),
            texto: texto.to_owned(),
            acao: false,
        };
    }
    if let Some(r) = resto.strip_prefix("* ")
        && let Some((autor, texto)) = r.split_once(' ')
    {
        return Linha {
            quando: quando.to_owned(),
            autor: autor.to_owned(),
            texto: texto.to_owned(),
            acao: true,
        };
    }
    Linha {
        quando: quando.to_owned(),
        autor: String::new(),
        texto: resto.to_owned(),
        acao: false,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn temp() -> PathBuf {
        let p = std::env::temp_dir().join(format!("audiophile-conversa-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn arquivo_por_conversa_com_nome_limpo() {
        let p = Path::new("dados");
        assert_eq!(
            Conversa::Sala("rock".into()).arquivo(p),
            p.join("conversas/salas/rock.log")
        );
        let a = Conversa::Privada("a/b:c?".into()).arquivo(p);
        assert!(a.starts_with(p.join("conversas").join("privadas")));
        let nome = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !nome.contains('/') && !nome.contains(':') && !nome.contains('?'),
            "{nome}"
        );
        assert!(Conversa::Privada(String::new()).arquivo(p).ends_with("_.log"));
    }

    #[test]
    fn grava_e_le_no_formato_do_nicotine() {
        let pasta = temp();
        let f = Conversa::Sala("jazz".into()).arquivo(&pasta);
        gravar(&f, 1_765_000_000, "ana", "oi, gente").unwrap();
        gravar(&f, 1_765_000_060, "bia", "/me acena").unwrap();
        gravar(&f, 1_765_000_120, "ana", "duas\nlinhas").unwrap();
        let bruto = std::fs::read_to_string(&f).unwrap();
        let primeira = bruto.lines().next().unwrap();
        assert_eq!(primeira.len(), "aaaa-mm-dd hh:mm:ss [ana] oi, gente".len());
        assert!(primeira.ends_with(" [ana] oi, gente"));
        assert!(bruto.lines().nth(1).unwrap().ends_with(" * bia acena"));
        let l = ler(&f, 10);
        assert_eq!(l.len(), 3);
        assert_eq!(
            (l[0].autor.as_str(), l[0].texto.as_str(), l[0].acao),
            ("ana", "oi, gente", false)
        );
        assert_eq!(
            (l[1].autor.as_str(), l[1].texto.as_str(), l[1].acao),
            ("bia", "acena", true)
        );
        assert_eq!(l[2].texto, "duas linhas");
        assert_eq!(l[0].quando.len(), 19);
        // só as últimas
        let ult = ler(&f, 2);
        assert_eq!(ult.len(), 2);
        assert_eq!(ult[0].autor, "bia");
        assert!(ler(&pasta.join("nada.log"), 5).is_empty());
        assert!(ler(&f, 0).is_empty());
        let _ = std::fs::remove_dir_all(pasta);
    }

    #[test]
    fn le_o_fim_de_historico_grande_e_linhas_estranhas() {
        let pasta = temp();
        let f = pasta.join("grande.log");
        let mut s = String::new();
        for i in 0..5000 {
            s.push_str(&format!("2026-01-02 03:04:05 [u] mensagem {i}\n"));
        }
        s.push_str("linha solta sem formato\n");
        std::fs::write(&f, s).unwrap();
        let l = ler(&f, 3);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].texto, "mensagem 4998");
        assert_eq!(
            (l[2].autor.as_str(), l[2].texto.as_str()),
            ("", "linha solta sem formato")
        );
        let _ = std::fs::remove_dir_all(pasta);
    }

    #[test]
    fn mencao_por_palavra_inteira() {
        let p = vec!["coltrane".to_owned(), " ".to_owned()];
        assert!(mencao("Oi ANA, tudo bem?", "ana", &[]));
        assert!(!mencao("banana", "ana", &[]));
        assert!(!mencao("ana_b chegou", "ana", &[]));
        assert!(mencao("alguém tem Coltrane?", "ana", &p));
        assert!(!mencao("nada aqui", "", &p));
        assert_eq!(acao("/me dança"), Some("dança"));
        assert_eq!(acao("/meu"), None);
    }
}
