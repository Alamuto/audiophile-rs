//! MusicBrainz, AcoustID, letras, scrobbling e Discord.
//!
//! Letras locais (R2.4). O resto entra na fase indicada em `docs/paridade.md`.

pub mod letras;

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use core_model as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "core-meta";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "core-meta");
    }
}
