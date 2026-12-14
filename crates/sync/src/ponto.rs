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
    /// Como `Local`, mas preso a um endereço só (testes de estresse: aparelho só IPv6 e PC só IPv4,
    /// para que o único caminho entre os dois seja o "cabo" do teste).
    Fixo(std::net::SocketAddr),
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
        Rede::Fixo(a) => Endpoint::builder(presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_ip_transports()
            .bind_addr(a)
            .map_err(|e| format!("endereço {a}: {e}"))?,
    };
    b.secret_key(chave)
        .transport_config(transporte())
        .alpns(alpns)
        .bind()
        .await
        .map_err(|e| format!("abrir o ponto iroh: {e}"))
}

/// O QUIC do iroh com a conexão morrendo em 15 s sem resposta (o padrão era 30 s; o keep-alive é a
/// cada 5 s): uma rede que sumiu calada (Wi-Fi sem internet, elevador) aparece em metade do tempo.
/// Controle de congestionamento BBR3 e janelas maiores (medido em 1.0.7 no Linux com `tc netem`, o atraso
/// e a perda feitos pelo próprio sistema; `zz_velocidade_direta`):
/// - com perda aleatória o Cubic do noq desaba (0,5 % de perda e 6 ms: 23 MB/s; 1 % e 20 ms num enlace de
///   200 Mbit: 2 MB/s) e o BBR3 não (190 MB/s; 21 MB/s). O TCP do Linux no mesmo caso faz 202 MB/s: era daí
///   que vinha boa parte da vantagem do Syncthing em Wi-Fi com perda;
/// - sem perda, num enlace já no limite, o BBR3 rende ~10 % menos que o Cubic (50 Mbit: 5,4 contra 5,8 MB/s);
/// - as janelas maiores ajudam ida e volta longa (100 ms: 14 → 18 MB/s). A da conexão inteira fica em 32 MB
///   para o celular não acumular memória se o disco dele for mais lento que a rede.
///
/// A medição de antes (1.0.5: "o BBR3 rende menos em tudo") era do proxy dos testes no Windows, cujo timer
/// de ~15 ms soltava os pacotes em rajadas. Com o proxy acertado, no Windows dos dois lados, 2 MB/s e 80 ms
/// de ida e volta: Cubic 1,8 MB/s e 0,23 com 1 % de perda; BBR3 1,7 e 1,44.
fn transporte() -> iroh::endpoint::QuicTransportConfig {
    iroh::endpoint::QuicTransportConfig::builder()
        .max_idle_timeout(Some(
            iroh::endpoint::IdleTimeout::try_from(std::time::Duration::from_secs(15)).expect("15 s cabe"),
        ))
        .congestion_controller_factory(std::sync::Arc::new(noq_proto::congestion::Bbr3Config::default()))
        .stream_receive_window(iroh::endpoint::VarInt::from_u32(16 << 20))
        .receive_window(iroh::endpoint::VarInt::from_u32(32 << 20))
        .send_window(64 << 20)
        .build()
}

/// "direto" ou "relay": o caminho em uso numa conexão.
pub fn caminho(conn: &iroh::endpoint::Connection) -> &'static str {
    match conn.paths().iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => "relay",
        Some(_) => "direto",
        None => "",
    }
}

/// Os caminhos que o iroh conhece numa conexão, para o log: `*` o escolhido, e o RTT de cada. Serve para
/// entender por que um aparelho na mesma rede ficou no relay (o endereço local nem apareceu, ou apareceu
/// e não respondeu).
pub fn caminhos_texto(conn: &iroh::endpoint::Connection) -> String {
    let v: Vec<String> = conn
        .paths()
        .iter()
        .map(|p| {
            format!(
                "{}{:?} {}ms",
                if p.is_selected() { "*" } else { "" },
                p.remote_addr(),
                p.rtt().as_millis()
            )
        })
        .collect();
    if v.is_empty() { "nenhum".into() } else { v.join(", ") }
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
