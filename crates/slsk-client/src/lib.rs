//! Buscas, filas, compartilhamento, chat e amigos: a API do Soulseek para o motor.
//!
//! Fase R0: esqueleto. O conteúdo entra na fase indicada em `docs/paridade.md`.

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use core_model as _;
use slsk_net as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "slsk-client";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "slsk-client");
    }
}
