//! Playlists importadas: o primeiro byte escolhe o formato, o resto é o arquivo.
#![no_main]

use std::path::Path;

use core_library::playlist_io::{Formato, NaColecao, ler, resolver};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|b: &[u8]| {
    let Some((&qual, resto)) = b.split_first() else { return };
    let f = [Formato::M3u8, Formato::Xspf, Formato::Csv, Formato::Json, Formato::Txt][qual as usize % 5];
    let t = String::from_utf8_lossy(resto);
    let (nome, v) = ler(&t, f, Some(Path::new("D:/listas/x.m3u8")));
    let artistas = ["Banda".to_owned()];
    let c = [NaColecao {
        caminho: "D:/listas/a.flac",
        titulo: "Um",
        artistas: &artistas,
    }];
    let n = v.len();
    let r = resolver(nome, &v, c);
    assert_eq!(r.caminhos.len() + r.faltando.len(), n);
});
