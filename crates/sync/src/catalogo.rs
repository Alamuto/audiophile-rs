//! O catálogo da coleção como viaja do PC para o celular (R11.1): uma linha por faixa, com um ID que não muda, e as
//! playlists. Só o que mudou desde a última vez, em páginas comprimidas (deflate).

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

/// Faixas por página: perto de 700 KB de JSON, 100 KB comprimidos.
pub const FAIXAS_POR_PAGINA: usize = 2_000;
/// Teto de uma página comprimida e de uma aberta, para um PC estragado não esgotar a memória do celular.
pub const PAGINA_MAX: usize = 16 << 20;
const ABERTA_MAX: u64 = 64 << 20;

fn zero<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Uma faixa. Nomes curtos: são dezenas de milhares de linhas. Os campos de várias vozes vão delimitados (`;a;;b;`),
/// como no banco.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaixaPc {
    pub id: String,
    /// Saiu da coleção: só o ID vale.
    #[serde(rename = "x", skip_serializing_if = "zero")]
    pub sumiu: bool,
    #[serde(rename = "t", skip_serializing_if = "zero")]
    pub titulo: String,
    #[serde(rename = "a", skip_serializing_if = "zero")]
    pub artistas: String,
    #[serde(rename = "aa", skip_serializing_if = "zero")]
    pub artistas_album: String,
    #[serde(rename = "al", skip_serializing_if = "zero")]
    pub album: String,
    #[serde(rename = "g", skip_serializing_if = "zero")]
    pub generos: String,
    #[serde(rename = "y", skip_serializing_if = "zero")]
    pub ano: u32,
    #[serde(rename = "d", skip_serializing_if = "zero")]
    pub disco: u32,
    #[serde(rename = "n", skip_serializing_if = "zero")]
    pub faixa: u32,
    #[serde(rename = "ms", skip_serializing_if = "zero")]
    pub duracao_ms: u64,
    #[serde(rename = "f", skip_serializing_if = "zero")]
    pub formato: String,
    #[serde(rename = "sr", skip_serializing_if = "zero")]
    pub taxa: u32,
    #[serde(rename = "b", skip_serializing_if = "zero")]
    pub bits: u32,
    #[serde(rename = "k", skip_serializing_if = "zero")]
    pub kbps: u32,
    #[serde(rename = "c", skip_serializing_if = "zero")]
    pub capa: String,
    #[serde(rename = "gf", skip_serializing_if = "Option::is_none")]
    pub rg_faixa_ganho: Option<f64>,
    #[serde(rename = "pf", skip_serializing_if = "Option::is_none")]
    pub rg_faixa_pico: Option<f64>,
    #[serde(rename = "ga", skip_serializing_if = "Option::is_none")]
    pub rg_album_ganho: Option<f64>,
    #[serde(rename = "pa", skip_serializing_if = "Option::is_none")]
    pub rg_album_pico: Option<f64>,
    #[serde(rename = "ad", skip_serializing_if = "zero")]
    pub adicionada_em: i64,
    #[serde(rename = "am", skip_serializing_if = "zero")]
    pub amada: bool,
    #[serde(rename = "no", skip_serializing_if = "zero")]
    pub nota: u32,
    /// Hash da foto do artista principal (o do álbum, ou o primeiro da faixa), pedida como uma capa.
    #[serde(rename = "fa", skip_serializing_if = "zero")]
    pub foto: String,
    /// O arquivo pronto (Opus) dela, relativo aos prontos: é o caminho que ela tem quando baixada. Vazio: não há.
    #[serde(rename = "r", skip_serializing_if = "zero")]
    pub rel: String,
    /// Tamanho do original (é o que "ouvir original" gasta) e do pronto.
    #[serde(rename = "s", skip_serializing_if = "zero")]
    pub bytes: u64,
    #[serde(rename = "rs", skip_serializing_if = "zero")]
    pub bytes_pronto: u64,
    /// Muda quando o som muda: vale no cache do celular.
    #[serde(rename = "v", skip_serializing_if = "zero")]
    pub rev: String,
    /// O celular toca o original como ele é.
    #[serde(rename = "o", skip_serializing_if = "zero")]
    pub original: bool,
}

/// Uma playlist do PC, pelas faixas do catálogo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistPc {
    pub nome: String,
    pub faixas: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pagina {
    pub faixas: Vec<FaixaPc>,
    /// Só na primeira página: todas, sempre (são poucas).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlists: Option<Vec<PlaylistPc>>,
}

/// O cabeçalho da página.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cabecalho {
    pub era: String,
    /// A versão do catálogo quando a página saiu. O aparelho guarda a da **primeira** página: o que mudou durante
    /// a leitura vem na próxima vez.
    pub versao: i64,
    /// Vem tudo: o que o aparelho tem e não estiver nas páginas saiu da coleção.
    pub tudo: bool,
    /// Faixas na coleção.
    pub total: u64,
    /// Peça a próxima com `depois` = o último ID.
    pub mais: bool,
    /// A versão do app do PC.
    pub app: String,
}

/// Comprime uma página.
pub fn fechar(p: &Pagina) -> std::io::Result<Vec<u8>> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(6));
    e.write_all(&serde_json::to_vec(p)?)?;
    e.finish()
}

pub fn abrir(b: &[u8]) -> std::io::Result<Pagina> {
    let mut v = Vec::new();
    flate2::read::DeflateDecoder::new(b)
        .take(ABERTA_MAX)
        .read_to_end(&mut v)?;
    Ok(serde_json::from_slice(&v)?)
}

/// Só letras e números dos IDs do catálogo.
pub fn id_de_faixa(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pagina_vai_e_volta_e_encolhe() {
        let f = |i: usize| FaixaPc {
            id: format!("{i:016x}"),
            titulo: format!("Música {i}"),
            artistas: ";Artista;".into(),
            album: "Álbum".into(),
            rg_faixa_ganho: Some(-7.5),
            amada: i.is_multiple_of(2),
            ..Default::default()
        };
        let p = Pagina {
            faixas: (0..2000).map(f).collect(),
            playlists: Some(vec![PlaylistPc {
                nome: "x".into(),
                faixas: vec!["1".into()],
            }]),
        };
        let b = fechar(&p).unwrap();
        assert!(b.len() < serde_json::to_vec(&p).unwrap().len() / 4, "{}", b.len());
        assert_eq!(abrir(&b).unwrap(), p);
        assert!(abrir(&b[..b.len() / 2]).is_err());
        // o que não existe não vai: uma faixa que saiu é só o ID
        let s = serde_json::to_string(&FaixaPc {
            id: "a".into(),
            sumiu: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(s, r#"{"id":"a","x":true}"#);
    }
}
