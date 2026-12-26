//! Ler o corpo de um download sem ficar preso a uma conexão que parou.
//!
//! Um prazo para o corpo inteiro não serve: o que é folgado para uma conexão lenta é uma eternidade para uma que
//! morreu. O que conta é há quanto tempo não chega nada.

use std::io::{Error, ErrorKind, Read, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

/// Sem chegar nada por este tempo, o download falha.
pub(crate) const PARADO: Duration = Duration::from_secs(60);
const PEDACO: usize = 256 * 1024;

pub(crate) struct Partes {
    rx: Receiver<Result<Vec<u8>>>,
    parado: Duration,
}

impl Partes {
    /// Lê em outra linha, que acaba quando a leitura acabar, falhar ou ninguém mais quiser o resto. Presa numa
    /// conexão morta, ela só sai com o prazo do corpo, que o agente precisa ter.
    pub(crate) fn de(mut r: impl Read + Send + 'static, parado: Duration) -> Self {
        let (tx, rx) = sync_channel(4);
        let _ = feedback::trilha::em_fundo("leitura", move || {
            loop {
                let mut b = vec![0u8; PEDACO];
                let lido = match r.read(&mut b) {
                    Ok(n) => {
                        b.truncate(n);
                        Ok(b)
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => Err(e),
                };
                let fim = lido.as_ref().map_or(true, Vec::is_empty);
                if tx.send(lido).is_err() || fim {
                    return;
                }
            }
        });
        Partes { rx, parado }
    }

    /// O próximo pedaço; `None` no fim. Cancelado, o erro é `Interrupted`; parado, `TimedOut`.
    pub(crate) fn proxima(&mut self, cancelar: Option<&AtomicBool>) -> Result<Option<Vec<u8>>> {
        let ate = Instant::now() + self.parado;
        loop {
            if cancelar.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(ErrorKind::Interrupted.into());
            }
            let falta = ate.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(falta.min(Duration::from_millis(200))) {
                Ok(b) => return b.map(|b| (!b.is_empty()).then_some(b)),
                Err(RecvTimeoutError::Timeout) if falta.is_zero() => {
                    return Err(Error::new(
                        ErrorKind::TimedOut,
                        i18n::tr!("o download parou: não chegou nada por um minuto"),
                    ));
                }
                Err(RecvTimeoutError::Timeout) => {}
                // a linha caiu sem dizer o fim: o que chegou não é o arquivo inteiro
                Err(RecvTimeoutError::Disconnected) => return Err(ErrorKind::UnexpectedEof.into()),
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Entrega `n` pedaços com uma pausa antes de cada um e depois faz o que mandarem.
    struct Lento(u32, Duration, bool);
    impl Read for Lento {
        fn read(&mut self, b: &mut [u8]) -> Result<usize> {
            if self.0 == 0 {
                if self.2 {
                    std::thread::sleep(Duration::from_secs(30));
                }
                return Ok(0);
            }
            self.0 -= 1;
            std::thread::sleep(self.1);
            b[0] = 7;
            Ok(1)
        }
    }

    #[test]
    fn devagar_chega_ao_fim_e_parado_falha() {
        let parado = Duration::from_millis(1500);
        // ao todo passa do prazo, mas nunca fica parado tanto tempo
        let mut p = Partes::de(Lento(10, Duration::from_millis(200), false), parado);
        let mut n = 0;
        while let Some(b) = p.proxima(None).unwrap() {
            n += b.len();
        }
        assert_eq!(n, 10);
        let mut p = Partes::de(Lento(1, Duration::ZERO, true), parado);
        assert_eq!(p.proxima(None).unwrap().unwrap(), [7]);
        let t = Instant::now();
        assert_eq!(p.proxima(None).unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(t.elapsed() < Duration::from_secs(20));
        // cancelar não espera o prazo
        let mut p = Partes::de(Lento(0, Duration::ZERO, true), PARADO);
        let e = p.proxima(Some(&AtomicBool::new(true))).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::Interrupted);
    }
}
