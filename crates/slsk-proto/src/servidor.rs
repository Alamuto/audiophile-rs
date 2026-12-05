//! Mensagens do servidor Soulseek (porta 2242). Referência: `pynicotine/slskmessages.py`.

use md5::{Digest, Md5};

use crate::{DecodeError, Reader, Writer};

/// Identificação honesta (princípio P5 do plano): o Nicotine+ documenta que clientes experimentais usam a
/// versão major 177 com uma minor própria. O Audiophile não se passa por outro cliente.
pub const VERSAO_MAJOR: u32 = 177;
pub const VERSAO_MINOR: u32 = 1;

pub const SERVIDOR: (&str, u16) = ("server.slsknet.org", 2242);

pub mod codigo {
    pub const LOGIN: u32 = 1;
    pub const SET_WAIT_PORT: u32 = 2;
    pub const ROOM_LIST: u32 = 64;
    pub const PRIVILEGED_USERS: u32 = 69;
    pub const PARENT_MIN_SPEED: u32 = 83;
    pub const PARENT_SPEED_RATIO: u32 = 84;
    pub const WISHLIST_INTERVAL: u32 = 104;
    pub const EXCLUDED_SEARCH_PHRASES: u32 = 160;
    pub const RELOGGED: u32 = 41;
}

/// Nome legível de um código do servidor (para registro e diagnóstico).
pub fn nome(codigo: u32) -> &'static str {
    match codigo {
        1 => "Login",
        2 => "SetWaitPort",
        18 => "ConnectToPeer",
        26 => "FileSearch",
        41 => "Relogged",
        64 => "RoomList",
        69 => "PrivilegedUsers",
        83 => "ParentMinSpeed",
        84 => "ParentSpeedRatio",
        92 => "CheckPrivileges",
        102 => "PossibleParents",
        104 => "WishlistInterval",
        160 => "ExcludedSearchPhrases",
        _ => "?",
    }
}

/// Login: usuário, senha, versão major, md5(usuário + senha) em hexadecimal, versão minor.
pub fn login(usuario: &str, senha: &str) -> Vec<u8> {
    let mut h = Md5::new();
    h.update(usuario.as_bytes());
    h.update(senha.as_bytes());
    let soma: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Writer::new()
        .string(usuario)
        .string(senha)
        .u32(VERSAO_MAJOR)
        .string(&soma)
        .u32(VERSAO_MINOR)
        .finish(codigo::LOGIN)
}

/// Situação do usuário: 1 ausente, 2 online.
pub fn set_status(status: u32) -> Vec<u8> {
    Writer::new().u32(status).finish(28)
}

/// Quantas pastas e arquivos compartilhamos (o servidor e os pares usam para regras de cortesia).
pub fn shared_folders_files(pastas: u32, arquivos: u32) -> Vec<u8> {
    Writer::new().u32(pastas).u32(arquivos).finish(35)
}

pub fn set_wait_port(porta: u32) -> Vec<u8> {
    Writer::new().u32(porta).finish(codigo::SET_WAIT_PORT)
}

#[derive(Debug, PartialEq, Eq)]
pub enum RespostaLogin {
    Aceito {
        mensagem_do_dia: String,
        ip: [u8; 4],
        apoiador: Option<bool>,
    },
    Recusado {
        motivo: String,
        detalhe: Option<String>,
    },
}

impl RespostaLogin {
    pub fn ler(corpo: &[u8]) -> Result<Self, DecodeError> {
        let mut r = Reader::new(corpo);
        if !r.bool()? {
            let motivo = r.string()?;
            let detalhe = if r.remaining() > 0 { Some(r.string()?) } else { None };
            return Ok(Self::Recusado { motivo, detalhe });
        }
        let mensagem_do_dia = r.string()?;
        let ip = r.u32()?.to_le_bytes(); // vem invertido: o byte mais alto é o primeiro octeto
        let ip = [ip[3], ip[2], ip[1], ip[0]];
        let _soma = r.string()?;
        let apoiador = if r.remaining() > 0 { Some(r.bool()?) } else { None };
        Ok(Self::Aceito {
            mensagem_do_dia,
            ip,
            apoiador,
        })
    }
}

/// O que um motivo de recusa quer dizer, em português.
pub fn explicar_recusa(motivo: &str) -> &'static str {
    match motivo {
        "INVALIDUSERNAME" => "nome de usuário inválido",
        "EMPTYPASSWORD" => "a senha está vazia",
        "INVALIDPASS" => "senha errada para esse usuário",
        "INVALIDVERSION" => "o servidor recusou a versão do cliente",
        "SVRFULL" => "o servidor está cheio; tente mais tarde",
        "SVRPRIVATE" => "o servidor está fechado para novos usuários",
        _ => "motivo desconhecido",
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::split_frame;

    #[test]
    fn login_igual_ao_nicotine() {
        // Corpo gerado pelo `Login(username="ana", password="x", major_version=177, minor_version=1).pack()`
        // do próprio Nicotine+ (pynicotine/slskmessages.py), byte a byte.
        const NICOTINE: &str = "03000000616e610100000078b100000020000000383931373031376130626261616665373530363263326337303433353538313801000000";
        let esperado: Vec<u8> = (0..NICOTINE.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&NICOTINE[i..i + 2], 16).unwrap())
            .collect();
        let m = login("ana", "x");
        let (cod, corpo, total) = split_frame(&m).unwrap();
        assert_eq!((cod, total), (codigo::LOGIN, m.len()));
        assert_eq!(corpo, esperado.as_slice());
    }

    #[test]
    fn resposta_aceita() {
        let mut w = Writer::new();
        w.bool(true)
            .string("Bem-vindo")
            .u32(u32::from_le_bytes([4, 3, 2, 1]))
            .string("abc")
            .bool(false);
        let m = w.finish(1);
        let (_, corpo, _) = split_frame(&m).unwrap();
        assert_eq!(
            RespostaLogin::ler(corpo).unwrap(),
            RespostaLogin::Aceito {
                mensagem_do_dia: "Bem-vindo".into(),
                ip: [1, 2, 3, 4],
                apoiador: Some(false)
            }
        );
    }

    #[test]
    fn resposta_recusada() {
        let mut w = Writer::new();
        w.bool(false).string("INVALIDPASS");
        let m = w.finish(1);
        let (_, corpo, _) = split_frame(&m).unwrap();
        assert_eq!(
            RespostaLogin::ler(corpo).unwrap(),
            RespostaLogin::Recusado {
                motivo: "INVALIDPASS".into(),
                detalhe: None
            }
        );
        assert_eq!(explicar_recusa("INVALIDPASS"), "senha errada para esse usuário");
    }
}
