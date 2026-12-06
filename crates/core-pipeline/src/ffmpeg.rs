//! ffmpeg opcional (R-D9): só para o que o decodificador interno não lê (APE, WMA, DSD…). Nunca é
//! obrigatório; sem ele, esses formatos passam sem verificação e a esteira avisa.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Onde está o ffmpeg: a pasta do app primeiro (baixado sob demanda), depois o PATH.
pub fn achar() -> Option<PathBuf> {
    static ACHADO: OnceLock<Option<PathBuf>> = OnceLock::new();
    ACHADO
        .get_or_init(|| {
            let nome = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
            let local = std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("Audiophile").join("ferramentas").join(nome));
            local.filter(|p| p.is_file()).or_else(|| {
                std::env::var_os("PATH")
                    .and_then(|path| std::env::split_paths(&path).map(|d| d.join(nome)).find(|p| p.is_file()))
            })
        })
        .clone()
}

/// Roda o ffmpeg sem janela e devolve (código, stderr). Para no meio se `cancelar` ligar.
pub fn rodar(ffmpeg: &Path, args: &[&std::ffi::OsStr], cancelar: &AtomicBool) -> std::io::Result<(i32, String)> {
    let mut v: Vec<&std::ffi::OsStr> = ["-nostdin", "-hide_banner", "-v", "error"]
        .iter()
        .map(std::ffi::OsStr::new)
        .collect();
    v.extend_from_slice(args);
    rodar_cru(ffmpeg, &v, cancelar)
}

/// Como [`rodar`], com os argumentos exatamente como vêm (o chamador escolhe o nível do log).
pub fn rodar_cru(ffmpeg: &Path, args: &[&std::ffi::OsStr], cancelar: &AtomicBool) -> std::io::Result<(i32, String)> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(args);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut filho = cmd.spawn()?;
    let mut stderr = filho.stderr.take();
    let leitor = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr.as_mut() {
            use std::io::Read;
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    loop {
        if let Some(st) = filho.try_wait()? {
            let err = leitor.join().unwrap_or_default();
            return Ok((st.code().unwrap_or(-1), err));
        }
        if cancelar.load(Ordering::Relaxed) {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelado"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Primeira linha útil do stderr do ffmpeg, para mostrar ao usuário.
pub fn linha_de_erro(stderr: &str) -> String {
    stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}
