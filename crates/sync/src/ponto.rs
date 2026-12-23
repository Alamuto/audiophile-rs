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
    /// Sem descoberta nem relay: só endereços IP dados, escutando em todas as interfaces (o CLI `aparelho --local`
    /// falando com um PC em outra máquina da rede).
    Local,
    /// Como `Local`, mas escutando só em 127.0.0.1 e ::1: a dos testes, exemplos e bancada. Nada abre porta para
    /// fora, e o firewall do Windows não pergunta nada a cada programa de teste novo (docs/TESTES.md).
    Loopback,
    /// Como `Local`, mas preso a um endereço só (testes de estresse: aparelho só IPv6 e PC só IPv4,
    /// para que o único caminho entre os dois seja o "cabo" do teste).
    Fixo(std::net::SocketAddr),
    /// Sem descoberta, sem IP e sem os relays da n0: só o relay próprio dado depois (testes).
    SoRelayProprio,
    /// Como `SoRelayProprio`, mas também com IP: a internet inteira de mentira do laboratório (testes).
    Laboratorio,
}

/// Lê a chave guardada ou cria uma (e guarda). A chave é a identidade do aparelho ou do PC: trocá-la desfaz o
/// pareamento. Por isso só nasce uma nova quando não há arquivo; se ele não abre agora (preso por outro programa,
/// sem permissão), o erro volta e quem chamou tenta de novo depois, sem gravar por cima. Um arquivo estragado (de
/// tamanho errado) fica guardado ao lado, em `.estragada`, antes de nascer outra.
pub fn chave(arquivo: &Path) -> std::io::Result<SecretKey> {
    match std::fs::read(arquivo) {
        Ok(b) => match <[u8; 32]>::try_from(b.as_slice()) {
            Ok(b) => return Ok(SecretKey::from_bytes(&b)),
            Err(_) => {
                tracing::warn!(
                    "chave guardada estragada ({} bytes): guardada ao lado, criando outra",
                    b.len()
                );
                std::fs::rename(arquivo, arquivo.with_extension("estragada"))?;
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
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

/// As portas UDP do PC (IPv4 e IPv6), as mesmas entre aberturas: com uma porta nova a cada vez, o endereço que o
/// celular guardou deixava de valer e o roteador abria outra porta (R11.0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Portas {
    pub v4: u16,
    pub v6: u16,
}

/// Abre o ponto do PC na porta guardada em `arquivo`, ou numa qualquer (que passa a ser a guardada). Se a guardada
/// estiver ocupada (outro programa, o app de antes fechando), usa outra só desta vez.
pub async fn abrir_na_porta(
    chave: SecretKey,
    rede: Rede,
    alpns: Vec<Vec<u8>>,
    arquivo: &Path,
) -> Result<Endpoint, String> {
    if !matches!(rede, Rede::Internet | Rede::Local | Rede::Loopback | Rede::Laboratorio) {
        return abrir(chave, rede, alpns).await;
    }
    let guardada: Option<Portas> = std::fs::read(arquivo)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(p) = guardada.filter(|p| p.v4 != 0) {
        match abrir_com(chave.clone(), rede, alpns.clone(), p).await {
            Ok(ep) => {
                // a primeira abertura foi sem IPv6: agora que há, a porta dele também fica
                if p.v6 == 0 {
                    guardar_portas(&ep, arquivo);
                }
                return Ok(ep);
            }
            Err(e) => tracing::warn!("aparelhos: porta {} ocupada, uso outra desta vez: {e}", p.v4),
        }
        return abrir(chave, rede, alpns).await;
    }
    let ep = abrir(chave, rede, alpns).await?;
    guardar_portas(&ep, arquivo);
    Ok(ep)
}

fn guardar_portas(ep: &Endpoint, arquivo: &Path) {
    let mut p = Portas::default();
    for s in ep.bound_sockets() {
        if s.is_ipv4() {
            p.v4 = s.port();
        } else {
            p.v6 = s.port();
        }
    }
    if p.v4 != 0
        && let Ok(b) = serde_json::to_vec(&p)
        && let Err(e) = std::fs::write(arquivo, b)
    {
        tracing::warn!("aparelhos: não guardei a porta: {e}");
    }
}

/// Abre o ponto iroh com a chave e os ALPN dados.
pub async fn abrir(chave: SecretKey, rede: Rede, alpns: Vec<Vec<u8>>) -> Result<Endpoint, String> {
    abrir_com(chave, rede, alpns, Portas::default()).await
}

async fn abrir_com(chave: SecretKey, rede: Rede, alpns: Vec<Vec<u8>>, portas: Portas) -> Result<Endpoint, String> {
    let mut b = match rede {
        Rede::Internet => Endpoint::builder(presets::N0),
        Rede::SoRelay => Endpoint::builder(presets::N0)
            .clear_ip_transports()
            .addr_filter(iroh::address_lookup::AddrFilter::relay_only()),
        Rede::SoRelayProprio => Endpoint::builder(presets::Minimal)
            .relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::empty()))
            .clear_ip_transports(),
        // escuta-todas (o padrão do iroh): o laboratório põe PC e celular em redes de mentira separadas
        Rede::Laboratorio => {
            Endpoint::builder(presets::Minimal).relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::empty()))
        }
        Rede::Local => Endpoint::builder(presets::Minimal).relay_mode(iroh::RelayMode::Disabled),
        // os soquetes vêm logo abaixo, só no loopback (com a porta guardada, se houver)
        Rede::Loopback => Endpoint::builder(presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_ip_transports(),
        Rede::Fixo(a) => Endpoint::builder(presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .clear_ip_transports()
            .bind_addr(a)
            .map_err(|e| format!("endereço {a}: {e}"))?,
    };
    // o portmapper (UPnP, NAT-PMP) abre UDP em todas as interfaces para falar com o roteador: só serve a quem
    // escuta em todas (Internet, Local, Laboratório); os outros (testes, só relay) passam sem ele
    if !matches!(rede, Rede::Internet | Rede::Local | Rede::Laboratorio) {
        b = b.portmapper_config(iroh::endpoint::PortmapperConfig::Disabled);
    }
    let (ip4, ip6, sempre) = escuta(rede);
    if portas.v4 != 0 || sempre {
        b = b.bind_addr((ip4, portas.v4)).map_err(|e| e.to_string())?;
    }
    if portas.v6 != 0 || sempre {
        // sem IPv6 na máquina o ponto abre assim mesmo, como no padrão do iroh
        b = b
            .bind_addr_with_opts(
                (ip6, portas.v6),
                iroh::endpoint::BindOpts::default().set_is_required(false),
            )
            .map_err(|e| e.to_string())?;
    }
    b.secret_key(chave)
        .transport_config(transporte())
        .alpns(alpns)
        .bind()
        .await
        .map_err(|e| format!("abrir o ponto iroh: {e}"))
}

/// Onde o ponto escuta: os IPs de IPv4 e IPv6 e se os soquetes são sempre abertos aqui (no loopback, sim; nos
/// outros modos só com a porta guardada, e sem ela valem os do próprio iroh, em todas as interfaces).
fn escuta(rede: Rede) -> (std::net::Ipv4Addr, std::net::Ipv6Addr, bool) {
    match rede {
        Rede::Loopback => (std::net::Ipv4Addr::LOCALHOST, std::net::Ipv6Addr::LOCALHOST, true),
        // escuta-todas: o celular chega ao PC pela rede de casa ou pela internet
        _ => (std::net::Ipv4Addr::UNSPECIFIED, std::net::Ipv6Addr::UNSPECIFIED, false),
    }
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
        // o protocolo só usa fluxos nos dois sentidos: ninguém leria o que chegasse por um destes
        .max_concurrent_uni_streams(0u32.into())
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

/// De que tipo é um endereço, para o diagnóstico.
pub fn tipo_de_endereco(ip: std::net::IpAddr) -> &'static str {
    match ip {
        std::net::IpAddr::V4(i) => {
            let o = i.octets();
            if i.is_loopback() || i.is_link_local() {
                "interno"
            } else if i.is_private() {
                "local"
            } else if o[0] == 100 && (64..128).contains(&o[1]) {
                // 100.64/10: o Tailscale usa a mesma faixa do NAT das operadoras
                "virtual"
            } else {
                "publico"
            }
        }
        std::net::IpAddr::V6(i) => {
            let s = i.segments();
            if s[..3] == [0xfd7a, 0x115c, 0xa1e0] {
                // a faixa do Tailscale
                "virtual"
            } else if (s[0] & 0xfe00) == 0xfc00 {
                "local"
            } else if s[..2] == [0x2001, 0] || s[0] == 0x2002 {
                // Teredo e 6to4: IPv6 dentro de IPv4, por servidores de terceiros; não servem de caminho direto
                "tunel"
            } else if (s[0] & 0xe000) == 0x2000 && s[..2] != [0x2001, 0xdb8] {
                "ipv6"
            } else {
                "interno"
            }
        }
    }
}

/// Vale mandar este endereço ao celular? Fora os que só existem neste computador, os túneis (Teredo) e o IPv6 de VPN
/// (o IPv4 dela já vai).
pub fn serve_ao_aparelho(ip: std::net::IpAddr) -> bool {
    match tipo_de_endereco(ip) {
        "interno" | "tunel" => false,
        "virtual" => ip.is_ipv4(),
        _ => true,
    }
}

/// O endereço de um relay próprio, conferido: `https://` (o certificado é o que dá também a descoberta do endereço
/// público, sem a qual o caminho direto piora); `http://` só neste computador, para testes.
pub fn ler_relay(texto: &str) -> Option<iroh::RelayUrl> {
    let u: iroh::RelayUrl = texto.trim().parse().ok()?;
    let host = u.host_str().filter(|h| !h.is_empty())?;
    match u.scheme() {
        "https" => Some(u),
        "http" if host == "127.0.0.1" || host == "localhost" => Some(u),
        _ => None,
    }
}

fn config_do_relay(u: &iroh::RelayUrl) -> std::sync::Arc<iroh::RelayConfig> {
    let quic = (u.scheme() == "https").then(Default::default);
    std::sync::Arc::new(iroh::RelayConfig::new(u.clone(), quic))
}

/// Junta o relay próprio aos que o ponto já conhece (o celular: quem escolhe o relay é o PC).
pub async fn juntar_relay(ep: &Endpoint, u: &iroh::RelayUrl) {
    ep.insert_relay(u.clone(), config_do_relay(u)).await;
}

/// O ponto está ligado a este relay agora.
pub fn ligado_ao_relay(ep: &Endpoint, u: &iroh::RelayUrl) -> bool {
    use iroh::Watcher;
    ep.home_relay_status()
        .get()
        .iter()
        .any(|s| s.url() == u && s.is_connected())
}

/// O ponto está ligado a algum relay agora.
pub fn ligado_a_um_relay(ep: &Endpoint) -> bool {
    use iroh::Watcher;
    ep.home_relay_status().get().iter().any(|s| s.is_connected())
}

/// O PC atende só pelo relay próprio: com os da n0 na lista, o iroh ficaria com o de menor atraso, que pode não ser
/// o dele. `None` volta aos da n0.
pub async fn so_este_relay(ep: &Endpoint, u: Option<&iroh::RelayUrl>, antes: Option<&iroh::RelayUrl>) {
    if let Some(u) = u {
        juntar_relay(ep, u).await;
        for n0 in iroh::RelayMode::Default.relay_map().urls::<Vec<_>>() {
            ep.remove_relay(&n0).await;
        }
    } else {
        relays_da_n0(ep).await;
    }
    if let Some(a) = antes.filter(|a| Some(*a) != u) {
        ep.remove_relay(a).await;
    }
}

/// Devolve os relays da n0 à lista (o próprio não respondeu, ou foi tirado).
pub async fn relays_da_n0(ep: &Endpoint) {
    for n0 in iroh::RelayMode::Default.relay_map().urls::<Vec<_>>() {
        juntar_relay(ep, &n0).await;
    }
}

/// Como um dos lados vê a própria rede (a tela "Diagnóstico da conexão").
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Retrato {
    /// O UDP sai para a internet (sem ele, só relay).
    pub udp: bool,
    /// Tem IPv6 de verdade com a internet (Teredo não conta).
    pub ipv6: bool,
    /// O roteador ou a operadora troca de porta a cada destino: o furo de NAT costuma falhar.
    pub nat_dificil: Option<bool>,
    /// Como a internet vê este lado.
    pub publico: Option<String>,
    /// O roteador abriu uma porta (UPnP, PCP, NAT-PMP) e ela tem endereço público.
    pub porta_aberta: bool,
    pub relay: Option<String>,
    pub relay_ms: Option<u64>,
    /// Endereços em que este lado atende, com o tipo.
    pub enderecos: Vec<(String, String)>,
}

/// O retrato da rede de agora. O relatório do iroh leva uns segundos depois de abrir; antes, vem só o que se sabe.
pub fn retrato(ep: &Endpoint) -> Retrato {
    use iroh::Watcher;
    let r = ep.net_report().get();
    let a = ep.addr();
    let mut v = Retrato {
        relay: a
            .relay_urls()
            .next()
            .map(|u| u.host_str().unwrap_or_default().to_owned()),
        enderecos: a
            .ip_addrs()
            .map(|s| (s.to_string(), tipo_de_endereco(s.ip()).to_owned()))
            .filter(|(_, t)| t != "interno" && t != "tunel")
            .collect(),
        ..Default::default()
    };
    if let Some(r) = r {
        v.udp = r.has_udp();
        v.ipv6 = r.udp_v6
            && r.global_v6.is_none_or(|x| tipo_de_endereco((*x.ip()).into()) == "ipv6")
            && v.enderecos.iter().any(|(_, t)| t == "ipv6");
        v.nat_dificil = r.mapping_varies_by_dest();
        v.publico = r
            .global_v4
            .map(|x| x.ip().to_string())
            .or_else(|| r.global_v6.map(|x| x.ip().to_string()));
        v.relay_ms = r
            .preferred_relay
            .as_ref()
            .and_then(|u| {
                r.relay_latency
                    .iter()
                    .filter(|(_, x, _)| *x == u)
                    .map(|(_, _, d)| d)
                    .min()
            })
            .map(|d| d.as_millis() as u64);
        // o endereço refletido também é público; o que não é ele foi o roteador que abriu
        let refletido = r.global_v4.map(std::net::SocketAddr::V4);
        v.porta_aberta = a
            .ip_addrs()
            .any(|s| s.is_ipv4() && tipo_de_endereco(s.ip()) == "publico" && Some(*s) != refletido);
    }
    v
}

/// O endereço do outro lado está na mesma casa que os `meus`? O iroh às vezes escolhe o IPv6 público entre dois
/// aparelhos do mesmo Wi-Fi: lá os dois têm o mesmo começo (/64).
fn na_mesma_rede(ip: std::net::IpAddr, meus: &[std::net::IpAddr]) -> bool {
    let tipo = tipo_de_endereco(ip);
    if tipo == "interno" || (tipo == "local" && ip.is_ipv4()) || meus.contains(&ip) {
        return true;
    }
    let std::net::IpAddr::V6(a) = ip else { return false };
    // numa VPN todos têm o mesmo começo, em casa ou não
    if tipo == "virtual" {
        return false;
    }
    meus.iter()
        .any(|m| matches!(m, std::net::IpAddr::V6(b) if a.segments()[..4] == b.segments()[..4]))
}

/// Os dois lados têm um endereço IPv4 privado na mesma rede /24?
pub fn mesma_sub_rede(a: &[std::net::IpAddr], b: &[std::net::IpAddr]) -> bool {
    let redes = |v: &[std::net::IpAddr]| -> Vec<[u8; 3]> {
        v.iter()
            .filter_map(|i| match i {
                std::net::IpAddr::V4(i) if i.is_private() => i.octets().first_chunk::<3>().copied(),
                _ => None,
            })
            .collect()
    };
    let b = redes(b);
    redes(a).iter().any(|r| b.contains(r))
}

/// Como [`caminho`], separando a rede de casa do direto pela internet: "local", "direto", "relay" ou "".
pub fn lugar(ep: &Endpoint, conn: &iroh::endpoint::Connection) -> &'static str {
    let paths = conn.paths();
    // logo ao conectar o iroh ainda não escolheu: vale o que já respondeu
    match paths.iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => return "relay",
        Some(_) => {}
        None if paths.iter().any(|p| !p.is_relay()) => {}
        None if paths.iter().next().is_some() => return "relay",
        None => return "",
    }
    let meus: Vec<_> = ep.addr().ip_addrs().map(|s| s.ip()).collect();
    // com uma VPN ligada dos dois lados (Tailscale, Radmin), o iroh pode preferir o endereço dela mesmo em casa:
    // basta um caminho vivo pela rede local
    let em_casa = paths
        .iter()
        .any(|p| matches!(p.remote_addr(), iroh::TransportAddr::Ip(a) if na_mesma_rede(a.ip(), &meus)));
    if em_casa { "local" } else { "direto" }
}

/// "ipv4", "ipv6", ou "" (no relay ou sem caminho): por qual dos dois a música vem.
pub fn versao_ip(conn: &iroh::endpoint::Connection) -> &'static str {
    match conn
        .paths()
        .iter()
        .find(|p| p.is_selected())
        .map(|p| p.remote_addr().clone())
    {
        Some(iroh::TransportAddr::Ip(a)) if a.ip().to_canonical().is_ipv6() => "ipv6",
        Some(iroh::TransportAddr::Ip(_)) => "ipv4",
        _ => "",
    }
}

/// O tempo de ida e volta do caminho em uso, em ms.
pub fn atraso_ms(conn: &iroh::endpoint::Connection) -> Option<u64> {
    conn.paths()
        .iter()
        .find(|p| p.is_selected())
        .map(|p| p.rtt().as_millis() as u64)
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
    fn relay_proprio_so_com_https() {
        assert!(ler_relay(" https://relay.exemplo.org ").is_some());
        assert!(ler_relay("http://127.0.0.1:3340").is_some());
        for ruim in [
            "",
            "relay.exemplo.org",
            "http://relay.exemplo.org",
            "ftp://a.b",
            "https://",
        ] {
            assert!(ler_relay(ruim).is_none(), "{ruim}");
        }
    }

    #[test]
    fn mesma_rede_pelo_ipv6_e_pelo_ip_de_casa() {
        let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
        let meus = [
            ip("192.168.0.5"),
            ip("2804:14c:1:2::5"),
            ip("100.70.1.2"),
            ip("fd7a:115c:a1e0::1"),
            ip("fd12:3456:789a:1::5"),
        ];
        for (a, e) in [
            ("192.168.0.9", true),
            ("2804:14c:1:2:aaaa::9", true),
            ("2804:14c:1:3::9", false),
            ("100.70.1.2", true),
            ("100.70.1.3", false),
            ("fd7a:115c:a1e0::7", false),
            ("fd12:3456:789a:1::9", true),
            ("fd99:3456:789a:1::9", false),
            ("177.10.0.1", false),
        ] {
            assert_eq!(na_mesma_rede(ip(a), &meus), e, "{a}");
        }
    }

    #[test]
    fn enderecos_por_tipo() {
        for (ip, t) in [
            ("192.168.0.4", "local"),
            ("100.101.2.3", "virtual"),
            ("100.200.2.3", "publico"),
            ("8.8.8.8", "publico"),
            ("fe80::1", "interno"),
            ("fd7a::1", "local"),
            ("fd7a:115c:a1e0::1", "virtual"),
            ("2804:14c::1", "ipv6"),
            ("2001:4860::1", "ipv6"),
            ("2001:0:53aa:64c::1", "tunel"),
            ("2002:c000:204::1", "tunel"),
            ("2001:db8::1", "interno"),
            ("::1", "interno"),
            ("ff02::1", "interno"),
        ] {
            assert_eq!(tipo_de_endereco(ip.parse().unwrap()), t, "{ip}");
        }
        for (ip, vai) in [
            ("2804:14c::1", true),
            ("fd12::1", true),
            ("192.168.0.4", true),
            ("100.101.2.3", true),
            ("fd7a:115c:a1e0::1", false),
            ("fe80::1", false),
            ("2001:0:53aa:64c::1", false),
            ("127.0.0.1", false),
        ] {
            assert_eq!(serve_ao_aparelho(ip.parse().unwrap()), vai, "{ip}");
        }
    }

    #[tokio::test]
    async fn a_porta_do_pc_e_a_mesma_entre_aberturas() {
        let dir = std::env::temp_dir().join(format!("porta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (k, arq) = (chave(&dir.join("k")).unwrap(), dir.join("pc.porta"));
        let v4 = |e: &Endpoint| {
            e.bound_sockets()
                .iter()
                .find(|s| s.is_ipv4())
                .map(|s| s.port())
                .unwrap()
        };
        let a = abrir_na_porta(k.clone(), Rede::Loopback, vec![], &arq).await.unwrap();
        let p = v4(&a);
        // ocupada: abre em outra, sem trocar a guardada
        let b = abrir_na_porta(k.clone(), Rede::Loopback, vec![], &arq).await.unwrap();
        assert_ne!(v4(&b), p);
        b.close().await;
        a.close().await;
        drop((a, b));
        // o sistema pode levar um instante para soltar a porta
        let mut igual = false;
        for _ in 0..20 {
            let c = abrir_na_porta(k.clone(), Rede::Loopback, vec![], &arq).await.unwrap();
            igual = v4(&c) == p;
            c.close().await;
            if igual {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(igual, "a porta guardada volta a ser usada");
        let _ = std::fs::remove_dir_all(&dir);
    }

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

    /// A identidade nunca é trocada calada: um arquivo que não dá para ler agora devolve o erro (o pareamento
    /// continua para a próxima tentativa) e um estragado fica guardado ao lado.
    #[test]
    fn chave_nao_e_trocada_por_cima() {
        let dir = std::env::temp_dir().join(format!("chave-cima-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // um "arquivo" que não se lê (uma pasta no lugar): erro, e nada é gravado por cima
        let preso = dir.join("preso.chave");
        std::fs::create_dir_all(&preso).unwrap();
        assert!(chave(&preso).is_err());
        assert!(preso.is_dir(), "o que estava lá continua");
        assert!(
            !preso.with_extension("tmp").exists(),
            "nenhuma chave nova ficou esperando para entrar"
        );
        // estragado: guardado ao lado antes de nascer outra
        let ruim = dir.join("ruim.chave");
        std::fs::write(&ruim, b"curta").unwrap();
        let k = chave(&ruim).unwrap();
        assert_eq!(std::fs::read(ruim.with_extension("estragada")).unwrap(), b"curta");
        assert_eq!(chave(&ruim).unwrap().public(), k.public());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mesma_sub_rede_so_com_ipv4_privado() {
        let v = |s: &str| {
            s.split(' ')
                .map(|x| x.parse().unwrap())
                .collect::<Vec<std::net::IpAddr>>()
        };
        assert!(mesma_sub_rede(
            &v("100.70.0.1 192.168.0.7"),
            &v("26.1.1.1 192.168.0.190")
        ));
        assert!(!mesma_sub_rede(&v("10.0.2.16"), &v("192.168.0.190")));
        assert!(!mesma_sub_rede(&v("177.1.1.1"), &v("177.1.1.2")));
    }
}
