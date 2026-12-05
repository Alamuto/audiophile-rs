//! Varredura, tags, capas, gêneros e organização da biblioteca.

pub mod agrupar;
pub mod capas;
pub mod colecao;
pub mod delimitado;
pub mod generos;
mod nomes_com_barra;
pub mod observar;
pub mod tags;
pub mod varredura;

// dependência ligada desde a R0; os eventos da biblioteca entram nela no passo do motor
use core_model as _;

pub const MODULE: &str = "core-library";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "core-library");
    }
}
