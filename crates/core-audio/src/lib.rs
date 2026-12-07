//! Motor de áudio: decodificação em fluxo, DSP, fila sem intervalo, crossfade e saída WASAPI.

pub mod autoeq;
pub mod decodificar;
pub mod dsp;
pub mod fila;
pub mod onda;
pub mod player;
pub mod reamostrar;
pub mod saida;
#[cfg(windows)]
pub mod wasapi;

// dependência ligada desde a R0
use core_model as _;

pub const MODULE: &str = "core-audio";

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "core-audio");
    }
}
