//! País de um IPv4 pela tabela do IP2Location LITE (CC BY-SA 4.0, ver `dados/LEIA-ME.md`). A tabela
//! vem embutida e comprimida (~620 KiB) e só é aberta na primeira consulta.

use std::io::Read;
use std::net::Ipv4Addr;
use std::sync::OnceLock;

static DADOS: &[u8] = include_bytes!("../dados/ip_pais.bin");

struct Tabela {
    limites: Vec<u32>,
    paises: Vec<[u8; 2]>,
}

fn tabela() -> &'static Tabela {
    static T: OnceLock<Tabela> = OnceLock::new();
    T.get_or_init(|| {
        let mut b = Vec::new();
        let ok = flate2::read::ZlibDecoder::new(DADOS).read_to_end(&mut b).is_ok();
        if !ok || b.len() < 4 {
            return Tabela {
                limites: Vec::new(),
                paises: Vec::new(),
            };
        }
        let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
        if b.len() < 4 + n * 6 {
            return Tabela {
                limites: Vec::new(),
                paises: Vec::new(),
            };
        }
        let limites = b[4..4 + n * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let paises = b[4 + n * 4..4 + n * 6].as_chunks::<2>().0.to_vec();
        Tabela { limites, paises }
    })
}

/// Código do país (duas letras maiúsculas) ou vazio se não se sabe (rede local, faixa reservada).
pub fn de(ip: Ipv4Addr) -> String {
    let t = tabela();
    let v = u32::from(ip);
    let i = t.limites.partition_point(|&x| x < v);
    match t.paises.get(i) {
        Some(c) if c != b"--" && c[0].is_ascii_uppercase() => String::from_utf8_lossy(c).into_owned(),
        _ => String::new(),
    }
}

/// Bandeira em emoji a partir do código (indicadores regionais).
pub fn bandeira(codigo: &str) -> String {
    let b = codigo.as_bytes();
    if b.len() != 2 || !b.iter().all(u8::is_ascii_uppercase) {
        return String::new();
    }
    b.iter()
        .filter_map(|c| char::from_u32(0x1F1E6 + u32::from(c - b'A')))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn paises_conhecidos() {
        assert_eq!(de(Ipv4Addr::new(8, 8, 8, 8)), "US");
        assert_eq!(de(Ipv4Addr::new(1, 0, 0, 1)), "AU");
        assert_eq!(de(Ipv4Addr::new(0, 0, 0, 1)), "");
        assert_eq!(de(Ipv4Addr::new(192, 168, 0, 1)), "");
        assert_eq!(de(Ipv4Addr::new(127, 0, 0, 1)), "");
        assert!(tabela().limites.len() > 200_000);
    }

    #[test]
    fn bandeiras() {
        assert_eq!(bandeira("BR"), "🇧🇷");
        assert_eq!(bandeira(""), "");
        assert_eq!(bandeira("b1"), "");
    }
}
