//! Buscas de ponta a ponta contra o servidor falso: global (pela rede distribuída), em sala, em
//! usuário, resultados conferidos pelo termo, ignorados, limite, wishlist e sem conexão.

mod comum;

use comum::*;
use slsk_client::busca::Modo;
use slsk_client::{Evento, Pedido};
use slsk_net::falso::ServidorFalso;
use slsk_net::proto::pares::FileSearchResponse;
use slsk_net::proto::servidor::envio;
use slsk_net::proto::tipos::Arquivo;

fn arquivo(caminho: &str, kbps: u32) -> Arquivo {
    Arquivo {
        caminho: caminho.into(),
        tamanho: 10_000_000,
        extensao: String::new(),
        atributos: vec![(0, kbps), (1, 250)],
    }
}

/// O par cru responde à primeira busca que chegar com três arquivos (um não confere com o termo).
async fn responder(b: &mut Cru) -> (String, u32, String) {
    let e = b.esperar(|e| matches!(e, slsk_net::Evento::Busca { .. })).await;
    let slsk_net::Evento::Busca { usuario, token, termo } = e else {
        unreachable!()
    };
    let r = FileSearchResponse {
        usuario: "bia".into(),
        token,
        arquivos: vec![
            arquivo("Jazz\\Miles Davis\\Kind of Blue\\01 So What.mp3", 320),
            arquivo("Jazz\\Coltrane\\01 Naima.mp3", 256),
        ],
        vaga_livre: true,
        velocidade: 123_456,
        fila: 2,
        privados: vec![arquivo("Privado\\Miles Davis\\Live.flac", 0)],
    };
    b.rede.par(&usuario, r);
    (usuario, token, termo)
}

#[tokio::test]
async fn busca_global_chega_pela_rede_distribuida() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (a, _p) = cliente(&fs, "ana").await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let token = a.buscar("Miles Davis", Modo::Global);
    // entra no histórico (a interface grava a configuração nova)
    let e = esperar(&a, |e| matches!(e, Evento::Config(_))).await;
    let Evento::Config(c) = e else { unreachable!() };
    assert_eq!(c.busca.historico.first().map(String::as_str), Some("Miles Davis"));
    let e = esperar(&a, |e| matches!(e, Evento::BuscaIniciada { .. })).await;
    assert!(matches!(e, Evento::BuscaIniciada { token: t, .. } if t == token));
    let (quem, t, termo) = responder(&mut b).await;
    assert_eq!((quem.as_str(), t, termo.as_str()), ("ana", token, "Miles Davis"));
    let e = esperar(&a, |e| matches!(e, Evento::Resultados { .. })).await;
    let Evento::Resultados {
        token: t,
        usuario,
        resultados,
    } = e
    else {
        unreachable!()
    };
    assert_eq!((t, usuario.as_str()), (token, "bia"));
    // o Coltrane não tem as palavras da busca e fica de fora; o privado vem marcado
    assert_eq!(resultados.len(), 2);
    assert_eq!(resultados[0].nome(), "01 So What.mp3");
    assert_eq!(
        (resultados[0].kbps, resultados[0].fila, resultados[0].velocidade),
        (320, 2, 123_456)
    );
    assert!(!resultados[0].privado && resultados[1].privado);
    // sem bitrate, estimado pelo tamanho e duração: 10 MB × 8 ÷ 250 s = 320 kbps
    assert_eq!(resultados[1].kbps, 320);
}

#[tokio::test]
async fn busca_em_usuario_e_em_sala() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (a, _p) = cliente(&fs, "ana").await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let token = a.buscar("miles", Modo::Usuario("bia".into()));
    let (_, t, _) = responder(&mut b).await;
    assert_eq!(t, token);
    esperar(&a, |e| matches!(e, Evento::Resultados { token: t, .. } if *t == token)).await;
    assert!(fs.recebidas("ana").iter().any(|m| m == "UserSearch"));

    b.rede.servidor(envio::JoinRoom {
        sala: "jazz".into(),
        tipo: 0,
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let token = a.buscar("miles", Modo::Sala("jazz".into()));
    let (_, t, _) = responder(&mut b).await;
    assert_eq!(t, token);
    esperar(&a, |e| matches!(e, Evento::Resultados { token: t, .. } if *t == token)).await;
}

#[tokio::test]
async fn ignorados_e_buscas_fechadas_nao_recebem() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = config(&fs, "ana", &pasta);
    cfg.ignorados.push("bia".into());
    let a = cliente_com(cfg, &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let mut c = Cru::entrar(&fs, "caio").await;
    let token = a.buscar("miles", Modo::Global);
    responder(&mut b).await;
    let e = c.esperar(|e| matches!(e, slsk_net::Evento::Busca { .. })).await;
    let slsk_net::Evento::Busca { usuario, token: t, .. } = e else {
        unreachable!()
    };
    let r = FileSearchResponse {
        usuario: "caio".into(),
        token: t,
        arquivos: vec![arquivo("Miles\\a.mp3", 128)],
        ..FileSearchResponse::default()
    };
    c.rede.par(&usuario, r.clone());
    let e = esperar(&a, |e| matches!(e, Evento::Resultados { .. })).await;
    // só o caio aparece: a bia está ignorada
    assert!(matches!(e, Evento::Resultados { ref usuario, .. } if usuario == "caio"));

    a.pedir(Pedido::PararBusca { token });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    c.rede.par("ana", r);
    let rx = a.eventos();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    while let Ok(e) = rx.try_recv() {
        assert!(
            !matches!(e, Evento::Resultados { .. }),
            "busca fechada recebeu resultado"
        );
    }
}

#[tokio::test]
async fn wishlist_no_intervalo_do_servidor() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    fs.intervalo_wishlist(1);
    let (a, _p) = cliente(&fs, "ana").await;
    let mut b = Cru::entrar(&fs, "bia").await;
    a.pedir(Pedido::AdicionarDesejo {
        termo: "Miles Davis".into(),
    });
    let e = esperar(&a, |e| matches!(e, Evento::DesejoBuscado { .. })).await;
    let Evento::DesejoBuscado { termo, token } = e else {
        unreachable!()
    };
    assert_eq!(termo, "Miles Davis");
    let (_, t, _) = responder(&mut b).await;
    assert_eq!(t, token);
    let e = esperar(&a, |e| matches!(e, Evento::DesejoEncontrado { .. })).await;
    assert!(matches!(e, Evento::DesejoEncontrado { quantos: 2, .. }));
    assert!(fs.recebidas("ana").iter().any(|m| m == "WishlistSearch"));
}

#[tokio::test]
async fn busca_sem_conexao_falha_com_motivo() {
    let pasta = pasta_temp("off");
    let c = slsk_client::Cliente::iniciar(slsk_client::ConfigSoulseek::default(), pasta).unwrap();
    let token = c.buscar("qualquer", Modo::Global);
    let e = esperar(&c, |e| matches!(e, Evento::BuscaFalhou { .. })).await;
    assert!(matches!(e, Evento::BuscaFalhou { token: t, .. } if t == token));
    let token = c.buscar("   ", Modo::Global);
    let e = esperar(&c, |e| matches!(e, Evento::BuscaFalhou { .. })).await;
    assert!(matches!(e, Evento::BuscaFalhou { token: t, ref motivo } if t == token && motivo == "busca vazia"));
}

#[tokio::test]
async fn busca_da_esteira_nao_entra_no_historico_e_vem_marcada() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (a, _p) = cliente(&fs, "ana").await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let token = a.novo_token();
    a.pedir(Pedido::Buscar {
        token,
        termo: "Miles Davis".into(),
        modo: Modo::Global,
        auto: true,
    });
    let e = esperar(&a, |e| matches!(e, Evento::BuscaIniciada { .. } | Evento::Config(_))).await;
    assert!(
        matches!(e, Evento::BuscaIniciada { token: t, auto: true, .. } if t == token),
        "nada de histórico novo: {e:?}"
    );
    // a busca anda normalmente
    let (_, t, _) = responder(&mut b).await;
    assert_eq!(t, token);
    esperar(&a, |e| matches!(e, Evento::Resultados { .. })).await;
}

#[tokio::test]
async fn busca_automatica_vai_pela_wishlist_do_servidor_uma_por_intervalo() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (a, _p) = cliente(&fs, "ana").await;
    let mut b = Cru::entrar(&fs, "bia").await;
    // o servidor manda o intervalo no login (12 min, como o de verdade)
    if a.vez().intervalo_s == 0 {
        esperar(&a, |e| matches!(e, Evento::IntervaloDesejos(_))).await;
    }
    assert_eq!(a.vez().intervalo_s, 720);
    let token = a.novo_token();
    a.buscar_automatica(token, "Miles Davis").unwrap();
    let (_, t, _) = responder(&mut b).await;
    assert_eq!(t, token);
    esperar(&a, |e| matches!(e, Evento::Resultados { .. })).await;
    let enviadas = fs.recebidas("ana");
    assert!(enviadas.iter().any(|m| m == "WishlistSearch"));
    assert!(
        !enviadas.iter().any(|m| m == "FileSearch"),
        "nada pelo canal das buscas comuns"
    );
    // a próxima só daqui a 12 minutos; a da pessoa sai na hora
    let e = a.buscar_automatica(a.novo_token(), "Coltrane").unwrap_err();
    assert!(e.contains("próxima busca automática"), "{e}");
    a.buscar("Coltrane", Modo::Global);
    esperar(&a, |e| matches!(e, Evento::BuscaIniciada { auto: false, .. })).await;
}

#[tokio::test]
async fn quem_esta_com_a_porta_fechada_recebe_resultados_pela_conexao_indireta() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (a, _p) = cliente(&fs, "ana").await;
    // o servidor anuncia uma porta onde ninguém escuta: os pares só chegam pedindo ao servidor
    fs.porta_falsa("ana", 1);
    let mut b = Cru::entrar(&fs, "bia").await;
    let token = a.buscar("Miles Davis", Modo::Global);
    let (_, t, _) = responder(&mut b).await;
    assert_eq!(t, token);
    let e = esperar(&a, |e| matches!(e, Evento::Resultados { .. })).await;
    assert!(matches!(e, Evento::Resultados { token: t, .. } if t == token));
}
