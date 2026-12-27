//! Arquivos de música: o primeiro byte escolhe a extensão, o resto é o arquivo. O pânico da biblioteca de etiquetas é
//! cercado em `tags::ler` (vira "não deu para ler"); aqui se procura o que a cerca não segura: laço e memória.
#![no_main]

use std::sync::Once;

use core_library::{flac_comentario, tags};
use libfuzzer_sys::fuzz_target;

const EXT: [&str; 8] = ["flac", "mp3", "m4a", "ogg", "opus", "wav", "aiff", "aac"];

/// O gancho da libFuzzer derruba o programa em qualquer pânico, até no cercado (com `FUZZ_DIZ`, ele aparece na tela).
static SEM_GANCHO: Once = Once::new();

fuzz_target!(|b: &[u8]| {
    SEM_GANCHO.call_once(|| {
        std::panic::set_hook(Box::new(|i| {
            if std::env::var_os("FUZZ_DIZ").is_some() {
                eprintln!("{i}")
            }
        }))
    });
    let Some((&qual, resto)) = b.split_first() else { return };
    let p = std::env::temp_dir().join(format!("av-fuzz-{}.{}", std::process::id(), EXT[qual as usize % 8]));
    if std::fs::write(&p, resto).is_err() {
        return;
    }
    let lido = tags::ler(&p);
    assert_eq!(lido.faixa.caminho, p.to_string_lossy());
    tags::isrc(&p);
    let _ = flac_comentario::ler(&p);
});
