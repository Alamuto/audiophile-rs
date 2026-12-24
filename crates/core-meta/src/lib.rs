//! Metadados e serviços externos: letras (locais e LRCLIB), MusicBrainz e Cover Art Archive,
//! Wikidata/Wikipédia (foto e biografia do artista), scrobbling (Last.fm, ListenBrainz) e Discord.
//!
//! Só clientes, sem estado: quem decide quando chamar, guarda no banco e respeita as escolhas do
//! usuário é o motor (`engine::servicos`). Identificação pelo som: `acoustid` (R4.5).

pub mod acoustid;
pub mod discord;
pub mod http;
pub mod imagens;
pub mod lastfm;
pub mod letra_palavras;
pub mod letras;
pub mod links;
pub mod listenbrainz;
pub mod lrclib;
pub mod musicbrainz;
pub mod wikidata;
pub mod youtube;

// dependências ligadas desde a R0 (as camadas do plano, seção 6.4)
use core_model as _;
use tracing as _;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "core-meta";

/// Uma escuta para os serviços de scrobbling.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Escuta {
    /// Artista principal (o primeiro, quando há vários).
    pub artista: String,
    pub titulo: String,
    pub album: String,
    pub artista_album: String,
    pub duracao_s: u32,
    /// Quando começou, em segundos Unix.
    pub quando: i64,
    /// ID da gravação no MusicBrainz, se houver.
    pub mbid: String,
}

#[cfg(test)]
mod tests {
    #[test]
    fn module_name() {
        assert_eq!(super::MODULE, "core-meta");
    }
}

/// Contra os serviços de verdade, com uma faixa conhecida (nada da coleção do usuário):
/// `cargo test -p core-meta -- --ignored rede`.
#[cfg(test)]
mod rede {
    #[test]
    #[ignore = "usa a internet: serviços de verdade"]
    fn rede_servicos_abertos() {
        let l = crate::lrclib::buscar("Radiohead", "Karma Police", "OK Computer", 264)
            .unwrap()
            .expect("LRCLIB tem esta");
        assert!(l.sincronizada.is_some(), "{l:?}");
        let a = crate::musicbrainz::buscar_artista("Radiohead")
            .unwrap()
            .expect("MB acha");
        let a = crate::musicbrainz::artista(&a.mbid).unwrap().unwrap();
        let q = a.wikidata.clone().expect("tem wikidata");
        let e = crate::wikidata::entidade(&q).unwrap().unwrap();
        let img = crate::wikidata::baixar_imagem(e.imagem.as_deref().unwrap(), 300)
            .unwrap()
            .unwrap();
        assert!(img.len() > 5000);
        let r = crate::wikidata::resumo("pt", e.wiki_pt.as_deref().unwrap())
            .unwrap()
            .unwrap();
        println!(
            "{} | {} bytes | {}",
            a.nome,
            img.len(),
            &r.texto[..80.min(r.texto.len())]
        );
        let rel = crate::musicbrainz::lancamento("b1392450-e666-3926-a536-22c65f834433").unwrap();
        println!("{rel:?}");
    }
}
