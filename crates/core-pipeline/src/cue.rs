//! Leitura de `.cue` (porte do `parse_cue` do Audiophile em Python).
//!
//! Texto em UTF-8 (com ou sem BOM); se não for, Windows-1252 (o comum em cue antigo), que aqui nunca
//! falha: os cinco bytes que o 1252 não define viram o caractere Latin-1 de mesmo número.

use std::path::{Path, PathBuf};

/// Uma faixa do cue.
#[derive(Debug, Clone, PartialEq)]
pub struct FaixaCue {
    pub numero: u32,
    pub titulo: String,
    pub interprete: String,
    /// Começo (INDEX 01) em quadros de CD (1/75 s), exato.
    pub inicio_cd: u64,
}

impl FaixaCue {
    pub fn inicio_s(&self) -> f64 {
        self.inicio_cd as f64 / 75.0
    }

    /// Começo em amostras na taxa dada (exato para 44,1, 48, 88,2, 96, 176,4 e 192 kHz).
    pub fn inicio_em(&self, taxa: u32) -> u64 {
        self.inicio_cd * u64::from(taxa) / 75
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cue {
    /// O primeiro arquivo citado (FILE).
    pub arquivo: String,
    pub titulo: String,
    pub interprete: String,
    pub data: String,
    pub genero: String,
    pub faixas: Vec<FaixaCue>,
    /// Quantas linhas FILE: mais de uma é cue de faixas já separadas.
    pub arquivos: usize,
}

pub(crate) const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Bytes de texto para `String`: UTF-8 (sem o BOM) ou Windows-1252.
pub fn texto(bytes: &[u8]) -> String {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_owned(),
        Err(_) => b
            .iter()
            .map(|&c| match c {
                0x80..=0x9F => CP1252[usize::from(c - 0x80)],
                _ => char::from(c),
            })
            .collect(),
    }
}

fn sem_aspas(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        v[1..v.len() - 1].to_owned()
    } else {
        v.to_owned()
    }
}

/// `FILE "nome com espaço.wav" WAVE` ou `FILE nome.wav WAVE` → o nome.
fn nome_do_file(resto: &str) -> String {
    let r = resto.trim();
    if let Some(sem) = r.strip_prefix('"')
        && let Some(fim) = sem.rfind('"')
    {
        return sem[..fim].to_owned();
    }
    // sem aspas: tira o tipo (a última palavra), se houver
    match r.rsplit_once(char::is_whitespace) {
        Some((nome, _)) if !nome.trim().is_empty() => nome.trim().to_owned(),
        _ => r.to_owned(),
    }
}

/// `mm:ss:ff` → quadros de CD.
fn tempo(v: &str) -> Option<u64> {
    let mut p = v.trim().split(':');
    let (m, s, f) = (p.next()?, p.next()?, p.next()?);
    let (m, s, f): (u64, u64, u64) = (m.parse().ok()?, s.parse().ok()?, f.parse().ok()?);
    if s >= 60 || f >= 75 {
        return None;
    }
    m.checked_mul(60)?.checked_add(s)?.checked_mul(75)?.checked_add(f)
}

pub fn analisar(conteudo: &str) -> Cue {
    let mut cue = Cue::default();
    let mut atual: Option<usize> = None;
    for linha in conteudo.lines() {
        let linha = linha.trim();
        let (chave, resto) = match linha.split_once(char::is_whitespace) {
            Some((k, r)) => (k.to_ascii_uppercase(), r.trim()),
            None => (linha.to_ascii_uppercase(), ""),
        };
        match chave.as_str() {
            "FILE" => {
                cue.arquivos += 1;
                if cue.arquivo.is_empty() {
                    cue.arquivo = nome_do_file(resto);
                }
            }
            "TRACK" => {
                let n = resto
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(cue.faixas.len() as u32 + 1);
                cue.faixas.push(FaixaCue {
                    numero: n,
                    titulo: String::new(),
                    interprete: String::new(),
                    inicio_cd: 0,
                });
                atual = Some(cue.faixas.len() - 1);
            }
            "TITLE" => match atual {
                None => cue.titulo = sem_aspas(resto),
                Some(i) => cue.faixas[i].titulo = sem_aspas(resto),
            },
            "PERFORMER" => match atual {
                None => cue.interprete = sem_aspas(resto),
                Some(i) => cue.faixas[i].interprete = sem_aspas(resto),
            },
            "INDEX" => {
                if let Some(i) = atual {
                    let mut p = resto.split_whitespace();
                    if p.next() == Some("01")
                        && let Some(t) = p.next().and_then(tempo)
                    {
                        cue.faixas[i].inicio_cd = t;
                    }
                }
            }
            "REM" => {
                if let Some((sub, valor)) = resto.split_once(char::is_whitespace) {
                    match sub.to_ascii_uppercase().as_str() {
                        "DATE" => cue.data = sem_aspas(valor),
                        "GENRE" => cue.genero = sem_aspas(valor),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    cue
}

pub fn ler(caminho: &Path) -> std::io::Result<Cue> {
    Ok(analisar(&texto(&std::fs::read(caminho)?)))
}

/// O arquivo de áudio único a que o cue se refere; `None` para cue de faixas já separadas (mais de um
/// FILE ou uma faixa só). O nome no cue às vezes não bate a extensão ("disco.wav" com o arquivo em FLAC):
/// vale o mesmo nome com outra extensão de áudio, ou o nome do próprio cue.
pub fn imagem_de(caminho_cue: &Path, cue: &Cue) -> Option<PathBuf> {
    if cue.arquivos != 1 || cue.faixas.len() < 2 {
        return None;
    }
    let pasta = caminho_cue.parent()?;
    let nome = Path::new(&cue.arquivo).file_name()?;
    let citado = pasta.join(nome);
    if citado.is_file() {
        return Some(citado);
    }
    let stem = |p: &Path| {
        p.file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let alvos = [stem(Path::new(nome)), stem(caminho_cue)];
    let mut achados: Vec<PathBuf> = std::fs::read_dir(pasta)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && crate::arquivos::e_fonte(p) && alvos.contains(&stem(p)))
        .collect();
    achados.sort();
    achados.into_iter().next()
}

#[cfg(test)]
mod testes {
    use super::*;

    pub const CUE: &str = "REM GENRE \"Indie Rock\"\nREM DATE 1999\nPERFORMER \"Banda Teste\"\nTITLE \"Disco Inteiro\"\n\
FILE \"{image}\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Primeira\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n\
    TITLE \"Segunda: a volta?\"\n    PERFORMER \"Convidado\"\n    INDEX 00 00:01:50\n    INDEX 01 00:02:00\n\
  TRACK 03 AUDIO\n    TITLE \"Terceira\"\n    INDEX 01 00:03:37\n";

    #[test]
    fn tempo_que_nao_cabe_no_numero() {
        let c = analisar("TRACK 01 AUDIO\nINDEX 01 9999999999999999999:00:00");
        assert_eq!(c.faixas[0].inicio_cd, 0);
        assert_eq!(tempo("999999999999999999:00:00"), None);
    }

    #[test]
    fn cue_completo() {
        let c = analisar(&CUE.replace("{image}", "disco.wav"));
        assert_eq!(
            (
                c.titulo.as_str(),
                c.interprete.as_str(),
                c.data.as_str(),
                c.genero.as_str(),
                c.arquivo.as_str(),
                c.arquivos
            ),
            ("Disco Inteiro", "Banda Teste", "1999", "Indie Rock", "disco.wav", 1)
        );
        assert_eq!(c.faixas.iter().map(|f| f.numero).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(c.faixas[1].interprete, "Convidado");
        assert!((c.faixas[1].inicio_s() - 2.0).abs() < 1e-9, "INDEX 01, não o 00");
        assert!((c.faixas[2].inicio_s() - (3.0 + 37.0 / 75.0)).abs() < 1e-9);
        assert_eq!(c.faixas[2].inicio_em(44_100), 3 * 44_100 + 37 * 588);
    }

    #[test]
    fn cue_em_cp1252_e_com_bom() {
        let mut b = b"TITLE \"Can".to_vec();
        b.extend_from_slice(&[0xE7, 0xE3]); // çã em 1252
        b.extend_from_slice(b"o \x93x\x94\"\nFILE \"a.flac\" WAVE\n  TRACK 01 AUDIO\n");
        assert_eq!(analisar(&texto(&b)).titulo, "Canção “x”");
        let mut u = b"\xEF\xBB\xBF".to_vec();
        u.extend_from_slice("TITLE \"Ação\"".as_bytes());
        assert_eq!(analisar(&texto(&u)).titulo, "Ação");
    }

    #[test]
    fn file_sem_aspas_e_cue_de_faixas_separadas() {
        let c = analisar("FILE disco.flac WAVE\nTRACK 01 AUDIO\nTRACK 02 AUDIO\n");
        assert_eq!(c.arquivo, "disco.flac");
        let separadas = analisar("FILE \"01.flac\" WAVE\n  TRACK 01 AUDIO\nFILE \"02.flac\" WAVE\n  TRACK 02 AUDIO\n");
        assert_eq!(separadas.arquivos, 2);
        assert!(imagem_de(Path::new("x/a.cue"), &separadas).is_none());
    }

    #[test]
    fn imagem_com_extensao_trocada() {
        let t = crate::testes_comuns::Tmp::new("cue-img");
        std::fs::write(t.0.join("disco.flac"), b"x").unwrap();
        let c = analisar(&CUE.replace("{image}", "disco.wav"));
        assert_eq!(imagem_de(&t.0.join("qualquer.cue"), &c), Some(t.0.join("disco.flac")));
        std::fs::remove_file(t.0.join("disco.flac")).unwrap();
        std::fs::write(t.0.join("qualquer.ape"), b"x").unwrap();
        assert_eq!(
            imagem_de(&t.0.join("qualquer.cue"), &c),
            Some(t.0.join("qualquer.ape")),
            "pelo nome do cue"
        );
    }
}
