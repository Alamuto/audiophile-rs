//! Ponte entre o motor e o player: a saída do sistema e a montagem de itens da fila.

use std::path::{Path, PathBuf};

use core_audio::dsp::ReplayGain;
use core_audio::fila::Item;
use core_audio::saida::Abridor;

/// WASAPI no Windows; nos outros sistemas, por enquanto, a saída nula em tempo real.
pub fn abridor_padrao() -> Box<dyn Abridor> {
    #[cfg(windows)]
    {
        Box::new(core_audio::wasapi::AbridorWasapi)
    }
    #[cfg(not(windows))]
    {
        Box::new(core_audio::saida::AbridorNulo::novo(true))
    }
}

/// O da fila e o dos trechos de conferir (dois players, uma saída).
pub fn abridores() -> (Box<dyn Abridor>, Box<dyn Abridor>) {
    core_audio::saida::em_turnos(abridor_padrao(), abridor_padrao())
}

/// Item da fila com o ReplayGain lido das tags.
pub fn item_do_arquivo(caminho: &Path) -> Item {
    let f = core_library::tags::ler(caminho).faixa;
    Item {
        id: 0,
        bloco: 0,
        caminho: caminho.to_path_buf(),
        rg: ReplayGain {
            faixa_ganho: f.rg_faixa_ganho,
            faixa_pico: f.rg_faixa_pico,
            album_ganho: f.rg_album_ganho,
            album_pico: f.rg_album_pico,
        },
    }
}

/// Arquivos e pastas (com subpastas, em ordem de nome) viram itens da fila.
pub fn itens_de(alvos: &[PathBuf]) -> Vec<Item> {
    let mut caminhos = Vec::new();
    for a in alvos {
        if a.is_dir() {
            let mut v: Vec<PathBuf> = walkdir_simples(a)
                .into_iter()
                .filter(|p| core_library::tags::e_audio(p))
                .collect();
            v.sort();
            caminhos.extend(v);
        } else if a.is_file() {
            caminhos.push(a.clone());
        }
    }
    caminhos.iter().map(|c| item_do_arquivo(c)).collect()
}

fn walkdir_simples(dir: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(walkdir_simples(&p));
            } else {
                v.push(p);
            }
        }
    }
    v
}
