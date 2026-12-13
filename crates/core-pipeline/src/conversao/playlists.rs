//! Playlists (`.m3u` / `.m3u8`) convertidas junto com as músicas (porte do `playlists.py`).
//!
//! Uma playlist da origem aponta para `Álbum/01 - Faixa.flac`; a cópia no destino precisa apontar para
//! `Álbum/01 - Faixa.opus` (ou para o nome novo, se a faixa foi renomeada pelas tags). O mapa origem →
//! saída vem do registro do destino, então vale também para o que foi convertido em execuções anteriores.
//! Comentários e endereços da internet ficam; o `#EXTINF` sai junto com a faixa que não tem saída.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::arquivos::{chave, dentro_de, extensao};

pub const EXTENSOES: &[&str] = &["m3u", "m3u8"];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RelatorioPlaylists {
    /// Playlists gravadas no destino.
    pub gravadas: usize,
    /// Faixas apontadas para a saída.
    pub entradas: usize,
    /// Faixas sem saída correspondente (retiradas).
    pub faltando: usize,
    pub erros: Vec<String>,
}

/// As playlists em `raiz` (em ordem), fora de `excluir` (a saída, quando fica dentro da origem).
pub fn achar(raiz: &Path, recursivo: bool, excluir: Option<&Path>) -> Vec<PathBuf> {
    let w = walkdir::WalkDir::new(raiz)
        .min_depth(1)
        .max_depth(if recursivo { usize::MAX } else { 1 });
    let mut v: Vec<PathBuf> = w
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && EXTENSOES.contains(&extensao(e.path()).as_str()))
        .map(walkdir::DirEntry::into_path)
        .filter(|p| excluir.is_none_or(|x| !dentro_de(p, x)))
        .collect();
    v.sort();
    v
}

/// Como gravar de volta: UTF-8, ou Windows-1252 para um `.m3u` que estava nela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Codificacao {
    Utf8,
    Cp1252,
}

pub(crate) fn ler(p: &Path) -> std::io::Result<(Vec<String>, Codificacao)> {
    let b = std::fs::read(p)?;
    let utf8 = std::str::from_utf8(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).is_ok();
    let cod = if utf8 || extensao(p) == "m3u8" {
        Codificacao::Utf8
    } else {
        Codificacao::Cp1252
    };
    Ok((crate::cue::texto(&b).lines().map(str::to_owned).collect(), cod))
}

pub(crate) fn em_cp1252(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match u32::from(c) {
            n @ (0..0x80 | 0xA0..=0xFF) => n as u8,
            _ => crate::cue::CP1252
                .iter()
                .position(|&x| x == c)
                .map_or(b'?', |i| 0x80 + i as u8),
        })
        .collect()
}

/// `alvo` relativo à pasta `base` (como o `os.path.relpath`); `None` em unidades diferentes.
pub(crate) fn relativo(alvo: &Path, base: &Path) -> Option<PathBuf> {
    let partes = |p: &Path| -> Vec<String> {
        let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let mut v: Vec<String> = Vec::new();
        for c in abs.components() {
            match c {
                Component::ParentDir => {
                    v.pop();
                }
                Component::CurDir | Component::RootDir => {}
                o => v.push(o.as_os_str().to_string_lossy().into_owned()),
            }
        }
        v
    };
    let (a, b) = (partes(alvo), partes(base));
    let igual = |x: &String, y: &String| {
        if cfg!(windows) {
            x.to_lowercase() == y.to_lowercase()
        } else {
            x == y
        }
    };
    let comum = a.iter().zip(&b).take_while(|(x, y)| igual(x, y)).count();
    if comum == 0 {
        return None;
    }
    let mut r = PathBuf::new();
    for _ in comum..b.len() {
        r.push("..");
    }
    for p in &a[comum..] {
        r.push(p);
    }
    Some(r)
}

/// O que sai de uma playlist.
struct Convertida {
    /// `None` se nenhuma faixa tem saída (a playlist não é gravada).
    linhas: Option<Vec<String>>,
    entradas: usize,
    faltando: usize,
    cod: Codificacao,
}

fn converter(
    playlist: &Path,
    origem_raiz: &Path,
    saida_raiz: &Path,
    mapa: &HashMap<String, PathBuf>,
) -> std::io::Result<Convertida> {
    let (linhas, cod) = ler(playlist)?;
    let rel = playlist
        .strip_prefix(origem_raiz)
        .unwrap_or(playlist.file_name().map_or(playlist, Path::new));
    let pasta_saida = saida_raiz
        .join(rel)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| saida_raiz.into());
    let pasta = playlist.parent().unwrap_or(Path::new("."));
    let (mut fora, mut meta) = (Vec::new(), Vec::new());
    let (mut entradas, mut faltando) = (0, 0);
    for linha in linhas {
        let t = linha.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with('#') {
            if t.to_uppercase().starts_with("#EXTINF") {
                meta.push(linha)
            } else {
                fora.push(linha)
            }
            continue;
        }
        if t.contains("://") {
            fora.append(&mut meta);
            fora.push(linha);
            continue;
        }
        let f = Path::new(t);
        let f = if f.is_absolute() {
            f.to_path_buf()
        } else {
            pasta.join(f)
        };
        let Some(d) = mapa.get(&chave(&f)) else {
            faltando += 1;
            meta.clear();
            continue;
        };
        let alvo = relativo(d, &pasta_saida).unwrap_or_else(|| d.clone());
        let s = alvo.to_string_lossy();
        let s = if t.contains('\\') {
            s.replace('/', "\\")
        } else {
            s.replace('\\', "/")
        };
        fora.append(&mut meta);
        fora.push(s);
        entradas += 1;
    }
    Ok(Convertida {
        linhas: (entradas > 0).then_some(fora),
        entradas,
        faltando,
        cod,
    })
}

/// Converte as playlists de `origem_raiz` para `saida_raiz`. `pares` = (origem, saída final) de tudo que
/// existe no destino (registro + este lote).
pub fn converter_todas(
    origem_raiz: &Path,
    saida_raiz: &Path,
    pares: &[(PathBuf, PathBuf)],
    recursivo: bool,
) -> RelatorioPlaylists {
    let mut rel = RelatorioPlaylists::default();
    let mapa: HashMap<String, PathBuf> = pares
        .iter()
        .filter(|(_, d)| d.exists())
        .map(|(o, d)| (chave(o), d.clone()))
        .collect();
    for pl in achar(origem_raiz, recursivo, Some(saida_raiz)) {
        let nome = pl
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let r = converter(&pl, origem_raiz, saida_raiz, &mapa).and_then(|c| {
            rel.faltando += c.faltando;
            let Some(linhas) = c.linhas else { return Ok(()) };
            let alvo = saida_raiz.join(pl.strip_prefix(origem_raiz).unwrap_or(Path::new(&nome)));
            if let Some(p) = alvo.parent() {
                std::fs::create_dir_all(p)?;
            }
            let texto = linhas.join("\n") + "\n";
            let bytes = match c.cod {
                Codificacao::Utf8 => texto.into_bytes(),
                Codificacao::Cp1252 => em_cp1252(&texto),
            };
            let tmp = alvo.with_file_name(format!(
                "{}.tmp",
                alvo.file_name().unwrap_or_default().to_string_lossy()
            ));
            std::fs::write(&tmp, bytes)
                .and_then(|_| std::fs::rename(&tmp, &alvo))
                .inspect_err(|_| {
                    let _ = std::fs::remove_file(&tmp);
                })?;
            rel.gravadas += 1;
            rel.entradas += c.entradas;
            Ok(())
        });
        if let Err(e) = r {
            rel.erros.push(format!("{nome}: {e}"));
        }
    }
    rel
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    #[test]
    #[cfg(windows)] // caminhos do Windows (barra invertida, letra de unidade)
    fn troca_os_caminhos_e_tira_o_que_falta() {
        let t = Tmp::new("playlists");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        std::fs::create_dir_all(o.join("Álbum")).unwrap();
        std::fs::create_dir_all(s.join("Álbum")).unwrap();
        std::fs::write(s.join("Álbum").join("01 - Novo.opus"), b"x").unwrap();
        std::fs::write(
            o.join("lista.m3u8"),
            "\u{feff}#EXTM3U\n#EXTINF:10,Um\nÁlbum\\01.flac\n#EXTINF:20,Dois\nÁlbum/02.flac\nhttp://radio/x\n\n",
        )
        .unwrap();
        std::fs::write(o.join("Álbum").join("vazia.m3u"), "02.flac\n").unwrap();
        let pares = vec![
            (o.join("Álbum").join("01.flac"), s.join("Álbum").join("01 - Novo.opus")),
            (o.join("Álbum").join("02.flac"), s.join("Álbum").join("02.opus")), // não existe
        ];
        let r = converter_todas(&o, &s, &pares, true);
        assert_eq!(
            r,
            RelatorioPlaylists {
                gravadas: 1,
                entradas: 1,
                faltando: 2,
                erros: vec![]
            }
        );
        let texto = std::fs::read_to_string(s.join("lista.m3u8")).unwrap();
        assert_eq!(texto, "#EXTM3U\n#EXTINF:10,Um\nÁlbum\\01 - Novo.opus\nhttp://radio/x\n");
        assert!(
            !s.join("Álbum").join("vazia.m3u").exists(),
            "sem nenhuma faixa não é gravada"
        );
    }

    #[test]
    fn m3u_em_1252_volta_em_1252_e_subpasta_relativa() {
        let t = Tmp::new("playlists-1252");
        let (o, s) = (t.0.join("o"), t.0.join("s"));
        std::fs::create_dir_all(o.join("listas")).unwrap();
        std::fs::create_dir_all(s.join("A")).unwrap();
        std::fs::write(s.join("A").join("ção.opus"), b"x").unwrap();
        let mut b = b"../A/".to_vec();
        b.extend_from_slice(&[0xE7, 0xE3, b'o']);
        b.extend_from_slice(b".flac\r\n");
        std::fs::write(o.join("listas").join("l.m3u"), &b).unwrap();
        let pares = vec![(o.join("A").join("ção.flac"), s.join("A").join("ção.opus"))];
        let r = converter_todas(&o, &s, &pares, true);
        assert_eq!((r.gravadas, r.entradas), (1, 1));
        let mut esperado = b"../A/".to_vec();
        esperado.extend_from_slice(&[0xE7, 0xE3, b'o']);
        esperado.extend_from_slice(b".opus\n");
        assert_eq!(std::fs::read(s.join("listas").join("l.m3u")).unwrap(), esperado);
        assert!(
            converter_todas(&o, &s, &pares, false).gravadas == 0,
            "sem subpastas não acha"
        );
    }

    #[test]
    fn saida_dentro_da_origem_fica_de_fora() {
        let t = Tmp::new("playlists-dentro");
        std::fs::create_dir_all(t.0.join("saida")).unwrap();
        std::fs::write(t.0.join("a.m3u"), "x.flac\n").unwrap();
        std::fs::write(t.0.join("saida").join("b.m3u"), "x.opus\n").unwrap();
        assert_eq!(achar(&t.0, true, Some(&t.0.join("saida"))), vec![t.0.join("a.m3u")]);
    }
}
