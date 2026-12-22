//! O mundo de fora, falso: um proxy HTTP que corta, demora ou derruba, e um servidor Soulseek em processo.
//! Nada sai do PC.

use std::io::Write as _;
use std::time::Duration;

/// Um proxy HTTP falso: "cortada" fecha na hora, "lenta" segura a conexão, "perda" derruba metade no meio.
/// Nunca conecta a lugar nenhum: nada sai do PC.
pub(super) fn proxy_falso(modo: &str) -> Option<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    let porta = l.local_addr().ok()?.port();
    let lento = modo == "lenta";
    let perda = modo == "perda";
    std::thread::spawn(move || {
        for (n, c) in l.incoming().flatten().enumerate() {
            std::thread::spawn(move || {
                use std::io::Read as _;
                let mut c = c;
                let mut b = [0u8; 2048];
                let _ = c.read(&mut b);
                if lento {
                    // no executor de teste a tarefa de fundo roda na linha principal: a demora é encurtada
                    std::thread::sleep(Duration::from_secs(2));
                } else if perda && n % 2 == 1 {
                    let _ = c.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n\x16\x03\x01garbage");
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
        }
    });
    Some(porta)
}

pub(super) fn soulseek_falso(locais: &engine::Locais) -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let servidor = rt
        .block_on(slsk_net::falso::ServidorFalso::iniciar())
        .map_err(|e| e.to_string())?;
    servidor.conta("bancada", "bancada");
    let mut cfg = engine::config::Config::ler(&locais.config).map_err(|e| e.to_string())?;
    cfg.soulseek.ligado = true;
    cfg.soulseek.servidor = "127.0.0.1".into();
    cfg.soulseek.porta_servidor = servidor.porta();
    cfg.soulseek.usuario = "bancada".into();
    cfg.soulseek.interface = "127.0.0.1".into();
    cfg.soulseek.mapear_porta = false;
    cfg.gravar(&locais.config).map_err(|e| e.to_string())?;
    // vivos até o fim do processo
    std::mem::forget(servidor);
    std::mem::forget(rt);
    Ok(())
}
