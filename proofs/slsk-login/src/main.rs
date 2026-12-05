//! Prova 3 da R0, parte 1: login real no servidor do Soulseek com o protocolo próprio (`slsk-proto`).
//!
//! Você digita o usuário e a senha aqui; a senha não aparece na tela, não é gravada em lugar nenhum e só
//! vai para o servidor do Soulseek, como em qualquer cliente. O app se identifica como cliente
//! experimental (versão 177/1), sem se passar pelo Nicotine+ nem por outro cliente.

use std::io::{BufRead, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use slsk_proto::servidor::{self, RespostaLogin, codigo};
use slsk_proto::{DecodeError, Reader, split_frame};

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
    println!(
        "Prova de login no Soulseek (Audiophile, cliente experimental {}/{})",
        servidor::VERSAO_MAJOR,
        servidor::VERSAO_MINOR
    );
    println!("Use a sua conta de sempre. A senha não aparece enquanto você digita.\n");
    print!("Usuário: ");
    std::io::stdout().flush().ok();
    let mut usuario = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut usuario)
        .map_err(|e| e.to_string())?;
    let usuario = usuario.trim().to_string();
    if usuario.is_empty() {
        return Err("usuário vazio".into());
    }
    let senha = rpassword::prompt_password("Senha: ").map_err(|e| e.to_string())?;

    let (host, porta) = servidor::SERVIDOR;
    let endereco = (host, porta)
        .to_socket_addrs()
        .map_err(|e| format!("não achei {host}: {e}"))?
        .next()
        .ok_or("o servidor não tem endereço")?;
    println!("\nconectando a {host}:{porta} ({endereco})…");
    let t0 = Instant::now();
    let mut conexao =
        TcpStream::connect_timeout(&endereco, Duration::from_secs(10)).map_err(|e| format!("conectar: {e}"))?;
    conexao.set_read_timeout(Some(Duration::from_millis(500))).ok();
    conexao.set_nodelay(true).ok();
    conexao
        .write_all(&servidor::login(&usuario, &senha))
        .map_err(|e| format!("enviar login: {e}"))?;
    drop(senha);

    let mut buffer: Vec<u8> = Vec::new();
    let mut pedaco = [0u8; 64 * 1024];
    let mut aceito = false;
    let mut vistas: Vec<(u32, usize)> = Vec::new();
    let fim = Instant::now() + Duration::from_secs(8);
    while Instant::now() < fim {
        match conexao.read(&mut pedaco) {
            Ok(0) => {
                println!("o servidor fechou a conexão");
                break;
            }
            Ok(n) => buffer.extend_from_slice(&pedaco[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(format!("ler: {e}")),
        }
        loop {
            let (cod, corpo, consumidos) = match split_frame(&buffer) {
                Ok(x) => x,
                Err(DecodeError::Incomplete) => break,
                Err(e) => return Err(format!("mensagem inválida do servidor: {e:?}")),
            };
            let corpo = corpo.to_vec();
            buffer.drain(..consumidos);
            vistas.push((cod, corpo.len()));
            match cod {
                codigo::LOGIN => match RespostaLogin::ler(&corpo).map_err(|e| format!("{e:?}"))? {
                    RespostaLogin::Aceito {
                        mensagem_do_dia,
                        ip,
                        apoiador,
                    } => {
                        aceito = true;
                        println!("LOGIN ACEITO em {} ms", t0.elapsed().as_millis());
                        println!(
                            "  seu IP público visto pelo servidor: {}.{}.{}.{}",
                            ip[0], ip[1], ip[2], ip[3]
                        );
                        if let Some(a) = apoiador {
                            println!("  conta com privilégios: {}", if a { "sim" } else { "não" });
                        }
                        let motd: String = mensagem_do_dia.chars().take(200).collect();
                        println!("  mensagem do servidor: {}", motd.replace('\n', " "));
                        // Porta de escuta (a prova não aceita conexões; a parte 2, de busca, vai aceitar).
                        conexao.write_all(&servidor::set_wait_port(2234)).ok();
                    }
                    RespostaLogin::Recusado { motivo, detalhe } => {
                        println!(
                            "LOGIN RECUSADO: {} ({motivo}){}",
                            servidor::explicar_recusa(&motivo),
                            detalhe.map(|d| format!(": {d}")).unwrap_or_default()
                        );
                        return Err("login recusado".into());
                    }
                },
                codigo::ROOM_LIST => {
                    let salas = Reader::new(&corpo).u32().unwrap_or(0);
                    println!("  lista de salas: {salas} salas públicas");
                }
                codigo::PRIVILEGED_USERS => {
                    let n = Reader::new(&corpo).u32().unwrap_or(0);
                    println!("  usuários com privilégios na rede: {n}");
                }
                codigo::RELOGGED => {
                    println!("  o servidor encerrou esta sessão porque a conta entrou em outro lugar");
                    break;
                }
                _ => {}
            }
        }
    }
    println!("\nmensagens recebidas do servidor:");
    for (cod, tamanho) in &vistas {
        println!("  {cod:>4} {:<22} {tamanho} bytes", servidor::nome(*cod));
    }
    let _ = conexao.shutdown(std::net::Shutdown::Both);
    if aceito {
        println!("\nresultado: protocolo próprio fez login e conversou com o servidor real. Sessão encerrada.");
        Ok(())
    } else {
        Err("o servidor não respondeu ao login a tempo".into())
    }
}
