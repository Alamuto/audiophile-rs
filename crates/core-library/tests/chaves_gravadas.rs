//! As chaves de agrupar a coleção ficam no banco: as mesmas da 2.5.1 (`core-model/tests/chaves_gravadas.rs`).

use core_library::agrupar::{SEPARADORES_PADRAO, chave_album, chave_artistas};

include!("../../core-model/tests/amostra.inc");

#[test]
fn as_da_colecao_nao_mudaram() {
    let era: Vec<(&str, &str)> = include_str!("../../core-model/tests/chaves-2.5.1.tsv")
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .collect();
    for (i, s) in AMOSTRA.iter().enumerate() {
        let outro = AMOSTRA[(i * 7 + 3) % AMOSTRA.len()];
        for (nome, agora) in [
            ("album_da_colecao", chave_album(s, &[outro])),
            ("artistas_da_colecao", chave_artistas(s, SEPARADORES_PADRAO, &[])),
        ] {
            let agora = format!("{i}\t{}", agora.escape_default());
            assert!(era.contains(&(nome, agora.as_str())), "{nome} mudou: {s:?} → {agora}");
        }
    }
}
