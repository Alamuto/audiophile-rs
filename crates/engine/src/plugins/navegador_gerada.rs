//! A ficha que o app monta quando o pacote do navegador não traz `browser.json`.
//!
//! Tudo sai do conteúdo do pacote e de regras genéricas: nunca do nome de um navegador conhecido.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::{FICHA, FichaNavegador, plataforma};

/// Os programas do pacote, o mais provável primeiro, com `/` entre as pastas.
///
/// Ordem: o que tem uma biblioteca irmã de mesmo nome (`x.exe` e `x.dll`), depois o mais raso, depois o nome mais
/// curto, depois o caminho.
pub(super) fn candidatos(pasta: &Path) -> Vec<String> {
    let mut achados = Vec::new();
    let mut faltam = vec![(pasta.to_owned(), Vec::<String>::new())];
    while let Some((d, rel)) = faltam.pop() {
        let Ok(ler) = std::fs::read_dir(&d) else { continue };
        let (mut nomes, mut programas) = (Vec::new(), Vec::new());
        for e in ler.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let nome = e.file_name().to_string_lossy().into_owned();
            if t.is_dir() {
                let mut r = rel.clone();
                r.push(nome);
                faltam.push((e.path(), r));
            } else if t.is_file() {
                if roda(&e.path(), &nome) {
                    programas.push(nome.clone());
                }
                nomes.push(nome.to_lowercase());
            }
        }
        for p in programas {
            let irma = tem_irma(&p, &nomes);
            let tamanho = p.chars().count();
            let mut r = rel.clone();
            r.push(p);
            achados.push((!irma, rel.len(), tamanho, r.join("/")));
        }
    }
    achados.sort();
    achados.into_iter().map(|a| a.3).collect()
}

#[cfg(windows)]
fn roda(_: &Path, nome: &str) -> bool {
    Path::new(nome)
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
}

#[cfg(unix)]
fn roda(caminho: &Path, nome: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let n = nome.to_lowercase();
    let biblioteca = n.ends_with(".so") || n.contains(".so.") || n.ends_with(".dylib");
    !biblioteca && n != FICHA && std::fs::metadata(caminho).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

fn tem_irma(programa: &str, nomes: &[String]) -> bool {
    let p = programa.to_lowercase();
    let tronco = Path::new(&p).file_stem().and_then(|t| t.to_str()).unwrap_or(&p);
    ["dll", "so", "dylib"]
        .iter()
        .any(|x| nomes.iter().any(|n| *n == format!("{tronco}.{x}")))
}

/// O `id` do contrato a partir do nome do pacote: minúsculas, algarismos, `-` e `_`, até 64.
pub(super) fn id_de(nome: &str) -> String {
    let mut s = String::new();
    for c in nome.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    let s: String = s.chars().take(64).collect();
    match s.trim_end_matches('-') {
        "" => "navegador".into(),
        t => t.to_owned(),
    }
}

pub(super) fn nome_de(nome: &str) -> String {
    match nome.trim() {
        n if n.is_empty() || n.contains('\0') => i18n::tr!("Navegador").to_owned(),
        n => n.to_owned(),
    }
}

/// Monta a ficha com `programa` (relativo a `pasta`). Sem argumentos: o pacote decide como abre.
pub(super) fn montar(pasta: &Path, id: String, nome: String, programa: &str) -> std::io::Result<FichaNavegador> {
    let caminho = pasta.join(programa);
    let soma: String = {
        let mut h = Sha256::new();
        // o sha2 0.11 não implementa `io::Write`: lê em blocos
        let mut arq = std::fs::File::open(&caminho)?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = std::io::Read::read(&mut arq, &mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    };
    let versao = versao_da_pasta(pasta, programa)
        .or_else(|| versao_do_arquivo(&caminho))
        .unwrap_or_else(|| i18n::tr!("desconhecida").to_owned());
    Ok(FichaNavegador {
        id,
        nome,
        versao,
        executavel: BTreeMap::from([(plataforma().to_owned(), programa.to_owned())]),
        args: Vec::new(),
        protocolo: "desconhecido".into(),
        sha256: Some(BTreeMap::from([(plataforma().to_owned(), soma)])),
        gerada: true,
        home_env: String::new(),
        home_layout: String::new(),
    })
}

pub(super) fn gravar(pasta: &Path, f: &FichaNavegador) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(f).map_err(std::io::Error::other)?;
    std::fs::write(pasta.join(FICHA), json + "\n")
}

/// Os números de uma pasta: a que guarda o programa, de dentro para fora, ou uma ao lado dele que só tenha números
/// (como `1.2.3`).
fn versao_da_pasta(pasta: &Path, programa: &str) -> Option<String> {
    let partes: Vec<&str> = programa.split('/').collect();
    let (_, pastas) = partes.split_last()?;
    if let Some(v) = pastas.iter().rev().find_map(|p| numeros(p)) {
        return Some(v);
    }
    let dir = pastas.iter().fold(pasta.to_owned(), |d, p| d.join(p));
    let mut ao_lado: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| n.contains('.') && n.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .filter_map(|n| numeros(&n))
        .collect();
    ao_lado.sort();
    ao_lado.pop()
}

/// O primeiro trecho de algarismos e pontos de um nome, como `12.0.1`.
fn numeros(nome: &str) -> Option<String> {
    let inicio = nome.find(|c: char| c.is_ascii_digit())?;
    let v: String = nome[inicio..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    Some(v.trim_end_matches('.').to_owned())
}

/// A versão gravada num `.exe` (o bloco `VS_FIXEDFILEINFO`), se houver.
pub(super) fn versao_do_arquivo(caminho: &Path) -> Option<String> {
    const MARCA: [u8; 8] = [0xBD, 0x04, 0xEF, 0xFE, 0x00, 0x00, 0x01, 0x00];
    let mut f = std::fs::File::open(caminho).ok()?;
    let mut buf = vec![0u8; 1 << 20];
    let mut guardado = 0;
    let mut primeiro = true;
    loop {
        let n = f.read(&mut buf[guardado..]).ok()?;
        let fim = guardado + n;
        if primeiro {
            if !buf[..fim].starts_with(b"MZ") {
                return None;
            }
            primeiro = false;
        }
        if let Some(i) = buf[..fim].windows(MARCA.len()).position(|j| j == MARCA)
            && i + 16 <= fim
        {
            let u = |k: usize| u32::from_le_bytes(buf[k..k + 4].try_into().unwrap());
            let (ms, ls) = (u(i + 8), u(i + 12));
            return Some(format!("{}.{}.{}.{}", ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff));
        }
        if n == 0 {
            return None;
        }
        // guarda o fim, para não perder uma marca cortada entre dois pedaços
        let resto = fim.min(32);
        buf.copy_within(fim - resto..fim, 0);
        guardado = resto;
    }
}
