//! Porta de escuta aberta no roteador: NAT-PMP primeiro (um pacote UDP), UPnP de reserva. O
//! mapeamento dura 12 horas e é renovado a cada 2, como no Nicotine+. Também o IP local e a
//! leitura da resposta do teste de porta do site do Soulseek.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use tokio::net::UdpSocket;

pub const DURACAO: u32 = 12 * 3600;
pub const RENOVAR: Duration = Duration::from_secs(2 * 3600);
const DESCRICAO: &str = "Audiophile";

/// Como a porta ficou aberta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metodo {
    NatPmp,
    Upnp,
}

impl Metodo {
    pub fn nome(self) -> &'static str {
        match self {
            Metodo::NatPmp => "NAT-PMP",
            Metodo::Upnp => "UPnP",
        }
    }
}

/// IP desta máquina na rede local: o endereço que o sistema usaria para sair (nenhum pacote é
/// enviado; `connect` em UDP só escolhe a rota).
pub fn ip_local() -> Ipv4Addr {
    // escuta-todas: só escolhe a rota (nada chega aqui); os testes dão `ip_local` e nunca passam por aqui
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("10.255.255.255:1")?;
            s.local_addr()
        })
        .ok()
        .and_then(|a| match a {
            SocketAddr::V4(v) => Some(*v.ip()),
            _ => None,
        })
        .unwrap_or(Ipv4Addr::LOCALHOST)
}

/// Gateway padrão tirado da tabela de rotas impressa pelo `netstat -rn` (Windows, macOS, BSD):
/// a primeira rota 0.0.0.0/0 (ou `default`) com um IPv4 de gateway.
pub fn gateway_da_tabela(saida: &str) -> Option<Ipv4Addr> {
    for linha in saida.lines() {
        let c: Vec<&str> = linha.split_whitespace().collect();
        let gw = match c.as_slice() {
            // Windows: destino, máscara, gateway, interface, métrica
            ["0.0.0.0", "0.0.0.0", gw, ..] => gw,
            // macOS/BSD: destino, gateway, flags…
            ["default" | "0.0.0.0", gw, flags, ..] if flags.contains('G') => gw,
            _ => continue,
        };
        if let Ok(ip) = gw.parse::<Ipv4Addr>() {
            return Some(ip);
        }
    }
    None
}

/// Gateway padrão do Linux (`/proc/net/route`: destino e gateway em hexadecimal little-endian).
pub fn gateway_do_proc(texto: &str) -> Option<Ipv4Addr> {
    texto.lines().skip(1).find_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        if c.len() > 2 && c[1] == "00000000" {
            u32::from_str_radix(c[2], 16)
                .ok()
                .map(|v| Ipv4Addr::from(v.swap_bytes()))
        } else {
            None
        }
    })
}

async fn gateway_padrao() -> Option<Ipv4Addr> {
    if cfg!(target_os = "linux") {
        return tokio::fs::read_to_string("/proc/net/route")
            .await
            .ok()
            .and_then(|t| gateway_do_proc(&t));
    }
    let mut cmd = tokio::process::Command::new("netstat");
    cmd.arg("-rn");
    #[cfg(windows)]
    {
        // sem piscar uma janela de console
        cmd.creation_flags(0x0800_0000);
    }
    let out = tokio::time::timeout(Duration::from_secs(5), cmd.output())
        .await
        .ok()?
        .ok()?;
    gateway_da_tabela(&String::from_utf8_lossy(&out.stdout))
}

/// Pedido de mapeamento TCP do NAT-PMP (RFC 6886, seção 3.3).
pub fn pedido_natpmp(porta_privada: u16, porta_publica: u16, duracao: u32) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[1] = 2;
    b[4..6].copy_from_slice(&porta_privada.to_be_bytes());
    b[6..8].copy_from_slice(&porta_publica.to_be_bytes());
    b[8..12].copy_from_slice(&duracao.to_be_bytes());
    b
}

/// Resultado da resposta (0 é sucesso) e a porta pública dada.
pub fn resposta_natpmp(b: &[u8]) -> Option<(u16, u16)> {
    if b.len() < 16 || b[0] != 0 || b[1] != 130 {
        return None;
    }
    Some((u16::from_be_bytes([b[2], b[3]]), u16::from_be_bytes([b[10], b[11]])))
}

async fn natpmp(ip: Ipv4Addr, porta: u16, duracao: u32, publica: u16) -> Result<(), String> {
    let gw = gateway_padrao().await.ok_or("gateway não encontrado")?;
    let s = UdpSocket::bind(SocketAddrV4::new(ip, 0))
        .await
        .map_err(|e| e.to_string())?;
    let pedido = pedido_natpmp(porta, publica, duracao);
    let mut espera = Duration::from_millis(250);
    let mut b = [0u8; 16];
    for _ in 0..3 {
        s.send_to(&pedido, (gw, 5351)).await.map_err(|e| e.to_string())?;
        if let Ok(Ok((n, de))) = tokio::time::timeout(espera, s.recv_from(&mut b)).await
            && de.ip() == std::net::IpAddr::V4(gw)
        {
            return match resposta_natpmp(&b[..n]) {
                Some((0, _)) => Ok(()),
                Some((codigo, _)) => Err(format!("o roteador recusou (código {codigo})")),
                None => Err("resposta inválida".into()),
            };
        }
        espera *= 2;
    }
    Err("sem resposta do roteador".into())
}

fn opcoes_busca(ip: Ipv4Addr, segundos: u64) -> igd_next::SearchOptions {
    let mut o = igd_next::SearchOptions::default();
    o.bind_addr = SocketAddr::V4(SocketAddrV4::new(ip, 0));
    o.timeout = Some(Duration::from_secs(segundos));
    o
}

async fn upnp(ip: Ipv4Addr, porta: u16, duracao: u32) -> Result<(), String> {
    use igd_next::{AddPortError, PortMappingProtocol};
    let opcoes = opcoes_busca(ip, 4);
    let gw = igd_next::aio::tokio::search_gateway(opcoes)
        .await
        .map_err(|_| "nenhum roteador com UPnP encontrado".to_string())?;
    let local = SocketAddr::V4(SocketAddrV4::new(ip, porta));
    match gw
        .add_port(PortMappingProtocol::TCP, porta, local, duracao, DESCRICAO)
        .await
    {
        Ok(()) => Ok(()),
        // roteadores antigos só aceitam mapeamento permanente
        Err(AddPortError::OnlyPermanentLeasesSupported) => gw
            .add_port(PortMappingProtocol::TCP, porta, local, 0, DESCRICAO)
            .await
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Abre a porta no roteador: NAT-PMP, depois UPnP. O erro junta os dois motivos.
pub async fn mapear(ip: Ipv4Addr, porta: u16) -> Result<Metodo, String> {
    let e1 = match natpmp(ip, porta, DURACAO, porta).await {
        Ok(()) => return Ok(Metodo::NatPmp),
        Err(e) => e,
    };
    match upnp(ip, porta, DURACAO).await {
        Ok(()) => Ok(Metodo::Upnp),
        Err(e2) => Err(format!("NAT-PMP: {e1}; UPnP: {e2}")),
    }
}

/// Fecha o mapeamento (ao desconectar de propósito). Erros são ignorados: o prazo vence sozinho.
pub async fn desmapear(ip: Ipv4Addr, porta: u16, metodo: Metodo) {
    match metodo {
        Metodo::NatPmp => {
            let _ = natpmp(ip, porta, 0, 0).await;
        }
        Metodo::Upnp => {
            let opcoes = opcoes_busca(ip, 3);
            if let Ok(gw) = igd_next::aio::tokio::search_gateway(opcoes).await {
                let _ = gw.remove_port(igd_next::PortMappingProtocol::TCP, porta).await;
            }
        }
    }
}

/// Endereço do teste de porta do site do Soulseek (o mesmo que o Nicotine+ usa).
pub fn url_teste(porta: u16) -> String {
    format!("https://www.slsknet.org/porttest.php?port={porta}")
}

/// Lê a resposta do teste: `Some(true)` aberta, `Some(false)` fechada, `None` se não deu para saber.
pub fn ler_teste(corpo: &str, porta: u16) -> Option<bool> {
    let c = corpo.to_ascii_lowercase();
    if c.contains(&format!("{porta}/tcp open")) {
        Some(true)
    } else if c.contains(&format!("{porta}/tcp closed")) {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gateway_do_windows_e_do_mac() {
        let win = "IPv4 Route Table\n===\nActive Routes:\nNetwork Destination        Netmask          Gateway       Interface  Metric\n          0.0.0.0          0.0.0.0      192.168.0.1    192.168.0.20     25\n        127.0.0.0        255.0.0.0         On-link         127.0.0.1    331\n";
        assert_eq!(gateway_da_tabela(win), Some(Ipv4Addr::new(192, 168, 0, 1)));
        let mac = "Routing tables\n\nInternet:\nDestination        Gateway            Flags        Netif Expire\ndefault            10.0.0.1           UGScg          en0\n";
        assert_eq!(gateway_da_tabela(mac), Some(Ipv4Addr::new(10, 0, 0, 1)));
        assert_eq!(gateway_da_tabela("nada aqui"), None);
    }

    #[test]
    fn gateway_do_linux() {
        let t = "Iface\tDestination\tGateway \tFlags\nwlan0\t00000000\t0100A8C0\t0003\n";
        assert_eq!(gateway_do_proc(t), Some(Ipv4Addr::new(192, 168, 0, 1)));
    }

    #[test]
    fn pacotes_natpmp() {
        let p = pedido_natpmp(2234, 2234, 43200);
        assert_eq!(p, [0, 2, 0, 0, 0x08, 0xba, 0x08, 0xba, 0, 0, 0xa8, 0xc0]);
        let r = [0, 130, 0, 0, 0, 0, 0, 1, 0x08, 0xba, 0x08, 0xba, 0, 0, 0xa8, 0xc0];
        assert_eq!(resposta_natpmp(&r), Some((0, 2234)));
        let mut erro = r;
        erro[3] = 3;
        assert_eq!(resposta_natpmp(&erro), Some((3, 2234)));
        assert_eq!(resposta_natpmp(&r[..10]), None);
    }

    #[test]
    fn teste_de_porta() {
        assert_eq!(ler_teste("Port: 2234/tcp OPEN", 2234), Some(true));
        assert_eq!(ler_teste("2234/tcp closed", 2234), Some(false));
        assert_eq!(ler_teste("<html>erro</html>", 2234), None);
        assert!(url_teste(2234).ends_with("port=2234"));
    }
}
