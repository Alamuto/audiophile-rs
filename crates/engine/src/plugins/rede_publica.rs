//! Os downloads do próprio app só vão à internet.
//!
//! O endereço de um arquivo sai do HTML de uma página ou de um desvio, isto é, de quem fez a página. Sem esta
//! recusa, ele poderia apontar para o roteador, outro aparelho da casa ou um programa deste computador. O nome é
//! conferido já resolvido, no endereço em que o app vai mesmo se conectar: um nome público que aponta para dentro
//! de casa também não passa. Atrás de um proxy é ele quem resolve os nomes, e aí só o que já vem como número (ou
//! `localhost`) dá para conferir.

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;
use url::{Host, Url};

use super::rodar::ErroRodar;

fn recado() -> &'static str {
    i18n::tr!("o endereço aponta para a rede local, e o app só baixa da internet")
}

fn v4_publico(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    // 198.18/15 fica de fora: é o que alguns programas de VPN e proxy devolvem no lugar de qualquer site
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a, b, c) == (192, 0, 0))
}

fn v6_publico(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let dentro = |a: u16, b: u16| Ipv4Addr::from((u32::from(a) << 16) | u32::from(b));
    if let Some(v4) = ip.to_ipv4_mapped() {
        return v4_publico(v4);
    }
    match s {
        // um IPv4 embrulhado: NAT64, 6to4 e o formato antigo, onde também caem `::` e `::1`
        [0x64, 0xff9b, 0, 0, 0, 0, a, b] | [0, 0, 0, 0, 0, 0, a, b] | [0x2002, a, b, ..] => v4_publico(dentro(a, b)),
        [0x64, 0xff9b, 1, ..] => false,
        // fc00::/7, fe80::/10, fec0::/10 e ff00::/8
        _ => s[0] & 0xfe00 != 0xfc00 && s[0] < 0xfe80,
    }
}

fn publico(a: SocketAddr) -> bool {
    #[cfg(test)]
    if testes::LIBERADOS.lock().unwrap().contains(&a.port()) {
        return true;
    }
    match a.ip() {
        IpAddr::V4(ip) => v4_publico(ip),
        IpAddr::V6(ip) => v6_publico(ip),
    }
}

/// O que dá para saber só pelo endereço escrito. O resto é com o [`SoPublica`], depois de resolver o nome.
pub(super) fn conferir(url: &Url) -> Result<(), ErroRodar> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ErroRodar::Recusado(recado().to_owned()));
    }
    let porta = url.port_or_known_default().unwrap_or(0);
    let certo = match url.host() {
        Some(Host::Ipv4(ip)) => publico((ip, porta).into()),
        Some(Host::Ipv6(ip)) => publico((ip, porta).into()),
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            let local = d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local");
            !local || publico((Ipv4Addr::LOCALHOST, porta).into())
        }
        None => false,
    };
    if certo {
        Ok(())
    } else {
        Err(ErroRodar::Recusado(recado().to_owned()))
    }
}

/// A recusa que veio do [`SoPublica`] volta como recusa; o resto é falha.
pub(super) fn erro(e: ureq::Error) -> ErroRodar {
    match e {
        ureq::Error::Io(e) if e.kind() == ErrorKind::PermissionDenied && e.to_string() == recado() => {
            ErroRodar::Recusado(recado().to_owned())
        }
        e => ErroRodar::Falhou(e.to_string()),
    }
}

#[derive(Debug, Default)]
pub(super) struct SoPublica(DefaultResolver);

impl Resolver for SoPublica {
    fn resolve(&self, uri: &Uri, config: &Config, prazo: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let achados = self.0.resolve(uri, config, prazo)?;
        // o proxy da pessoa costuma morar neste computador ou na rede dela, e foi ela quem o pôs lá
        if config
            .proxy()
            .is_some_and(|p| uri.host() == Some(p.host()) && uri.port_u16() == Some(p.port()))
        {
            return Ok(achados);
        }
        let mut ficam = self.empty();
        for a in achados.iter().filter(|a| publico(**a)) {
            ficam.push(*a);
        }
        if ficam.is_empty() {
            return Err(std::io::Error::new(ErrorKind::PermissionDenied, recado()).into());
        }
        Ok(ficam)
    }
}

#[cfg(test)]
pub(super) mod testes {
    use std::collections::HashSet;
    use std::sync::{LazyLock, Mutex};

    use super::*;

    /// As portas dos sites de mentira dos testes, que só podem morar neste computador.
    pub(in crate::plugins) static LIBERADOS: LazyLock<Mutex<HashSet<u16>>> = LazyLock::new(Mutex::default);

    #[test]
    fn so_a_internet() {
        let vai = |u: &str| conferir(&Url::parse(u).unwrap()).is_ok();
        for u in [
            "https://rede.example/a.flac",
            "http://93.184.215.14/",
            "http://172.32.0.1/",
            "http://198.18.0.7/",
            "http://[2606:2800:21f:cb07::1]/",
            "http://[64:ff9b::5db8:d70e]/",
        ] {
            assert!(vai(u), "{u}");
        }
        for u in [
            "http://127.0.0.1/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://0.0.0.0/",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://192.168.1.1/",
            "http://169.254.169.254/",
            "http://100.64.0.1/",
            "http://255.255.255.255/",
            "http://[::1]/",
            "http://[::]/",
            "http://[::ffff:192.168.1.1]/",
            "http://[64:ff9b::c0a8:101]/",
            "http://[2002:c0a8:101::1]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
            "http://[ff02::1]/",
            "http://localhost/",
            "http://localhost./",
            "http://a.localhost/",
            "http://roteador.local/",
            "ftp://rede.example/",
        ] {
            assert!(!vai(u), "{u}");
        }
    }

    /// O nome passa pelo `conferir`; quem o recusa é o endereço que ele tem.
    #[test]
    fn o_nome_vale_pelo_endereco_que_tem() {
        let a = ureq::Agent::with_parts(
            ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(std::time::Duration::from_secs(5)))
                .build(),
            ureq::unversioned::transport::DefaultConnector::default(),
            SoPublica::default(),
        );
        // `localhost` escrito direto no agente, sem o `conferir` antes
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let e = a
            .get(format!("http://localhost:{}/", l.local_addr().unwrap().port()))
            .call()
            .unwrap_err();
        assert_eq!(erro(e), ErroRodar::Recusado(recado().to_owned()));
        assert!(l.accept().is_err(), "ninguém chegou a bater na porta");
    }
}
