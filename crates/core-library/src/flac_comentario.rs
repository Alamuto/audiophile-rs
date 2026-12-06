//! Edição direta do bloco VORBIS_COMMENT do FLAC, byte a byte.
//!
//! O `lofty` reescreve os comentários ao salvar e normaliza alguns valores (`TRACKNUMBER=09` vira `9`)
//! e a tag genérica dele apaga os campos que não conhece. Aqui só as linhas que quem chama mexe mudam; o
//! resto do bloco, os outros blocos (capa, cue, enchimento além do usado) e o áudio ficam como estavam.
//! Se o bloco de enchimento (PADDING) comporta a diferença, só o começo do arquivo é regravado; senão o
//! arquivo é reescrito numa cópia ao lado (com 4 KiB de enchimento novo) e trocado de uma vez, para nunca
//! deixar um arquivo pela metade.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

const COMENTARIO: u8 = 4;
const ENCHIMENTO: u8 = 1;

struct Bloco {
    tipo: u8,
    corpo: Vec<u8>,
}

fn invalido(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_owned())
}

/// Lê só os metadados; devolve os blocos e onde começa o áudio.
fn ler_blocos(arq: &mut File) -> io::Result<(Vec<Bloco>, u64)> {
    let mut marca = [0u8; 4];
    arq.read_exact(&mut marca)?;
    if &marca != b"fLaC" {
        return Err(invalido("não é um FLAC (talvez tenha ID3 na frente)"));
    }
    let mut blocos = Vec::new();
    let mut pos = 4u64;
    loop {
        let mut h = [0u8; 4];
        arq.read_exact(&mut h)?;
        let n = u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
        let mut corpo = vec![0u8; n];
        arq.read_exact(&mut corpo)?;
        pos += 4 + n as u64;
        blocos.push(Bloco {
            tipo: h[0] & 0x7f,
            corpo,
        });
        if h[0] & 0x80 != 0 {
            break;
        }
        if blocos.len() > 1024 {
            return Err(invalido("metadados demais"));
        }
    }
    Ok((blocos, pos))
}

/// Fornecedor e entradas (`CHAVE=valor`, em bytes) de um corpo de VORBIS_COMMENT.
fn decompor(c: &[u8]) -> io::Result<(Vec<u8>, Vec<Vec<u8>>)> {
    let u32_em = |i: usize| -> io::Result<usize> {
        c.get(i..i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| invalido("comentário cortado"))
    };
    let vl = u32_em(0)?;
    let vendor = c.get(4..4 + vl).ok_or_else(|| invalido("comentário cortado"))?.to_vec();
    let mut j = 4 + vl;
    let n = u32_em(j)?;
    j += 4;
    let mut v = Vec::with_capacity(n.min(4096));
    for _ in 0..n {
        let l = u32_em(j)?;
        j += 4;
        v.push(c.get(j..j + l).ok_or_else(|| invalido("comentário cortado"))?.to_vec());
        j += l;
    }
    Ok((vendor, v))
}

/// Corpo de VORBIS_COMMENT a partir do fornecedor e das entradas.
pub fn compor(vendor: &[u8], entradas: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    out.extend_from_slice(vendor);
    out.extend_from_slice(&(entradas.len() as u32).to_le_bytes());
    for e in entradas {
        out.extend_from_slice(&(e.len() as u32).to_le_bytes());
        out.extend_from_slice(e);
    }
    out
}

fn serializar(blocos: &[Bloco]) -> Vec<u8> {
    let mut out = b"fLaC".to_vec();
    for (i, b) in blocos.iter().enumerate() {
        let ult = if i + 1 == blocos.len() { 0x80 } else { 0 };
        let n = b.corpo.len() as u32;
        out.push(ult | b.tipo);
        out.extend_from_slice(&n.to_be_bytes()[1..]);
        out.extend_from_slice(&b.corpo);
    }
    out
}

/// A chave de uma entrada, em maiúsculas.
pub fn chave(entrada: &[u8]) -> String {
    let k = entrada.split(|&b| b == b'=').next().unwrap_or(&[]);
    String::from_utf8_lossy(k).to_ascii_uppercase()
}

/// Os valores de `chave` (sem diferenciar maiúsculas), na ordem do arquivo.
pub fn valores(entradas: &[Vec<u8>], chave_: &str) -> Vec<String> {
    entradas
        .iter()
        .filter(|e| chave(e).eq_ignore_ascii_case(chave_))
        .map(|e| {
            let i = e.iter().position(|&b| b == b'=').map_or(e.len(), |i| i + 1);
            String::from_utf8_lossy(&e[i..]).into_owned()
        })
        .collect()
}

/// Troca todas as linhas de `chave` por `novos`, no lugar da primeira (ou no fim, se não havia).
/// Devolve se mudou alguma coisa.
pub fn trocar(entradas: &mut Vec<Vec<u8>>, chave_: &str, novos: &[String]) -> bool {
    if valores(entradas, chave_) == novos {
        return false;
    }
    let pos = entradas.iter().position(|e| chave(e).eq_ignore_ascii_case(chave_));
    entradas.retain(|e| !chave(e).eq_ignore_ascii_case(chave_));
    let novas = novos
        .iter()
        .map(|v| format!("{}={v}", chave_.to_ascii_uppercase()).into_bytes());
    let pos = pos.unwrap_or(entradas.len()).min(entradas.len());
    entradas.splice(pos..pos, novas);
    true
}

/// As entradas do comentário (vazio se o arquivo não tem).
pub fn ler(caminho: &Path) -> io::Result<Vec<Vec<u8>>> {
    let mut arq = File::open(caminho)?;
    let (blocos, _) = ler_blocos(&mut arq)?;
    match blocos.iter().find(|b| b.tipo == COMENTARIO) {
        Some(b) => Ok(decompor(&b.corpo)?.1),
        None => Ok(Vec::new()),
    }
}

/// Lê as entradas, deixa `mudar` alterá-las e grava só se ele disser que mudou (devolve isso).
pub fn editar(caminho: &Path, mudar: impl FnOnce(&mut Vec<Vec<u8>>) -> bool) -> io::Result<bool> {
    let mut arq = OpenOptions::new().read(true).write(true).open(caminho)?;
    let (mut blocos, inicio_audio) = ler_blocos(&mut arq)?;
    let i_com = blocos.iter().position(|b| b.tipo == COMENTARIO);
    let (vendor, mut entradas) = match i_com {
        Some(i) => decompor(&blocos[i].corpo)?,
        None => (b"Audiophile".to_vec(), Vec::new()),
    };
    if !mudar(&mut entradas) {
        return Ok(false);
    }
    let novo = compor(&vendor, &entradas);
    if novo.len() >= 1 << 24 {
        return Err(invalido("comentário grande demais"));
    }
    match i_com {
        Some(i) => blocos[i].corpo = novo,
        // depois do STREAMINFO (que é sempre o primeiro)
        None => blocos.insert(
            1.min(blocos.len()),
            Bloco {
                tipo: COMENTARIO,
                corpo: novo,
            },
        ),
    }
    // cabe no espaço antigo usando o enchimento?
    let sem_enchimento: u64 = 4 + blocos
        .iter()
        .filter(|b| b.tipo != ENCHIMENTO)
        .map(|b| 4 + b.corpo.len() as u64)
        .sum::<u64>();
    let tem_enchimento = blocos.iter().any(|b| b.tipo == ENCHIMENTO);
    if tem_enchimento && sem_enchimento + 4 <= inicio_audio {
        let sobra = (inicio_audio - sem_enchimento - 4) as usize;
        // um só bloco de enchimento, no fim, com o espaço que sobra
        blocos.retain(|b| b.tipo != ENCHIMENTO);
        blocos.push(Bloco {
            tipo: ENCHIMENTO,
            corpo: vec![0; sobra],
        });
        let meta = serializar(&blocos);
        debug_assert_eq!(meta.len() as u64, inicio_audio);
        arq.seek(SeekFrom::Start(0))?;
        arq.write_all(&meta)?;
        arq.sync_all()?;
        return Ok(true);
    }
    // não cabe: cópia ao lado com enchimento novo e troca
    blocos.retain(|b| b.tipo != ENCHIMENTO);
    blocos.push(Bloco {
        tipo: ENCHIMENTO,
        corpo: vec![0; 4096],
    });
    let meta = serializar(&blocos);
    let temp = caminho.with_extension("flac.audiophile-tmp");
    {
        let mut out = File::create(&temp)?;
        out.write_all(&meta)?;
        arq.seek(SeekFrom::Start(inicio_audio))?;
        io::copy(&mut arq, &mut out)?;
        out.sync_all()?;
    }
    drop(arq);
    if let Err(e) = fs::rename(&temp, caminho) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn e(s: &str) -> Vec<u8> {
        s.as_bytes().to_vec()
    }

    #[test]
    fn trocar_mantem_a_ordem_e_o_resto() {
        let mut v = vec![
            e("TITLE=Um"),
            e("genre=Indie Rock"),
            e("GENRE=Vocal"),
            e("TRACKNUMBER=09"),
        ];
        assert_eq!(valores(&v, "Genre"), ["Indie Rock", "Vocal"]);
        assert!(trocar(&mut v, "GENRE", &["Alternative".into()]));
        assert_eq!(v, [e("TITLE=Um"), e("GENRE=Alternative"), e("TRACKNUMBER=09")]);
        assert!(!trocar(&mut v, "genre", &["Alternative".into()]), "igual não muda");
        assert!(trocar(&mut v, "DISCNUMBER", &["2".into()]));
        assert_eq!(v.last().unwrap(), &e("DISCNUMBER=2"));
        assert!(trocar(&mut v, "TITLE", &[]));
        assert!(valores(&v, "TITLE").is_empty());
    }
}
