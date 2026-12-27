//! O que o próprio app lê byte a byte: o comentário do Opus, as páginas Ogg e a folha `.cue`.
#![no_main]

use core_pipeline::{cue, ogg};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|b: &[u8]| {
    if let Ok(t) = ogg::OpusTags::analisar(b) {
        let de_novo = ogg::OpusTags::analisar(&t.pacote(0)).expect("o que ele escreve, ele lê");
        assert_eq!((&de_novo.fornecedor, &de_novo.linhas), (&t.fornecedor, &t.linhas));
    }
    let mut r = b;
    while let Ok(Some(_)) = ogg::Pagina::ler(&mut r) {}
    cue::analisar(&String::from_utf8_lossy(b));
});
