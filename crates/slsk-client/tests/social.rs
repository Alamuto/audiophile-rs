//! O lado social de ponta a ponta, com dois clientes daqui no servidor falso: salas (entrar, falar,
//! menção, ticker, lista, sair, voltar no próximo login), privadas (confirmação, histórico em
//! arquivo, ignorados, guardadas enquanto fora, resposta automática), amigos e interesses.

mod comum;

use comum::*;
use slsk_client::conversa::Conversa;
use slsk_client::{Evento, Pedido, PedidoSocial as S};
use slsk_net::falso::ServidorFalso;

fn social(c: &slsk_client::Cliente, p: S) {
    c.pedir(Pedido::Social(p));
}

#[tokio::test]
async fn salas_entrar_falar_ticker_listar_e_sair() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (ana, pasta_ana) = cliente(&fs, "ana").await;
    let (bia, _p) = cliente(&fs, "bia").await;

    social(
        &ana,
        S::EntrarSala {
            sala: "jazz".into(),
            privada: false,
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::SalaEntrou { .. })).await;
    let Evento::SalaEntrou {
        sala,
        usuarios,
        privada,
    } = e
    else {
        unreachable!()
    };
    assert_eq!(sala, "jazz");
    assert_eq!(usuarios.iter().map(|u| u.nome.as_str()).collect::<Vec<_>>(), ["ana"]);
    assert!(privada.is_none());
    // a sala entra na lista das que voltam no próximo login
    let e = esperar(
        &ana,
        |e| matches!(e, Evento::Config(c) if !c.salas_ao_entrar.is_empty()),
    )
    .await;
    let Evento::Config(c) = e else { unreachable!() };
    assert_eq!(c.salas_ao_entrar, ["jazz"]);

    social(
        &bia,
        S::EntrarSala {
            sala: "jazz".into(),
            privada: false,
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::SalaEntrada { .. })).await;
    assert!(matches!(e, Evento::SalaEntrada { sala, membro } if sala == "jazz" && membro.nome == "bia"));

    social(
        &bia,
        S::FalarSala {
            sala: "jazz".into(),
            texto: "oi Ana, tem Coltrane?".into(),
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::SalaMensagem { .. })).await;
    let Evento::SalaMensagem {
        sala,
        usuario,
        texto,
        mencao,
        ..
    } = e
    else {
        unreachable!()
    };
    assert_eq!(
        (sala.as_str(), usuario.as_str(), texto.as_str(), mencao),
        ("jazz", "bia", "oi Ana, tem Coltrane?", true)
    );
    // a nossa volta do servidor e não conta como menção
    social(
        &ana,
        S::FalarSala {
            sala: "jazz".into(),
            texto: "/me procura".into(),
        },
    );
    let e = esperar(
        &ana,
        |e| matches!(e, Evento::SalaMensagem { usuario, .. } if usuario == "ana"),
    )
    .await;
    assert!(matches!(e, Evento::SalaMensagem { mencao: false, .. }));
    // vazia não vai
    social(
        &ana,
        S::FalarSala {
            sala: "jazz".into(),
            texto: "   ".into(),
        },
    );

    social(
        &bia,
        S::Ticker {
            sala: "jazz".into(),
            texto: "ouvindo Kind of Blue".into(),
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::SalaTicker { .. })).await;
    assert!(
        matches!(e, Evento::SalaTicker { usuario, texto: Some(t), .. } if usuario == "bia" && t == "ouvindo Kind of Blue")
    );

    social(&ana, S::ListarSalas);
    let e = esperar(
        &ana,
        |e| matches!(e, Evento::Salas { publicas, .. } if !publicas.is_empty()),
    )
    .await;
    let Evento::Salas { publicas, .. } = e else {
        unreachable!()
    };
    assert_eq!(publicas, [("jazz".to_owned(), 2)]);

    social(&bia, S::SairSala { sala: "jazz".into() });
    let e = esperar(&ana, |e| matches!(e, Evento::SalaSaida { .. })).await;
    assert!(matches!(e, Evento::SalaSaida { usuario, .. } if usuario == "bia"));

    // histórico em arquivo: as três falas, a ação com asterisco
    let arq = Conversa::Sala("jazz".into()).arquivo(&pasta_ana);
    let linhas = slsk_client::conversa::ler(&arq, 10);
    assert_eq!(linhas.len(), 2, "{linhas:?}");
    assert_eq!((linhas[0].autor.as_str(), linhas[0].acao), ("bia", false));
    assert_eq!(
        (linhas[1].autor.as_str(), linhas[1].texto.as_str(), linhas[1].acao),
        ("ana", "procura", true)
    );

    social(&ana, S::SairSala { sala: "jazz".into() });
    // a configuração muda na hora do pedido; a saída vem do servidor depois
    let e = esperar(&ana, |e| matches!(e, Evento::Config(_))).await;
    assert!(matches!(e, Evento::Config(c) if c.salas_ao_entrar.is_empty()));
    esperar(&ana, |e| matches!(e, Evento::SalaSaiu { sala } if sala == "jazz")).await;
}

#[tokio::test]
async fn sala_volta_no_login_com_historico_e_privada_de_outro_recusa() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = config(&fs, "ana", &pasta);
    cfg.salas_ao_entrar = vec!["rock".into()];
    // histórico de antes
    slsk_client::conversa::gravar(
        &Conversa::Sala("rock".into()).arquivo(&pasta),
        1_700_000_000,
        "caio",
        "de ontem",
    )
    .unwrap();
    let ana = cliente_com(cfg, &pasta).await;
    let e = esperar(&ana, |e| matches!(e, Evento::Historico { .. })).await;
    let Evento::Historico { conversa, linhas } = e else {
        unreachable!()
    };
    assert_eq!(conversa, Conversa::Sala("rock".into()));
    assert_eq!(linhas.len(), 1);
    assert_eq!(linhas[0].texto, "de ontem");
    esperar(&ana, |e| matches!(e, Evento::SalaEntrou { sala, .. } if sala == "rock")).await;

    // sala privada: o dono vem junto; outra pessoa não entra
    let (bia, _p) = cliente(&fs, "bia").await;
    social(
        &bia,
        S::EntrarSala {
            sala: "clube".into(),
            privada: true,
        },
    );
    let e = esperar(&bia, |e| matches!(e, Evento::SalaEntrou { .. })).await;
    assert!(matches!(e, Evento::SalaEntrou { privada: Some((dono, _)), .. } if dono == "bia"));
    social(
        &ana,
        S::EntrarSala {
            sala: "clube".into(),
            privada: false,
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::SalaRecusada { .. })).await;
    assert!(matches!(e, Evento::SalaRecusada { sala } if sala == "clube"));
}

#[tokio::test]
async fn privadas_confirmadas_guardadas_e_ignoradas() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (ana, pasta_ana) = cliente(&fs, "ana").await;
    let (bia, pasta_bia) = cliente(&fs, "bia").await;

    social(
        &ana,
        S::MandarPrivada {
            usuario: "bia".into(),
            texto: "oi, bia".into(),
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::Privada { .. })).await;
    assert!(matches!(e, Evento::Privada { nossa: true, ref usuario, .. } if usuario == "bia"));
    let e = esperar(&bia, |e| matches!(e, Evento::Privada { .. })).await;
    let Evento::Privada {
        usuario,
        texto,
        nossa,
        nova,
        mencao,
        ..
    } = e
    else {
        unreachable!()
    };
    assert_eq!(
        (usuario.as_str(), texto.as_str(), nossa, nova, mencao),
        ("ana", "oi, bia", false, true, true)
    );
    // a conversa fica aberta (volta ao reiniciar) e foi confirmada ao servidor
    let e = esperar(
        &bia,
        |e| matches!(e, Evento::Config(c) if !c.conversas.abertas.is_empty()),
    )
    .await;
    assert!(matches!(e, Evento::Config(c) if c.conversas.abertas == ["ana"]));
    // a confirmação vai ao servidor em paralelo ao evento: espera ela chegar
    let t = std::time::Instant::now();
    while !fs.recebidas("bia").iter().any(|m| m == "MessageAcked") {
        assert!(
            t.elapsed() < std::time::Duration::from_secs(10),
            "MessageAcked não chegou ao servidor"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // nos dois históricos
    let l = slsk_client::conversa::ler(&Conversa::Privada("bia".into()).arquivo(&pasta_ana), 5);
    assert_eq!((l.len(), l[0].autor.as_str()), (1, "ana"));
    let l = slsk_client::conversa::ler(&Conversa::Privada("ana".into()).arquivo(&pasta_bia), 5);
    assert_eq!((l.len(), l[0].texto.as_str()), (1, "oi, bia"));

    // ignorada some (mas é confirmada); a próxima de outra pessoa chega
    bia.pedir(Pedido::Ignorar { usuario: "ana".into() });
    // o pedido e a mensagem chegam por filas diferentes: só vale para o que vier depois de ele ser atendido
    esperar(&bia, |e| matches!(e, Evento::Config(c) if c.ignorados == ["ana"])).await;
    social(
        &ana,
        S::MandarPrivada {
            usuario: "bia".into(),
            texto: "ignorada".into(),
        },
    );
    let (caio, _p) = cliente(&fs, "caio").await;
    social(
        &caio,
        S::MandarPrivada {
            usuario: "bia".into(),
            texto: "do caio".into(),
        },
    );
    let e = esperar(&bia, |e| matches!(e, Evento::Privada { nossa: false, .. })).await;
    assert!(matches!(e, Evento::Privada { usuario, .. } if usuario == "caio"));

    // para quem está fora: chega no login, marcada como antiga
    social(
        &ana,
        S::MandarPrivada {
            usuario: "davi".into(),
            texto: "quando voltar".into(),
        },
    );
    esperar(
        &ana,
        |e| matches!(e, Evento::Privada { usuario, .. } if usuario == "davi"),
    )
    .await;
    // o eco acima é local: uma ida e volta pelo servidor garante que ele já guardou a mensagem antes de davi entrar
    social(&ana, S::ListarSalas);
    esperar(&ana, |e| matches!(e, Evento::Salas { .. })).await;
    let pasta_davi = pasta_temp("davi");
    let davi = slsk_client::Cliente::iniciar(config(&fs, "davi", &pasta_davi), pasta_davi.clone()).unwrap();
    davi.pedir(Pedido::Conectar { senha: "senha".into() });
    let e = esperar(&davi, |e| matches!(e, Evento::Privada { .. })).await;
    assert!(matches!(e, Evento::Privada { nova: false, ref texto, .. } if texto == "quando voltar"));
}

#[tokio::test]
async fn resposta_automatica_uma_vez_enquanto_ausente() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (ana, _p) = cliente(&fs, "ana").await;
    let pasta = pasta_temp("bia");
    let mut cfg = config(&fs, "bia", &pasta);
    cfg.ausente = true;
    cfg.resposta_automatica = "volto já".into();
    let bia = cliente_com(cfg, &pasta).await;
    for t in ["um", "dois"] {
        social(
            &ana,
            S::MandarPrivada {
                usuario: "bia".into(),
                texto: t.into(),
            },
        );
    }
    let e = esperar(&ana, |e| matches!(e, Evento::Privada { nossa: false, .. })).await;
    assert!(matches!(e, Evento::Privada { ref texto, .. } if texto == "volto já"));
    // um terceiro recado: nada de segunda resposta (uma segunda chegaria antes da marca da bia)
    social(
        &ana,
        S::MandarPrivada {
            usuario: "bia".into(),
            texto: "três".into(),
        },
    );
    esperar(&bia, |e| matches!(e, Evento::Privada { texto, .. } if texto == "três")).await;
    social(
        &bia,
        S::MandarPrivada {
            usuario: "ana".into(),
            texto: "marca".into(),
        },
    );
    let e = esperar(&ana, |e| matches!(e, Evento::Privada { nossa: false, .. })).await;
    assert!(
        matches!(e, Evento::Privada { ref texto, .. } if texto == "marca"),
        "{e:?}"
    );
}

#[tokio::test]
async fn amigos_vigiados_e_visto_por_ultimo() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (ana, _p) = cliente(&fs, "ana").await;
    let (bia, _pb) = cliente(&fs, "bia").await;
    social(&ana, S::AdicionarAmigo { usuario: "bia".into() });
    let e = esperar(&ana, |e| matches!(e, Evento::Config(c) if !c.amigos.is_empty())).await;
    assert!(matches!(e, Evento::Config(c) if c.amigos[0].nome == "bia"));
    esperar(
        &ana,
        |e| matches!(e, Evento::Status { usuario, status: 2, .. } if usuario == "bia"),
    )
    .await;
    // repetido não entra duas vezes
    social(&ana, S::AdicionarAmigo { usuario: "bia".into() });
    let nota = slsk_client::config::Amigo {
        nome: "bia".into(),
        nota: "baixista".into(),
        ..Default::default()
    };
    social(&ana, S::MudarAmigo(nota));
    let e = esperar(
        &ana,
        |e| matches!(e, Evento::Config(c) if c.amigos.iter().any(|a| a.nota == "baixista")),
    )
    .await;
    assert!(matches!(e, Evento::Config(c) if c.amigos.len() == 1));
    // saiu: status e "visto" guardado
    drop(bia);
    esperar(
        &ana,
        |e| matches!(e, Evento::Status { usuario, status: 0, .. } if usuario == "bia"),
    )
    .await;
    let e = esperar(
        &ana,
        |e| matches!(e, Evento::Config(c) if c.amigos.first().is_some_and(|a| a.visto > 0)),
    )
    .await;
    assert!(matches!(e, Evento::Config(c) if c.amigos[0].nota == "baixista"));
    social(&ana, S::RemoverAmigo { usuario: "bia".into() });
    esperar(&ana, |e| matches!(e, Evento::Config(c) if c.amigos.is_empty())).await;
}

#[tokio::test]
async fn interesses_recomendacoes_e_semelhantes() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let (ana, _p) = cliente(&fs, "ana").await;
    let (bia, _pb) = cliente(&fs, "bia").await;
    for (c, item) in [(&ana, "Jazz"), (&bia, "jazz"), (&bia, "bossa nova")] {
        social(
            c,
            S::Interesse {
                item: item.into(),
                gosta: true,
                por: true,
            },
        );
    }
    social(
        &ana,
        S::Interesse {
            item: "sertanejo".into(),
            gosta: false,
            por: true,
        },
    );
    // guardado em minúsculas
    let e = esperar(
        &ana,
        |e| matches!(e, Evento::Config(c) if !c.interesses.nao_gosta.is_empty()),
    )
    .await;
    let Evento::Config(c) = e else { unreachable!() };
    assert_eq!(
        (c.interesses.gosta.as_slice(), c.interesses.nao_gosta.as_slice()),
        (&["jazz".to_owned()][..], &["sertanejo".to_owned()][..])
    );

    // dá tempo de o servidor registrar os da bia
    let prazo = std::time::Instant::now() + ESPERA;
    while fs.recebidas("bia").iter().filter(|m| *m == "AddThingILike").count() < 2 {
        assert!(std::time::Instant::now() < prazo, "interesses da bia não chegaram");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    social(&ana, S::Recomendacoes { global: false });
    let e = esperar(&ana, |e| matches!(e, Evento::Recomendacoes { .. })).await;
    let Evento::Recomendacoes { global, gosta, .. } = e else {
        unreachable!()
    };
    assert!(!global);
    assert!(gosta.iter().any(|(i, _)| i == "bossa nova"), "{gosta:?}");

    social(&ana, S::Semelhantes);
    let e = esperar(&ana, |e| matches!(e, Evento::Semelhantes { .. })).await;
    assert!(matches!(e, Evento::Semelhantes { item: None, usuarios } if usuarios == [("bia".to_owned(), 1)]));

    social(&ana, S::InteressesDe { usuario: "bia".into() });
    let e = esperar(&ana, |e| matches!(e, Evento::Interesses { .. })).await;
    assert!(matches!(e, Evento::Interesses { usuario, gosta, .. } if usuario == "bia" && gosta.len() == 2));

    social(
        &ana,
        S::Interesse {
            item: "jazz".into(),
            gosta: true,
            por: false,
        },
    );
    esperar(
        &ana,
        |e| matches!(e, Evento::Config(c) if c.interesses.gosta.is_empty()),
    )
    .await;
}
