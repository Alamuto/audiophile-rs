//! Varredura, tags, capas, gêneros e organização da biblioteca.

pub mod agrupar;
pub mod artista;
pub mod auxio;
pub mod avaliacao;
pub mod capa_album;
pub mod capas;
pub mod colecao;
pub mod delimitado;
pub mod descobrir;
pub mod facetas;
pub mod flac_comentario;
pub mod generos;
pub mod guardado;
pub mod inteligente;
mod nomes_com_barra;
pub mod observar;
pub mod parecidas;
pub mod playlist_io;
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
