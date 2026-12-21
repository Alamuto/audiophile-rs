//! O estado do IPv6 neste computador, e o comando que o liga na placa (só com o clique da pessoa).
//!
//! Com IPv6 dos dois lados o celular acha o PC direto mesmo atrás de CGNAT: cada aparelho tem o seu endereço, e só o
//! firewall do roteador fica no meio (os dois lados mandam ao mesmo tempo e ele deixa passar). O app nunca mexe no
//! Windows sozinho.

use crate::ponto;

/// Como está o IPv6 na placa que leva à internet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Estado {
    /// Há um endereço IPv6 de verdade e a internet responde por ele.
    Funciona,
    /// O protocolo está desmarcado na placa. O GUID é o dela.
    DesligadoNaPlaca { guid: String },
    /// Desligado no Windows inteiro (registro `DisabledComponents`): ligar na placa não basta.
    DesligadoNoWindows,
    /// Ligado, mas o roteador ou a operadora não dá endereço (ou ele não chega à internet).
    SemEndereco,
    /// Não dá para dizer: o app acabou de abrir, a saída é por uma VPN, ou não é Windows.
    NaoSei,
}

impl Estado {
    /// Como vai no diagnóstico, para o celular.
    pub fn chave(&self) -> &'static str {
        match self {
            Estado::Funciona => "ok",
            Estado::DesligadoNaPlaca { .. } => "desligado",
            Estado::DesligadoNoWindows => "desligado_tudo",
            Estado::SemEndereco => "sem_endereco",
            Estado::NaoSei => "",
        }
    }
}

/// O que se sabe de uma placa de rede.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placa {
    pub guid: String,
    /// Uma placa de verdade (não VPN, máquina virtual, túnel).
    pub fisica: bool,
    pub ligada: bool,
    /// Tem um roteador (é por ela que se chega à internet).
    pub roteador: bool,
    pub ipv6: bool,
    pub metrica: u32,
}

/// A placa que leva à internet: a de verdade, ligada, com roteador e a de menor custo. Nunca uma de VPN ou virtual.
pub fn da_internet(placas: &[Placa]) -> Option<&Placa> {
    placas
        .iter()
        .filter(|p| p.fisica && p.ligada && p.roteador)
        .min_by_key(|p| p.metrica)
}

/// `funciona`: o que a rede respondeu (`None`: ainda não respondeu).
pub fn decidir(funciona: Option<bool>, desligado_no_windows: bool, placas: &[Placa]) -> Estado {
    if funciona == Some(true) {
        return Estado::Funciona;
    }
    if desligado_no_windows {
        return Estado::DesligadoNoWindows;
    }
    match (da_internet(placas), funciona) {
        (Some(p), _) if !p.ipv6 => Estado::DesligadoNaPlaca { guid: p.guid.clone() },
        (Some(_), Some(false)) => Estado::SemEndereco,
        _ => Estado::NaoSei,
    }
}

/// O estado agora, pelo que o ponto de rede viu e pelo que o sistema diz.
pub fn estado(ep: &iroh::Endpoint) -> Estado {
    use iroh::Watcher;
    let funciona = ep.net_report().get().map(|_| ponto::retrato(ep).ipv6);
    if funciona == Some(true) {
        return Estado::Funciona;
    }
    decidir(funciona, sistema::desligado_no_windows(), &sistema::placas())
}

/// Sem o canal dos aparelhos aberto: só o que o sistema diz.
pub fn estado_sem_canal() -> Estado {
    decidir(None, sistema::desligado_no_windows(), &sistema::placas())
}

/// Os argumentos do PowerShell que liga o IPv6 numa placa só. `None` se o GUID não for um GUID: ele entra no comando.
/// `simular`: só diz o que faria (`-WhatIf`).
pub fn comando_de_ligar(guid: &str, simular: bool) -> Option<Vec<String>> {
    let miolo = guid.strip_prefix('{')?.strip_suffix('}')?;
    let certo = miolo.len() == 36
        && miolo.char_indices().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    if !certo {
        return None;
    }
    let fim = if simular { " -WhatIf" } else { "" };
    Some(vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-WindowStyle".into(),
        "Hidden".into(),
        "-Command".into(),
        format!(
            "$ErrorActionPreference='Stop'; Get-NetAdapter -Physical | Where-Object InterfaceGuid -eq '{guid}' | \
             Enable-NetAdapterBinding -ComponentID ms_tcpip6{fim}"
        ),
    ])
}

/// O que deu o pedido de ligar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ligar {
    Feito,
    /// A pessoa disse não ao pedido de administrador.
    Recusado,
    Falhou,
}

/// Liga o IPv6 na placa, com o pedido de administrador do Windows. Espera o fim: chamar fora da linha da tela, e só no
/// clique da pessoa.
pub fn ligar(guid: &str) -> Ligar {
    match comando_de_ligar(guid, false) {
        Some(args) => sistema::como_administrador(&args),
        None => Ligar::Falhou,
    }
}

#[cfg(windows)]
mod sistema {
    use super::{Ligar, Placa};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_BUFFER_OVERFLOW, ERROR_CANCELLED, GetLastError};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, GetIfEntry2, IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_IPV6_ENABLED,
        MIB_IF_ROW2,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::AF_UNSPEC;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};

    fn largo(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn placas() -> Vec<Placa> {
        let mut n: u32 = 32 * 1024;
        for _ in 0..4 {
            // u64: o Windows pede o alinhamento de 8
            let mut mem = vec![0u64; (n as usize).div_ceil(8)];
            let p = mem.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `mem` tem `n` bytes; o Windows diz em `n` quanto falta se não couber
            let r = unsafe { GetAdaptersAddresses(AF_UNSPEC as u32, GAA_FLAG_INCLUDE_GATEWAYS, null(), p, &mut n) };
            if r == ERROR_BUFFER_OVERFLOW {
                continue;
            }
            if r != 0 {
                return Vec::new();
            }
            let mut v = Vec::new();
            let mut a = p.cast_const();
            // SAFETY: a lista encadeada que o Windows montou dentro de `mem`, viva até o fim do bloco
            while let Some(x) = unsafe { a.as_ref() } {
                v.push(uma(x));
                a = x.Next;
            }
            return v;
        }
        Vec::new()
    }

    fn uma(x: &IP_ADAPTER_ADDRESSES_LH) -> Placa {
        let mut linha = MIB_IF_ROW2 {
            InterfaceLuid: x.Luid,
            ..Default::default()
        };
        // SAFETY: a linha é nossa e o LUID veio do Windows
        let fisica = unsafe { GetIfEntry2(&mut linha) } == 0 && linha.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
        // SAFETY: `AdapterName` é um texto ASCII terminado em zero; as flags são um u32 em qualquer lado da união
        let (guid, flags) = unsafe {
            (
                std::ffi::CStr::from_ptr(x.AdapterName.cast())
                    .to_string_lossy()
                    .into_owned(),
                x.Anonymous2.Flags,
            )
        };
        Placa {
            guid,
            fisica,
            ligada: x.OperStatus == IfOperStatusUp,
            roteador: !x.FirstGatewayAddress.is_null(),
            ipv6: flags & IP_ADAPTER_IPV6_ENABLED != 0,
            metrica: x.Ipv4Metric,
        }
    }

    pub fn desligado_no_windows() -> bool {
        let mut v = 0u32;
        let mut n = 4u32;
        // SAFETY: um DWORD lido num DWORD
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                largo(r"SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters").as_ptr(),
                largo("DisabledComponents").as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&raw mut v).cast(),
                &mut n,
            )
        };
        // 0x10: as interfaces que não são túnel
        r == 0 && v & 0x10 != 0
    }

    pub fn como_administrador(args: &[String]) -> Ligar {
        // nenhum argumento tem aspas duplas (o único variável é o GUID conferido)
        let linha: Vec<String> = args
            .iter()
            .map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() })
            .collect();
        let (verbo, linha) = (largo("runas"), largo(&linha.join(" ")));
        let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let programa = largo(&format!(r"{raiz}\System32\WindowsPowerShell\v1.0\powershell.exe"));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verbo.as_ptr(),
            lpFile: programa.as_ptr(),
            lpParameters: linha.as_ptr(),
            nShow: 0,
            ..Default::default()
        };
        // SAFETY: os textos vivem até o fim da função; o processo é fechado depois de esperado
        unsafe {
            if ShellExecuteExW(&mut i) == 0 {
                return if GetLastError() == ERROR_CANCELLED {
                    Ligar::Recusado
                } else {
                    Ligar::Falhou
                };
            }
            if i.hProcess.is_null() {
                return Ligar::Falhou;
            }
            WaitForSingleObject(i.hProcess, INFINITE);
            let mut codigo = 1u32;
            GetExitCodeProcess(i.hProcess, &mut codigo);
            CloseHandle(i.hProcess);
            if codigo == 0 { Ligar::Feito } else { Ligar::Falhou }
        }
    }
}

#[cfg(not(windows))]
mod sistema {
    use super::{Ligar, Placa};

    pub fn placas() -> Vec<Placa> {
        Vec::new()
    }

    pub fn desligado_no_windows() -> bool {
        false
    }

    pub fn como_administrador(_: &[String]) -> Ligar {
        Ligar::Falhou
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const G: &str = "{0A1B2C3D-0000-1111-2222-ABCDEF012345}";

    fn placa(guid: &str, fisica: bool, ipv6: bool, metrica: u32) -> Placa {
        Placa {
            guid: guid.into(),
            fisica,
            ligada: true,
            roteador: true,
            ipv6,
            metrica,
        }
    }

    #[test]
    fn a_placa_da_internet_nunca_e_a_da_vpn() {
        let vpn = placa("vpn", false, true, 1);
        let cabo = placa(G, true, false, 25);
        let wifi = placa("wifi", true, true, 50);
        let solta = Placa {
            roteador: false,
            ..placa("solta", true, false, 5)
        };
        let todas = [vpn.clone(), wifi, cabo, solta];
        assert_eq!(da_internet(&todas).unwrap().guid, G);
        assert_eq!(da_internet(&[vpn]), None);
    }

    #[test]
    fn cada_estado() {
        let off = [placa(G, true, false, 1)];
        let on = [placa(G, true, true, 1)];
        assert_eq!(decidir(Some(true), false, &off), Estado::Funciona);
        assert_eq!(decidir(None, false, &off), Estado::DesligadoNaPlaca { guid: G.into() });
        assert_eq!(decidir(Some(false), true, &off), Estado::DesligadoNoWindows);
        assert_eq!(decidir(Some(false), false, &on), Estado::SemEndereco);
        assert_eq!(decidir(None, false, &on), Estado::NaoSei, "ainda não respondeu");
        assert_eq!(decidir(Some(false), false, &[]), Estado::NaoSei);
    }

    #[test]
    fn o_comando_so_aceita_um_guid() {
        let c = comando_de_ligar(G, false).unwrap().pop().unwrap();
        assert!(c.contains(G) && c.ends_with("ms_tcpip6"), "{c}");
        for ruim in [
            "",
            "Ethernet",
            "{0A1B2C3D-0000-1111-2222-ABCDEF01234'}",
            "{0A1B2C3D-0000-1111-2222-ABCDEF012345}'; calc; '",
            "0A1B2C3D-0000-1111-2222-ABCDEF012345",
        ] {
            assert_eq!(comando_de_ligar(ruim, false), None, "{ruim}");
        }
    }

    /// O comando de verdade, em simulação (`-WhatIf`): não muda nada e não pede administrador.
    #[cfg(windows)]
    #[test]
    #[ignore = "chama o PowerShell deste computador, só em simulação"]
    fn simular_neste_computador() {
        let placas = sistema::placas();
        let p = da_internet(&placas).expect("uma placa com internet");
        println!(
            "ipv6 na placa: {}, no Windows inteiro: {}",
            p.ipv6,
            !sistema::desligado_no_windows()
        );
        let r = std::process::Command::new("powershell.exe")
            .args(comando_de_ligar(&p.guid, true).unwrap())
            .output()
            .unwrap();
        let saida = String::from_utf8_lossy(&r.stdout);
        println!("{} {saida}", r.status);
        assert!(r.status.success());
        assert!(saida.contains("ms_tcpip6") || saida.contains("IPv6"), "{saida}");
        let depois = sistema::placas();
        assert_eq!(da_internet(&depois), Some(p), "a simulação não muda nada");
    }
}
