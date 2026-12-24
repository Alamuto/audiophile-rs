//! Letras sincronizadas (`.lrc`) ao lado de cada arquivo pronto (porte do `hub/lyrics.py`): o celular
//! não busca letra das músicas da esteira, elas chegam prontas.
//!
//! De onde vem, nesta ordem:
//! 1. um `.lrc` ao lado da origem (mesmo nome): copiado;
//! 2. letra sincronizada gravada na origem (SYNCEDLYRICS/LYRICS com marcas `[mm:ss.xx]`): extraída;
//! 3. o LRCLIB (aberto, sem conta), se a busca online estiver ligada. Só saem do computador o artista,
//!    o álbum, o título e a duração. Respostas (inclusive "não tem") ficam 30 dias no cache.
//!
//! Letra sem sincronia não vira `.lrc`. Nunca sobrescreve um `.lrc` que já exista. Rede fora desliga a
//! busca online pelo resto do lote (sem travar a esteira).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use core_store::consultas::Consultas;
use serde::{Deserialize, Serialize};

/// Dias que uma resposta do LRCLIB fica no cache.
pub const DIAS_CACHE: u64 = 30;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relatorio {
    pub copiadas: usize,
    pub embutidas: usize,
    pub baixadas: usize,
    pub faltando: usize,
    /// A rede caiu: as que faltam ficam para depois.
    pub sem_rede: bool,
}

/// Tem pelo menos 3 linhas começando com `[m:ss]`, `[mm:ss.xx]` ou `[mm:ss:xx]`.
pub fn sincronizada(texto: &str) -> bool {
    texto.lines().filter(|l| comeca_com_tempo(l.trim_start())).count() >= 3
}

/// `^\[\d{1,3}:\d{2}(?:[.:]\d{1,3})?\]`
fn comeca_com_tempo(l: &str) -> bool {
    let Some(r) = l.strip_prefix('[') else { return false };
    let b = r.as_bytes();
    let mut i = 0;
    while i < b.len() && i < 3 && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 || b.get(i) != Some(&b':') {
        return false;
    }
    i += 1;
    if !(b.get(i).is_some_and(u8::is_ascii_digit) && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
        return false;
    }
    i += 2;
    if matches!(b.get(i), Some(b'.' | b':')) {
        let ini = i + 1;
        let mut j = ini;
        while j < b.len() && j - ini < 3 && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == ini {
            return false;
        }
        i = j;
    }
    b.get(i) == Some(&b']')
}

/// O que a busca precisa da origem.
#[derive(Debug, Clone, Default)]
pub struct InfoFaixa {
    pub artista: String,
    pub album: String,
    pub titulo: String,
    pub duracao: f64,
    pub letra: String,
}

/// Artista, álbum, título, duração e letra gravada.
pub fn info_da_faixa(p: &Path) -> InfoFaixa {
    use lofty::file::AudioFile;
    let (com, _) = crate::organizar::tags_da_fonte(p);
    let pega = |ks: &[&str]| {
        ks.iter()
            .find_map(|k| {
                com.iter()
                    .find(|(c, v)| c.eq_ignore_ascii_case(k) && !v.trim().is_empty())
                    .map(|(_, v)| v.clone())
            })
            .unwrap_or_default()
    };
    let duracao = lofty::read_from_path(p)
        .map(|f| f.properties().duration().as_secs_f64())
        .unwrap_or(0.0);
    InfoFaixa {
        artista: pega(&["ARTIST", "ALBUMARTIST"]),
        album: pega(&["ALBUM"]),
        titulo: pega(&["TITLE"]),
        duracao,
        letra: pega(&["SYNCEDLYRICS", "LYRICS", "UNSYNCEDLYRICS"]),
    }
}

/// Busca online: `Some("")` = respondeu e não tem letra sincronizada; `None` = a rede falhou.
pub type Buscar<'a> = &'a dyn Fn(&InfoFaixa) -> Option<String>;

/// O LRCLIB de verdade.
pub fn buscar_no_lrclib(i: &InfoFaixa) -> Option<String> {
    let dur = i.duracao.round() as u32;
    match core_meta::lrclib::buscar(&i.artista, &i.titulo, &i.album, dur) {
        Ok(Some(l)) => {
            let lrc = l.sincronizada.filter(|t| sincronizada(t)).unwrap_or_default();
            // o tempo das palavras vai junto no `.lrc`, e chega ao celular com a música
            Some(match l.palavras {
                Some(p) if !lrc.is_empty() => core_meta::letra_palavras::no_lrc(&lrc, &p),
                _ => lrc,
            })
        }
        Ok(None) => Some(String::new()),
        Err(e) if e.passageiro() => None,
        Err(_) => Some(String::new()),
    }
}

fn gravar(alvo: &Path, texto: &str) -> std::io::Result<()> {
    let tmp = alvo.with_file_name(format!(
        "{}.tmp",
        alvo.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    std::fs::write(&tmp, format!("{}\n", texto.trim()))?;
    std::fs::rename(&tmp, alvo)
}

/// Grava `<saída>.lrc` para cada par (origem, saída) quando acha letra sincronizada.
pub fn colocar(
    pares: &[(PathBuf, PathBuf)],
    online: bool,
    cache: Option<&Consultas>,
    cancelar: &AtomicBool,
    buscar: Buscar<'_>,
) -> Relatorio {
    let mut r = Relatorio::default();
    for (origem, saida) in pares {
        if cancelar.load(Ordering::Relaxed) {
            break;
        }
        let alvo = saida.with_extension("lrc");
        if alvo.exists() || !saida.exists() {
            continue;
        }
        let ao_lado = origem.with_extension("lrc");
        if ao_lado.is_file() {
            if std::fs::copy(&ao_lado, &alvo).is_ok() {
                r.copiadas += 1;
            } else {
                r.faltando += 1;
            }
            continue;
        }
        let info = info_da_faixa(origem);
        if sincronizada(&info.letra) {
            if gravar(&alvo, &info.letra).is_ok() {
                r.embutidas += 1;
            } else {
                r.faltando += 1;
            }
            continue;
        }
        if !online || r.sem_rede || info.artista.is_empty() || info.titulo.is_empty() {
            r.faltando += 1;
            continue;
        }
        let chave = [
            info.artista.to_lowercase(),
            info.titulo.to_lowercase(),
            info.album.to_lowercase(),
            (info.duracao.round() as i64).to_string(),
        ]
        .join("|");
        let guardada = cache
            .and_then(|c| c.get("lrclib", &chave))
            .and_then(|t| serde_json::from_str::<String>(&t).ok());
        let texto = match guardada {
            Some(t) => t,
            None => match buscar(&info) {
                Some(t) => {
                    if let Some(c) = cache {
                        c.put("lrclib", &chave, &serde_json::Value::String(t.clone()).to_string());
                    }
                    t
                }
                None => {
                    r.sem_rede = true; // rede fora: para de tentar neste lote
                    r.faltando += 1;
                    continue;
                }
            },
        };
        if !texto.is_empty() && gravar(&alvo, &texto).is_ok() {
            r.baixadas += 1;
        } else {
            r.faltando += 1;
        }
    }
    r
}

#[cfg(test)]
mod testes {
    use std::cell::Cell;
    use std::time::Duration;

    use super::*;
    use crate::testes_comuns::{Tmp, gravar_flac};

    const LRC: &str = "[00:01.00]um\n[00:02.50]dois\n[00:04.00]tres\n";

    fn par(t: &Tmp, nome: &str, tags: &[(&str, &str)]) -> (PathBuf, PathBuf) {
        let o = gravar_flac(&t.0.join(format!("{nome}.flac")), &vec![0; 44_100 * 2], tags);
        let s = t.0.join("prontos").join(format!("{nome}.opus"));
        std::fs::create_dir_all(s.parent().unwrap()).unwrap();
        std::fs::write(&s, b"opus").unwrap();
        (o, s)
    }

    #[test]
    fn reconhece_sincronia() {
        assert!(sincronizada(LRC));
        assert!(sincronizada("[1:02]a\n[01:03:5]b\n  [100:00.123]c"));
        assert!(!sincronizada("[00:01.00]a\n[00:02.00]b\nsó texto"));
        assert!(!sincronizada("[ar:Artista]\n[ti:Titulo]\n[al:x]\n[00:01.00]a"));
    }

    #[test]
    fn copia_embutida_e_lrclib_com_cache() {
        let t = Tmp::new("letras");
        let a = par(&t, "a", &[("ARTIST", "X"), ("TITLE", "A")]);
        std::fs::write(a.0.with_extension("lrc"), LRC).unwrap();
        let b = par(&t, "b", &[("ARTIST", "X"), ("TITLE", "B"), ("LYRICS", LRC)]);
        let c = par(&t, "c", &[("ARTIST", "X"), ("TITLE", "C"), ("ALBUM", "Al")]);
        let d = par(&t, "d", &[("ARTIST", "X"), ("TITLE", "D")]);
        let e = par(&t, "e", &[("TITLE", "Sem artista")]);
        let cache = Consultas::abrir(&t.0.join("c.db"), Duration::from_secs(3600));
        let chamadas = Cell::new(0);
        let busca = |i: &InfoFaixa| {
            chamadas.set(chamadas.get() + 1);
            assert!((i.duracao - 1.0).abs() < 0.01);
            Some(if i.titulo == "C" { LRC.to_owned() } else { String::new() })
        };
        let nada = AtomicBool::new(false);
        let pares = [a.clone(), b.clone(), c.clone(), d.clone(), e.clone()];
        let r = colocar(&pares, true, Some(&cache), &nada, &busca);
        assert_eq!(
            r,
            Relatorio {
                copiadas: 1,
                embutidas: 1,
                baixadas: 1,
                faltando: 2,
                sem_rede: false
            }
        );
        assert_eq!(std::fs::read_to_string(a.1.with_extension("lrc")).unwrap(), LRC);
        assert!(
            std::fs::read_to_string(c.1.with_extension("lrc"))
                .unwrap()
                .starts_with("[00:01.00]um")
        );
        assert!(!d.1.with_extension("lrc").exists());
        assert_eq!(chamadas.get(), 2);
        // de novo: as que existem não são tocadas; "não tem" veio do cache, sem chamar a rede
        std::fs::write(c.1.with_extension("lrc"), "minha").unwrap();
        let r = colocar(&pares, true, Some(&cache), &nada, &busca);
        assert_eq!(chamadas.get(), 2);
        assert_eq!(r.faltando, 2);
        assert_eq!(std::fs::read_to_string(c.1.with_extension("lrc")).unwrap(), "minha");
    }

    #[test]
    fn rede_fora_para_de_tentar_e_desligado_nao_busca() {
        let t = Tmp::new("letras-rede");
        let pares: Vec<_> = ["a", "b", "c"]
            .iter()
            .map(|n| par(&t, n, &[("ARTIST", "X"), ("TITLE", n)]))
            .collect();
        let chamadas = Cell::new(0);
        let fora = |_: &InfoFaixa| {
            chamadas.set(chamadas.get() + 1);
            None
        };
        let nada = AtomicBool::new(false);
        let r = colocar(&pares, true, None, &nada, &fora);
        assert!(r.sem_rede);
        assert_eq!((chamadas.get(), r.faltando), (1, 3));
        let r = colocar(&pares, false, None, &nada, &fora);
        assert_eq!((chamadas.get(), r.faltando, r.sem_rede), (1, 3, false));
    }
}
