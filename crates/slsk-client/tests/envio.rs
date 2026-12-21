//! Compartilhar e enviar de ponta a ponta contra o servidor falso: resposta a buscas, navegar,
//! conteúdo de pasta, perfil, fila de envios, conexão F (inteira e retomada), limite de velocidade,
//! recusas (banido, IP bloqueado, não compartilhado, só amigos, fila cheia) e cancelamento.

mod comum;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use comum::*;
use slsk_client::config::{ConfigSoulseek, Limite, Pasta};
use slsk_client::transferencia::{EstadoTransf, Transferencia};
use slsk_client::{Cliente, Estado, Evento, Pedido};
use slsk_net::falso::ServidorFalso;
use slsk_net::proto::pares::{self, Par, TransferResponse, arquivo};
use slsk_net::proto::servidor::envio;
use slsk_net::proto::servidor::recebe::Recebe;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const DISCO: &str = "Artista - Disco (2001)";

/// O que há nas pastas e não pode sair: nem na lista, nem na busca, nem pedido direto.
const BLOQUEADOS: &[&str] = &[
    "contrato faixa.pdf",
    "Documentos\\faixa.txt",
    "Artista - Disco (2001)\\faixa.exe",
    "Artista - Disco (2001)\\faixa.part.flac",
    "_lixeira\\faixa.flac",
];

/// Pasta de música com três arquivos públicos (e os [`BLOQUEADOS`]) e um só para amigos.
fn montar(pasta: &Path) -> (PathBuf, PathBuf) {
    let musica = pasta.join("musica");
    std::fs::create_dir_all(musica.join(DISCO)).unwrap();
    let um: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(musica.join(DISCO).join("01 Primeira Faixa.flac"), &um).unwrap();
    std::fs::write(musica.join(DISCO).join("02 Segunda Faixa.flac"), vec![7u8; 1000]).unwrap();
    std::fs::write(musica.join(DISCO).join("03 Terceira Faixa.flac"), vec![9u8; 1000]).unwrap();
    for b in BLOQUEADOS {
        let p = b.split('\\').fold(musica.clone(), |p, s| p.join(s));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"faixa").unwrap();
    }
    let amigos = pasta.join("amigos");
    std::fs::create_dir_all(&amigos).unwrap();
    std::fs::write(amigos.join("Faixa Secreta.flac"), vec![1u8; 500]).unwrap();
    (musica, amigos)
}

fn config_com(fs: &ServidorFalso, pasta: &Path) -> ConfigSoulseek {
    let (musica, amigos) = montar(pasta);
    let mut c = config(fs, "ana", pasta);
    c.transferencias.compartilhadas = vec![Pasta {
        nome: "Música".into(),
        caminho: musica,
    }];
    c.transferencias.so_amigos = vec![Pasta {
        nome: "Amigos".into(),
        caminho: amigos,
    }];
    c.perfil.descricao = "Perfil de teste".into();
    c
}

/// Sobe o cliente e espera estar conectado e com o compartilhamento varrido (em qualquer ordem).
async fn pronto(cfg: ConfigSoulseek, pasta: &Path) -> Cliente {
    let esperado = if cfg.transferencias.revelar_amigos {
        (3, 4)
    } else {
        (2, 3)
    };
    let c = Cliente::iniciar(cfg, pasta.to_path_buf()).unwrap();
    c.pedir(Pedido::Conectar { senha: "senha".into() });
    let (mut conectado, mut varrido) = (false, false);
    while !(conectado && varrido) {
        match esperar(&c, |e| {
            matches!(
                e,
                Evento::Estado(Estado::Conectado { .. }) | Evento::Compartilhamento { escaneando: false, .. }
            )
        })
        .await
        {
            Evento::Estado(_) => conectado = true,
            Evento::Compartilhamento { pastas, arquivos, .. } => {
                assert_eq!((pastas, arquivos), esperado);
                varrido = true;
            }
            _ => unreachable!(),
        }
    }
    c
}

async fn msg_de(b: &mut Cru, f: impl Fn(&Par) -> bool) -> Par {
    let e = b
        .esperar(|e| matches!(e, slsk_net::Evento::Par { msg, .. } if f(msg)))
        .await;
    let slsk_net::Evento::Par { msg, .. } = e else {
        unreachable!()
    };
    msg
}

async fn envio_ate(a: &Cliente, f: impl Fn(&Transferencia) -> bool) -> Transferencia {
    let e = esperar(a, |e| matches!(e, Evento::Envio(t) if f(t))).await;
    let Evento::Envio(t) = e else { unreachable!() };
    t
}

fn caminho(nome: &str) -> String {
    format!("Música\\{DISCO}\\{nome}")
}

#[tokio::test]
async fn responde_buscas_e_conta_ao_servidor() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let _a = pronto(config_com(&fs, &pasta), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;

    // busca direta (UserSearch vira FileSearch para ana)
    b.rede.servidor(envio::UserSearch {
        usuario: "ana".into(),
        token: 77,
        termo: "faixa disco -segunda".into(),
    });
    let Par::FileSearchResponse(r) = msg_de(&mut b, |m| matches!(m, Par::FileSearchResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(r.token, 77);
    assert_eq!(r.usuario, "ana");
    let nomes: Vec<&str> = r.arquivos.iter().map(|a| a.caminho.as_str()).collect();
    assert_eq!(
        nomes,
        [caminho("01 Primeira Faixa.flac"), caminho("03 Terceira Faixa.flac")]
    );
    assert!(r.privados.is_empty(), "pasta de amigos não é revelada por padrão");
    assert!(r.vaga_livre);
    assert!(r.arquivos.iter().all(|a| a.tamanho > 0));

    // termo curto demais e termo sem nada: nenhuma resposta (a próxima que chega é a do token 79)
    b.rede.servidor(envio::UserSearch {
        usuario: "ana".into(),
        token: 78,
        termo: "fa".into(),
    });
    b.rede.servidor(envio::UserSearch {
        usuario: "ana".into(),
        token: 79,
        termo: "secreta".into(),
    });
    b.rede.servidor(envio::UserSearch {
        usuario: "ana".into(),
        token: 80,
        termo: "segunda".into(),
    });
    let Par::FileSearchResponse(r) = msg_de(&mut b, |m| matches!(m, Par::FileSearchResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(r.token, 80);

    // o servidor ficou sabendo quantas pastas e arquivos compartilhamos
    b.rede.servidor(envio::GetUserStats { usuario: "ana".into() });
    let e = b
        .esperar(|e| matches!(e, slsk_net::Evento::Servidor(Recebe::GetUserStats(s)) if s.usuario == "ana"))
        .await;
    let slsk_net::Evento::Servidor(Recebe::GetUserStats(s)) = e else {
        unreachable!()
    };
    assert_eq!((s.estatisticas.pastas, s.estatisticas.arquivos), (2, 3));
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn navegar_pasta_e_perfil() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let _a = pronto(config_com(&fs, &pasta), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;

    b.rede.par("ana", pares::SharedFileListRequest {});
    let Par::SharedFileListResponse(l) = msg_de(&mut b, |m| matches!(m, Par::SharedFileListResponse(_))).await else {
        unreachable!()
    };
    let pastas: Vec<&str> = l.pastas.iter().map(|p| p.caminho.as_str()).collect();
    assert_eq!(pastas, ["Música".to_owned(), format!("Música\\{DISCO}")]);
    assert_eq!(l.pastas[1].arquivos.len(), 3);
    assert_eq!(l.pastas[1].arquivos[0].caminho, "01 Primeira Faixa.flac");
    assert!(l.privadas.is_empty());
    let texto = format!("{l:?}");
    assert!(
        !texto.contains(&pasta.to_string_lossy().to_string()),
        "caminho real vazou"
    );

    b.rede.par(
        "ana",
        pares::FolderContentsRequest {
            token: 5,
            pasta: format!("Música\\{DISCO}"),
        },
    );
    let Par::FolderContentsResponse(c) = msg_de(&mut b, |m| matches!(m, Par::FolderContentsResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(c.token, 5);
    assert_eq!(c.pastas.len(), 1);
    assert_eq!(c.pastas[0].arquivos.len(), 3);

    b.rede.par("ana", pares::UserInfoRequest {});
    let Par::UserInfoResponse(p) = msg_de(&mut b, |m| matches!(m, Par::UserInfoResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(p.descricao, "Perfil de teste");
    assert_eq!(p.vagas, 3);
    assert!(p.vaga_livre);
    assert_eq!(p.fila, 0);
    let _ = std::fs::remove_dir_all(pasta);
}

/// Faz o papel de quem baixa: aceita o pedido, recebe a conexão F e lê a partir de `offset`.
async fn baixar(b: &mut Cru, offset: u64) -> (u32, Vec<u8>, Duration) {
    let Par::TransferRequest(t) = msg_de(b, |m| matches!(m, Par::TransferRequest(_))).await else {
        unreachable!()
    };
    assert_eq!(t.direcao, 1);
    b.rede.par(
        "ana",
        TransferResponse::Aceita {
            token: t.token,
            tamanho: None,
        },
    );
    let e = b.esperar(|e| matches!(e, slsk_net::Evento::Arquivo(_))).await;
    let slsk_net::Evento::Arquivo(mut f) = e else {
        unreachable!()
    };
    assert_eq!(f.token, t.token);
    let inicio = Instant::now();
    f.conexao.write_all(&arquivo::file_offset(offset)).await.unwrap();
    let falta = t.tamanho.unwrap() - offset;
    let mut dados = vec![0u8; falta as usize];
    f.conexao.read_exact(&mut dados).await.unwrap();
    let dt = inicio.elapsed();
    drop(f);
    (t.token, dados, dt)
}

#[tokio::test]
async fn envio_inteiro_e_retomado() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let a = pronto(config_com(&fs, &pasta), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let original = std::fs::read(pasta.join("musica").join(DISCO).join("01 Primeira Faixa.flac")).unwrap();

    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: caminho("01 Primeira Faixa.flac"),
        },
    );
    let t = envio_ate(&a, |t| t.estado.na_fila()).await;
    assert_eq!(t.usuario, "bia");
    assert_eq!(t.tamanho, 200_000);
    let (_, dados, _) = baixar(&mut b, 0).await;
    assert_eq!(dados, original);
    let t = envio_ate(&a, |t| t.estado == EstadoTransf::Concluida).await;
    assert_eq!(t.feito, 200_000);
    let e = esperar(
        &a,
        |e| matches!(e, Evento::Config(c) if c.estatisticas.envios_concluidos == 1),
    )
    .await;
    let Evento::Config(c) = e else { unreachable!() };
    assert_eq!((c.estatisticas.envios_iniciados, c.estatisticas.enviado), (1, 200_000));

    // de novo, retomando do meio (com a caixa do caminho trocada, que o índice aceita)
    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: caminho("01 Primeira Faixa.flac").to_lowercase(),
        },
    );
    let (_, dados, _) = baixar(&mut b, 150_000).await;
    assert_eq!(dados, original[150_000..]);
    envio_ate(&a, |t| {
        t.estado == EstadoTransf::Concluida && t.caminho.starts_with("música")
    })
    .await;

    // a velocidade média foi mandada ao servidor
    b.rede.servidor(envio::GetUserStats { usuario: "ana".into() });
    let e = b
        .esperar(|e| matches!(e, slsk_net::Evento::Servidor(Recebe::GetUserStats(s)) if s.usuario == "ana"))
        .await;
    let slsk_net::Evento::Servidor(Recebe::GetUserStats(s)) = e else {
        unreachable!()
    };
    assert!(s.estatisticas.velocidade > 0);
    let _ = std::fs::remove_dir_all(pasta);
}

/// Quem baixa some no meio do envio (fechou o app) sem a conexão cair de vez e pede o arquivo de novo: o
/// envio velho sai e o novo começa (achado no ensaio da R9: o pedido repetido era ignorado e a faixa ficava
/// "na fila" para sempre).
#[tokio::test]
async fn pedido_repetido_durante_o_envio_recomeca() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = config_com(&fs, &pasta);
    cfg.transferencias.limite_envio = Limite::Principal;
    cfg.transferencias.envio_kib = 20; // 200 kB levam ~10 s: dá para largar no meio
    let a = pronto(cfg, &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let original = std::fs::read(pasta.join("musica").join(DISCO).join("01 Primeira Faixa.flac")).unwrap();
    let pedir = |b: &Cru| {
        b.rede.par(
            "ana",
            pares::QueueUpload {
                caminho: caminho("01 Primeira Faixa.flac"),
            },
        )
    };
    pedir(&b);
    let Par::TransferRequest(t) = msg_de(&mut b, |m| matches!(m, Par::TransferRequest(_))).await else {
        unreachable!()
    };
    b.rede.par(
        "ana",
        TransferResponse::Aceita {
            token: t.token,
            tamanho: None,
        },
    );
    let slsk_net::Evento::Arquivo(mut f) = b.esperar(|e| matches!(e, slsk_net::Evento::Arquivo(_))).await else {
        unreachable!()
    };
    f.conexao.write_all(&arquivo::file_offset(0)).await.unwrap();
    let mut pedaco = vec![0u8; 10_000];
    f.conexao.read_exact(&mut pedaco).await.unwrap();
    envio_ate(&a, |t| t.estado.ativa()).await;
    // a conexão velha fica aberta e parada (o outro lado ainda não sabe), e o pedido vem de novo
    pedir(&b);
    let (token, dados, _) = baixar(&mut b, 0).await;
    assert_ne!(token, t.token, "um envio novo");
    assert_eq!(dados, original);
    envio_ate(&a, |t| t.estado == EstadoTransf::Concluida).await;
    drop(f);
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn limite_de_velocidade() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = config_com(&fs, &pasta);
    cfg.transferencias.limite_envio = Limite::Principal;
    cfg.transferencias.envio_kib = 100;
    let _a = pronto(cfg, &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: caminho("01 Primeira Faixa.flac"),
        },
    );
    // 200 kB a 100 KiB/s: perto de 2 s
    let (_, dados, dt) = baixar(&mut b, 0).await;
    assert_eq!(dados.len(), 200_000);
    assert!(dt >= Duration::from_millis(1500), "rápido demais: {dt:?}");
    assert!(dt < Duration::from_secs(6), "lento demais: {dt:?}");
    let _ = std::fs::remove_dir_all(pasta);
}

async fn negado(b: &mut Cru) -> pares::UploadDenied {
    let Par::UploadDenied(d) = msg_de(b, |m| matches!(m, Par::UploadDenied(_))).await else {
        unreachable!()
    };
    d
}

#[tokio::test]
async fn recusas_fila_e_cancelamento() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = config_com(&fs, &pasta);
    cfg.transferencias.fila_arquivos = 1;
    cfg.transferencias.usar_motivo_banido = true;
    cfg.transferencias.motivo_banido = "sem vagas para você".into();
    cfg.banidos = vec!["caio".into()];
    let a = pronto(cfg.clone(), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let mut c = Cru::entrar(&fs, "caio").await;

    // banido, com o motivo
    c.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: caminho("02 Segunda Faixa.flac"),
        },
    );
    let d = negado(&mut c).await;
    assert_eq!(d.motivo, "Banned (sem vagas para você)");
    // banido também não recebe a lista nem resultados
    c.rede.par("ana", pares::SharedFileListRequest {});
    let Par::SharedFileListResponse(l) = msg_de(&mut c, |m| matches!(m, Par::SharedFileListResponse(_))).await else {
        unreachable!()
    };
    assert!(l.pastas.is_empty() && l.privadas.is_empty());

    // não compartilhado, e só para amigos
    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: "Música\\nada.flac".into(),
        },
    );
    assert_eq!(negado(&mut b).await.motivo, "File not shared.");
    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: "Amigos\\Faixa Secreta.flac".into(),
        },
    );
    assert_eq!(negado(&mut b).await.motivo, "File not shared.");

    // o que está na pasta mas não é música nem acompanha um disco: pedir direto pelo caminho não adianta
    for x in BLOQUEADOS {
        b.rede.par(
            "ana",
            pares::QueueUpload {
                caminho: format!("Música\\{x}"),
            },
        );
        assert_eq!(negado(&mut b).await.motivo, "File not shared.", "{x}");
    }

    // fila: o primeiro vira pedido (bia não responde), o segundo espera, o terceiro passa do limite
    for n in [
        "01 Primeira Faixa.flac",
        "02 Segunda Faixa.flac",
        "03 Terceira Faixa.flac",
    ] {
        b.rede.par("ana", pares::QueueUpload { caminho: caminho(n) });
    }
    let Par::TransferRequest(t) = msg_de(&mut b, |m| matches!(m, Par::TransferRequest(_))).await else {
        unreachable!()
    };
    assert_eq!(t.caminho, caminho("01 Primeira Faixa.flac"));
    let d = negado(&mut b).await;
    assert_eq!(
        (d.caminho.as_str(), d.motivo.as_str()),
        (caminho("03 Terceira Faixa.flac").as_str(), "Too many files")
    );

    // lugar na fila
    b.rede.par(
        "ana",
        pares::PlaceInQueueRequest {
            caminho: caminho("02 Segunda Faixa.flac"),
        },
    );
    let Par::PlaceInQueueResponse(p) = msg_de(&mut b, |m| matches!(m, Par::PlaceInQueueResponse(_))).await else {
        unreachable!()
    };
    // rodízio (o padrão): usuários na fila + posição na própria fila, como o Nicotine+ conta
    assert_eq!(p.lugar, 2);

    // pedido antigo (TransferRequest de download) ouve "Queued" quando já está na fila
    b.rede.par(
        "ana",
        pares::TransferRequest {
            direcao: 0,
            token: 999,
            caminho: caminho("02 Segunda Faixa.flac"),
            tamanho: None,
        },
    );
    let Par::TransferResponse(r) = msg_de(&mut b, |m| matches!(m, Par::TransferResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(
        r,
        TransferResponse::Recusada {
            token: 999,
            motivo: "Queued".into()
        }
    );

    // cancelar o que está na fila avisa "Cancelled"
    let t2 = envio_ate(&a, |t| {
        t.caminho == caminho("02 Segunda Faixa.flac") && t.estado.na_fila()
    })
    .await;
    a.pedir(Pedido::CancelarEnvios(vec![t2.id]));
    let d = negado(&mut b).await;
    assert_eq!(d.motivo, "Cancelled");

    // banir agora tira tudo de bia da lista
    a.pedir(Pedido::Banir { usuario: "bia".into() });
    esperar(&a, |e| matches!(e, Evento::EnvioRemovido(_))).await;
    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: caminho("03 Terceira Faixa.flac"),
        },
    );
    assert!(negado(&mut b).await.motivo.starts_with("Banned"));
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn ip_bloqueado_e_amigo_de_confianca() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = config_com(&fs, &pasta);
    cfg.transferencias.revelar_amigos = true;
    cfg.amigos = vec![slsk_client::config::Amigo {
        nome: "duda".into(),
        ..Default::default()
    }];
    let a = pronto(cfg.clone(), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let mut d = Cru::entrar(&fs, "duda").await;

    // revelar: bia vê a pasta de amigos como privada; duda (amiga) vê como pública
    b.rede.par("ana", pares::SharedFileListRequest {});
    let Par::SharedFileListResponse(l) = msg_de(&mut b, |m| matches!(m, Par::SharedFileListResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(l.privadas.len(), 1);
    d.rede.par("ana", pares::SharedFileListRequest {});
    let Par::SharedFileListResponse(l) = msg_de(&mut d, |m| matches!(m, Par::SharedFileListResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(l.pastas.len(), 3);
    assert!(l.privadas.is_empty());

    // amiga baixa da pasta de amigos
    d.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: "Amigos\\Faixa Secreta.flac".into(),
        },
    );
    let Par::TransferRequest(t) = msg_de(&mut d, |m| matches!(m, Par::TransferRequest(_))).await else {
        unreachable!()
    };
    assert_eq!(t.tamanho, Some(500));

    // IP bloqueado (todo mundo aqui é 127.0.0.1)
    cfg.ips_bloqueados.insert("127.0.0.1".into(), "teste".into());
    a.pedir(Pedido::Config(Box::new(cfg)));
    tokio::time::sleep(Duration::from_millis(200)).await;
    b.rede.par(
        "ana",
        pares::QueueUpload {
            caminho: caminho("02 Segunda Faixa.flac"),
        },
    );
    assert_eq!(negado(&mut b).await.motivo, "Banned");
    let _ = std::fs::remove_dir_all(pasta);
}
