//! Conversão (R4.4, porte do conversor do Audiophile em Python): formatos e cópia inteligente, registro
//! de conversões, plano, conversão de um arquivo, lote com pós-processamento (ganho de álbum, capa de
//! pasta, playlists, órfãos), pasta vigiada e perfis.

pub mod arquivo;
pub mod capas;
pub mod discos;
pub mod formatos;
pub mod lote;
pub mod manifesto;
pub mod perfis;
pub mod plano;
pub mod playlists;
pub mod vigia;
