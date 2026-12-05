//! Conexões Soulseek, rede distribuída, transferências e mapeamento de porta.
//!
//! Fase R0: esqueleto. O conteúdo entra na fase indicada em `docs/paridade.md`.

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use slsk_proto as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "slsk-net";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "slsk-net");
    }
}
