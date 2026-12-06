//! Gerado por `tools/slsk_nicotine.py` a partir do Nicotine+: não edite à mão.
//! Cada linha: o valor esperado, os bytes de referência e se o corpo é comprimido.

#![allow(clippy::all)]

use std::net::Ipv4Addr;

use slsk_proto::campo::Resto;
use slsk_proto::pares::{self, *};
use slsk_proto::servidor::{self, envio, recebe};
use slsk_proto::tipos::*;

fn s(x: &str) -> String {
    x.to_owned()
}

fn ip(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
    Ipv4Addr::new(a, b, c, d)
}

fn hex(x: &str) -> Vec<u8> {
    (0..x.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&x[i..i + 2], 16).unwrap())
        .collect()
}

macro_rules! confere {
    ($canal:ty, $($nome:literal => $valor:expr, $hex:literal, $comp:literal;)*) => {{
        let mut n = 0;
        $({
            let esperado: $canal = $valor.into();
            let bytes = hex($hex);
            let lido = <$canal>::decodificar(esperado.codigo(), &bytes)
                .unwrap_or_else(|e| panic!("{}: {e}", $nome));
            assert_eq!(lido, esperado, "{}: lido diferente do Nicotine+", $nome);
            if $comp {
                let volta = <$canal>::decodificar(esperado.codigo(), &esperado.corpo()).unwrap();
                assert_eq!(volta, esperado, "{}: ida e volta", $nome);
            } else {
                assert_eq!(esperado.corpo(), bytes, "{}: bytes diferentes do Nicotine+", $nome);
            }
            // corpo cortado em qualquer ponto ou com lixo: erro ou valor, nunca pânico
            for corte in 0..bytes.len() {
                let _ = <$canal>::decodificar(esperado.codigo(), &bytes[..corte]);
            }
            let mut lixo = bytes.clone();
            for (i, b) in lixo.iter_mut().enumerate() {
                *b ^= (i as u8).wrapping_mul(151).wrapping_add(7);
            }
            let _ = <$canal>::decodificar(esperado.codigo(), &lixo);
            n += 1;
        })*
        n
    }};
}

#[test]
fn envio_igual_ao_nicotine() {
    let n = confere!(servidor::envio::Envio,
        "Login" => envio::Login::novo("ana", "x"),
            "03000000616e610100000078b100000020000000383931373031376130626261616665373530363263326337303433353538313801000000", false;
        "SetWaitPort" => envio::SetWaitPort { porta: 2234, ofuscada: None },
            "ba080000", false;
        "GetPeerAddress" => envio::GetPeerAddress { usuario: s("bob") },
            "03000000626f62", false;
        "WatchUser" => envio::WatchUser { usuario: s("bob") },
            "03000000626f62", false;
        "UnwatchUser" => envio::UnwatchUser { usuario: s("bob") },
            "03000000626f62", false;
        "GetUserStatus" => envio::GetUserStatus { usuario: s("bob") },
            "03000000626f62", false;
        "GetUserStats" => envio::GetUserStats { usuario: s("bob") },
            "03000000626f62", false;
        "UserInterests" => envio::UserInterests { usuario: s("bob") },
            "03000000626f62", false;
        "SayChatroom" => envio::SayChatroom { sala: s("sala"), texto: s("olá, ação") },
            "0400000073616c610c0000006f6cc3a12c2061c3a7c3a36f", false;
        "JoinRoom" => envio::JoinRoom { sala: s("sala"), tipo: 1 },
            "0400000073616c6101000000", false;
        "LeaveRoom" => envio::LeaveRoom { sala: s("sala") },
            "0400000073616c61", false;
        "CancelRoomMembership" => envio::CancelRoomMembership { sala: s("sala") },
            "0400000073616c61", false;
        "CancelRoomOwnership" => envio::CancelRoomOwnership { sala: s("sala") },
            "0400000073616c61", false;
        "ConnectToPeer" => envio::ConnectToPeer { token: 7, usuario: s("bob"), tipo: s("P") },
            "0700000003000000626f620100000050", false;
        "MessageUser" => envio::MessageUser { usuario: s("bob"), texto: s("oi") },
            "03000000626f62020000006f69", false;
        "MessageAcked" => envio::MessageAcked { id: 42 },
            "2a000000", false;
        "FileSearch" => envio::FileSearch { token: 77, termo: s("pink floyd") },
            "4d0000000a00000070696e6b20666c6f7964", false;
        "SetStatus" => envio::SetStatus { status: 2 },
            "02000000", false;
        "ServerPing" => envio::ServerPing {},
            "", false;
        "Recommendations" => envio::Recommendations {},
            "", false;
        "GlobalRecommendations" => envio::GlobalRecommendations {},
            "", false;
        "RoomList" => envio::RoomList {},
            "", false;
        "CheckPrivileges" => envio::CheckPrivileges {},
            "", false;
        "SimilarUsers" => envio::SimilarUsers {},
            "", false;
        "JoinGlobalRoom" => envio::JoinGlobalRoom {},
            "", false;
        "LeaveGlobalRoom" => envio::LeaveGlobalRoom {},
            "", false;
        "SharedFoldersFiles" => envio::SharedFoldersFiles { pastas: 10, arquivos: 200 },
            "0a000000c8000000", false;
        "UserSearch" => envio::UserSearch { usuario: s("bob"), token: 5, termo: s("x") },
            "03000000626f62050000000100000078", false;
        "AddThingILike" => envio::AddThingILike { item: s("jazz") },
            "040000006a617a7a", false;
        "RemoveThingILike" => envio::RemoveThingILike { item: s("jazz") },
            "040000006a617a7a", false;
        "ItemRecommendations" => envio::ItemRecommendations { item: s("jazz") },
            "040000006a617a7a", false;
        "ItemSimilarUsers" => envio::ItemSimilarUsers { item: s("jazz") },
            "040000006a617a7a", false;
        "AddThingIHate" => envio::AddThingIHate { item: s("jazz") },
            "040000006a617a7a", false;
        "RemoveThingIHate" => envio::RemoveThingIHate { item: s("jazz") },
            "040000006a617a7a", false;
        "HaveNoParent" => envio::HaveNoParent { sem_pai: true },
            "01", false;
        "AcceptChildren" => envio::AcceptChildren { aceita: false },
            "00", false;
        "WishlistSearch" => envio::WishlistSearch { token: 9, termo: s("miles davis") },
            "090000000b0000006d696c6573206461766973", false;
        "SetRoomTicker" => envio::SetRoomTicker { sala: s("sala"), texto: s("tocando") },
            "0400000073616c6107000000746f63616e646f", false;
        "RoomSearch" => envio::RoomSearch { sala: s("sala"), token: 3, termo: s("flac") },
            "0400000073616c610300000004000000666c6163", false;
        "SendUploadSpeed" => envio::SendUploadSpeed { velocidade: 123456 },
            "40e20100", false;
        "GivePrivileges" => envio::GivePrivileges { usuario: s("bob"), dias: 7 },
            "03000000626f6207000000", false;
        "BranchLevel" => envio::BranchLevel { nivel: 2 },
            "02000000", false;
        "BranchRoot" => envio::BranchRoot { usuario: s("bob") },
            "03000000626f62", false;
        "AddRoomMember" => envio::AddRoomMember { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "RemoveRoomMember" => envio::RemoveRoomMember { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "AddRoomOperator" => envio::AddRoomOperator { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "RemoveRoomOperator" => envio::RemoveRoomOperator { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "EnableRoomInvitations" => envio::EnableRoomInvitations { ativar: true },
            "01", false;
        "ChangePassword" => envio::ChangePassword { senha: s("nova") },
            "040000006e6f7661", false;
        "MessageUsers" => envio::MessageUsers { usuarios: vec![s("ana"), s("bob")], texto: s("oi") },
            "0200000003000000616e6103000000626f62020000006f69", false;
        "CantConnectToPeer" => envio::CantConnectToPeer { token: 8, usuario: s("bob") },
            "0800000003000000626f62", false;
    );
    assert_eq!(n, 51);
}

#[test]
fn recebe_igual_ao_nicotine() {
    let n = confere!(servidor::recebe::Recebe,
        "Login (aceito)" => recebe::Login::aceito("Bem-vindo", ip(1, 2, 3, 4), "x", true),
            "010900000042656d2d76696e646f0403020120000000396464346534363132363863383033346635633835363465313535633637613601", false;
        "Login (recusado)" => recebe::Login::Recusado { motivo: s("INVALIDUSERNAME"), detalhe: Some(s("Nick too long.")) },
            "000f000000494e56414c4944555345524e414d450e0000004e69636b20746f6f206c6f6e672e", false;
        "GetPeerAddress" => recebe::GetPeerAddress { usuario: s("bob"), ip: ip(10, 0, 0, 5), porta: 2234, ofuscacao: 1, porta_ofuscada: 2235 },
            "03000000626f620500000aba08000001000000bb08", false;
        "WatchUser" => recebe::WatchUser { usuario: s("bob"), dados: Some(recebe::Visto { status: 2, estatisticas: Estatisticas { velocidade: 1000, uploads: 3, desconhecido: 0, arquivos: 500, pastas: 20 }, pais: Some(s("BR")) }) },
            "03000000626f620102000000e80300000300000000000000f401000014000000020000004252", false;
        "WatchUser (não existe)" => recebe::WatchUser { usuario: s("fantasma"), dados: None },
            "0800000066616e7461736d6100", false;
        "GetUserStatus" => recebe::GetUserStatus { usuario: s("bob"), status: 1, privilegiado: true },
            "03000000626f620100000001", false;
        "SayChatroom" => recebe::SayChatroom { sala: s("sala"), usuario: s("bob"), texto: s("olá") },
            "0400000073616c6103000000626f62040000006f6cc3a1", false;
        "JoinRoom" => recebe::JoinRoom { sala: s("sala"), usuarios: UsuariosSala(vec![UsuarioSala { nome: s("ana"), status: 2, estatisticas: Estatisticas { velocidade: 1000, uploads: 3, desconhecido: 0, arquivos: 500, pastas: 20 }, vagas_cheias: 0, pais: s("BR") }, UsuarioSala { nome: s("bob"), status: 1, estatisticas: Estatisticas { velocidade: 10, uploads: 1, desconhecido: 2, arquivos: 10, pastas: 2 }, vagas_cheias: 1, pais: s("PT") }]), privada: None },
            "0400000073616c610200000003000000616e6103000000626f6202000000020000000100000002000000e80300000300000000000000f4010000140000000a00000001000000020000000a0000000200000002000000000000000100000002000000020000004252020000005054", false;
        "JoinRoom (privada)" => recebe::JoinRoom { sala: s("sala"), usuarios: UsuariosSala(vec![UsuarioSala { nome: s("ana"), status: 2, estatisticas: Estatisticas { velocidade: 1000, uploads: 3, desconhecido: 0, arquivos: 500, pastas: 20 }, vagas_cheias: 0, pais: s("BR") }, UsuarioSala { nome: s("bob"), status: 1, estatisticas: Estatisticas { velocidade: 10, uploads: 1, desconhecido: 2, arquivos: 10, pastas: 2 }, vagas_cheias: 1, pais: s("PT") }]), privada: Some((s("ana"), vec![s("bob")])) },
            "0400000073616c610200000003000000616e6103000000626f6202000000020000000100000002000000e80300000300000000000000f4010000140000000a00000001000000020000000a000000020000000200000000000000010000000200000002000000425202000000505403000000616e610100000003000000626f62", false;
        "LeaveRoom" => recebe::LeaveRoom { sala: s("sala") },
            "0400000073616c61", false;
        "UserJoinedRoom" => recebe::UserJoinedRoom { sala: s("sala"), usuario: s("bob"), status: 2, estatisticas: Estatisticas { velocidade: 1000, uploads: 3, desconhecido: 0, arquivos: 500, pastas: 20 }, vagas_cheias: 0, pais: s("BR") },
            "0400000073616c6103000000626f6202000000e80300000300000000000000f40100001400000000000000020000004252", false;
        "UserLeftRoom" => recebe::UserLeftRoom { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "ConnectToPeer" => recebe::ConnectToPeer { usuario: s("bob"), tipo: s("F"), ip: ip(192, 168, 0, 9), porta: 2234, token: 99, privilegiado: false, ofuscada: Some((0, 0)) },
            "03000000626f6201000000460900a8c0ba08000063000000000000000000000000", false;
        "MessageUser" => recebe::MessageUser { id: 5, quando: 1700000000, usuario: s("bob"), texto: s("oi"), nova: true },
            "0500000000f1536503000000626f62020000006f6901", false;
        "FileSearch" => recebe::FileSearch { usuario: s("bob"), token: 12, termo: s("x") },
            "03000000626f620c0000000100000078", false;
        "ServerPing" => recebe::ServerPing {},
            "", false;
        "GetUserStats" => recebe::GetUserStats { usuario: s("bob"), estatisticas: Estatisticas { velocidade: 1000, uploads: 3, desconhecido: 0, arquivos: 500, pastas: 20 } },
            "03000000626f62e80300000300000000000000f401000014000000", false;
        "Relogged" => recebe::Relogged {},
            "", false;
        "Recommendations" => recebe::Recommendations { recomendacoes: vec![(s("jazz"), 5), (s("rock"), 3)], desrecomendacoes: Some(vec![(s("pop"), -2)]) },
            "02000000040000006a617a7a0500000004000000726f636b030000000100000003000000706f70feffffff", false;
        "GlobalRecommendations" => recebe::GlobalRecommendations { recomendacoes: vec![(s("jazz"), 5), (s("rock"), 3)], desrecomendacoes: Some(vec![(s("pop"), -2)]) },
            "02000000040000006a617a7a0500000004000000726f636b030000000100000003000000706f70feffffff", false;
        "UserInterests" => recebe::UserInterests { usuario: s("bob"), gosta: vec![s("jazz"), s("blues")], odeia: vec![s("pop")] },
            "03000000626f6202000000040000006a617a7a05000000626c7565730100000003000000706f70", false;
        "RoomList" => recebe::RoomList { salas: Salas(vec![(s("sala1"), 10), (s("sala2"), 3)]), donas: Salas(vec![(s("minha"), 4)]), membro: Salas(vec![]), operador: vec![s("minha")] },
            "020000000500000073616c61310500000073616c6132020000000a0000000300000001000000050000006d696e68610100000004000000000000000000000001000000050000006d696e6861", false;
        "AdminMessage" => recebe::AdminMessage { texto: s("aviso") },
            "05000000617669736f", false;
        "PrivilegedUsers" => recebe::PrivilegedUsers { usuarios: vec![s("ana"), s("bob")] },
            "0200000003000000616e6103000000626f62", false;
        "ParentMinSpeed" => recebe::ParentMinSpeed { velocidade: 1 },
            "01000000", false;
        "ParentSpeedRatio" => recebe::ParentSpeedRatio { razao: 50 },
            "32000000", false;
        "CheckPrivileges" => recebe::CheckPrivileges { segundos: 86400 },
            "80510100", false;
        "EmbeddedMessage" => recebe::EmbeddedMessage { codigo: 3, mensagem: Resto(hex("3100000003000000626f621500000004000000666c6163")) },
            "033100000003000000626f621500000004000000666c6163", false;
        "PossibleParents" => recebe::PossibleParents { pais: vec![(s("pai"), ip(8, 8, 4, 4), 2234)] },
            "010000000300000070616904040808ba080000", false;
        "WishlistInterval" => recebe::WishlistInterval { segundos: 720 },
            "d0020000", false;
        "SimilarUsers" => recebe::SimilarUsers { usuarios: vec![(s("bob"), 3)] },
            "0100000003000000626f6203000000", false;
        "ItemRecommendations" => recebe::ItemRecommendations { item: s("jazz"), recomendacoes: vec![(s("blues"), 4)] },
            "040000006a617a7a0100000005000000626c75657304000000", false;
        "ItemSimilarUsers" => recebe::ItemSimilarUsers { item: s("jazz"), usuarios: vec![s("bob")] },
            "040000006a617a7a0100000003000000626f62", false;
        "RoomTickers" => recebe::RoomTickers { sala: s("sala"), tickers: vec![(s("bob"), s("ouvindo"))] },
            "0400000073616c610100000003000000626f62070000006f7576696e646f", false;
        "RoomTickerAdded" => recebe::RoomTickerAdded { sala: s("sala"), usuario: s("bob"), texto: s("ouvindo") },
            "0400000073616c6103000000626f62070000006f7576696e646f", false;
        "RoomTickerRemoved" => recebe::RoomTickerRemoved { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "ResetDistributed" => recebe::ResetDistributed {},
            "", false;
        "RoomMembers" => recebe::RoomMembers { sala: s("sala"), membros: vec![s("ana"), s("bob")] },
            "0400000073616c610200000003000000616e6103000000626f62", false;
        "AddRoomMember" => recebe::AddRoomMember { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "RemoveRoomMember" => recebe::RemoveRoomMember { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "AddRoomOperator" => recebe::AddRoomOperator { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "RemoveRoomOperator" => recebe::RemoveRoomOperator { sala: s("sala"), usuario: s("bob") },
            "0400000073616c6103000000626f62", false;
        "RoomMembershipGranted" => recebe::RoomMembershipGranted { sala: s("sala") },
            "0400000073616c61", false;
        "RoomMembershipRevoked" => recebe::RoomMembershipRevoked { sala: s("sala") },
            "0400000073616c61", false;
        "RoomOperatorshipGranted" => recebe::RoomOperatorshipGranted { sala: s("sala") },
            "0400000073616c61", false;
        "RoomOperatorshipRevoked" => recebe::RoomOperatorshipRevoked { sala: s("sala") },
            "0400000073616c61", false;
        "CantCreateRoom" => recebe::CantCreateRoom { sala: s("sala") },
            "0400000073616c61", false;
        "EnableRoomInvitations" => recebe::EnableRoomInvitations { ativar: true },
            "01", false;
        "ChangePassword" => recebe::ChangePassword { senha: s("nova") },
            "040000006e6f7661", false;
        "RoomOperators" => recebe::RoomOperators { sala: s("sala"), operadores: vec![s("bob")] },
            "0400000073616c610100000003000000626f62", false;
        "GlobalRoomMessage" => recebe::GlobalRoomMessage { sala: s("sala"), usuario: s("bob"), texto: s("oi") },
            "0400000073616c6103000000626f62020000006f69", false;
        "ExcludedSearchPhrases" => recebe::ExcludedSearchPhrases { frases: vec![s("frase proibida")] },
            "010000000e00000066726173652070726f6962696461", false;
        "CantConnectToPeer" => recebe::CantConnectToPeer { token: 8 },
            "08000000", false;
    );
    assert_eq!(n, 53);
}

#[test]
fn abertura_igual_ao_nicotine() {
    let n = confere!(pares::abertura::Abertura,
        "PierceFireWall" => abertura::PierceFireWall { token: 5 },
            "05000000", false;
        "PeerInit" => abertura::PeerInit::novo("ana", "P"),
            "03000000616e61010000005000000000", false;
    );
    assert_eq!(n, 2);
}

#[test]
fn par_igual_ao_nicotine() {
    let n = confere!(pares::Par,
        "FileSearchResponse" => FileSearchResponse { usuario: s("ana"), token: 7, arquivos: vec![Arquivo { caminho: s("Musica\\Album\\01 Faixa.flac"), tamanho: 23456789, extensao: s(""), atributos: vec![(1, 245), (4, 44100), (5, 16)] }, Arquivo { caminho: s("Musica\\Album\\02 Outra.mp3"), tamanho: 9000000, extensao: s(""), atributos: vec![(0, 320), (1, 200), (2, 0)] }], vaga_livre: true, velocidade: 1500000, fila: 2, privados: vec![Arquivo { caminho: s("Privado\\x.flac"), tamanho: 100, extensao: s(""), atributos: vec![(1, 10)] }] },
            "789c6366606048cc4b64676060606260606094626060f02d2dce4c4e8c71cc492acd8d313054704bccac48d44bcb494c167d93cac80005cc20e50c0c0c5f191818581818185cd63030b03230300880c425318c3152f02f2d294ad4cb2d307608e98419023605041c1821a69d803a040418131e8b213820ccc7c0c0105094599698921f530176510adc24a8120606062e0606060084c0205f", true;
        "FileSearchResponse (sem opcionais)" => FileSearchResponse { usuario: s("ana"), token: 7, arquivos: vec![Arquivo { caminho: s("Musica\\Album\\01 Faixa.flac"), tamanho: 23456789, extensao: s(""), atributos: vec![(1, 245), (4, 44100), (5, 16)] }, Arquivo { caminho: s("Musica\\Album\\02 Outra.mp3"), tamanho: 9000000, extensao: s(""), atributos: vec![(0, 320), (1, 200), (2, 0)] }], vaga_livre: false, velocidade: 0, fila: 0, privados: vec![] },
            "789c6366606048cc4b64676060606260606094626060f02d2dce4c4e8c71cc492acd8d313054704bccac48d44bcb494c167d93cac80005cc20e50c0c0c5f191818581818185cd63030b03230300880c425318c3152f02f2d294ad4cb2d307608e98419023605041c1821a69d803a040500007e431916", true;
        "SharedFileListResponse" => SharedFileListResponse { pastas: vec![Pasta { caminho: s("Musica\\Album"), arquivos: vec![Arquivo { caminho: s("01 Faixa.flac"), tamanho: 23456789, extensao: s(""), atributos: vec![(1, 245), (4, 44100), (5, 16)] }] }], privadas: vec![Pasta { caminho: s("Privado"), arquivos: vec![Arquivo { caminho: s("x.flac"), tamanho: 100, extensao: s(""), atributos: vec![(1, 10)] }] }] },
            "789c35cc3d0ac2400005e16ff10f44c1c6de1388398220768207b059138540445022399447b3b5975de28357cd3001331cda675dc6d3b639b7b78030c7a658ed63ddc5f5b589e5f27349206f900c7c31c4eecd088b9e2736c1f151bf6275cfc131ba5caafe99de4c9fe207f07311f4", true;
        "FolderContentsResponse" => FolderContentsResponse { token: 4, pasta: s("Musica\\Album"), pastas: vec![Pasta { caminho: s("Musica\\Album"), arquivos: vec![Arquivo { caminho: s("01 Faixa.flac"), tamanho: 23456789, extensao: s(""), atributos: vec![(1, 245), (4, 44100), (5, 16)] }] }] },
            "789c63616060e0616060f02d2dce4c4e8c71cc492acd65c421c6c8cbc0c06060a8e096985991a8979693982cfa2615240106cc20150c0c0c5f191818581818185cd63030b032303008303030000003481122", true;
        "SharedFileListRequest" => SharedFileListRequest {},
            "", false;
        "FileSearchRequest" => FileSearchRequest { token: 7, termo: s("x") },
            "070000000100000078", false;
        "UserInfoRequest" => UserInfoRequest {},
            "", false;
        "UserInfoResponse" => UserInfoResponse { descricao: s("olá"), imagem: Some(hex("89504e47")), vagas: 2, fila: 3, vaga_livre: true, permissao: Some(1) },
            "040000006f6cc3a1010400000089504e4702000000030000000101000000", false;
        "UserInfoResponse (sem imagem)" => UserInfoResponse { descricao: s(""), imagem: None, vagas: 0, fila: 0, vaga_livre: false, permissao: Some(0) },
            "000000000000000000000000000000000000", false;
        "FolderContentsRequest" => FolderContentsRequest { token: 4, pasta: s("Musica\\Album") },
            "040000000c0000004d75736963615c416c62756d", false;
        "TransferRequest" => TransferRequest { direcao: 1, token: 9, caminho: s("Musica\\x.flac"), tamanho: Some(4242) },
            "01000000090000000d0000004d75736963615c782e666c61639210000000000000", false;
        "TransferRequest (baixar)" => TransferRequest { direcao: 0, token: 9, caminho: s("Musica\\x.flac"), tamanho: None },
            "00000000090000000d0000004d75736963615c782e666c6163", false;
        "TransferResponse" => TransferResponse::Aceita { token: 9, tamanho: None },
            "0900000001", false;
        "TransferResponse (com tamanho)" => TransferResponse::Aceita { token: 9, tamanho: Some(100) },
            "09000000016400000000000000", false;
        "TransferResponse (recusada)" => TransferResponse::Recusada { token: 9, motivo: s("Queued") },
            "090000000006000000517565756564", false;
        "PlaceholdUpload" => PlaceholdUpload { caminho: s("Musica\\x.flac") },
            "0d0000004d75736963615c782e666c6163", false;
        "QueueUpload" => QueueUpload { caminho: s("Musica\\x.flac") },
            "0d0000004d75736963615c782e666c6163", false;
        "UploadFailed" => UploadFailed { caminho: s("Musica\\x.flac") },
            "0d0000004d75736963615c782e666c6163", false;
        "PlaceInQueueRequest" => PlaceInQueueRequest { caminho: s("Musica\\x.flac") },
            "0d0000004d75736963615c782e666c6163", false;
        "PlaceInQueueResponse" => PlaceInQueueResponse { caminho: s("Musica\\x.flac"), lugar: 3 },
            "0d0000004d75736963615c782e666c616303000000", false;
        "UploadDenied" => UploadDenied { caminho: s("Musica\\x.flac"), motivo: s("File not shared.") },
            "0d0000004d75736963615c782e666c61631000000046696c65206e6f74207368617265642e", false;
        "UploadQueueNotification" => UploadQueueNotification {},
            "", false;
    );
    assert_eq!(n, 22);
}

#[test]
fn distribuida_igual_ao_nicotine() {
    let n = confere!(pares::distribuida::Distribuida,
        "DistribPing" => distribuida::DistribPing {},
            "", false;
        "DistribSearch" => distribuida::DistribSearch::nova("bob", 21, "flac"),
            "3100000003000000626f621500000004000000666c6163", false;
        "DistribBranchLevel" => distribuida::DistribBranchLevel { nivel: -1 },
            "ffffffff", false;
        "DistribBranchRoot" => distribuida::DistribBranchRoot { usuario: s("bob") },
            "03000000626f62", false;
        "DistribChildDepth" => distribuida::DistribChildDepth { profundidade: 3 },
            "03000000", false;
        "DistribEmbeddedMessage" => distribuida::DistribEmbeddedMessage { codigo: 3, mensagem: Resto(hex("3100000003000000626f621500000004000000666c6163")) },
            "033100000003000000626f621500000004000000666c6163", false;
    );
    assert_eq!(n, 6);
}
