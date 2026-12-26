//! Logs em arquivo diário rotativo, guardando os últimos N dias, e também na saída de erro quando
//! a CLI pede.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::format::{FormatEvent, FormatFields, Writer};
use tracing_subscriber::prelude::*;

pub const PREFIXO: &str = "audiophile";

/// A linha do arquivo do dia, com a mesma limpeza da trilha: nenhum nome fica no disco.
struct Limpa;

impl<S, N> FormatEvent<S, N> for Limpa
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _: &fmt::FmtContext<'_, S, N>,
        mut w: Writer<'_>,
        ev: &tracing::Event<'_>,
    ) -> std::fmt::Result {
        let m = ev.metadata();
        writeln!(
            w,
            "{} {:>5} {}: {}",
            jiff::Timestamp::now()
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M:%S%.3f"),
            m.level(),
            m.target(),
            crate::trilha::limpa(ev)
        )
    }
}

/// Liga os logs. Guarde o retorno até o fim do programa: soltá-lo descarrega o que falta.
/// `AUDIOPHILE_LOG` (sintaxe do `tracing`) sobrepõe o nível da configuração.
pub fn ligar(dir: &Path, nivel: &str, dias: usize, na_tela: bool) -> std::io::Result<WorkerGuard> {
    std::fs::create_dir_all(dir)?;
    // antes da primeira linha: os códigos dela já são os desta instalação
    feedback::codigo::ligar(dir);
    let arquivo = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(PREFIXO)
        .filename_suffix("log")
        .max_log_files(dias.max(1))
        .build(dir)
        .map_err(std::io::Error::other)?;
    let (escritor, guarda) = tracing_appender::non_blocking(arquivo);
    let filtro = || EnvFilter::try_from_env("AUDIOPHILE_LOG").unwrap_or_else(|_| EnvFilter::new(nivel));
    let tela = na_tela.then(|| fmt::layer().with_writer(std::io::stderr).with_target(false).compact());
    // segunda chamada no mesmo processo (testes) não é erro
    let _ = tracing_subscriber::registry()
        .with(
            fmt::layer()
                .event_format(Limpa)
                .with_writer(escritor)
                .with_ansi(false)
                .with_filter(filtro()),
        )
        .with(tela.with_filter(filtro()))
        // a trilha guarda o detalhe mesmo com o arquivo no nível normal
        .with(crate::trilha::Camada.with_filter(crate::trilha::filtro()))
        .try_init();
    Ok(guarda)
}
