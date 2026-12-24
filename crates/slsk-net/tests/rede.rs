//! A rede contra o servidor falso: login, recusa, queda e reconexão, "entrou em outro lugar",
//! conexão direta e indireta, usuário desconectado, transferência F nos dois caminhos e a rede
//! distribuída (raiz de galho, pai, repasse de busca).

use std::time::Duration;

use slsk_net::falso::ServidorFalso;
use slsk_net::proto::pares::arquivo;
use slsk_net::proto::pares::{Par, UserInfoRequest};
use slsk_net::proto::servidor::envio;
use slsk_net::{Comando, Estado, Evento, Opcoes, Rede};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

const ESPERA: Duration = Duration::from_secs(15);

struct Cliente {
    rede: Rede,
    ev: mpsc::UnboundedReceiver<Evento>,
}

fn opcoes(fs: &ServidorFalso, usuario: &str) -> Opcoes {
    Opcoes {
        servidor: "127.0.0.1".into(),
        porta_servidor: fs.porta(),
        portas: (0, 0),
        mapear_porta: false,
        ip_local: Some(std::net::Ipv4Addr::LOCALHOST),
        escuta: std::net::Ipv4Addr::LOCALHOST,
        espera: (1, 1),
        ..Opcoes::novo(usuario, "senha")
    }
}

impl Cliente {
    fn novo() -> Self {
        let (rede, ev) = Rede::iniciar();
        Self { rede, ev }
    }

    async fn entrar(fs: &ServidorFalso, usuario: &str) -> Self {
        let mut c = Self::novo();
        c.rede.enviar(Comando::Conectar(opcoes(fs, usuario)));
        c.esperar(|e| matches!(e, Evento::Estado(Estado::Conectado { .. })))
            .await;
        c
    }

    /// Espera um evento que satisfaça `f`, descartando os outros.
    async fn esperar(&mut self, mut f: impl FnMut(&Evento) -> bool) -> Evento {
        tokio::time::timeout(ESPERA, async {
            loop {
                let e = self.ev.recv().await.expect("rede parou");
                if f(&e) {
                    return e;
                }
            }
        })
        .await
        .expect("evento não chegou a tempo")
    }
}

#[tokio::test]
async fn login_aceito_e_recusado() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    assert_eq!(fs.conectados(), vec!["ana"]);
    // o login vai com a porta de escuta logo atrás, e a rede pede um pai na rede distribuída
    tokio::time::sleep(Duration::from_millis(200)).await;
    let r = fs.recebidas("ana");
    assert_eq!(r.first().map(String::as_str), Some("SetWaitPort"));
    assert!(r.iter().any(|m| m == "HaveNoParent"));
    a.rede.enviar(Comando::Desconectar);
    a.esperar(|e| matches!(e, Evento::Estado(Estado::Desconectado))).await;

    fs.conta("bia", "certa");
    let mut b = Cliente::novo();
    b.rede.enviar(Comando::Conectar(opcoes(&fs, "bia")));
    let e = b
        .esperar(|e| matches!(e, Evento::Estado(Estado::Recusado { .. })))
        .await;
    let Evento::Estado(Estado::Recusado { motivo }) = e else {
        unreachable!()
    };
    assert_eq!(motivo, "INVALIDPASS");
    // senha recusada não reconecta
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(fs.conectados().is_empty());
}

/// Pede ao servidor o WatchUser do próprio nome e diz se a conta existe.
async fn conta_existe(c: &mut Cliente, usuario: &str) -> bool {
    c.rede.enviar(Comando::Servidor(
        envio::WatchUser {
            usuario: usuario.into(),
        }
        .into(),
    ));
    let u = usuario.to_owned();
    let e = c
        .esperar(|e| matches!(e, Evento::Servidor(slsk_net::proto::servidor::recebe::Recebe::WatchUser(w)) if w.usuario == u))
        .await;
    let Evento::Servidor(slsk_net::proto::servidor::recebe::Recebe::WatchUser(w)) = e else {
        unreachable!()
    };
    w.dados.is_some()
}

async fn recusa(fs: &ServidorFalso, usuario: &str) -> String {
    let mut c = Cliente::novo();
    c.rede.enviar(Comando::Conectar(opcoes(fs, usuario)));
    let e = c
        .esperar(|e| matches!(e, Evento::Estado(Estado::Recusado { .. })))
        .await;
    let Evento::Estado(Estado::Recusado { motivo }) = e else {
        unreachable!()
    };
    motivo
}

#[tokio::test]
async fn conta_nova_nome_usado_nome_invalido() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    // nome livre: o primeiro login cria a conta, e o servidor confirma que ela existe
    let mut a = Cliente::entrar(&fs, "nova_conta").await;
    assert!(conta_existe(&mut a, "nova_conta").await);
    a.rede.enviar(Comando::Desconectar);
    a.esperar(|e| matches!(e, Evento::Estado(Estado::Desconectado))).await;
    // o mesmo nome com outra senha: já tem dono
    fs.conta("dono", "outra");
    assert_eq!(recusa(&fs, "dono").await, "INVALIDPASS");
    // nome inválido
    assert_eq!(recusa(&fs, &"x".repeat(31)).await, "INVALIDUSERNAME");
}

#[tokio::test]
async fn login_aceito_sem_conta_criada_aparece_no_watchuser() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    fs.sem_registro(true);
    let mut a = Cliente::entrar(&fs, "fantasma").await;
    assert!(!conta_existe(&mut a, "fantasma").await);
}

#[tokio::test]
async fn servidor_mudo_tenta_de_novo() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    fs.mudo(true);
    let mut c = Cliente::novo();
    c.rede.enviar(Comando::Conectar(Opcoes {
        espera_login: 1,
        ..opcoes(&fs, "ana")
    }));
    let e = c
        .esperar(|e| matches!(e, Evento::Estado(Estado::Esperando { .. })))
        .await;
    let Evento::Estado(Estado::Esperando { motivo, .. }) = e else {
        unreachable!()
    };
    assert_eq!(motivo, slsk_net::MotivoEspera::SemResposta);
    // o servidor volta a falar: a nova tentativa entra
    fs.mudo(false);
    c.esperar(|e| matches!(e, Evento::Estado(Estado::Conectado { .. })))
        .await;
}

#[tokio::test]
async fn queda_reconecta_e_outra_sessao_derruba() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    fs.derrubar("ana");
    let e = a
        .esperar(|e| matches!(e, Evento::Estado(Estado::Esperando { .. })))
        .await;
    assert!(matches!(e, Evento::Estado(Estado::Esperando { segundos: 1, .. })));
    a.esperar(|e| matches!(e, Evento::Estado(Estado::Conectado { .. })))
        .await;

    // a mesma conta em outro lugar: a sessão antiga recebe Relogged e não volta
    let _b = Cliente::entrar(&fs, "ana").await;
    a.esperar(|e| matches!(e, Evento::Estado(Estado::Substituido))).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(fs.conectados(), vec!["ana"]);
}

async fn mensagem_chega(fs: &ServidorFalso, a: &mut Cliente, b: &mut Cliente) {
    a.rede.par("bia", UserInfoRequest {});
    let e = b.esperar(|e| matches!(e, Evento::Par { .. })).await;
    let Evento::Par { usuario, msg, .. } = e else {
        unreachable!()
    };
    assert_eq!(usuario, "ana");
    assert_eq!(msg, Par::UserInfoRequest(UserInfoRequest {}));
    // a resposta volta pela mesma conexão, sem pedir endereço de novo
    let pedidos_antes = fs.recebidas("bia").iter().filter(|m| *m == "GetPeerAddress").count();
    b.rede.par("ana", UserInfoRequest {});
    a.esperar(|e| matches!(e, Evento::Par { usuario, .. } if usuario == "bia"))
        .await;
    let pedidos = fs.recebidas("bia").iter().filter(|m| *m == "GetPeerAddress").count();
    assert_eq!(pedidos, pedidos_antes);
}

#[tokio::test]
async fn conexao_direta() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    let mut b = Cliente::entrar(&fs, "bia").await;
    mensagem_chega(&fs, &mut a, &mut b).await;
}

#[tokio::test]
async fn conexao_indireta_quando_o_outro_esta_atras_de_firewall() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    let mut b = Cliente::entrar(&fs, "bia").await;
    // porta anunciada da bia está fechada: só a conexão indireta (bia → ana) funciona
    fs.porta_falsa("bia", 1);
    mensagem_chega(&fs, &mut a, &mut b).await;
    assert!(fs.recebidas("ana").iter().any(|m| m == "ConnectToPeer"));
}

#[tokio::test]
async fn sem_caminho_e_usuario_desconectado() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    let _b = Cliente::entrar(&fs, "bia").await;

    a.rede.par("ninguem", UserInfoRequest {});
    let e = a.esperar(|e| matches!(e, Evento::FalhaPar { .. })).await;
    let Evento::FalhaPar {
        usuario,
        mensagens,
        desconectado,
    } = e
    else {
        unreachable!()
    };
    assert_eq!((usuario.as_str(), desconectado, mensagens.len()), ("ninguem", true, 1));

    // os dois atrás de firewall: a bia não alcança a ana, avisa o servidor, e a ana desiste já
    fs.porta_falsa("ana", 1);
    fs.porta_falsa("bia", 1);
    let antes = std::time::Instant::now();
    a.rede.par("bia", UserInfoRequest {});
    let e = a.esperar(|e| matches!(e, Evento::FalhaPar { .. })).await;
    assert!(matches!(
        e,
        Evento::FalhaPar {
            desconectado: false,
            ..
        }
    ));
    assert!(
        antes.elapsed() < Duration::from_secs(10),
        "CantConnectToPeer não encurtou a espera"
    );
}

async fn transferir(fs: &ServidorFalso, firewall: bool) {
    let a = Cliente::entrar(fs, "ana").await;
    let mut b = Cliente::entrar(fs, "bia").await;
    if firewall {
        fs.porta_falsa("bia", 1);
    }
    let (tx, rx) = oneshot::channel();
    a.rede.enviar(Comando::AbrirArquivo {
        usuario: "bia".into(),
        token: 77,
        resposta: tx,
    });
    let e = b.esperar(|e| matches!(e, Evento::Arquivo(_))).await;
    let Evento::Arquivo(mut entrada) = e else {
        unreachable!()
    };
    assert_eq!((entrada.usuario.as_str(), entrada.token), ("ana", 77));
    entrada.conexao.write_all(&arquivo::file_offset(5)).await.unwrap();
    let mut saida = tokio::time::timeout(ESPERA, rx).await.unwrap().unwrap().unwrap();
    assert_eq!(saida.offset, 5);
    saida.conexao.write_all(b"musica").await.unwrap();
    saida.conexao.shutdown().await.unwrap();
    let mut v = Vec::new();
    entrada.conexao.read_to_end(&mut v).await.unwrap();
    assert_eq!(v, b"musica");
}

#[tokio::test]
async fn transferencia_direta() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    transferir(&fs, false).await;
}

#[tokio::test]
async fn transferencia_indireta() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    transferir(&fs, true).await;
}

#[tokio::test]
async fn arquivo_para_desconectado_falha() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let a = Cliente::entrar(&fs, "ana").await;
    let (tx, rx) = oneshot::channel();
    a.rede.enviar(Comando::AbrirArquivo {
        usuario: "ninguem".into(),
        token: 1,
        resposta: tx,
    });
    let r = tokio::time::timeout(ESPERA, rx).await.unwrap().unwrap();
    assert_eq!(r.unwrap_err(), "usuário desconectado");
}

#[tokio::test]
async fn rede_distribuida() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    let c = Cliente::entrar(&fs, "caio").await;
    // o servidor mediu a ana: 50 000 B/s ÷ razão 50 ÷ 100 = 10 filhos
    fs.velocidade("ana", 50_000);
    a.esperar(|e| matches!(e, Evento::Distribuida(i) if i.max_filhos == 10))
        .await;

    // sem pai, a ana é raiz de galho: recebe a busca embutida do servidor
    c.rede.servidor(envio::FileSearch {
        token: 9,
        termo: "jazz".into(),
    });
    a.esperar(|e| matches!(e, Evento::Distribuida(i) if i.servidor_e_pai))
        .await;
    let e = a.esperar(|e| matches!(e, Evento::Busca { .. })).await;
    assert!(matches!(e, Evento::Busca { ref usuario, token: 9, ref termo } if usuario == "caio" && termo == "jazz"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(fs.recebidas("ana").iter().any(|m| m == "AcceptChildren"));

    // o davi entra, recebe a ana como candidata, conecta e a adota ao receber a próxima busca
    let mut d = Cliente::entrar(&fs, "davi").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    c.rede.servidor(envio::FileSearch {
        token: 10,
        termo: "blues".into(),
    });
    let e = d
        .esperar(|e| matches!(e, Evento::Distribuida(i) if i.pai.as_deref() == Some("ana")))
        .await;
    let Evento::Distribuida(info) = e else { unreachable!() };
    assert_eq!((info.nivel, info.raiz.as_str()), (1, "ana"));
    a.esperar(|e| matches!(e, Evento::Distribuida(i) if i.filhos == 1))
        .await;

    // agora a busca desce pela ana até o davi
    c.rede.servidor(envio::FileSearch {
        token: 11,
        termo: "soul".into(),
    });
    d.esperar(|e| matches!(e, Evento::Busca { token: 11, .. })).await;
}

/// Abre conexões e cala: passando do teto por IP, as novas fecham na hora; quando elas saem, o lugar volta.
#[tokio::test]
async fn conexoes_caladas_nao_tomam_a_porta() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::novo();
    a.rede.enviar(Comando::Conectar(opcoes(&fs, "ana")));
    let e = a
        .esperar(|e| matches!(e, Evento::Estado(Estado::Conectado { .. })))
        .await;
    let Evento::Estado(Estado::Conectado { porta, .. }) = e else {
        unreachable!()
    };
    let mut caladas = Vec::new();
    for _ in 0..80 {
        caladas.push(tokio::net::TcpStream::connect(("127.0.0.1", porta)).await.unwrap());
    }
    let mut fechadas = 0;
    for s in &mut caladas {
        let mut b = [0u8; 1];
        if let Ok(r) = tokio::time::timeout(Duration::from_millis(20), s.read(&mut b)).await {
            assert!(!matches!(r, Ok(n) if n > 0));
            fechadas += 1;
        }
    }
    assert_eq!(fechadas, 16, "80 de um IP só, com teto de 64");
    drop(caladas);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut b = Cliente::entrar(&fs, "bia").await;
    mensagem_chega(&fs, &mut a, &mut b).await;
}

/// Uma lista de compartilhados que ninguém pediu não vira evento; a pedida, sim.
#[tokio::test]
async fn lista_so_a_pedida() {
    use slsk_net::proto::pares::{SharedFileListRequest, SharedFileListResponse};
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::entrar(&fs, "ana").await;
    let mut b = Cliente::entrar(&fs, "bia").await;
    b.rede.par("ana", SharedFileListResponse::default());
    b.rede.par("ana", UserInfoRequest {});
    let e = a.esperar(|e| matches!(e, Evento::Par { .. })).await;
    assert!(
        matches!(
            e,
            Evento::Par {
                msg: Par::UserInfoRequest(_),
                ..
            }
        ),
        "a lista não pedida foi ignorada: {e:?}"
    );
    a.rede.par("bia", SharedFileListRequest {});
    b.esperar(|e| {
        matches!(
            e,
            Evento::Par {
                msg: Par::SharedFileListRequest(_),
                ..
            }
        )
    })
    .await;
    b.rede.par("ana", SharedFileListResponse::default());
    a.esperar(|e| {
        matches!(
            e,
            Evento::Par {
                msg: Par::SharedFileListResponse(_),
                ..
            }
        )
    })
    .await;
}

#[tokio::test]
async fn lixo_na_porta_de_escuta_nao_derruba_nada() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let mut a = Cliente::novo();
    a.rede.enviar(Comando::Conectar(opcoes(&fs, "ana")));
    let e = a
        .esperar(|e| matches!(e, Evento::Estado(Estado::Conectado { .. })))
        .await;
    let Evento::Estado(Estado::Conectado { porta, .. }) = e else {
        unreachable!()
    };
    for lixo in [
        &[0xffu8, 0xff, 0xff, 0xff, 1][..],
        &[5, 0, 0, 0, 9, 1, 2, 3, 4],
        &[0, 0, 0, 0],
    ] {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", porta)).await.unwrap();
        s.write_all(lixo).await.unwrap();
        drop(s);
    }
    // PeerInit com nome inválido também é ignorado
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", porta)).await.unwrap();
    let init = slsk_net::proto::pares::abertura::Abertura::from(slsk_net::proto::pares::abertura::PeerInit::novo(
        "server", "P",
    ));
    s.write_all(&init.quadro()).await.unwrap();
    let mut b = Cliente::entrar(&fs, "bia").await;
    mensagem_chega(&fs, &mut a, &mut b).await;
}

/// Prazos curtos: 2 s sem nada chegar ou 2 s para saírem 16 KiB.
const PRAZO: Duration = Duration::from_secs(2);

/// `ana` com os prazos curtos e a porta de escuta dela.
async fn ana_apressada(fs: &ServidorFalso) -> (Cliente, u16) {
    let mut a = Cliente::novo();
    a.rede.enviar(Comando::Conectar(Opcoes {
        ociosa: PRAZO,
        envio_parado: PRAZO,
        ..opcoes(fs, "ana")
    }));
    let e = a
        .esperar(|e| matches!(e, Evento::Estado(Estado::Conectado { .. })))
        .await;
    let Evento::Estado(Estado::Conectado { porta, .. }) = e else {
        unreachable!()
    };
    (a, porta)
}

/// `bia` à mão: uma conexão P com a ana, já reconhecida. O buffer de recepção pequeno deixa a lentidão chegar nela.
async fn bia_na_mao(a: &mut Cliente, porta: u16) -> tokio::net::TcpStream {
    use slsk_net::proto::pares::abertura::{Abertura, PeerInit};
    let s = tokio::net::TcpSocket::new_v4().unwrap();
    s.set_recv_buffer_size(16 * 1024).unwrap();
    let mut s = s.connect(([127, 0, 0, 1], porta).into()).await.unwrap();
    s.write_all(&Abertura::from(PeerInit::novo("bia", "P")).quadro())
        .await
        .unwrap();
    s.write_all(&Par::from(UserInfoRequest {}).quadro()).await.unwrap();
    a.esperar(|e| matches!(e, Evento::Par { .. })).await;
    s
}

/// Uma lista que ocupa pelo menos `min` bytes no fio (os nomes sorteados não comprimem bem).
fn lista(min: usize) -> slsk_net::proto::pares::SharedFileListResponse {
    use slsk_net::proto::pares::SharedFileListResponse;
    use slsk_net::proto::tipos::Pasta;
    let mut r = SharedFileListResponse::default();
    while r.pastas.len() * 100 < min {
        let caminho = (0..200).map(|_| fastrand::alphanumeric()).collect::<String>();
        r.pastas.push(Pasta {
            caminho,
            arquivos: Vec::new(),
        });
    }
    assert!(Par::from(r.clone()).quadro().len() >= min);
    r
}

/// Lê até o fim e diz quanto demorou para a conexão fechar.
async fn ate_fechar(s: &mut tokio::net::TcpStream) -> Duration {
    let t = std::time::Instant::now();
    let mut b = [0u8; 4096];
    tokio::time::timeout(ESPERA, async {
        while matches!(s.read(&mut b).await, Ok(n) if n > 0) {}
    })
    .await
    .expect("a conexão devia ter fechado");
    t.elapsed()
}

#[tokio::test]
async fn lista_lenta_chega_inteira() {
    use slsk_net::proto::pares::SharedFileListRequest;
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (mut a, porta) = ana_apressada(&fs).await;
    let mut s = bia_na_mao(&mut a, porta).await;
    a.rede.par("bia", SharedFileListRequest {});
    let l = lista(240 * 1024);
    let q = Par::from(l.clone()).quadro();
    let t = std::time::Instant::now();
    // três vezes o prazo, sem nenhuma pausa perto dele
    for p in q.chunks(q.len() / 20 + 1) {
        s.write_all(p).await.expect("fechada no meio da lista");
        tokio::time::sleep(PRAZO * 3 / 20).await;
    }
    assert!(t.elapsed() > PRAZO * 2);
    let e = a.esperar(|e| matches!(e, Evento::Par { .. })).await;
    assert!(matches!(e, Evento::Par { msg: Par::SharedFileListResponse(r), .. } if r.pastas.len() == l.pastas.len()));
}

/// O par lê a nossa lista devagar e, no meio, pede outra coisa pela mesma conexão.
#[tokio::test]
async fn lista_lenta_sai_inteira_e_a_conexao_segue_ouvindo() {
    // por que a conexão fechou, se o teste falhar
    let _registro = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_test_writer()
            .finish(),
    );
    // antes de abrir a conexão: montar a lista prende a única thread do teste (1 s num PC bom, mais de `PRAZO` no
    // CI), e a rede, que roda nela, acharia a conexão parada antes de receber o envio
    let l = lista(3 << 20);
    let q = Par::from(l.clone()).quadro();
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (mut a, porta) = ana_apressada(&fs).await;
    let mut s = bia_na_mao(&mut a, porta).await;
    let t = std::time::Instant::now();
    a.rede.par("bia", l);
    let mut lido = vec![0u8; q.len()];
    let pedaco = q.len() / 30 + 1;
    let mut n = 0;
    for (i, p) in lido.chunks_mut(pedaco).enumerate() {
        let mut do_pedaco = 0;
        while do_pedaco < p.len() {
            match s.read(&mut p[do_pedaco..]).await {
                Ok(b) if b > 0 => do_pedaco += b,
                fim => panic!(
                    "cortada no pedaço {i} de 30, com {} de {} bytes, {:?} depois do envio: {fim:?}",
                    n + do_pedaco,
                    q.len(),
                    t.elapsed()
                ),
            }
        }
        n += p.len();
        if i == 25 {
            s.write_all(&Par::from(UserInfoRequest {}).quadro()).await.unwrap();
        }
        tokio::time::sleep(PRAZO * 3 / 30).await;
    }
    assert_eq!(n, q.len());
    assert!(lido == q, "a lista chegou diferente");
    a.esperar(|e| matches!(e, Evento::Par { .. })).await;
}

#[tokio::test]
async fn conexao_parada_fecha() {
    use slsk_net::proto::pares::SharedFileListRequest;
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (mut a, porta) = ana_apressada(&fs).await;
    // sem nada
    let mut s = bia_na_mao(&mut a, porta).await;
    let t = ate_fechar(&mut s).await;
    assert!(t < PRAZO * 3, "{t:?}");
    // no meio de uma lista pedida
    let mut s = bia_na_mao(&mut a, porta).await;
    a.rede.par("bia", SharedFileListRequest {});
    let q = Par::from(lista(200 * 1024)).quadro();
    s.write_all(&q[..100 * 1024]).await.unwrap();
    let t = ate_fechar(&mut s).await;
    assert!(t < PRAZO * 3, "{t:?}");
}

#[tokio::test]
async fn gotejo_fecha() {
    use slsk_net::proto::pares::SharedFileListRequest;
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (mut a, porta) = ana_apressada(&fs).await;
    let s = bia_na_mao(&mut a, porta).await;
    a.rede.par("bia", SharedFileListRequest {});
    let q = Par::from(lista(200 * 1024)).quadro();
    let (mut le, mut escreve) = s.into_split();
    let gota = tokio::spawn(async move {
        for b in q {
            if escreve.write_all(&[b]).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    let t = std::time::Instant::now();
    let mut b = [0u8; 1024];
    tokio::time::timeout(ESPERA, async {
        while matches!(le.read(&mut b).await, Ok(n) if n > 0) {}
    })
    .await
    .expect("o gotejo segurou a conexão");
    assert!(t.elapsed() < PRAZO * 3, "{:?}", t.elapsed());
    gota.abort();
}

/// Quem pede a nossa lista e não lê não segura a conexão nem a memória dela.
#[tokio::test]
async fn quem_nao_le_a_lista_perde_a_conexao() {
    // bem mais do que cabe nos buffers dos dois lados (256 KiB no envio, 16 KiB na recepção); montada antes de
    // abrir a conexão, que senão pararia enquanto isso
    let l = lista(1 << 20);
    let total = Par::from(l.clone()).quadro().len();
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (mut a, porta) = ana_apressada(&fs).await;
    let mut s = bia_na_mao(&mut a, porta).await;
    a.rede.par("bia", l);
    // sem ler nada, até a conexão cair: uma pausa fixa não serve, porque com a máquina cheia o envio começa tarde.
    // Os pedidos também mostram que falar não segura a conexão de quem não lê
    let pedido = Par::from(UserInfoRequest {}).quadro();
    tokio::time::timeout(ESPERA * 4, async {
        while s.write_all(&pedido).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("quem não lê segurou a conexão");
    let mut lido = 0;
    let mut b = vec![0u8; 64 * 1024];
    let r = tokio::time::timeout(ESPERA, async {
        loop {
            match s.read(&mut b).await {
                Ok(0) | Err(_) => return,
                Ok(n) => lido += n,
            }
        }
    })
    .await;
    assert!(r.is_ok(), "a conexão devia ter fechado");
    assert!(lido < total, "sobrou lista para ler: {lido} de {total}");
}
