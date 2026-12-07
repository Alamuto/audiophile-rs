//! Pareamento por QR (R5.1), porte do `hub/pairing.py` sobre o iroh.
//!
//! O PC mostra um QR com a **chave pública** dele (que é o endereço: o iroh acha o PC só por ela, em
//! qualquer rede) e um **código de uso único**. O aparelho lê, conecta e manda o código. O PC cria o
//! aparelho **pendente**; nada funciona até "Permitir" no PC. As regras são as do Python:
//! - o código tem 6 dígitos, vale 24 h e troca a cada uso;
//! - 5 erros em 5 minutos bloqueiam novas tentativas até a janela passar (contra tentativa e erro);
//! - o nome do aparelho perde espaços repetidos e fica com até 60 caracteres ("Celular" se vazio).
//!
//! O código não é segredo permanente: a chave do aparelho é a identidade dele (o QUIC do iroh prova que
//! quem fala tem a chave privada), e a aprovação manual no PC é a trava de verdade.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Validade do código.
pub const VALIDADE_S: i64 = 24 * 3600;
/// Erros aceitos dentro da janela.
pub const MAX_ERROS: usize = 5;
/// Janela dos erros.
pub const JANELA_S: i64 = 300;
/// Esquema do link do QR.
pub const ESQUEMA: &str = "audiophile:parear";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Codigo {
    codigo: String,
    vence: i64,
}

/// Por que o pareamento foi recusado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    /// Código errado ou vencido.
    CodigoErrado,
    /// Erros demais; tentar de novo em `segundos`.
    Tentativas { segundos: i64 },
    /// O acesso de aparelhos está desligado no PC.
    Desligado,
}

/// O estado do pareamento: o código atual (guardado em arquivo, para o QR continuar valendo depois de
/// reabrir o app) e os erros recentes (só na memória, como no Python).
#[derive(Debug)]
pub struct Pareamento {
    arquivo: Option<PathBuf>,
    atual: Codigo,
    erros: VecDeque<i64>,
}

fn novo_codigo(agora: i64) -> Codigo {
    let mut b = [0u8; 8];
    getrandom(&mut b);
    let n = u64::from_le_bytes(b) % 1_000_000;
    Codigo {
        codigo: format!("{n:06}"),
        vence: agora + VALIDADE_S,
    }
}

/// Aleatório do sistema (o mesmo gerador que o iroh usa para as chaves).
fn getrandom(buf: &mut [u8]) {
    let k = iroh::SecretKey::generate().to_bytes();
    let n = buf.len().min(k.len());
    buf[..n].copy_from_slice(&k[..n]);
}

/// Comparação em tempo constante (não revela quantos dígitos acertou).
fn iguais(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// O nome que o aparelho mandou, limpo.
pub fn limpar_nome(nome: &str) -> String {
    let n: String = nome
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(60)
        .collect();
    if n.is_empty() { "Celular".into() } else { n }
}

impl Pareamento {
    /// Lê o código guardado (ou cria um). `arquivo` = `None` só nos testes.
    pub fn abrir(arquivo: Option<&Path>, agora: i64) -> Self {
        let guardado = arquivo
            .and_then(|a| std::fs::read(a).ok())
            .and_then(|b| serde_json::from_slice::<Codigo>(&b).ok())
            .filter(|c| c.vence > agora && c.codigo.len() == 6);
        let p = Self {
            arquivo: arquivo.map(Path::to_path_buf),
            atual: guardado.clone().unwrap_or_else(|| novo_codigo(agora)),
            erros: VecDeque::new(),
        };
        if guardado.is_none() {
            p.gravar();
        }
        p
    }

    fn gravar(&self) {
        if let Some(a) = &self.arquivo {
            if let Some(d) = a.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let tmp = a.with_extension("tmp");
            if let Ok(b) = serde_json::to_vec(&self.atual)
                && std::fs::write(&tmp, b).is_ok()
            {
                let _ = std::fs::rename(&tmp, a);
            }
        }
    }

    /// Outro processo (a linha de comando, com o app aberto) pode ter trocado o código no arquivo: o
    /// arquivo manda.
    fn recarregar(&mut self, agora: i64) {
        if let Some(c) = self
            .arquivo
            .as_deref()
            .and_then(|a| std::fs::read(a).ok())
            .and_then(|b| serde_json::from_slice::<Codigo>(&b).ok())
            .filter(|c| c.vence > agora && c.codigo.len() == 6)
        {
            self.atual = c;
        }
    }

    /// O código em vigor (troca sozinho se venceu) e quando vence.
    pub fn codigo(&mut self, agora: i64) -> (String, i64) {
        self.recarregar(agora);
        if self.atual.vence <= agora {
            self.trocar(agora);
        }
        (self.atual.codigo.clone(), self.atual.vence)
    }

    /// Um código novo (o anterior para de valer).
    pub fn trocar(&mut self, agora: i64) {
        self.atual = novo_codigo(agora);
        self.gravar();
    }

    /// Confere o código. Certo: troca o código (uso único) e devolve `Ok`.
    pub fn conferir(&mut self, codigo: &str, agora: i64) -> Result<(), Recusa> {
        while self.erros.front().is_some_and(|&t| agora - t > JANELA_S) {
            self.erros.pop_front();
        }
        if self.erros.len() >= MAX_ERROS {
            let primeiro = self.erros.front().copied().unwrap_or(agora);
            return Err(Recusa::Tentativas {
                segundos: JANELA_S - (agora - primeiro) + 1,
            });
        }
        let (atual, _) = self.codigo(agora);
        if !iguais(codigo.trim(), &atual) {
            self.erros.push_back(agora);
            return Err(Recusa::CodigoErrado);
        }
        self.trocar(agora);
        Ok(())
    }
}

/// O que vai no QR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Convite {
    /// Chave pública do PC (o endereço dele no iroh).
    pub pc: String,
    pub codigo: String,
    /// Nome do PC, para o aparelho mostrar.
    pub nome: String,
}

fn codificar(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn decodificar(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                o.push(u8::from_str_radix(h, 16).ok()?);
                i += 3;
            }
            b'+' => {
                o.push(b' ');
                i += 1;
            }
            c => {
                o.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(o).ok()
}

impl Convite {
    /// `audiophile:parear?pc=<chave>&c=<código>&n=<nome>`.
    pub fn link(&self) -> String {
        format!(
            "{ESQUEMA}?pc={}&c={}&n={}",
            codificar(&self.pc),
            codificar(&self.codigo),
            codificar(&self.nome)
        )
    }

    /// Lê o link do QR (ou colado). A chave é conferida por quem conecta.
    pub fn ler(link: &str) -> Option<Self> {
        let resto = link.trim().strip_prefix(ESQUEMA)?.strip_prefix('?')?;
        let (mut pc, mut codigo, mut nome) = (None, None, String::new());
        for par in resto.split('&') {
            let (k, v) = par.split_once('=')?;
            let v = decodificar(v)?;
            match k {
                "pc" => pc = Some(v),
                "c" => codigo = Some(v),
                "n" => nome = v,
                _ => {}
            }
        }
        Some(Self {
            pc: pc.filter(|p| !p.is_empty())?,
            codigo: codigo.filter(|c| !c.is_empty())?,
            nome,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn codigo_de_seis_digitos_e_uso_unico() {
        let mut p = Pareamento::abrir(None, 1000);
        let (c, vence) = p.codigo(1000);
        assert_eq!(c.len(), 6);
        assert!(c.chars().all(|x| x.is_ascii_digit()));
        assert_eq!(vence, 1000 + VALIDADE_S);
        assert_eq!(p.conferir(&format!(" {c} "), 1001), Ok(()));
        // usado: não vale de novo
        let (c2, _) = p.codigo(1002);
        if c2 != c {
            assert_eq!(p.conferir(&c, 1002), Err(Recusa::CodigoErrado));
        }
    }

    #[test]
    fn codigo_vence_em_24h() {
        let mut p = Pareamento::abrir(None, 0);
        let (c, _) = p.codigo(0);
        let (c2, _) = p.codigo(VALIDADE_S);
        // depois de vencer, troca (com chance de 1 em 1 milhão de repetir)
        if c2 == c {
            return;
        }
        assert_eq!(p.conferir(&c, VALIDADE_S + 1), Err(Recusa::CodigoErrado));
    }

    #[test]
    fn cinco_erros_em_cinco_minutos_bloqueiam() {
        let mut p = Pareamento::abrir(None, 0);
        let (certo, _) = p.codigo(0);
        let errado = if certo == "000000" { "111111" } else { "000000" };
        for i in 0..MAX_ERROS as i64 {
            assert_eq!(p.conferir(errado, i), Err(Recusa::CodigoErrado));
        }
        // nem o certo passa durante o bloqueio
        assert!(matches!(p.conferir(&certo, 10), Err(Recusa::Tentativas { segundos }) if segundos > 0));
        // a janela passa
        assert_eq!(p.conferir(&certo, JANELA_S + 1), Ok(()));
    }

    #[test]
    fn codigo_fica_guardado_entre_aberturas() {
        let dir = std::env::temp_dir().join(format!("pareamento-{}", std::process::id()));
        let arq = dir.join("pareamento.json");
        let _ = std::fs::remove_dir_all(&dir);
        let (c, _) = Pareamento::abrir(Some(&arq), 100).codigo(100);
        let (c2, _) = Pareamento::abrir(Some(&arq), 200).codigo(200);
        assert_eq!(c, c2);
        // vencido: outro
        let p = Pareamento::abrir(Some(&arq), 100 + VALIDADE_S);
        assert_eq!(p.atual.vence, 100 + 2 * VALIDADE_S);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nome_limpo() {
        assert_eq!(limpar_nome("  Pixel\t 9  Pro \n"), "Pixel 9 Pro");
        assert_eq!(limpar_nome(""), "Celular");
        assert_eq!(limpar_nome(&"x".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn link_do_qr_vai_e_volta() {
        let c = Convite {
            pc: "abc123".into(),
            codigo: "042042".into(),
            nome: "PC da sala & cia".into(),
        };
        let l = c.link();
        assert!(l.starts_with("audiophile:parear?pc=abc123&c=042042&n=PC%20da%20sala%20%26%20cia"));
        assert_eq!(Convite::ler(&l), Some(c));
        assert_eq!(Convite::ler("audiophile:parear?c=1"), None);
        assert_eq!(Convite::ler("https://x"), None);
    }
}
