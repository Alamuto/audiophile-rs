"""Gera crates/slsk-proto/tests/nicotine.rs: a referência byte a byte do protocolo, tirada do Nicotine+.

Uso: python -I tools/slsk_nicotine.py CAMINHO_DO_NICOTINE

- O que o cliente manda (e as mensagens entre pares que o Nicotine+ sabe montar): os bytes vêm do
  `pack()` do próprio Nicotine+, e o teste exige que o nosso `corpo()` seja idêntico.
- O que o servidor manda (o Nicotine+ só sabe ler): os bytes são montados aqui, campo a campo pela
  documentação, e conferidos com o `unpack()` do Nicotine+ antes de virarem referência.
- Corpos comprimidos (zlib) não são comparados byte a byte (o compressor pode diferir); o teste
  confere que os dois lados leem o mesmo conteúdo.

Cada amostra traz o literal Rust esperado, então o valor está num lugar só.
"""

import hashlib
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, sys.argv[1])
from pynicotine import slskmessages as m  # noqa: E402

S, U, Q, B, U8, I, IP = (m.pack_string, m.pack_uint32, m.pack_uint64, m.pack_bool, m.pack_uint8,
                         m.pack_int32, m.pack_ip)


def U16(v):
    return struct.pack("<H", v)


def ler(cls, dados):
    return cls.unpack(m.MessageParser(memoryview(bytes(dados))))


def arq(caminho, tamanho, atributos):
    b = U8(1) + S(caminho) + Q(tamanho) + S("") + U(len(atributos))
    for k, v in atributos:
        b += U(k) + U(v)
    return b


def rarq(caminho, tamanho, atributos):
    attrs = ", ".join(f"({k}, {v})" for k, v in atributos)
    return (f'Arquivo {{ caminho: s({caminho!r}), tamanho: {tamanho}, extensao: s(""), '
            f'atributos: vec![{attrs}] }}').replace("'", '"')


AMOSTRAS = []  # (canal, nome, literal rust, bytes, comprimida)


def envio(nome, msg, rust):
    AMOSTRAS.append(("Envio", nome, rust, bytes(msg.pack()), False))


def recebe(nome, dados, rust, confere):
    lido = ler(getattr(m, nome), dados)
    assert confere(lido), f"o Nicotine+ não leu {nome} como esperado"
    AMOSTRAS.append(("Recebe", nome, rust, bytes(dados), False))


def par(nome, dados, rust, comprimida=False, confere=None, canal="Par", cls=None):
    if confere is not None:
        lido = ler(cls or getattr(m, nome), dados)
        assert confere(lido), f"o Nicotine+ não leu {nome} como esperado"
    AMOSTRAS.append((canal, nome, rust, bytes(dados), comprimida))


E = "envio::"
R = "recebe::"

# ---------------------------------------------------------------- cliente → servidor
envio("Login", m.Login(username="ana", password="x", major_version=177, minor_version=1),
      'envio::Login::novo("ana", "x")')
envio("SetWaitPort", m.SetWaitPort(port=2234), E + "SetWaitPort { porta: 2234, ofuscada: None }")
for n in ["GetPeerAddress", "WatchUser", "UnwatchUser", "GetUserStatus", "GetUserStats", "UserInterests"]:
    envio(n, getattr(m, n)(username="bob"), E + n + ' { usuario: s("bob") }')
envio("SayChatroom", m.SayChatroom(room_name="sala", message="olá, ação"),
      E + 'SayChatroom { sala: s("sala"), texto: s("olá, ação") }')
envio("JoinRoom", m.JoinRoom(room_name="sala", room_type=1), E + 'JoinRoom { sala: s("sala"), tipo: 1 }')
for n in ["LeaveRoom", "CancelRoomMembership", "CancelRoomOwnership"]:
    envio(n, getattr(m, n)(room_name="sala"), E + n + ' { sala: s("sala") }')
envio("ConnectToPeer", m.ConnectToPeer(token=7, username="bob", conn_type="P"),
      E + 'ConnectToPeer { token: 7, usuario: s("bob"), tipo: s("P") }')
envio("MessageUser", m.MessageUser(username="bob", message="oi"),
      E + 'MessageUser { usuario: s("bob"), texto: s("oi") }')
envio("MessageAcked", m.MessageAcked(message_id=42), E + "MessageAcked { id: 42 }")
envio("FileSearch", m.FileSearch(token=77, search_term="pink floyd"),
      E + 'FileSearch { token: 77, termo: s("pink floyd") }')
envio("SetStatus", m.SetStatus(status=2), E + "SetStatus { status: 2 }")
for n in ["ServerPing", "Recommendations", "GlobalRecommendations", "RoomList", "CheckPrivileges",
          "SimilarUsers", "JoinGlobalRoom", "LeaveGlobalRoom"]:
    envio(n, getattr(m, n)(), E + n + " {}")
envio("SharedFoldersFiles", m.SharedFoldersFiles(num_folders=10, num_files=200),
      E + "SharedFoldersFiles { pastas: 10, arquivos: 200 }")
envio("UserSearch", m.UserSearch(username="bob", token=5, search_term="x"),
      E + 'UserSearch { usuario: s("bob"), token: 5, termo: s("x") }')
for n in ["AddThingILike", "RemoveThingILike", "ItemRecommendations", "ItemSimilarUsers", "AddThingIHate",
          "RemoveThingIHate"]:
    envio(n, getattr(m, n)(item="jazz"), E + n + ' { item: s("jazz") }')
envio("HaveNoParent", m.HaveNoParent(no_parent=True), E + "HaveNoParent { sem_pai: true }")
envio("AcceptChildren", m.AcceptChildren(accept=False), E + "AcceptChildren { aceita: false }")
envio("WishlistSearch", m.WishlistSearch(token=9, search_term="miles davis"),
      E + 'WishlistSearch { token: 9, termo: s("miles davis") }')
envio("SetRoomTicker", m.SetRoomTicker(room_name="sala", message="tocando"),
      E + 'SetRoomTicker { sala: s("sala"), texto: s("tocando") }')
envio("RoomSearch", m.RoomSearch(room_name="sala", token=3, search_term="flac"),
      E + 'RoomSearch { sala: s("sala"), token: 3, termo: s("flac") }')
envio("SendUploadSpeed", m.SendUploadSpeed(speed=123456), E + "SendUploadSpeed { velocidade: 123456 }")
envio("GivePrivileges", m.GivePrivileges(username="bob", days=7),
      E + 'GivePrivileges { usuario: s("bob"), dias: 7 }')
envio("BranchLevel", m.BranchLevel(level=2), E + "BranchLevel { nivel: 2 }")
envio("BranchRoot", m.BranchRoot(username="bob"), E + 'BranchRoot { usuario: s("bob") }')
for n in ["AddRoomMember", "RemoveRoomMember", "AddRoomOperator", "RemoveRoomOperator"]:
    envio(n, getattr(m, n)(room_name="sala", username="bob"), E + n + ' { sala: s("sala"), usuario: s("bob") }')
envio("EnableRoomInvitations", m.EnableRoomInvitations(enable=True), E + "EnableRoomInvitations { ativar: true }")
envio("ChangePassword", m.ChangePassword(password="nova"), E + 'ChangePassword { senha: s("nova") }')
envio("MessageUsers", m.MessageUsers(usernames=["ana", "bob"], message="oi"),
      E + 'MessageUsers { usuarios: vec![s("ana"), s("bob")], texto: s("oi") }')
envio("CantConnectToPeer", m.CantConnectToPeer(token=8, username="bob"),
      E + 'CantConnectToPeer { token: 8, usuario: s("bob") }')

# ---------------------------------------------------------------- servidor → cliente
md5x = hashlib.md5(b"x").hexdigest()
recebe("Login", B(True) + S("Bem-vindo") + IP("1.2.3.4") + S(md5x) + B(True),
       f'recebe::Login::aceito("Bem-vindo", ip(1, 2, 3, 4), "x", true)',
       lambda x: x.success and x.motd == "Bem-vindo" and x.ip_address == "1.2.3.4" and x.is_supporter)
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("Login (aceito)",) + AMOSTRAS[-1][2:]
recebe("Login", B(False) + S("INVALIDUSERNAME") + S("Nick too long."),
       R + 'Login::Recusado { motivo: s("INVALIDUSERNAME"), detalhe: Some(s("Nick too long.")) }',
       lambda x: not x.success and x.rejection_reason == "INVALIDUSERNAME" and x.rejection_detail == "Nick too long.")
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("Login (recusado)",) + AMOSTRAS[-1][2:]
recebe("GetPeerAddress", S("bob") + IP("10.0.0.5") + U(2234) + U(1) + U16(2235),
       R + 'GetPeerAddress { usuario: s("bob"), ip: ip(10, 0, 0, 5), porta: 2234, ofuscacao: 1, porta_ofuscada: 2235 }',
       lambda x: x.addr.ip == "10.0.0.5" and x.addr.port == 2234 and x.obfuscated_port == 2235)
EST = "Estatisticas { velocidade: 1000, uploads: 3, desconhecido: 0, arquivos: 500, pastas: 20 }"
EST_B = U(1000) + U(3) + U(0) + U(500) + U(20)
recebe("WatchUser", S("bob") + B(True) + U(2) + EST_B + S("BR"),
       R + f'WatchUser {{ usuario: s("bob"), dados: Some(recebe::Visto {{ status: 2, estatisticas: {EST}, pais: Some(s("BR")) }}) }}',
       lambda x: x.exists and x.stats.status == 2 and x.stats.num_files == 500 and x.stats.country_code == "BR")
recebe("WatchUser", S("fantasma") + B(False), R + 'WatchUser { usuario: s("fantasma"), dados: None }',
       lambda x: not x.exists)
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("WatchUser (não existe)",) + AMOSTRAS[-1][2:]
recebe("GetUserStatus", S("bob") + U(1) + B(True),
       R + 'GetUserStatus { usuario: s("bob"), status: 1, privilegiado: true }',
       lambda x: x.status == 1 and x.privileged)
recebe("SayChatroom", S("sala") + S("bob") + S("olá"),
       R + 'SayChatroom { sala: s("sala"), usuario: s("bob"), texto: s("olá") }',
       lambda x: x.username == "bob" and x.message == "olá")
USU_B = (U(2) + S("ana") + S("bob") + U(2) + U(2) + U(1) + U(2) + EST_B + U(10) + U(1) + U(2) + U(10) + U(2)
         + U(2) + U(0) + U(1) + U(2) + S("BR") + S("PT"))
USU = ('UsuariosSala(vec![UsuarioSala { nome: s("ana"), status: 2, estatisticas: ' + EST
       + ', vagas_cheias: 0, pais: s("BR") }, UsuarioSala { nome: s("bob"), status: 1, estatisticas: '
       'Estatisticas { velocidade: 10, uploads: 1, desconhecido: 2, arquivos: 10, pastas: 2 }, '
       'vagas_cheias: 1, pais: s("PT") }])')
recebe("JoinRoom", S("sala") + USU_B, R + f'JoinRoom {{ sala: s("sala"), usuarios: {USU}, privada: None }}',
       lambda x: [u.username for u in x.users] == ["ana", "bob"] and x.users[1].status == 1
       and x.users[0].num_files == 500 and x.users[1].country_code == "PT" and x.owner is None)
recebe("JoinRoom", S("sala") + USU_B + S("ana") + U(1) + S("bob"),
       R + f'JoinRoom {{ sala: s("sala"), usuarios: {USU}, privada: Some((s("ana"), vec![s("bob")])) }}',
       lambda x: x.owner == "ana" and x.operators == ["bob"])
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("JoinRoom (privada)",) + AMOSTRAS[-1][2:]
recebe("LeaveRoom", S("sala"), R + 'LeaveRoom { sala: s("sala") }', lambda x: x.room_name == "sala")
recebe("UserJoinedRoom", S("sala") + S("bob") + U(2) + EST_B + U(0) + S("BR"),
       R + f'UserJoinedRoom {{ sala: s("sala"), usuario: s("bob"), status: 2, estatisticas: {EST}, vagas_cheias: 0, pais: s("BR") }}',
       lambda x: x.stats.status == 2 and x.stats.upload_speed == 1000 and x.stats.country_code == "BR")
recebe("UserLeftRoom", S("sala") + S("bob"), R + 'UserLeftRoom { sala: s("sala"), usuario: s("bob") }',
       lambda x: x.username == "bob")
recebe("ConnectToPeer", S("bob") + S("F") + IP("192.168.0.9") + U(2234) + U(99) + B(False) + U(0) + U(0),
       R + 'ConnectToPeer { usuario: s("bob"), tipo: s("F"), ip: ip(192, 168, 0, 9), porta: 2234, token: 99, privilegiado: false, ofuscada: Some((0, 0)) }',
       lambda x: x.conn_type == "F" and x.addr.ip == "192.168.0.9" and x.token == 99)
recebe("MessageUser", U(5) + U(1700000000) + S("bob") + S("oi") + B(True),
       R + 'MessageUser { id: 5, quando: 1700000000, usuario: s("bob"), texto: s("oi"), nova: true }',
       lambda x: x.message_id == 5 and x.timestamp == 1700000000 and x.is_new_message)
recebe("FileSearch", S("bob") + U(12) + S("x"), R + 'FileSearch { usuario: s("bob"), token: 12, termo: s("x") }',
       lambda x: x.search_username == "bob" and x.token == 12)
recebe("ServerPing", b"", R + "ServerPing {}", lambda x: True)
recebe("GetUserStats", S("bob") + EST_B, R + f'GetUserStats {{ usuario: s("bob"), estatisticas: {EST} }}',
       lambda x: x.stats.num_folders == 20)
recebe("Relogged", b"", R + "Relogged {}", lambda x: True)
REC_B = U(2) + S("jazz") + I(5) + S("rock") + I(3) + U(1) + S("pop") + I(-2)
REC = 'recomendacoes: vec![(s("jazz"), 5), (s("rock"), 3)], desrecomendacoes: Some(vec![(s("pop"), -2)])'
for n in ["Recommendations", "GlobalRecommendations"]:
    recebe(n, REC_B, R + n + " { " + REC + " }",
           lambda x: [r.item for r in x.recommendations] == ["jazz", "rock"] and x.unrecommendations[0].rating == -2)
recebe("UserInterests", S("bob") + U(2) + S("jazz") + S("blues") + U(1) + S("pop"),
       R + 'UserInterests { usuario: s("bob"), gosta: vec![s("jazz"), s("blues")], odeia: vec![s("pop")] }',
       lambda x: list(x.likes) == ["jazz", "blues"] and list(x.hates) == ["pop"])
recebe("RoomList", U(2) + S("sala1") + S("sala2") + U(2) + U(10) + U(3) + U(1) + S("minha") + U(1) + U(4)
       + U(0) + U(0) + U(1) + S("minha"),
       R + 'RoomList { salas: Salas(vec![(s("sala1"), 10), (s("sala2"), 3)]), donas: Salas(vec![(s("minha"), 4)]), membro: Salas(vec![]), operador: vec![s("minha")] }',
       lambda x: x.rooms[1].num_users == 3 and x.rooms_owner[0].name == "minha" and x.rooms_operator == ["minha"])
recebe("AdminMessage", S("aviso"), R + 'AdminMessage { texto: s("aviso") }', lambda x: x.message == "aviso")
recebe("PrivilegedUsers", U(2) + S("ana") + S("bob"),
       R + 'PrivilegedUsers { usuarios: vec![s("ana"), s("bob")] }', lambda x: list(x.usernames) == ["ana", "bob"])
recebe("ParentMinSpeed", U(1), R + "ParentMinSpeed { velocidade: 1 }", lambda x: x.speed == 1)
recebe("ParentSpeedRatio", U(50), R + "ParentSpeedRatio { razao: 50 }", lambda x: x.ratio == 50)
recebe("CheckPrivileges", U(86400), R + "CheckPrivileges { segundos: 86400 }", lambda x: x.seconds == 86400)
DS_B = U(49) + S("bob") + U(21) + S("flac")
recebe("EmbeddedMessage", U8(3) + DS_B,
       R + "EmbeddedMessage { codigo: 3, mensagem: Resto(hex(\"" + DS_B.hex() + "\")) }",
       lambda x: x.distrib_code == 3 and bytes(x.distrib_message) == DS_B)
recebe("PossibleParents", U(1) + S("pai") + IP("8.8.4.4") + U(2234),
       R + 'PossibleParents { pais: vec![(s("pai"), ip(8, 8, 4, 4), 2234)] }',
       lambda x: x.candidates[0].username == "pai" and x.candidates[0].addr.ip == "8.8.4.4")
recebe("WishlistInterval", U(720), R + "WishlistInterval { segundos: 720 }", lambda x: x.seconds == 720)
recebe("SimilarUsers", U(1) + S("bob") + U(3), R + 'SimilarUsers { usuarios: vec![(s("bob"), 3)] }',
       lambda x: True)
recebe("ItemRecommendations", S("jazz") + U(1) + S("blues") + I(4),
       R + 'ItemRecommendations { item: s("jazz"), recomendacoes: vec![(s("blues"), 4)] }',
       lambda x: x.item == "jazz" and x.recommendations[0].item == "blues")
recebe("ItemSimilarUsers", S("jazz") + U(1) + S("bob"),
       R + 'ItemSimilarUsers { item: s("jazz"), usuarios: vec![s("bob")] }', lambda x: [u.username for u in x.users] == ["bob"])
recebe("RoomTickers", S("sala") + U(1) + S("bob") + S("ouvindo"),
       R + 'RoomTickers { sala: s("sala"), tickers: vec![(s("bob"), s("ouvindo"))] }',
       lambda x: x.room_name == "sala" and len(x.tickers) == 1)
recebe("RoomTickerAdded", S("sala") + S("bob") + S("ouvindo"),
       R + 'RoomTickerAdded { sala: s("sala"), usuario: s("bob"), texto: s("ouvindo") }', lambda x: True)
recebe("RoomTickerRemoved", S("sala") + S("bob"),
       R + 'RoomTickerRemoved { sala: s("sala"), usuario: s("bob") }', lambda x: x.username == "bob")
recebe("ResetDistributed", b"", R + "ResetDistributed {}", lambda x: True)
recebe("RoomMembers", S("sala") + U(2) + S("ana") + S("bob"),
       R + 'RoomMembers { sala: s("sala"), membros: vec![s("ana"), s("bob")] }', lambda x: list(x.members) == ["ana", "bob"])
for n in ["AddRoomMember", "RemoveRoomMember", "AddRoomOperator", "RemoveRoomOperator"]:
    recebe(n, S("sala") + S("bob"), R + n + ' { sala: s("sala"), usuario: s("bob") }', lambda x: x.username == "bob")
for n in ["RoomMembershipGranted", "RoomMembershipRevoked", "RoomOperatorshipGranted", "RoomOperatorshipRevoked",
          "CantCreateRoom"]:
    recebe(n, S("sala"), R + n + ' { sala: s("sala") }', lambda x: x.room_name == "sala")
recebe("EnableRoomInvitations", B(True), R + "EnableRoomInvitations { ativar: true }", lambda x: x.enable)
recebe("ChangePassword", S("nova"), R + 'ChangePassword { senha: s("nova") }', lambda x: x.password == "nova")
recebe("RoomOperators", S("sala") + U(1) + S("bob"),
       R + 'RoomOperators { sala: s("sala"), operadores: vec![s("bob")] }', lambda x: list(x.operators) == ["bob"])
recebe("GlobalRoomMessage", S("sala") + S("bob") + S("oi"),
       R + 'GlobalRoomMessage { sala: s("sala"), usuario: s("bob"), texto: s("oi") }', lambda x: x.message == "oi")
recebe("ExcludedSearchPhrases", U(1) + S("frase proibida"),
       R + 'ExcludedSearchPhrases { frases: vec![s("frase proibida")] }', lambda x: list(x.phrases) == ["frase proibida"])
recebe("CantConnectToPeer", U(8), R + "CantConnectToPeer { token: 8 }", lambda x: x.token == 8)

# ---------------------------------------------------------------- abertura de conexão
par("PierceFireWall", m.PierceFireWall(token=5).pack(), "abertura::PierceFireWall { token: 5 }", canal="Abertura")
par("PeerInit", m.PeerInit(init_username="ana", conn_type="P").pack(), 'abertura::PeerInit::novo("ana", "P")',
    canal="Abertura")

# ---------------------------------------------------------------- conexão P
A1 = [("Musica\\Album\\01 Faixa.flac", 23456789, [(1, 245), (4, 44100), (5, 16)]),
      ("Musica\\Album\\02 Outra.mp3", 9000000, [(0, 320), (1, 200), (2, 0)])]
arqs_b = U(len(A1)) + b"".join(arq(*a) for a in A1)
arqs_r = "vec![" + ", ".join(rarq(*a) for a in A1) + "]"
priv = ("Privado\\x.flac", 100, [(1, 10)])
fsr = S("ana") + U(7) + arqs_b + B(True) + U(1500000) + U(2) + U(0) + U(1) + arq(*priv)
par("FileSearchResponse", zlib.compress(fsr),
    f'FileSearchResponse {{ usuario: s("ana"), token: 7, arquivos: {arqs_r}, vaga_livre: true, velocidade: 1500000, fila: 2, privados: vec![{rarq(*priv)}] }}',
    comprimida=True,
    confere=lambda x: x.search_username == "ana" and x.token == 7 and len(x.public_files) == 2
    and x.private_files[0].path == "Privado\\x.flac" and x.upload_speed == 1500000)
# resposta antiga, sem os campos opcionais do fim
par("FileSearchResponse", zlib.compress(S("ana") + U(7) + arqs_b + B(False) + U(0) + U(0)),
    f'FileSearchResponse {{ usuario: s("ana"), token: 7, arquivos: {arqs_r}, vaga_livre: false, velocidade: 0, fila: 0, privados: vec![] }}',
    comprimida=True, confere=lambda x: len(x.public_files) == 2 and not x.private_files)
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("FileSearchResponse (sem opcionais)",) + AMOSTRAS[-1][2:]
pasta_b = S("Musica\\Album") + U(1) + arq("01 Faixa.flac", 23456789, [(1, 245), (4, 44100), (5, 16)])
pasta_r = 'Pasta { caminho: s("Musica\\\\Album"), arquivos: vec![' + rarq("01 Faixa.flac", 23456789, [(1, 245), (4, 44100), (5, 16)]) + "] }"
ppriv_b = S("Privado") + U(1) + arq("x.flac", 100, [(1, 10)])
ppriv_r = 'Pasta { caminho: s("Privado"), arquivos: vec![' + rarq("x.flac", 100, [(1, 10)]) + "] }"
par("SharedFileListResponse", zlib.compress(U(1) + pasta_b + U(0) + U(1) + ppriv_b),
    f"SharedFileListResponse {{ pastas: vec![{pasta_r}], privadas: vec![{ppriv_r}] }}", comprimida=True,
    confere=lambda x: x.public_folders[0][0] == "Musica\\Album" and x.private_folders[0][0] == "Privado")
par("FolderContentsResponse", zlib.compress(U(4) + S("Musica\\Album") + U(1) + pasta_b),
    f'FolderContentsResponse {{ token: 4, pasta: s("Musica\\\\Album"), pastas: vec![{pasta_r}] }}', comprimida=True,
    confere=lambda x: x.token == 4 and x.folder_path == "Musica\\Album")
par("SharedFileListRequest", m.SharedFileListRequest().pack(), "SharedFileListRequest {}")
par("FileSearchRequest", m.FileSearchRequest(token=7, search_term="x").pack(),
    'FileSearchRequest { token: 7, termo: s("x") }')
par("UserInfoRequest", m.UserInfoRequest().pack(), "UserInfoRequest {}")
par("UserInfoResponse", m.UserInfoResponse(description="olá", picture=b"\x89PNG", num_upload_slots=2,
                                           num_queued_uploads=3, slot_available=True, upload_permission=1).pack(),
    'UserInfoResponse { descricao: s("olá"), imagem: Some(hex("89504e47")), vagas: 2, fila: 3, vaga_livre: true, permissao: Some(1) }')
par("UserInfoResponse", m.UserInfoResponse(description="", picture=None, num_upload_slots=0,
                                           num_queued_uploads=0, slot_available=False, upload_permission=0).pack(),
    'UserInfoResponse { descricao: s(""), imagem: None, vagas: 0, fila: 0, vaga_livre: false, permissao: Some(0) }')
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("UserInfoResponse (sem imagem)",) + AMOSTRAS[-1][2:]
par("FolderContentsRequest", m.FolderContentsRequest(token=4, folder_path="Musica\\Album").pack(),
    'FolderContentsRequest { token: 4, pasta: s("Musica\\\\Album") }')
par("TransferRequest", m.TransferRequest(direction=1, token=9, file_path="Musica\\x.flac", file_size=4242).pack(),
    'TransferRequest { direcao: 1, token: 9, caminho: s("Musica\\\\x.flac"), tamanho: Some(4242) }')
par("TransferRequest", m.TransferRequest(direction=0, token=9, file_path="Musica\\x.flac").pack(),
    'TransferRequest { direcao: 0, token: 9, caminho: s("Musica\\\\x.flac"), tamanho: None }')
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("TransferRequest (baixar)",) + AMOSTRAS[-1][2:]
par("TransferResponse", m.TransferResponse(token=9, allowed=True).pack(),
    "TransferResponse::Aceita { token: 9, tamanho: None }")
par("TransferResponse", m.TransferResponse(token=9, allowed=True, file_size=100).pack(),
    "TransferResponse::Aceita { token: 9, tamanho: Some(100) }")
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("TransferResponse (com tamanho)",) + AMOSTRAS[-1][2:]
par("TransferResponse", m.TransferResponse(token=9, allowed=False, reason="Queued").pack(),
    'TransferResponse::Recusada { token: 9, motivo: s("Queued") }')
AMOSTRAS[-1] = AMOSTRAS[-1][:1] + ("TransferResponse (recusada)",) + AMOSTRAS[-1][2:]
for n in ["PlaceholdUpload", "QueueUpload", "UploadFailed", "PlaceInQueueRequest"]:
    par(n, getattr(m, n)(file_path="Musica\\x.flac").pack(), n + ' { caminho: s("Musica\\\\x.flac") }')
par("PlaceInQueueResponse", m.PlaceInQueueResponse(file_path="Musica\\x.flac", place=3).pack(),
    'PlaceInQueueResponse { caminho: s("Musica\\\\x.flac"), lugar: 3 }')
par("UploadDenied", m.UploadDenied(file_path="Musica\\x.flac", reason="File not shared.").pack(),
    'UploadDenied { caminho: s("Musica\\\\x.flac"), motivo: s("File not shared.") }')
par("UploadQueueNotification", m.UploadQueueNotification().pack(), "UploadQueueNotification {}")

# ---------------------------------------------------------------- rede distribuída
D = "distribuida::"
par("DistribPing", m.DistribPing().pack(), D + "DistribPing {}", canal="Distribuida")
par("DistribSearch", DS_B, D + 'DistribSearch::nova("bob", 21, "flac")', canal="Distribuida",
    confere=lambda x: x.search_username == "bob" and x.token == 21 and x.search_term == "flac")
par("DistribBranchLevel", m.DistribBranchLevel(level=-1).pack(), D + "DistribBranchLevel { nivel: -1 }",
    canal="Distribuida")
par("DistribBranchRoot", m.DistribBranchRoot(root_username="bob").pack(),
    D + 'DistribBranchRoot { usuario: s("bob") }', canal="Distribuida")
par("DistribChildDepth", m.DistribChildDepth(depth=3).pack(), D + "DistribChildDepth { profundidade: 3 }",
    canal="Distribuida")
par("DistribEmbeddedMessage", U8(3) + DS_B,
    D + 'DistribEmbeddedMessage { codigo: 3, mensagem: Resto(hex("' + DS_B.hex() + '")) }', canal="Distribuida",
    confere=lambda x: x.distrib_code == 3)

# ---------------------------------------------------------------- arquivo (sem moldura)
assert bytes(m.FileTransferInit(token=9).pack()) == (9).to_bytes(4, "little")
assert bytes(m.FileOffset(offset=1 << 33).pack()) == (1 << 33).to_bytes(8, "little")

# ---------------------------------------------------------------- saída
CAMINHO = {"Envio": "servidor::envio::Envio", "Recebe": "servidor::recebe::Recebe", "Par": "pares::Par",
           "Abertura": "pares::abertura::Abertura", "Distribuida": "pares::distribuida::Distribuida"}
linhas = [
    "//! Gerado por `tools/slsk_nicotine.py` a partir do Nicotine+: não edite à mão.",
    "//! Cada linha: o valor esperado, os bytes de referência e se o corpo é comprimido.",
    "",
    "#![allow(clippy::all)]",
    "",
    "use std::net::Ipv4Addr;",
    "",
    "use slsk_proto::campo::Resto;",
    "use slsk_proto::pares::{self, *};",
    "use slsk_proto::servidor::{self, envio, recebe};",
    "use slsk_proto::tipos::*;",
    "",
    "fn s(x: &str) -> String {",
    "    x.to_owned()",
    "}",
    "",
    "fn ip(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {",
    "    Ipv4Addr::new(a, b, c, d)",
    "}",
    "",
    "fn hex(x: &str) -> Vec<u8> {",
    "    (0..x.len()).step_by(2).map(|i| u8::from_str_radix(&x[i..i + 2], 16).unwrap()).collect()",
    "}",
    "",
    "macro_rules! confere {",
    "    ($canal:ty, $($nome:literal => $valor:expr, $hex:literal, $comp:literal;)*) => {{",
    "        let mut n = 0;",
    "        $({",
    "            let esperado: $canal = $valor.into();",
    "            let bytes = hex($hex);",
    "            let lido = <$canal>::decodificar(esperado.codigo(), &bytes)",
    "                .unwrap_or_else(|e| panic!(\"{}: {e}\", $nome));",
    "            assert_eq!(lido, esperado, \"{}: lido diferente do Nicotine+\", $nome);",
    "            if $comp {",
    "                let volta = <$canal>::decodificar(esperado.codigo(), &esperado.corpo()).unwrap();",
    "                assert_eq!(volta, esperado, \"{}: ida e volta\", $nome);",
    "            } else {",
    "                assert_eq!(esperado.corpo(), bytes, \"{}: bytes diferentes do Nicotine+\", $nome);",
    "            }",
    "            // corpo cortado em qualquer ponto ou com lixo: erro ou valor, nunca pânico",
    "            for corte in 0..bytes.len() {",
    "                let _ = <$canal>::decodificar(esperado.codigo(), &bytes[..corte]);",
    "            }",
    "            let mut lixo = bytes.clone();",
    "            for (i, b) in lixo.iter_mut().enumerate() {",
    "                *b ^= (i as u8).wrapping_mul(151).wrapping_add(7);",
    "            }",
    "            let _ = <$canal>::decodificar(esperado.codigo(), &lixo);",
    "            n += 1;",
    "        })*",
    "        n",
    "    }};",
    "}",
    "",
]
total = 0
for canal in ["Envio", "Recebe", "Abertura", "Par", "Distribuida"]:
    amostras = [a for a in AMOSTRAS if a[0] == canal]
    total += len(amostras)
    linhas.append("#[test]")
    linhas.append(f"fn {canal.lower()}_igual_ao_nicotine() {{")
    linhas.append(f"    let n = confere!({CAMINHO[canal]},")
    for _, nome, rust, dados, comp in amostras:
        linhas.append(f'        "{nome}" => {rust},')
        linhas.append(f'            "{dados.hex()}", {str(comp).lower()};')
    linhas.append("    );")
    linhas.append(f"    assert_eq!(n, {len(amostras)});")
    linhas.append("}")
    linhas.append("")

saida = Path(__file__).resolve().parent.parent / "crates" / "slsk-proto" / "tests" / "nicotine.rs"
saida.parent.mkdir(exist_ok=True)
saida.write_text("\n".join(linhas), encoding="utf-8", newline="\n")
print(f"{total} amostras em {saida}")
