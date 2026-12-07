//! A chave do aparelho (guardada) e o ponto iroh.
//!
//! A chave privada fica num arquivo dentro da pasta de dados; a pública é a identidade e o endereço:
//! o aparelho acha o PC só por ela, em qualquer rede (descoberta da n0, furo de NAT, relay público
//! como reserva, R-D12).

use std::path::Path;

use iroh::endpoint::presets;
use iroh::{Endpoint, SecretKey};

/// Por onde o ponto fala.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rede {
    /// O normal: descoberta pela n0, direto quando dá, relay quando não dá.
    #[default]
    Internet,
    /// Só pelo relay (teste do caminho de reserva).
    SoRelay,
    /// Sem descoberta nem relay: só endereços IP dados (testes locais, sem internet).
    Local,
}

/// Lê a chave guardada ou cria uma (e guarda).
pub fn chave(arquivo: &Path) -> std::io::Result<SecretKey> {
    if let Ok(b) = std::fs::read(arquivo)
        && let Ok(b) = <[u8; 32]>::try_from(b.as_slice())
    {
        return Ok(SecretKey::from_bytes(&b));
    }
    let k = SecretKey::generate();
    if let Some(d) = arquivo.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = arquivo.with_extension("tmp");
    std::fs::write(&tmp, k.to_bytes())?;
    std::fs::rename(&tmp, arquivo)?;
    Ok(k)
}

/// Abre o ponto iroh com a chave e os ALPN dados.
pub async fn abrir(chave: SecretKey, rede: Rede, alpns: Vec<Vec<u8>>) -> Result<Endpoint, String> {
    let b = match rede {
        Rede::Internet => Endpoint::builder(presets::N0),
        Rede::SoRelay => Endpoint::builder(presets::N0)
            .clear_ip_transports()
            .addr_filter(iroh::address_lookup::AddrFilter::relay_only()),
        Rede::Local => Endpoint::builder(presets::Minimal).relay_mode(iroh::RelayMode::Disabled),
    };
    b.secret_key(chave)
        .alpns(alpns)
        .bind()
        .await
        .map_err(|e| format!("abrir o ponto iroh: {e}"))
}

/// "direto" ou "relay": o caminho em uso numa conexão.
pub fn caminho(conn: &iroh::endpoint::Connection) -> &'static str {
    match conn.paths().iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => "relay",
        Some(_) => "direto",
        None => "",
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chave_guardada_e_relida() {
        let dir = std::env::temp_dir().join(format!("chave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = dir.join("aparelho.chave");
        let k1 = chave(&a).unwrap();
        let k2 = chave(&a).unwrap();
        assert_eq!(k1.public(), k2.public());
        assert_eq!(std::fs::read(&a).unwrap().len(), 32);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
