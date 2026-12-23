//! Cerca em volta das bibliotecas que leem arquivos de música (decodificadores e etiquetas): um arquivo malformado
//! pode fazê-las entrar em pânico, e isso tem de custar aquele arquivo, não a linha de execução inteira.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Roda `f`; se ela entrar em pânico, devolve o motivo. O que `f` mexeu pela metade não deve ser usado depois, e
/// `f` não deve segurar uma trava compartilhada (ela ficaria envenenada).
pub fn sem_panico<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|p| {
        let motivo = p
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| p.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        format!("erro inesperado: {motivo}")
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn devolve_o_motivo() {
        assert_eq!(sem_panico(|| 7), Ok(7));
        assert_eq!(
            sem_panico(|| panic!("ruim")),
            Err::<(), _>("erro inesperado: ruim".into())
        );
        let v: Vec<u8> = Vec::new();
        let n = std::hint::black_box(3);
        assert!(sem_panico(|| v[n]).unwrap_err().contains("out of bounds"));
    }
}
