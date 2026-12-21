//! Metadados (R4.5, porte do `enricher.py`, do `lookup_cache.py` e do `hub/lyrics.py`): completar tags
//! e capa que faltam nos arquivos convertidos pelo MusicBrainz, pelos IDs do Picard e pelo AcoustID, com
//! revisão das correspondências incertas e cache das consultas; e as letras `.lrc` ao lado de cada
//! arquivo pronto.
//!
//! Nada é gravado na coleção (R-D14): o enriquecedor só mexe nos arquivos convertidos, e só nos campos
//! vazios.

pub mod editor;
pub mod enriquecer;
pub mod fonte;
pub mod letras;
pub mod semelhanca;
pub mod tags;

pub use enriquecer::{Completar, Origem, Pedido, Pendente, Resultado, aplicar, enriquecer};
pub use fonte::{Fonte, Internet};
