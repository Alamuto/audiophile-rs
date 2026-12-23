//! Downloads de ponta a ponta contra o servidor falso: arquivo inteiro, retomada do incompleto,
//! pasta inteira, recusa, falha com nova tentativa, filtro, arquivo que já existe, envio espontâneo
//! (recusado e aceito), comando ao terminar e a lista que volta depois de reiniciar.

mod comum;

use std::path::{Path, PathBuf};

use comum::*;
use slsk_client::config::{Amigo, ConfigSoulseek};
use slsk_client::download;
use slsk_client::transferencia::{EstadoTransf, Falha, Transferencia};
use slsk_client::{Cliente, Evento, Pedido};
use slsk_net::Comando;
use slsk_net::falso::ServidorFalso;
use slsk_net::proto::pares::{self, FolderContentsResponse, Par, TransferResponse};
use slsk_net::proto::tipos::{Arquivo, Pasta};
use tokio::io::AsyncWriteExt;
use tokio::sync::oneshot;

const ARQ: &str = "Música\\Artista\\Disco\\01 Faixa.flac";

fn dados(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 253) as u8).collect()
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

async fn download_ate(a: &Cliente, f: impl Fn(&Transferencia) -> bool) -> Transferencia {
    let e = esperar(a, |e| matches!(e, Evento::Download(t) if f(t))).await;
    let Evento::Download(t) = e else { unreachable!() };
    t
}

fn pedir(a: &Cliente, caminho: &str, tamanho: u64) {
    a.pedir(Pedido::Baixar {
        usuario: "bia".into(),
        caminho: caminho.into(),
        tamanho,
        atributos: vec![(1, 200)],
        pasta: None,
    });
}

/// bia faz o papel de quem envia: espera o QueueUpload, avisa que vai mandar, abre a conexão F e
/// manda a partir da posição que ana pedir. Devolve a posição.
async fn enviar(b: &mut Cru, caminho: &str, conteudo: &[u8]) -> u64 {
    let Par::QueueUpload(q) = msg_de(b, |m| matches!(m, Par::QueueUpload(_))).await else {
        unreachable!()
    };
    assert_eq!(q.caminho, caminho);
    let token = fastrand::u32(1..u32::MAX);
    b.rede.par(
        "ana",
        pares::TransferRequest {
            direcao: 1,
            token,
            caminho: caminho.into(),
            tamanho: Some(conteudo.len() as u64),
        },
    );
    let Par::TransferResponse(r) = msg_de(b, |m| matches!(m, Par::TransferResponse(_))).await else {
        unreachable!()
    };
    assert!(
        matches!(r, TransferResponse::Aceita { token: t, .. } if t == token),
        "{r:?}"
    );
    let (tx, rx) = oneshot::channel();
    b.rede.enviar(Comando::AbrirArquivo {
        usuario: "ana".into(),
        token,
        resposta: tx,
    });
    let mut s = rx.await.unwrap().unwrap();
    let off = s.offset;
    s.conexao.write_all(&conteudo[off as usize..]).await.unwrap();
    s.conexao.flush().await.unwrap();
    // espera ana fechar (recebeu tudo)
    let mut lixo = [0u8; 8];
    let _ = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        use tokio::io::AsyncReadExt;
        while let Ok(n) = s.conexao.read(&mut lixo).await {
            if n == 0 {
                break;
            }
        }
    })
    .await;
    off
}

fn cfg_ana(fs: &ServidorFalso, pasta: &Path) -> ConfigSoulseek {
    config(fs, "ana", pasta)
}

#[tokio::test]
async fn baixa_inteiro_e_retoma() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let cfg = cfg_ana(&fs, &pasta);
    let a = cliente_com(cfg.clone(), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let conteudo = dados(300_000);

    pedir(&a, ARQ, conteudo.len() as u64);
    let t = download_ate(&a, |t| t.estado.na_fila()).await;
    assert_eq!(t.local, cfg.transferencias.pasta_downloads);
    assert_eq!(enviar(&mut b, ARQ, &conteudo).await, 0);
    let e = esperar(&a, |e| matches!(e, Evento::DownloadConcluido { .. })).await;
    let Evento::DownloadConcluido { arquivo, caminho, .. } = e else {
        unreachable!()
    };
    assert_eq!(caminho, ARQ);
    assert_eq!(arquivo, cfg.transferencias.pasta_downloads.join("01 Faixa.flac"));
    assert_eq!(std::fs::read(&arquivo).unwrap(), conteudo);
    let inc = download::incompleto(&cfg.transferencias.pasta_incompletos, "bia", ARQ);
    assert!(!inc.exists(), "incompleto ficou para trás");
    // estatísticas: um download começou e terminou, com o tamanho do arquivo
    let e = esperar(
        &a,
        |e| matches!(e, Evento::Config(c) if c.estatisticas.downloads_concluidos == 1),
    )
    .await;
    let Evento::Config(c) = e else { unreachable!() };
    assert_eq!(c.estatisticas.downloads_iniciados, 1);
    assert_eq!(c.estatisticas.baixado, conteudo.len() as u64);

    // retomada: metade já está no incompleto de outro arquivo
    let outro = "Música\\Artista\\Disco\\02 Outra.flac";
    let inc = download::incompleto(&cfg.transferencias.pasta_incompletos, "bia", outro);
    std::fs::create_dir_all(inc.parent().unwrap()).unwrap();
    std::fs::write(&inc, &conteudo[..120_000]).unwrap();
    pedir(&a, outro, conteudo.len() as u64);
    let t = download_ate(&a, |t| t.caminho == outro && t.estado.na_fila()).await;
    assert_eq!(t.feito, 120_000, "a lista mostra o que já veio");
    assert_eq!(enviar(&mut b, outro, &conteudo).await, 120_000);
    let e = esperar(
        &a,
        |e| matches!(e, Evento::DownloadConcluido { caminho, .. } if caminho == outro),
    )
    .await;
    let Evento::DownloadConcluido { arquivo, .. } = e else {
        unreachable!()
    };
    assert_eq!(std::fs::read(&arquivo).unwrap(), conteudo);

    // o mesmo arquivo de novo, já no destino com o mesmo tamanho: conclui sem pedir
    a.pedir(Pedido::LimparDownloadsTerminados);
    pedir(&a, ARQ, conteudo.len() as u64);
    let t = download_ate(&a, |t| t.caminho == ARQ).await;
    assert_eq!(t.estado, EstadoTransf::Concluida);
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn pasta_inteira() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let cfg = cfg_ana(&fs, &pasta);
    let a = cliente_com(cfg.clone(), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;

    a.pedir(Pedido::BaixarPasta {
        usuario: "bia".into(),
        pasta: "Música\\Artista\\Disco".into(),
        destino: None,
        conhecidos: Vec::new(),
    });
    let Par::FolderContentsRequest(p) = msg_de(&mut b, |m| matches!(m, Par::FolderContentsRequest(_))).await else {
        unreachable!()
    };
    let arq = |n: &str| Arquivo {
        caminho: n.into(),
        tamanho: 10,
        extensao: String::new(),
        atributos: vec![],
    };
    b.rede.par(
        "ana",
        FolderContentsResponse {
            token: p.token,
            pasta: p.pasta.clone(),
            pastas: vec![
                Pasta {
                    caminho: "Música\\Artista\\Disco".into(),
                    arquivos: vec![arq("01.flac"), arq("02.flac")],
                },
                Pasta {
                    caminho: "Música\\Artista\\Disco\\Extras".into(),
                    arquivos: vec![arq("capa.jpg")],
                },
            ],
        },
    );
    // os downloads entram na lista antes do aviso da pasta
    let t = download_ate(&a, |t| t.caminho.ends_with("capa.jpg")).await;
    assert_eq!(t.local, cfg.transferencias.pasta_downloads.join("Disco").join("Extras"));
    let e = esperar(&a, |e| matches!(e, Evento::PastaRecebida { .. })).await;
    assert!(matches!(e, Evento::PastaRecebida { arquivos: 3, .. }));
    let mut pedidos = Vec::new();
    for _ in 0..3 {
        let Par::QueueUpload(q) = msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await else {
            unreachable!()
        };
        pedidos.push(q.caminho);
    }
    pedidos.sort();
    assert_eq!(
        pedidos,
        [
            "Música\\Artista\\Disco\\01.flac",
            "Música\\Artista\\Disco\\02.flac",
            "Música\\Artista\\Disco\\Extras\\capa.jpg"
        ]
    );
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn recusa_falha_e_filtro() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = cfg_ana(&fs, &pasta);
    cfg.transferencias.filtros_download_ligados = true;
    let a = cliente_com(cfg, &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;

    // recusado pelo outro lado
    pedir(&a, ARQ, 100);
    msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await;
    b.rede.par(
        "ana",
        pares::UploadDenied {
            caminho: ARQ.into(),
            motivo: "File not shared.".into(),
        },
    );
    let t = download_ate(&a, |t| matches!(t.estado, EstadoTransf::Falhou(_))).await;
    assert_eq!(
        t.estado,
        EstadoTransf::Falhou(Falha::Recusada("File not shared.".into()))
    );

    // falha do outro lado: na primeira vez, pede de novo sozinho
    a.pedir(Pedido::RetomarDownloads(vec![t.id]));
    msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await;
    b.rede.par("ana", pares::UploadFailed { caminho: ARQ.into() });
    let Par::QueueUpload(q) = msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await else {
        unreachable!()
    };
    assert_eq!(q.caminho, ARQ);

    // lugar na fila do outro lado
    b.rede.par(
        "ana",
        pares::PlaceInQueueResponse {
            caminho: ARQ.into(),
            lugar: 4,
        },
    );
    let t = download_ate(&a, |t| matches!(t.estado, EstadoTransf::NaFila { lugar: Some(4), .. })).await;
    assert_eq!(t.caminho, ARQ);

    // filtro: .exe não entra; retomado sozinho, passa
    pedir(&a, "Programas\\setup.exe", 10);
    let t = download_ate(&a, |t| t.caminho.ends_with("setup.exe")).await;
    assert_eq!(t.estado, EstadoTransf::Falhou(Falha::Filtrada));
    a.pedir(Pedido::RetomarDownloads(vec![t.id]));
    let Par::QueueUpload(q) = msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await else {
        unreachable!()
    };
    assert_eq!(q.caminho, "Programas\\setup.exe");

    // pausar e limpar
    a.pedir(Pedido::PausarDownloads(vec![t.id]));
    download_ate(&a, |x| x.id == t.id && x.estado == EstadoTransf::Pausada).await;
    a.pedir(Pedido::LimparDownloads(vec![t.id]));
    esperar(&a, |e| matches!(e, Evento::DownloadRemovido(id) if *id == t.id)).await;
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn envio_espontaneo() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = cfg_ana(&fs, &pasta);
    let a = cliente_com(cfg.clone(), &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;

    // ninguém pediu: recusado
    b.rede.par(
        "ana",
        pares::TransferRequest {
            direcao: 1,
            token: 5,
            caminho: "Presente\\musica.flac".into(),
            tamanho: Some(4),
        },
    );
    let Par::TransferResponse(r) = msg_de(&mut b, |m| matches!(m, Par::TransferResponse(_))).await else {
        unreachable!()
    };
    assert_eq!(
        r,
        TransferResponse::Recusada {
            token: 5,
            motivo: "Cancelled".into()
        }
    );

    // amiga, com envio remoto ligado para a lista: aceito, vai para recebidos/bia/Presente
    cfg.transferencias.envio_remoto = true;
    cfg.transferencias.quem_envia = 2;
    cfg.amigos = vec![Amigo {
        nome: "bia".into(),
        ..Default::default()
    }];
    a.pedir(Pedido::Config(Box::new(cfg.clone())));
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    b.rede.par(
        "ana",
        pares::TransferRequest {
            direcao: 1,
            token: 6,
            caminho: "Presente\\musica.flac".into(),
            tamanho: Some(4),
        },
    );
    let Par::TransferResponse(r) = msg_de(&mut b, |m| matches!(m, Par::TransferResponse(_))).await else {
        unreachable!()
    };
    assert!(matches!(r, TransferResponse::Aceita { token: 6, .. }));
    let (tx, rx) = oneshot::channel();
    b.rede.enviar(Comando::AbrirArquivo {
        usuario: "ana".into(),
        token: 6,
        resposta: tx,
    });
    let mut s = rx.await.unwrap().unwrap();
    s.conexao.write_all(b"abcd").await.unwrap();
    let e = esperar(&a, |e| matches!(e, Evento::DownloadConcluido { .. })).await;
    let Evento::DownloadConcluido { arquivo, .. } = e else {
        unreachable!()
    };
    assert_eq!(
        arquivo,
        cfg.transferencias
            .pasta_recebidos
            .join("bia")
            .join("Presente")
            .join("musica.flac")
    );
    assert_eq!(std::fs::read(arquivo).unwrap(), b"abcd");
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn comando_ao_terminar() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let mut cfg = cfg_ana(&fs, &pasta);
    let copia: PathBuf = pasta.join("copia.flac");
    cfg.transferencias.ao_terminar = if cfg!(windows) {
        format!("cmd /C copy \"$\" \"{}\"", copia.display())
    } else {
        format!("cp \"$\" \"{}\"", copia.display())
    };
    let a = cliente_com(cfg, &pasta).await;
    let mut b = Cru::entrar(&fs, "bia").await;
    let conteudo = dados(5000);
    pedir(&a, ARQ, conteudo.len() as u64);
    enviar(&mut b, ARQ, &conteudo).await;
    esperar(&a, |e| matches!(e, Evento::DownloadConcluido { .. })).await;
    // o arquivo aparece antes de o comando acabar de gravar: até lá, ler dá "em uso" ou só um pedaço
    let mut lido = std::fs::read(&copia);
    for _ in 0..100 {
        if lido.as_ref().is_ok_and(|l| *l == conteudo) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        lido = std::fs::read(&copia);
    }
    assert_eq!(lido.unwrap(), conteudo);
    let _ = std::fs::remove_dir_all(pasta);
}

#[tokio::test]
async fn lista_volta_depois_de_reiniciar() {
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta = pasta_temp("ana");
    let cfg = cfg_ana(&fs, &pasta);
    let mut b = Cru::entrar(&fs, "bia").await;
    {
        let a = cliente_com(cfg.clone(), &pasta).await;
        pedir(&a, ARQ, 100);
        download_ate(&a, |t| t.estado.na_fila()).await;
        msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await;
    } // cliente cai e grava a lista

    let lista = std::fs::read_to_string(pasta.join("transferencias.json")).unwrap();
    assert!(lista.contains("01 Faixa.flac"));
    let a = Cliente::iniciar(cfg.clone(), pasta.clone()).unwrap();
    // interrompido ao fechar: volta na fila e é pedido de novo assim que entra
    let t = download_ate(&a, |t| t.caminho == ARQ).await;
    assert!(t.estado.na_fila(), "{:?}", t.estado);
    a.pedir(Pedido::Conectar { senha: "senha".into() });
    let Par::QueueUpload(q) = msg_de(&mut b, |m| matches!(m, Par::QueueUpload(_))).await else {
        unreachable!()
    };
    assert_eq!(q.caminho, ARQ);
    let _ = std::fs::remove_dir_all(pasta);
}

/// Dois clientes completos: ana compartilha, bia busca, baixa e recebe os mesmos bytes.
#[tokio::test]
async fn cliente_para_cliente() {
    use slsk_client::busca::Modo;
    use slsk_client::config::Pasta as PastaCfg;
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta_a = pasta_temp("ana");
    let musica = pasta_a.join("musica").join("Disco Bom");
    std::fs::create_dir_all(&musica).unwrap();
    let conteudo = dados(700_000);
    std::fs::write(musica.join("07 Canção Longa.flac"), &conteudo).unwrap();
    let mut cfg_a = config(&fs, "ana", &pasta_a);
    cfg_a.transferencias.compartilhadas = vec![PastaCfg {
        nome: "Música".into(),
        caminho: pasta_a.join("musica"),
    }];
    let a = Cliente::iniciar(cfg_a, pasta_a.clone()).unwrap();
    a.pedir(Pedido::Conectar { senha: "senha".into() });
    esperar(&a, |e| {
        matches!(
            e,
            Evento::Compartilhamento {
                escaneando: false,
                arquivos: 1,
                ..
            }
        )
    })
    .await;

    let (b, pasta_b) = cliente(&fs, "bia").await;
    let token = b.buscar("canção longa", Modo::Usuario("ana".into()));
    let e = esperar(&b, |e| matches!(e, Evento::Resultados { token: t, .. } if *t == token)).await;
    let Evento::Resultados { resultados, .. } = e else {
        unreachable!()
    };
    assert_eq!(resultados.len(), 1);
    let r = &resultados[0];
    assert_eq!(r.caminho, "Música\\Disco Bom\\07 Canção Longa.flac");
    b.pedir(Pedido::Baixar {
        usuario: r.usuario.clone(),
        caminho: r.caminho.clone(),
        tamanho: r.tamanho,
        atributos: Vec::new(),
        pasta: None,
    });
    let e = esperar(&b, |e| matches!(e, Evento::DownloadConcluido { .. })).await;
    let Evento::DownloadConcluido { arquivo, .. } = e else {
        unreachable!()
    };
    assert_eq!(std::fs::read(&arquivo).unwrap(), conteudo);
    drop(a);
    drop(b);
    let _ = std::fs::remove_dir_all(pasta_a);
    let _ = std::fs::remove_dir_all(pasta_b);
}

#[tokio::test]
async fn navegar_e_perfil_entre_clientes() {
    use slsk_client::config::Pasta as PastaCfg;
    let fs = ServidorFalso::iniciar().await.unwrap();
    let pasta_a = pasta_temp("ana-nav");
    let musica = pasta_a.join("musica").join("Disco");
    std::fs::create_dir_all(&musica).unwrap();
    std::fs::write(musica.join("01 Faixa.flac"), dados(1000)).unwrap();
    let mut cfg_a = config(&fs, "ana", &pasta_a);
    cfg_a.transferencias.compartilhadas = vec![PastaCfg {
        nome: "Música".into(),
        caminho: pasta_a.join("musica"),
    }];
    cfg_a.perfil.descricao = "Só discos bons".into();
    let a = Cliente::iniciar(cfg_a, pasta_a.clone()).unwrap();
    a.pedir(Pedido::Conectar { senha: "senha".into() });
    esperar(&a, |e| {
        matches!(
            e,
            Evento::Compartilhamento {
                escaneando: false,
                arquivos: 1,
                ..
            }
        )
    })
    .await;

    // a própria lista responde na hora
    a.pedir(Pedido::Navegar { usuario: "ana".into() });
    let e = esperar(&a, |e| matches!(e, Evento::Lista { .. })).await;
    let Evento::Lista { pastas, .. } = e else {
        unreachable!()
    };
    assert_eq!(pastas.len(), 2, "a raiz vazia vem junto, como no Nicotine+");

    let (b, pasta_b) = cliente(&fs, "bia").await;
    b.pedir(Pedido::Navegar { usuario: "ana".into() });
    let e = esperar(&b, |e| matches!(e, Evento::Lista { .. })).await;
    let Evento::Lista {
        usuario,
        pastas,
        privadas,
    } = e
    else {
        unreachable!()
    };
    assert_eq!(usuario, "ana");
    assert_eq!(pastas.len(), 2);
    assert_eq!(pastas[1].caminho, r"Música\Disco");
    assert_eq!(pastas[1].arquivos[0].caminho, "01 Faixa.flac");
    assert!(privadas.is_empty());

    b.pedir(Pedido::Perfil { usuario: "ana".into() });
    let mut viu = (false, false, false);
    while viu != (true, true, true) {
        match esperar(&b, |e| {
            matches!(
                e,
                Evento::Perfil { .. } | Evento::Estatisticas { .. } | Evento::Status { .. }
            )
        })
        .await
        {
            Evento::Perfil {
                descricao, vaga_livre, ..
            } => {
                assert_eq!(descricao, "Só discos bons");
                assert!(vaga_livre);
                viu.0 = true;
            }
            Evento::Estatisticas { usuario, .. } => {
                assert_eq!(usuario, "ana");
                viu.1 = true;
            }
            Evento::Status { usuario, status, .. } => {
                assert_eq!(usuario, "ana");
                assert_eq!(status, 2);
                viu.2 = true;
            }
            _ => unreachable!(),
        }
    }

    // usuário que não existe: a lista falha com motivo
    b.pedir(Pedido::Navegar {
        usuario: "ninguem".into(),
    });
    let e = esperar(&b, |e| matches!(e, Evento::UsuarioFalhou { .. })).await;
    let Evento::UsuarioFalhou { usuario, lista, .. } = e else {
        unreachable!()
    };
    assert_eq!(usuario, "ninguem");
    assert!(lista);
    drop(a);
    drop(b);
    let _ = std::fs::remove_dir_all(pasta_a);
    let _ = std::fs::remove_dir_all(pasta_b);
}
