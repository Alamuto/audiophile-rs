//! Verificação de integridade antes de um álbum entrar na coleção.
//!
//! Cada arquivo é decodificado inteiro pelo decodificador interno (sem tocar), com o MD5 do FLAC
//! conferido; qualquer trecho danificado, áudio faltando ou MD5 diferente reprova. FLAC decodifica a
//! centenas de vezes o tempo real, então um álbum leva poucos segundos. O que o decodificador interno não
//! lê vai para o ffmpeg, se houver (R-D9); sem ele, o arquivo passa marcado como "não verificado".

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use rayon::prelude::*;
use serde::Serialize;

use crate::ffmpeg;

/// Resultado de um arquivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conferido {
    pub caminho: PathBuf,
    pub ok: bool,
    /// Vazio quando passou; o motivo quando reprovou.
    pub problema: String,
    /// Passou sem ser verificado (formato que só o ffmpeg lê e ele não está instalado).
    pub sem_verificar: bool,
}

/// Resultado do álbum.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Relatorio {
    pub conferidos: Vec<Conferido>,
}

impl Relatorio {
    pub fn reprovados(&self) -> impl Iterator<Item = &Conferido> {
        self.conferidos.iter().filter(|c| !c.ok)
    }

    pub fn ok(&self) -> bool {
        self.conferidos.iter().all(|c| c.ok)
    }

    pub fn sem_verificar(&self) -> usize {
        self.conferidos.iter().filter(|c| c.sem_verificar).count()
    }
}

/// Formatos que o decodificador interno lê.
fn interno(p: &Path) -> bool {
    let e = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        e.as_str(),
        "flac" | "wav" | "aiff" | "aif" | "mp3" | "m4a" | "aac" | "alac" | "ogg" | "oga" | "opus"
    )
}

fn pelo_ffmpeg(caminho: &Path, cancelar: &AtomicBool) -> Conferido {
    let base = Conferido {
        caminho: caminho.to_path_buf(),
        ok: true,
        problema: String::new(),
        sem_verificar: false,
    };
    let Some(ff) = ffmpeg::achar() else {
        return Conferido {
            sem_verificar: true,
            ..base
        };
    };
    let args: [&std::ffi::OsStr; 7] = [
        "-i".as_ref(),
        caminho.as_os_str(),
        "-map".as_ref(),
        "0:a:0".as_ref(),
        "-f".as_ref(),
        "null".as_ref(),
        "-".as_ref(),
    ];
    match ffmpeg::rodar(&ff, &args, cancelar) {
        Ok((0, err)) if err.trim().is_empty() => base,
        Ok((codigo, err)) => Conferido {
            ok: false,
            problema: if err.trim().is_empty() {
                format!("o ffmpeg saiu com código {codigo}")
            } else {
                ffmpeg::linha_de_erro(&err)
            },
            ..base
        },
        Err(e) => Conferido {
            ok: false,
            problema: format!("não deu para rodar o ffmpeg: {e}"),
            ..base
        },
    }
}

/// Confere um arquivo.
pub fn conferir(caminho: &Path, cancelar: &AtomicBool) -> Conferido {
    if !interno(caminho) {
        return pelo_ffmpeg(caminho, cancelar);
    }
    let base = Conferido {
        caminho: caminho.to_path_buf(),
        ok: true,
        problema: String::new(),
        sem_verificar: false,
    };
    match core_audio::decodificar::conferir(caminho, cancelar) {
        Ok(c) if c.integro() => base,
        Ok(c) => Conferido {
            ok: false,
            problema: c.problema(),
            ..base
        },
        // não abriu por dentro: o ffmpeg dá a segunda opinião antes de reprovar (o leitor interno é
        // mais exigente com cabeçalhos incomuns que outros players aceitam)
        Err(e) if ffmpeg::achar().is_some() => {
            let segunda = pelo_ffmpeg(caminho, cancelar);
            if segunda.ok {
                segunda
            } else {
                Conferido {
                    problema: e.to_string(),
                    ..segunda
                }
            }
        }
        Err(e) => Conferido {
            ok: false,
            problema: e.to_string(),
            ..base
        },
    }
}

/// Confere todos, em paralelo (até `tarefas` de uma vez), na ordem recebida.
pub fn conferir_todos(arquivos: &[PathBuf], tarefas: usize, cancelar: &AtomicBool) -> Relatorio {
    if arquivos.is_empty() {
        return Relatorio::default();
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(tarefas.clamp(1, arquivos.len()))
        .build();
    let conferidos = match pool {
        Ok(p) => p.install(|| arquivos.par_iter().map(|a| conferir(a, cancelar)).collect()),
        Err(_) => arquivos.iter().map(|a| conferir(a, cancelar)).collect(),
    };
    Relatorio { conferidos }
}
