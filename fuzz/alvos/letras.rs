//! Letras que vêm de arquivos e da internet: LRC simples e rico, TTML, texto puro e o `lyricsfile` do LRCLIB.
#![no_main]

use core_meta::letra_palavras::{do_lyricsfile, do_registro};
use core_meta::letras::{Letra, em_lrc, interpretar, linha_em, progresso_da_linha};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|b: &[u8]| {
    let t = String::from_utf8_lossy(b);
    if let Some(Letra::Sincronizada(l)) = interpretar(&t) {
        assert!(l.is_sorted_by_key(|x| x.inicio_ms));
        for ms in [0, 1000, l[l.len() - 1].inicio_ms, u64::MAX] {
            if let Some(i) = linha_em(&l, ms) {
                let p = progresso_da_linha(&l, i, ms);
                assert!((0.0..=1.0).contains(&p), "{p}");
            }
        }
        em_lrc(&l);
    }
    do_lyricsfile(&t, 0);
    do_lyricsfile(&t, 20_000);
    if let Some((lrc, yaml)) = t.split_once("\n\n\n") {
        do_registro(lrc, yaml, 20_000);
    }
});
