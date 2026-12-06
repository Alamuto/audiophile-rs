//! Mensagens do servidor Soulseek (porta 2242), nos dois sentidos.
//!
//! [`envio`] é o que o cliente manda ao servidor; [`recebe`] é o que o servidor manda ao cliente.
//! Os dois lados sabem se escrever e se ler: o cliente usa `envio` para escrever e `recebe` para
//! ler, e o servidor falso dos testes faz o contrário. Ficam de fora as mensagens que a
//! documentação do Nicotine+ marca como obsoletas ou em desuso; se o servidor mandar uma delas,
//! ela chega como `Desconhecida`.

use md5::{Digest, Md5};

/// Identificação honesta (princípio P5 do plano): o Nicotine+ documenta que clientes experimentais usam a
/// versão major 177 com uma minor própria. O Audiophile não se passa por outro cliente.
pub const VERSAO_MAJOR: u32 = 177;
pub const VERSAO_MINOR: u32 = 1;

pub const SERVIDOR: (&str, u16) = ("server.slsknet.org", 2242);

/// O que um motivo de recusa do login quer dizer, em português.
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

/// MD5 em hexadecimal minúsculo (checksum do login).
pub fn md5_hex(s: &str) -> String {
    Md5::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Cliente → servidor.
pub mod envio {
    use crate::{canal, mensagem};

    mensagem! {
        /// Primeira mensagem da sessão. Use [`Login::novo`].
        pub struct Login {
            pub usuario: String,
            pub senha: String,
            pub versao_major: u32,
            /// MD5 (hex) de usuário + senha
            pub checksum: String,
            pub versao_minor: u32,
        }
        /// Porta de escuta; a ofuscada (tipo e porta) é opcional.
        pub struct SetWaitPort {
            pub porta: u32,
            pub ofuscada: Option<(u32, u32)>,
        }
        pub struct GetPeerAddress { pub usuario: String }
        pub struct WatchUser { pub usuario: String }
        pub struct UnwatchUser { pub usuario: String }
        pub struct GetUserStatus { pub usuario: String }
        pub struct SayChatroom { pub sala: String, pub texto: String }
        /// Entra numa sala; o tipo (ver [`crate::tipos::sala`]) vale se ela ainda não existe.
        pub struct JoinRoom { pub sala: String, pub tipo: u32 }
        pub struct LeaveRoom { pub sala: String }
        /// Pede ao servidor que o par abra a conexão até nós (estamos atrás de NAT ou a direta falhou).
        pub struct ConnectToPeer { pub token: u32, pub usuario: String, pub tipo: String }
        pub struct MessageUser { pub usuario: String, pub texto: String }
        pub struct MessageAcked { pub id: u32 }
        pub struct FileSearch { pub token: u32, pub termo: String }
        pub struct SetStatus { pub status: i32 }
        pub struct ServerPing {}
        pub struct SharedFoldersFiles { pub pastas: u32, pub arquivos: u32 }
        pub struct GetUserStats { pub usuario: String }
        pub struct UserSearch { pub usuario: String, pub token: u32, pub termo: String }
        pub struct AddThingILike { pub item: String }
        pub struct RemoveThingILike { pub item: String }
        pub struct Recommendations {}
        pub struct GlobalRecommendations {}
        pub struct UserInterests { pub usuario: String }
        pub struct RoomList {}
        pub struct HaveNoParent { pub sem_pai: bool }
        pub struct CheckPrivileges {}
        pub struct AcceptChildren { pub aceita: bool }
        pub struct WishlistSearch { pub token: u32, pub termo: String }
        pub struct SimilarUsers {}
        pub struct ItemRecommendations { pub item: String }
        pub struct ItemSimilarUsers { pub item: String }
        pub struct SetRoomTicker { pub sala: String, pub texto: String }
        pub struct AddThingIHate { pub item: String }
        pub struct RemoveThingIHate { pub item: String }
        pub struct RoomSearch { pub sala: String, pub token: u32, pub termo: String }
        pub struct SendUploadSpeed { pub velocidade: u32 }
        pub struct GivePrivileges { pub usuario: String, pub dias: u32 }
        pub struct BranchLevel { pub nivel: u32 }
        pub struct BranchRoot { pub usuario: String }
        pub struct AddRoomMember { pub sala: String, pub usuario: String }
        pub struct RemoveRoomMember { pub sala: String, pub usuario: String }
        pub struct CancelRoomMembership { pub sala: String }
        pub struct CancelRoomOwnership { pub sala: String }
        pub struct EnableRoomInvitations { pub ativar: bool }
        pub struct ChangePassword { pub senha: String }
        pub struct AddRoomOperator { pub sala: String, pub usuario: String }
        pub struct RemoveRoomOperator { pub sala: String, pub usuario: String }
        pub struct MessageUsers { pub usuarios: Vec<String>, pub texto: String }
        pub struct JoinGlobalRoom {}
        pub struct LeaveGlobalRoom {}
        pub struct CantConnectToPeer { pub token: u32, pub usuario: String }
    }

    impl Login {
        /// Login com a identificação honesta do Audiophile ([`super::VERSAO_MAJOR`]/[`super::VERSAO_MINOR`]).
        pub fn novo(usuario: &str, senha: &str) -> Self {
            Self {
                usuario: usuario.into(),
                senha: senha.into(),
                versao_major: super::VERSAO_MAJOR,
                checksum: super::md5_hex(&format!("{usuario}{senha}")),
                versao_minor: super::VERSAO_MINOR,
            }
        }
    }

    canal! {
        /// Tudo o que o cliente manda ao servidor.
        pub enum Envio: u32 {
            Login = 1,
            SetWaitPort = 2,
            GetPeerAddress = 3,
            WatchUser = 5,
            UnwatchUser = 6,
            GetUserStatus = 7,
            SayChatroom = 13,
            JoinRoom = 14,
            LeaveRoom = 15,
            ConnectToPeer = 18,
            MessageUser = 22,
            MessageAcked = 23,
            FileSearch = 26,
            SetStatus = 28,
            ServerPing = 32,
            SharedFoldersFiles = 35,
            GetUserStats = 36,
            UserSearch = 42,
            AddThingILike = 51,
            RemoveThingILike = 52,
            Recommendations = 54,
            GlobalRecommendations = 56,
            UserInterests = 57,
            RoomList = 64,
            HaveNoParent = 71,
            CheckPrivileges = 92,
            AcceptChildren = 100,
            WishlistSearch = 103,
            SimilarUsers = 110,
            ItemRecommendations = 111,
            ItemSimilarUsers = 112,
            SetRoomTicker = 116,
            AddThingIHate = 117,
            RemoveThingIHate = 118,
            RoomSearch = 120,
            SendUploadSpeed = 121,
            GivePrivileges = 123,
            BranchLevel = 126,
            BranchRoot = 127,
            AddRoomMember = 134,
            RemoveRoomMember = 135,
            CancelRoomMembership = 136,
            CancelRoomOwnership = 137,
            EnableRoomInvitations = 141,
            ChangePassword = 142,
            AddRoomOperator = 143,
            RemoveRoomOperator = 144,
            MessageUsers = 149,
            JoinGlobalRoom = 150,
            LeaveGlobalRoom = 151,
            CantConnectToPeer = 1001,
        }
    }
}

/// Servidor → cliente.
pub mod recebe {
    use std::net::Ipv4Addr;

    use crate::campo::{Campo, Resto};
    use crate::tipos::*;
    use crate::{DecodeError, Reader, Writer, canal, mensagem};

    /// Resposta ao login.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Login {
        Aceito {
            mensagem_do_dia: String,
            /// nosso IP visto pelo servidor
            ip: Ipv4Addr,
            /// MD5 (hex) da senha
            checksum: String,
            /// já doou ao Soulseek
            apoiador: bool,
        },
        Recusado {
            /// ver [`super::explicar_recusa`]
            motivo: String,
            /// só em INVALIDUSERNAME
            detalhe: Option<String>,
        },
    }

    impl Login {
        /// A resposta que o servidor dá a uma senha aceita (servidor falso).
        pub fn aceito(mensagem_do_dia: &str, ip: Ipv4Addr, senha: &str, apoiador: bool) -> Self {
            Self::Aceito {
                mensagem_do_dia: mensagem_do_dia.into(),
                ip,
                checksum: super::md5_hex(senha),
                apoiador,
            }
        }
    }

    impl Campo for Login {
        fn escrever(&self, w: &mut Writer) {
            match self {
                Login::Aceito {
                    mensagem_do_dia,
                    ip,
                    checksum,
                    apoiador,
                } => {
                    w.bool(true).string(mensagem_do_dia);
                    ip.escrever(w);
                    w.string(checksum).bool(*apoiador);
                }
                Login::Recusado { motivo, detalhe } => {
                    w.bool(false).string(motivo);
                    detalhe.escrever(w);
                }
            }
        }
        fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
            if r.bool()? {
                Ok(Login::Aceito {
                    mensagem_do_dia: r.string()?,
                    ip: Campo::ler(r)?,
                    checksum: r.string()?,
                    apoiador: r.bool()?,
                })
            } else {
                Ok(Login::Recusado {
                    motivo: r.string()?,
                    detalhe: Campo::ler(r)?,
                })
            }
        }
    }

    /// Dados de um usuário que existe (WatchUser).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Visto {
        pub status: u32,
        pub estatisticas: Estatisticas,
        /// só vem quando o usuário está ausente ou conectado (obsoleto)
        pub pais: Option<String>,
    }

    /// Resposta ao WatchUser: `None` em `dados` quando o usuário não existe.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct WatchUser {
        pub usuario: String,
        pub dados: Option<Visto>,
    }

    impl Campo for WatchUser {
        fn escrever(&self, w: &mut Writer) {
            w.string(&self.usuario).bool(self.dados.is_some());
            if let Some(d) = &self.dados {
                w.u32(d.status);
                d.estatisticas.escrever(w);
                d.pais.escrever(w);
            }
        }
        fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
            let usuario = r.string()?;
            let dados = if r.bool()? {
                Some(Visto {
                    status: r.u32()?,
                    estatisticas: Campo::ler(r)?,
                    pais: Campo::ler(r)?,
                })
            } else {
                None
            };
            Ok(Self { usuario, dados })
        }
    }

    /// Resposta ao JoinRoom: quem está na sala; nas privadas, também dono e operadores.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct JoinRoom {
        pub sala: String,
        pub usuarios: UsuariosSala,
        /// (dono, operadores), só nas salas privadas
        pub privada: Option<(String, Vec<String>)>,
    }

    impl Campo for JoinRoom {
        fn escrever(&self, w: &mut Writer) {
            w.string(&self.sala);
            self.usuarios.escrever(w);
            self.privada.escrever(w);
        }
        fn ler(r: &mut Reader) -> Result<Self, DecodeError> {
            Ok(Self {
                sala: r.string()?,
                usuarios: Campo::ler(r)?,
                privada: Campo::ler(r)?,
            })
        }
    }

    mensagem! {
        /// Endereço de um usuário (porta 0 quando está desconectado).
        pub struct GetPeerAddress {
            pub usuario: String,
            pub ip: Ipv4Addr,
            pub porta: u32,
            pub ofuscacao: u32,
            pub porta_ofuscada: u16,
        }
        pub struct GetUserStatus { pub usuario: String, pub status: u32, pub privilegiado: bool }
        pub struct SayChatroom { pub sala: String, pub usuario: String, pub texto: String }
        pub struct LeaveRoom { pub sala: String }
        pub struct UserJoinedRoom {
            pub sala: String,
            pub usuario: String,
            pub status: u32,
            pub estatisticas: Estatisticas,
            pub vagas_cheias: u32,
            pub pais: String,
        }
        pub struct UserLeftRoom { pub sala: String, pub usuario: String }
        /// Um par pediu para abrirmos a conexão até ele (responder com PierceFireWall e o token).
        pub struct ConnectToPeer {
            pub usuario: String,
            pub tipo: String,
            pub ip: Ipv4Addr,
            pub porta: u32,
            pub token: u32,
            pub privilegiado: bool,
            /// (tipo de ofuscação, porta ofuscada); servidores antigos não mandam
            pub ofuscada: Option<(u32, u32)>,
        }
        pub struct MessageUser {
            pub id: u32,
            /// segundos desde 1970
            pub quando: u32,
            pub usuario: String,
            pub texto: String,
            /// falso quando é reenvio (o destinatário estava desconectado)
            pub nova: bool,
        }
        /// Alguém na rede buscou isto (repassado pelo servidor, raro).
        pub struct FileSearch { pub usuario: String, pub token: u32, pub termo: String }
        pub struct ServerPing {}
        pub struct GetUserStats { pub usuario: String, pub estatisticas: Estatisticas }
        /// A conta entrou em outro lugar; esta sessão acaba.
        pub struct Relogged {}
        pub struct Recommendations {
            pub recomendacoes: Vec<(String, i32)>,
            pub desrecomendacoes: Option<Vec<(String, i32)>>,
        }
        pub struct GlobalRecommendations {
            pub recomendacoes: Vec<(String, i32)>,
            pub desrecomendacoes: Option<Vec<(String, i32)>>,
        }
        pub struct UserInterests { pub usuario: String, pub gosta: Vec<String>, pub odeia: Vec<String> }
        pub struct RoomList {
            pub salas: Salas,
            pub donas: Salas,
            pub membro: Salas,
            pub operador: Vec<String>,
        }
        pub struct AdminMessage { pub texto: String }
        pub struct PrivilegedUsers { pub usuarios: Vec<String> }
        pub struct ParentMinSpeed { pub velocidade: u32 }
        pub struct ParentSpeedRatio { pub razao: u32 }
        pub struct CheckPrivileges { pub segundos: u32 }
        /// Busca da rede distribuída embutida (somos raiz de galho): código e corpo da mensagem D.
        pub struct EmbeddedMessage { pub codigo: u8, pub mensagem: Resto }
        pub struct PossibleParents { pub pais: Vec<(String, Ipv4Addr, u32)> }
        pub struct WishlistInterval { pub segundos: u32 }
        pub struct SimilarUsers { pub usuarios: Vec<(String, u32)> }
        pub struct ItemRecommendations { pub item: String, pub recomendacoes: Vec<(String, i32)> }
        pub struct ItemSimilarUsers { pub item: String, pub usuarios: Vec<String> }
        pub struct RoomTickers { pub sala: String, pub tickers: Vec<(String, String)> }
        pub struct RoomTickerAdded { pub sala: String, pub usuario: String, pub texto: String }
        pub struct RoomTickerRemoved { pub sala: String, pub usuario: String }
        pub struct ResetDistributed {}
        pub struct RoomMembers { pub sala: String, pub membros: Vec<String> }
        pub struct AddRoomMember { pub sala: String, pub usuario: String }
        pub struct RemoveRoomMember { pub sala: String, pub usuario: String }
        pub struct RoomMembershipGranted { pub sala: String }
        pub struct RoomMembershipRevoked { pub sala: String }
        pub struct EnableRoomInvitations { pub ativar: bool }
        pub struct ChangePassword { pub senha: String }
        pub struct AddRoomOperator { pub sala: String, pub usuario: String }
        pub struct RemoveRoomOperator { pub sala: String, pub usuario: String }
        pub struct RoomOperatorshipGranted { pub sala: String }
        pub struct RoomOperatorshipRevoked { pub sala: String }
        pub struct RoomOperators { pub sala: String, pub operadores: Vec<String> }
        pub struct GlobalRoomMessage { pub sala: String, pub usuario: String, pub texto: String }
        pub struct ExcludedSearchPhrases { pub frases: Vec<String> }
        pub struct CantConnectToPeer { pub token: u32 }
        pub struct CantCreateRoom { pub sala: String }
    }

    canal! {
        /// Tudo o que o servidor manda ao cliente.
        pub enum Recebe: u32 {
            Login = 1,
            GetPeerAddress = 3,
            WatchUser = 5,
            GetUserStatus = 7,
            SayChatroom = 13,
            JoinRoom = 14,
            LeaveRoom = 15,
            UserJoinedRoom = 16,
            UserLeftRoom = 17,
            ConnectToPeer = 18,
            MessageUser = 22,
            FileSearch = 26,
            ServerPing = 32,
            GetUserStats = 36,
            Relogged = 41,
            Recommendations = 54,
            GlobalRecommendations = 56,
            UserInterests = 57,
            RoomList = 64,
            AdminMessage = 66,
            PrivilegedUsers = 69,
            ParentMinSpeed = 83,
            ParentSpeedRatio = 84,
            CheckPrivileges = 92,
            EmbeddedMessage = 93,
            PossibleParents = 102,
            WishlistInterval = 104,
            SimilarUsers = 110,
            ItemRecommendations = 111,
            ItemSimilarUsers = 112,
            RoomTickers = 113,
            RoomTickerAdded = 114,
            RoomTickerRemoved = 115,
            ResetDistributed = 130,
            RoomMembers = 133,
            AddRoomMember = 134,
            RemoveRoomMember = 135,
            RoomMembershipGranted = 139,
            RoomMembershipRevoked = 140,
            EnableRoomInvitations = 141,
            ChangePassword = 142,
            AddRoomOperator = 143,
            RemoveRoomOperator = 144,
            RoomOperatorshipGranted = 145,
            RoomOperatorshipRevoked = 146,
            RoomOperators = 148,
            GlobalRoomMessage = 152,
            ExcludedSearchPhrases = 160,
            CantConnectToPeer = 1001,
            CantCreateRoom = 1003,
        }
    }
}
