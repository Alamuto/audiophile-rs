//! Os códigos do registro: a mesma música, álbum ou pedido tem sempre o mesmo código, e ninguém volta do código ao
//! nome. São resumos com chave (BLAKE3) de um segredo que nunca sai do aparelho; um resumo simples do nome cairia
//! testando uma lista de músicas conhecidas.
//!
//! As faixas do PC têm um segundo segredo, tirado do primeiro, que o PC entrega ao celular pareado: assim a faixa
//! tem o mesmo código no relato dos dois. Trocar o código da instalação troca os segredos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use core_model::trava::TravaDeLeitura as _;

/// Sem vogais: um código nunca forma uma palavra.
const LETRAS: &[u8; 32] = b"0123456789bcdfghjkmnpqrstvwxyz-_";

struct Segredos {
    daqui: [u8; 32],
    /// O das faixas do PC (no PC, tirado do de cima; no celular, o que o PC mandou).
    do_pc: [u8; 32],
    arquivo: Option<PathBuf>,
}

fn segredos() -> &'static RwLock<Segredos> {
    static S: OnceLock<RwLock<Segredos>> = OnceLock::new();
    // antes de ligar (testes, o começo do programa) vale um segredo só deste processo
    S.get_or_init(|| RwLock::new(Segredos::de(sorteado(), None)))
}

fn sorteado() -> [u8; 32] {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("o sistema sempre tem números aleatórios");
    b
}

impl Segredos {
    fn de(daqui: [u8; 32], arquivo: Option<PathBuf>) -> Self {
        Self {
            do_pc: *blake3::keyed_hash(&daqui, b"faixas do pc").as_bytes(),
            daqui,
            arquivo,
        }
    }
}

/// Lê (ou cria) o segredo guardado nesta pasta.
pub fn ligar(pasta: &Path) {
    let p = pasta.join("codigos.chave");
    let lido = std::fs::read(&p).ok().and_then(|b| <[u8; 32]>::try_from(b).ok());
    let s = lido.unwrap_or_else(|| {
        let s = sorteado();
        gravar(&p, &s);
        s
    });
    let mut g = segredos().mudar();
    // a chave que o PC mandou continua valendo num segundo `ligar` do mesmo processo
    if g.daqui != s {
        *g = Segredos::de(s, Some(p));
    } else {
        g.arquivo = Some(p);
    }
    // no celular: o que o PC mandou da última vez, para valer também antes de conectar
    if let Some(b) = std::fs::read_to_string(pasta.join(DO_PC)).ok().and_then(|h| de_hex(&h)) {
        g.do_pc = b;
    }
}

/// O segredo que o PC mandou, em hexadecimal; ou `-` e o resumo dele, se a pessoa trocou o código daqui depois.
const DO_PC: &str = "codigos-pc.chave";

fn recusado(hex: &str) -> String {
    format!("-{}", blake3::hash(hex.as_bytes()).to_hex())
}

fn de_hex(hex: &str) -> Option<[u8; 32]> {
    let v: Option<Vec<u8>> = (hex.len() == 64 && hex.is_ascii())
        .then(|| {
            (0..32)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
                .collect()
        })
        .flatten();
    v.and_then(|v| v.try_into().ok())
}

fn gravar(p: &Path, s: &[u8; 32]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

/// Troca os segredos: os códigos daqui em diante não se ligam aos de antes. Devolve o de antes, para o "Desfazer".
pub fn trocar() -> [u8; 32] {
    let antes = segredos().ler().daqui;
    voltar(sorteado());
    // o do PC ligaria os relatos de antes e de depois: só um novo dele volta a valer
    if let Some(p) = segredos().ler().arquivo.as_ref().map(|p| p.with_file_name(DO_PC))
        && let Ok(h) = std::fs::read_to_string(&p)
        && !h.starts_with('-')
    {
        let _ = std::fs::write(p, recusado(&h));
    }
    antes
}

/// O segredo de antes de um [`trocar`] desfeito.
pub fn voltar(s: [u8; 32]) {
    let mut g = segredos().mudar();
    let arquivo = g.arquivo.take();
    if let Some(p) = &arquivo {
        gravar(p, &s);
    }
    *g = Segredos::de(s, arquivo);
}

/// O que o PC entrega ao celular pareado, em hexadecimal: só serve para os códigos das faixas.
pub fn para_o_celular() -> String {
    segredos().ler().do_pc.iter().map(|b| format!("{b:02x}")).collect()
}

/// O que o PC mandou no pareamento. `false`: não é um segredo (um PC antigo não manda).
pub fn do_pc(hex: &str) -> bool {
    let Some(b) = de_hex(hex) else {
        return false;
    };
    let mut g = segredos().mudar();
    if let Some(p) = g.arquivo.as_ref().map(|p| p.with_file_name(DO_PC)) {
        let guardado = std::fs::read_to_string(&p).unwrap_or_default();
        if guardado == recusado(hex) {
            return false;
        }
        if guardado != hex {
            let _ = std::fs::write(p, hex);
        }
    }
    g.do_pc = b;
    true
}

/// Um código, com o tipo na frente: `faixa:7k2mxq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cod {
    tipo: &'static str,
    letras: [u8; 6],
}

impl std::fmt::Display for Cod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.tipo, std::str::from_utf8(&self.letras).unwrap_or("?"))
    }
}

fn com(chave: &[u8; 32], tipo: &'static str, valor: &str) -> Cod {
    let mut h = blake3::Hasher::new_keyed(chave);
    h.update(tipo.as_bytes());
    h.update(&[0]);
    h.update(valor.as_bytes());
    let b = h.finalize();
    let mut letras = [0u8; 6];
    for (l, x) in letras.iter_mut().zip(b.as_bytes()) {
        *l = LETRAS[usize::from(x & 31)];
    }
    Cod { tipo, letras }
}

/// O código de algo daqui (um arquivo, uma playlist, uma pessoa).
pub fn de(tipo: &'static str, valor: &str) -> Cod {
    if id_do_catalogo(valor) {
        return faixa_do_pc(valor);
    }
    let s = segredos().ler();
    // o pedido nasce no PC e o celular o acompanha: o mesmo código nos dois
    com(if tipo == "pedido" { &s.do_pc } else { &s.daqui }, tipo, valor)
}

/// Um ID do catálogo do PC (16 algarismos em hexadecimal, sorteados).
fn id_do_catalogo(v: &str) -> bool {
    v.len() == 16 && v.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// O caminho das faixas daqui no catálogo que os celulares veem: resumo do caminho → ID.
static CATALOGO: RwLock<Option<HashMap<u64, String>>> = RwLock::new(None);

fn resumo(caminho: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::hash::DefaultHasher::new();
    core_model::chaves::caminho(caminho).hash(&mut h);
    h.finish()
}

/// Lembra quais faixas daqui estão no catálogo dos celulares, para o código ser o mesmo nos dois.
pub fn mapear<'a>(ids: impl Iterator<Item = (&'a str, &'a str)>) {
    let m = ids.map(|(c, id)| (resumo(c), id.to_owned())).collect();
    *CATALOGO.mudar() = Some(m);
}

/// O código de uma faixa, pelo caminho do arquivo, pelo `pc:/id` do celular ou pelo ID do catálogo.
pub fn faixa(v: &str) -> Cod {
    let id = v.strip_prefix("pc:/").unwrap_or(v);
    if id.len() != v.len() || id_do_catalogo(id) {
        return faixa_do_pc(id);
    }
    if let Some(id) = CATALOGO.ler().as_ref().and_then(|m| m.get(&resumo(v))) {
        return faixa_do_pc(id);
    }
    de("faixa", v)
}

/// O código de uma faixa pelo ID dela no catálogo do PC (o mesmo nos dois aparelhos).
pub fn faixa_do_pc(id: &str) -> Cod {
    com(&segredos().ler().do_pc, "faixa", id)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mesmo_nome_mesmo_codigo_e_outro_segredo_outro_codigo() {
        let (a, b) = ([1u8; 32], [2u8; 32]);
        assert_eq!(com(&a, "faixa", "Elis"), com(&a, "faixa", "Elis"));
        assert_ne!(com(&a, "faixa", "Elis"), com(&b, "faixa", "Elis"));
        assert_ne!(com(&a, "faixa", "Elis"), com(&a, "album", "Elis"));
        let t = com(&a, "faixa", "Elis").to_string();
        assert!(t.starts_with("faixa:") && t.len() == 12, "{t}");
    }

    #[test]
    fn o_segredo_do_pc_nao_diz_o_daqui() {
        let s = Segredos::de([7; 32], None);
        assert_ne!(s.do_pc, s.daqui);
        assert_eq!(s.do_pc, Segredos::de([7; 32], None).do_pc);
        assert!(!do_pc("curto") && !do_pc(&"é".repeat(32)));
    }
}
