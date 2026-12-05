//! Junta os serviços: barramento de eventos, permissões por aparelho, modo sem janela.
//!
//! Fase R0: esqueleto. O conteúdo entra na fase indicada em `docs/paridade.md`.

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use core_audio as _;
use core_library as _;
use core_meta as _;
use core_model as _;
use core_pipeline as _;
use core_store as _;
use slsk_client as _;
use sync as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "engine";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "engine");
    }
}
