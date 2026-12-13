//! Arquivo estragado ou feito para quebrar (baixado do Soulseek, de qualquer um): o decodificador, a
//! conferência de integridade e a leitura de etiquetas não podem derrubar o app. Um FLAC bom é
//! estragado de várias formas (bytes trocados, cortado, cabeçalho com tamanhos absurdos) e também
//! entram arquivos só de lixo com as extensões que o app abre.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use core_audio::decodificar::{Decodificador, conferir};
use core_pipeline::flac::EscritorFlac;

struct Sorte(u64);

impl Sorte {
    fn prox(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

fn flac_bom(p: &Path) {
    let tags = vec![
        ("TITLE".to_owned(), "x".to_owned()),
        ("ARTIST".to_owned(), "y".to_owned()),
    ];
    let mut w = EscritorFlac::novo(p, 44_100, 2, 16, &tags, &[]).unwrap();
    let am: Vec<i32> = (0..44_100 * 2)
        .map(|i| ((i as f64 * 0.031).sin() * 9_000.0) as i32)
        .collect();
    w.escrever(&am).unwrap();
    let fim = w.terminar().unwrap();
    std::fs::rename(fim, p).unwrap();
}

/// Abre, decodifica tudo, confere e lê as etiquetas: erro pode, pânico não.
fn tudo(p: &Path) {
    let nao = AtomicBool::new(false);
    if let Ok(mut d) = Decodificador::abrir(p) {
        let mut v = Vec::new();
        for _ in 0..10_000 {
            v.clear();
            match d.ler(&mut v) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }
    let _ = conferir(p, &nao);
    let _ = lofty::read_from_path(p);
}

#[test]
fn arquivos_estragados_nao_derrubam() {
    let dir = std::env::temp_dir().join(format!("audiophile-hostis-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bom = dir.join("bom.flac");
    flac_bom(&bom);
    let original = std::fs::read(&bom).unwrap();
    let alvo = dir.join("t.flac");
    let mut s = Sorte(0x1234_5678_9abc_def1);
    for rodada in 0..300 {
        let mut b = original.clone();
        match rodada % 4 {
            // bytes trocados em qualquer lugar (cabeçalho incluído)
            0 => {
                for _ in 0..1 + s.prox() % 8 {
                    let i = (s.prox() as usize) % b.len();
                    b[i] = s.prox() as u8;
                }
            }
            // só no começo: STREAMINFO e blocos de metadados com tamanhos absurdos
            1 => {
                for _ in 0..1 + s.prox() % 4 {
                    let i = 4 + (s.prox() as usize) % 120.min(b.len() - 4);
                    b[i] = 0xff;
                }
            }
            // cortado no meio
            2 => b.truncate((s.prox() as usize) % b.len()),
            // um pedaço repetido no meio (quadros fora de ordem)
            _ => {
                let a = (s.prox() as usize) % b.len();
                let z = (a + 4_000).min(b.len());
                let pedaco = b[a..z].to_vec();
                b.splice(a..a, pedaco);
            }
        }
        std::fs::write(&alvo, &b).unwrap();
        tudo(&alvo);
    }
    // lixo com cada extensão que o app abre
    for ext in ["flac", "mp3", "m4a", "ogg", "opus", "wav", "aiff", "wv"] {
        for n in [0usize, 3, 64, 5_000] {
            let lixo: Vec<u8> = (0..n).map(|_| s.prox() as u8).collect();
            let p = dir.join(format!("lixo.{ext}"));
            std::fs::write(&p, &lixo).unwrap();
            tudo(&p);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
