//! O que o programa de um plugin herda do ambiente do app: só o que um programa comum precisa para rodar.
//!
//! O resto pode ser segredo de outra coisa (a chave de um serviço de nuvem, o token de uma ferramenta) que só
//! está ali porque o app foi aberto numa sessão que o tinha. O que o plugin precisa a mais, a ficha dele declara.

use std::ffi::OsString;

/// Nomes inteiros, em maiúsculas: no Windows o nome não distingue maiúsculas, e os de proxy existem dos dois jeitos.
const NOMES: &[&str] = &[
    // achar e abrir programas
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_ARCHITEW6432",
    "PROCESSOR_IDENTIFIER",
    "PROCESSOR_LEVEL",
    "PROCESSOR_REVISION",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "COMMONPROGRAMW6432",
    "SHELL",
    "LD_LIBRARY_PATH",
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    // as pastas da pessoa e as temporárias
    "TEMP",
    "TMP",
    "TMPDIR",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "USER",
    "USERNAME",
    "USERDOMAIN",
    "LOGNAME",
    "COMPUTERNAME",
    // idioma e fuso
    "LANG",
    "LANGUAGE",
    "TZ",
    "__CF_USER_TEXT_ENCODING",
    // a tela, para o navegador no Linux
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    // a rede de quem está atrás de um proxy ou de um certificado da empresa
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "NODE_EXTRA_CA_CERTS",
];
const COMECOS: &[&str] = &["LC_", "XDG_"];

pub(super) fn herdado(todas: impl Iterator<Item = (OsString, OsString)>) -> impl Iterator<Item = (OsString, OsString)> {
    todas.filter(|(k, _)| {
        k.to_str().is_some_and(|k| {
            let k = k.to_ascii_uppercase();
            NOMES.contains(&k.as_str()) || COMECOS.iter().any(|c| k.starts_with(c))
        })
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn passa_o_que_um_programa_precisa_e_mais_nada() {
        let passa = |k: &str| herdado([(k.into(), "x".into())].into_iter()).count() == 1;
        for k in [
            "Path",
            "SystemRoot",
            "TEMP",
            "https_proxy",
            "LC_ALL",
            "XDG_RUNTIME_DIR",
            "ProgramFiles(x86)",
        ] {
            assert!(passa(k), "{k}");
        }
        for k in [
            "AWS_SECRET_ACCESS_KEY",
            "GITHUB_TOKEN",
            "AUDIOPHILE_ASSINATURA",
            "AUDIOPHILE_BROWSER",
            "PATH2",
            "",
        ] {
            assert!(!passa(k), "{k}");
        }
    }
}
