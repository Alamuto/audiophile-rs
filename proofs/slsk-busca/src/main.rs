//! Prova 3 da R0, partes 2 e 3: busca real no Soulseek e download de um arquivo, com o protocolo próprio.
//!
//!   slsk-busca            busca e mostra os resultados
//!   slsk-busca --baixar   busca e baixa um arquivo de quem tem vaga livre e fila vazia
//!
//! Você digita usuário, senha e o que buscar; a senha não aparece nem é gravada. O app não abre porta de
//! escuta (sem aviso do firewall): os pares chegam até nós por conexão indireta, pedida pelo servidor.
//! Feche o Nicotine+ antes: a mesma conta em dois lugares derruba a outra sessão.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use slsk_proto::pares::abertura::{self, Abertura};
use slsk_proto::pares::{self, FileSearchResponse, Par, QueueUpload, TransferResponse};
use slsk_proto::servidor::envio::{self, Envio};
use slsk_proto::servidor::recebe::{self, Recebe};
use slsk_proto::servidor::{self};
use slsk_proto::tipos::Arquivo;
use slsk_proto::{DecodeError, split_frame};

const TEMPO_DE_BUSCA: Duration = Duration::from_secs(20);
const TEMPO_POR_CANDIDATO: Duration = Duration::from_secs(45);
const TEMPO_TOTAL: Duration = Duration::from_secs(300);

enum Ev {
    Servidor(u32, Vec<u8>),
    ServidorCaiu(String),
    ParAberto {
        usuario: String,
        saida: TcpStream,
    },
    ParMsg {
        usuario: String,
        codigo: u32,
        corpo: Vec<u8>,
    },
    ArquivoAberto {
        token: u32,
        conexao: TcpStream,
    },
    Progresso(u64),
    Baixado {
        bytes: u64,
        segundos: f64,
    },
    FalhaDownload(String),
}

/// Lê mensagens emolduradas (`tamanho | código | corpo`) até a conexão fechar.
fn ler_molduras(mut s: TcpStream, mut f: impl FnMut(u32, Vec<u8>) -> bool) -> Result<(), String> {
    let mut buf = Vec::new();
    let mut pedaco = vec![0u8; 64 * 1024];
    loop {
        match s.read(&mut pedaco) {
            Ok(0) => return Ok(()),
            Ok(n) => buf.extend_from_slice(&pedaco[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        }
        loop {
            match split_frame(&buf) {
                Ok((cod, corpo, n)) => {
                    let corpo = corpo.to_vec();
                    buf.drain(..n);
                    if !f(cod, corpo) {
                        return Ok(());
                    }
                }
                Err(DecodeError::Incomplete) => break,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

fn conectar(ip: Ipv4Addr, porta: u32, timeout: Duration) -> std::io::Result<TcpStream> {
    let porta = u16::try_from(porta).map_err(|_| std::io::Error::other("porta inválida"))?;
    let s = TcpStream::connect_timeout(&SocketAddr::from((ip, porta)), timeout)?;
    s.set_nodelay(true).ok();
    Ok(s)
}

/// Conexão P já aberta (indireta ou direta): repassa mensagens ao laço principal.
fn servir_par(usuario: String, s: TcpStream, tx: Sender<Ev>) {
    let Ok(saida) = s.try_clone() else { return };
    if tx
        .send(Ev::ParAberto {
            usuario: usuario.clone(),
            saida,
        })
        .is_err()
    {
        return;
    }
    s.set_read_timeout(Some(Duration::from_secs(120))).ok();
    let _ = ler_molduras(s, |codigo, corpo| {
        tx.send(Ev::ParMsg {
            usuario: usuario.clone(),
            codigo,
            corpo,
        })
        .is_ok()
    });
}

fn atender_connect_to_peer(c: recebe::ConnectToPeer, tx: Sender<Ev>) {
    thread::spawn(move || {
        let Ok(mut s) = conectar(c.ip, c.porta, Duration::from_secs(8)) else {
            return;
        };
        if s.write_all(&Abertura::from(abertura::PierceFireWall { token: c.token }).quadro())
            .is_err()
        {
            return;
        }
        match c.tipo.as_str() {
            "P" => servir_par(c.usuario, s, tx),
            "F" => {
                // O par manda o token da transferência (4 bytes, sem moldura).
                s.set_read_timeout(Some(Duration::from_secs(30))).ok();
                let mut t = [0u8; 4];
                if s.read_exact(&mut t).is_ok() {
                    let _ = tx.send(Ev::ArquivoAberto {
                        token: u32::from_le_bytes(t),
                        conexao: s,
                    });
                }
            }
            _ => {}
        }
    });
}

fn baixar(mut s: TcpStream, destino: PathBuf, tamanho: u64, tx: Sender<Ev>) {
    thread::spawn(move || {
        let t0 = Instant::now();
        let resultado = (|| -> Result<u64, String> {
            s.write_all(&pares::arquivo::file_offset(0))
                .map_err(|e| format!("enviar posição: {e}"))?;
            s.set_read_timeout(Some(Duration::from_secs(30))).ok();
            let mut f = File::create(&destino).map_err(|e| format!("criar {}: {e}", destino.display()))?;
            let mut recebidos = 0u64;
            let mut buf = vec![0u8; 256 * 1024];
            let mut ultimo_aviso = Instant::now();
            while recebidos < tamanho {
                let n = s.read(&mut buf).map_err(|e| format!("ler: {e}"))?;
                if n == 0 {
                    break;
                }
                let n = n.min((tamanho - recebidos) as usize);
                f.write_all(&buf[..n]).map_err(|e| format!("gravar: {e}"))?;
                recebidos += n as u64;
                if ultimo_aviso.elapsed() > Duration::from_millis(500) {
                    let _ = tx.send(Ev::Progresso(recebidos));
                    ultimo_aviso = Instant::now();
                }
            }
            f.flush().map_err(|e| e.to_string())?;
            Ok(recebidos)
        })();
        let _ = tx.send(match resultado {
            Ok(bytes) => Ev::Baixado {
                bytes,
                segundos: t0.elapsed().as_secs_f64(),
            },
            Err(e) => Ev::FalhaDownload(e),
        });
    });
}

/// QueueUpload pronto para a conexão P.
fn fila(caminho: &str) -> Vec<u8> {
    Par::from(QueueUpload {
        caminho: caminho.to_owned(),
    })
    .quadro()
}

fn perguntar(rotulo: &str) -> Result<String, String> {
    print!("{rotulo}");
    std::io::stdout().flush().ok();
    let mut s = String::new();
    std::io::stdin().lock().read_line(&mut s).map_err(|e| e.to_string())?;
    Ok(s.trim().to_string())
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_000_000.0)
}

fn descrever(a: &Arquivo) -> String {
    let qualidade = match (a.bits(), a.taxa(), a.kbps()) {
        (Some(b), Some(t), _) => format!("{b} bits/{:.1} kHz", t as f64 / 1000.0),
        (_, _, Some(k)) => format!("{k} kbps"),
        _ => String::new(),
    };
    let nome = a.caminho.rsplit(['\\', '/']).next().unwrap_or(&a.caminho);
    format!("{nome} · {} · {qualidade}", mb(a.tamanho))
}

struct Candidato {
    usuario: String,
    arquivo: Arquivo,
    velocidade: u32,
}

enum Fase {
    Buscando {
        ate: Instant,
    },
    Pedindo {
        c: usize,
        desde: Instant,
        token: Option<u32>,
    },
    Baixando,
}

fn main() -> ExitCode {
    match executar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

fn executar() -> Result<(), String> {
    let quer_baixar = std::env::args().any(|a| a == "--baixar");
    println!(
        "Prova de busca{} no Soulseek (Audiophile, cliente experimental {}/{})",
        if quer_baixar { " e download" } else { "" },
        servidor::VERSAO_MAJOR,
        servidor::VERSAO_MINOR
    );
    println!("Feche o Nicotine+ antes. A senha não aparece enquanto você digita.\n");
    let usuario = perguntar("Usuário: ")?;
    let senha = rpassword::prompt_password("Senha: ").map_err(|e| e.to_string())?;
    let termo = perguntar("O que buscar (ex.: artista e álbum): ")?;
    if usuario.is_empty() || termo.is_empty() {
        return Err("usuário e busca não podem ficar vazios".into());
    }

    let (host, porta) = servidor::SERVIDOR;
    let endereco = (host, porta)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("sem endereço")?;
    let mut srv =
        TcpStream::connect_timeout(&endereco, Duration::from_secs(10)).map_err(|e| format!("conectar: {e}"))?;
    srv.set_nodelay(true).ok();
    srv.write_all(&Envio::from(envio::Login::novo(&usuario, &senha)).quadro())
        .map_err(|e| e.to_string())?;
    drop(senha);

    let (tx, rx): (Sender<Ev>, Receiver<Ev>) = mpsc::channel();
    {
        let leitura = srv.try_clone().map_err(|e| e.to_string())?;
        let tx = tx.clone();
        thread::spawn(move || {
            let r = ler_molduras(leitura, |c, b| tx.send(Ev::Servidor(c, b)).is_ok());
            let _ = tx.send(Ev::ServidorCaiu(r.err().unwrap_or_else(|| "conexão encerrada".into())));
        });
    }

    let token_busca: u32 = (Instant::now().elapsed().as_nanos() as u32) ^ 0x5eed_0000 ^ std::process::id();
    let inicio = Instant::now();
    let mut fase: Option<Fase> = None;
    let mut respostas: Vec<FileSearchResponse> = Vec::new();
    let mut saidas: HashMap<String, TcpStream> = HashMap::new();
    let mut candidatos: Vec<Candidato> = Vec::new();
    let mut destino = PathBuf::new();
    let mut tamanho_esperado = 0u64;

    let pedir = |c: &Candidato, saidas: &mut HashMap<String, TcpStream>, srv: &mut TcpStream| {
        println!("\npedindo a {}: {}", c.usuario, descrever(&c.arquivo));
        let enviado = saidas
            .get_mut(&c.usuario)
            .is_some_and(|s| s.write_all(&fila(&c.arquivo.caminho)).is_ok());
        if !enviado {
            saidas.remove(&c.usuario);
            let pedido = envio::GetPeerAddress {
                usuario: c.usuario.clone(),
            };
            let _ = srv.write_all(&Envio::from(pedido).quadro());
        }
    };

    loop {
        if inicio.elapsed() > TEMPO_TOTAL {
            return Err("tempo esgotado".into());
        }
        let ev = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(ev) => Some(ev),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Err("canal fechado".into()),
        };
        match ev {
            Some(Ev::Servidor(cod, corpo)) => match Recebe::decodificar(cod, &corpo) {
                Ok(Recebe::Login(recebe::Login::Aceito { .. })) => {
                    println!(
                        "login aceito; buscando \"{termo}\" por {} s…\n",
                        TEMPO_DE_BUSCA.as_secs()
                    );
                    let pedidos: [Envio; 4] = [
                        envio::SetWaitPort {
                            porta: 2234,
                            ofuscada: None,
                        }
                        .into(),
                        envio::SetStatus { status: 2 }.into(),
                        envio::SharedFoldersFiles { pastas: 0, arquivos: 0 }.into(),
                        envio::FileSearch {
                            token: token_busca,
                            termo: termo.clone(),
                        }
                        .into(),
                    ];
                    for m in pedidos {
                        srv.write_all(&m.quadro()).map_err(|e| e.to_string())?;
                    }
                    fase = Some(Fase::Buscando {
                        ate: Instant::now() + TEMPO_DE_BUSCA,
                    });
                }
                Ok(Recebe::Login(recebe::Login::Recusado { motivo, .. })) => {
                    return Err(format!("login recusado: {}", servidor::explicar_recusa(&motivo)));
                }
                Ok(Recebe::ConnectToPeer(c)) => atender_connect_to_peer(c, tx.clone()),
                Ok(Recebe::GetPeerAddress(e)) => {
                    let (tx, nosso) = (tx.clone(), usuario.clone());
                    let caminho = candidatos
                        .iter()
                        .find(|c| c.usuario == e.usuario)
                        .map(|c| c.arquivo.caminho.clone());
                    thread::spawn(move || {
                        if e.porta == 0 {
                            return;
                        }
                        let Ok(mut s) = conectar(e.ip, e.porta, Duration::from_secs(8)) else {
                            return;
                        };
                        if s.write_all(&Abertura::from(abertura::PeerInit::novo(&nosso, "P")).quadro())
                            .is_err()
                        {
                            return;
                        }
                        if let Some(c) = caminho {
                            let _ = s.write_all(&fila(&c));
                        }
                        servir_par(e.usuario, s, tx);
                    });
                }
                Ok(Recebe::Relogged(_)) => {
                    return Err("o servidor encerrou a sessão: a conta entrou em outro lugar".into());
                }
                Err(e) if cod == 1 => return Err(format!("resposta de login ilegível: {e}")),
                _ => {}
            },
            Some(Ev::ServidorCaiu(e)) => return Err(format!("conexão com o servidor caiu: {e}")),
            Some(Ev::ParAberto { usuario, saida }) => {
                saidas.insert(usuario, saida);
            }
            Some(Ev::ParMsg {
                usuario: par,
                codigo,
                corpo,
            }) => match Par::decodificar(codigo, &corpo) {
                Ok(Par::FileSearchResponse(r)) => {
                    if r.token == token_busca && matches!(fase, Some(Fase::Buscando { .. })) {
                        println!(
                            "• {} — {} arquivos · {} · fila {} · {}/s",
                            r.usuario,
                            r.arquivos.len(),
                            if r.vaga_livre { "vaga livre" } else { "sem vaga" },
                            r.fila,
                            mb(u64::from(r.velocidade))
                        );
                        for a in r.arquivos.iter().take(2) {
                            println!("    {}", descrever(a));
                        }
                        respostas.push(r);
                    }
                }
                Ok(Par::TransferRequest(t)) => {
                    if let Some(Fase::Pedindo { c, token, .. }) = &mut fase
                        && t.direcao == 1
                        && candidatos[*c].usuario == par
                        && t.caminho == candidatos[*c].arquivo.caminho
                    {
                        println!("  {par} vai enviar ({}); aceitando", mb(t.tamanho.unwrap_or(0)));
                        if let Some(s) = saidas.get_mut(&par) {
                            let aceite = TransferResponse::Aceita {
                                token: t.token,
                                tamanho: None,
                            };
                            let _ = s.write_all(&Par::from(aceite).quadro());
                        }
                        *token = Some(t.token);
                        tamanho_esperado = t.tamanho.unwrap_or(candidatos[*c].arquivo.tamanho);
                    }
                }
                Ok(Par::PlaceInQueueResponse(p)) => {
                    println!("  {par}: na fila, posição {}", p.lugar);
                }
                Ok(m @ (Par::UploadDenied(_) | Par::UploadFailed(_))) => {
                    let motivo = match m {
                        Par::UploadDenied(d) => d.motivo,
                        _ => String::new(),
                    };
                    if let Some(Fase::Pedindo { c, desde, token }) = &mut fase
                        && candidatos[*c].usuario == par
                    {
                        println!(
                            "  {par} recusou{}",
                            if motivo.is_empty() {
                                String::new()
                            } else {
                                format!(": {motivo}")
                            }
                        );
                        *c += 1;
                        *desde = Instant::now();
                        *token = None;
                        if *c >= candidatos.len() {
                            return Err("nenhum candidato aceitou enviar".into());
                        }
                        pedir(&candidatos[*c], &mut saidas, &mut srv);
                    }
                }
                _ => {}
            },
            Some(Ev::ArquivoAberto { token: t, conexao }) => {
                if let Some(Fase::Pedindo {
                    token: Some(esperado), ..
                }) = fase
                    && t == esperado
                {
                    println!("  conexão de arquivo aberta; baixando para {}", destino.display());
                    baixar(conexao, destino.clone(), tamanho_esperado, tx.clone());
                    fase = Some(Fase::Baixando);
                }
            }
            Some(Ev::Progresso(n)) => {
                print!(
                    "\r  {} de {} ({:.0}%)   ",
                    mb(n),
                    mb(tamanho_esperado),
                    n as f64 * 100.0 / tamanho_esperado.max(1) as f64
                );
                std::io::stdout().flush().ok();
            }
            Some(Ev::Baixado { bytes, segundos }) => {
                println!(
                    "\r  recebidos {} de {} em {:.1} s ({}/s)",
                    mb(bytes),
                    mb(tamanho_esperado),
                    segundos,
                    mb((bytes as f64 / segundos.max(0.001)) as u64)
                );
                return if bytes == tamanho_esperado {
                    println!("\nresultado: arquivo completo em {}", destino.display());
                    Ok(())
                } else {
                    Err("o arquivo chegou incompleto".into())
                };
            }
            Some(Ev::FalhaDownload(e)) => return Err(format!("o download falhou: {e}")),
            None => {}
        }

        // Transições por tempo.
        match &mut fase {
            Some(Fase::Buscando { ate }) if Instant::now() >= *ate => {
                let arquivos: usize = respostas.iter().map(|r| r.arquivos.len()).sum();
                println!("\nbusca: {} usuários responderam, {arquivos} arquivos", respostas.len());
                if !quer_baixar {
                    return if respostas.is_empty() {
                        Err("nenhum resultado".into())
                    } else {
                        Ok(())
                    };
                }
                let audio = ["flac", "mp3", "ogg", "opus", "m4a"];
                candidatos = respostas
                    .iter()
                    .filter(|r| r.vaga_livre && r.fila == 0)
                    .flat_map(|r| {
                        r.arquivos.iter().map(move |a| Candidato {
                            usuario: r.usuario.clone(),
                            arquivo: a.clone(),
                            velocidade: r.velocidade,
                        })
                    })
                    .filter(|c| {
                        audio.contains(&c.arquivo.extensao_do_nome().as_str())
                            && (500_000..80_000_000).contains(&c.arquivo.tamanho)
                    })
                    .collect();
                candidatos.sort_by_key(|c| std::cmp::Reverse(c.velocidade));
                let mut vistos = std::collections::HashSet::new();
                candidatos.retain(|c| vistos.insert(c.usuario.clone())); // um arquivo por usuário
                candidatos.truncate(6);
                if candidatos.is_empty() {
                    return Err("nenhum resultado com vaga livre e fila vazia".into());
                }
                std::fs::create_dir_all("downloads-prova").map_err(|e| e.to_string())?;
                fase = Some(Fase::Pedindo {
                    c: 0,
                    desde: Instant::now(),
                    token: None,
                });
                pedir(&candidatos[0], &mut saidas, &mut srv);
            }
            Some(Fase::Pedindo { c, desde, token }) if desde.elapsed() > TEMPO_POR_CANDIDATO => {
                println!("  {} não respondeu a tempo", candidatos[*c].usuario);
                *c += 1;
                *desde = Instant::now();
                *token = None;
                if *c >= candidatos.len() {
                    return Err("nenhum candidato enviou a tempo".into());
                }
                pedir(&candidatos[*c], &mut saidas, &mut srv);
            }
            _ => {}
        }
        if let Some(Fase::Pedindo { c, .. }) = &fase {
            let nome = candidatos[*c]
                .arquivo
                .caminho
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("arquivo")
                .to_string();
            let limpo: String = nome
                .chars()
                .map(|ch| {
                    if "<>:\"/\\|?*".contains(ch) || ch.is_control() {
                        '_'
                    } else {
                        ch
                    }
                })
                .collect();
            destino = PathBuf::from("downloads-prova").join(limpo);
        }
    }
}
