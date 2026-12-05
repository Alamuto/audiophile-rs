//! O que o app Android enxerga do núcleo (UniFFI).
//!
//! Prova 5 da R0: tipos do núcleo atravessando para o Kotlin, um comando checado contra as
//! permissões, notícias do núcleo chegando ao Kotlin a partir de threads do Rust, e o receptor iroh
//! da prova 4 rodando dentro do celular.

use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use core_model::{Command, Permission, RequestState, SearchKind, Tone};
use sync as _;

uniffi::setup_scaffolding!();

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "mobile-ffi";

/// Um só runtime para o núcleo inteiro; o Kotlin espera os resultados por corrotina.
static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("nucleo")
        .enable_all()
        .build()
        .expect("runtime do núcleo")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Tom {
    Ok,
    Atencao,
    Erro,
    Andamento,
    Cancelado,
}

impl From<Tone> for Tom {
    fn from(t: Tone) -> Self {
        match t {
            Tone::Ok => Tom::Ok,
            Tone::Warn => Tom::Atencao,
            Tone::Error => Tom::Erro,
            Tone::Busy => Tom::Andamento,
            Tone::Off => Tom::Cancelado,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EstadoPedido {
    /// Nome no contrato (`baixando`, `no_celular`...).
    pub nome: String,
    pub tom: Tom,
}

impl From<RequestState> for EstadoPedido {
    fn from(s: RequestState) -> Self {
        Self {
            nome: s.wire_name().into(),
            tom: s.tone().into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Permissao {
    Pedir,
    ControleRemoto,
    Receber,
    Admin,
}

impl From<Permission> for Permissao {
    fn from(p: Permission) -> Self {
        match p {
            Permission::Request => Permissao::Pedir,
            Permission::RemoteControl => Permissao::ControleRemoto,
            Permission::Receive => Permissao::Receber,
            Permission::Admin => Permissao::Admin,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Comando {
    Tocar,
    Pausar,
    Volume { valor: f32 },
    BuscarAlbum { termo: String },
    Cancelar { id: u64 },
}

impl From<Comando> for Command {
    fn from(c: Comando) -> Self {
        match c {
            Comando::Tocar => Command::Play,
            Comando::Pausar => Command::Pause,
            Comando::Volume { valor } => Command::SetVolume(valor),
            Comando::BuscarAlbum { termo } => Command::Search {
                query: termo,
                kind: SearchKind::Album,
            },
            Comando::Cancelar { id } => Command::CancelRequest { id },
        }
    }
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ErroNucleo {
    #[error("este aparelho não tem a permissão {precisa:?}")]
    SemPermissao { precisa: Permissao },
    #[error("iroh: {detalhe}")]
    Iroh { detalhe: String },
}

/// Uma transferência recebida pelo iroh (andamento ou fim).
#[derive(Debug, Clone, uniffi::Record)]
pub struct Transferencia {
    pub de: String,
    pub bytes: u64,
    pub total: u64,
    pub segundos: f64,
    /// "direto" ou "relay", com o RTT.
    pub caminho: String,
    /// Preenchido no fim: o BLAKE3 de tudo que chegou, em hexadecimal.
    pub blake3: Option<String>,
}

/// O Kotlin implementa; o núcleo chama de qualquer thread.
#[uniffi::export(with_foreign)]
pub trait Ouvinte: Send + Sync {
    fn pedido_mudou(&self, id: u64, estado: EstadoPedido);
    fn transferencia(&self, t: Transferencia);
}

#[uniffi::export]
pub fn versao() -> String {
    format!("audiophile-nucleo {}", env!("CARGO_PKG_VERSION"))
}

#[uniffi::export]
pub fn estados() -> Vec<EstadoPedido> {
    RequestState::ALL.iter().map(|&s| s.into()).collect()
}

/// A mesma regra que o computador aplica: o comando passa se o aparelho tiver a permissão exigida.
#[uniffi::export]
pub fn autorizar(comando: Comando, permissoes: Vec<Permissao>) -> Result<Permissao, ErroNucleo> {
    let precisa: Permissao = Command::from(comando).required_permission().into();
    if permissoes.contains(&precisa) {
        Ok(precisa)
    } else {
        Err(ErroNucleo::SemPermissao { precisa })
    }
}

/// Ida e volta vazia, para medir o custo de uma chamada Kotlin → Rust.
#[uniffi::export]
pub fn eco(x: u64) -> u64 {
    x
}

/// Percorre o caminho feliz de um pedido, avisando o Kotlin a cada passo (de uma thread do Rust).
#[uniffi::export]
pub fn simular_pedido(id: u64, passo_ms: u64, ouvinte: Arc<dyn Ouvinte>) {
    use RequestState::*;
    RT.spawn(async move {
        for s in [
            Novo,
            Buscando,
            Escolhendo,
            NaFila,
            Baixando,
            Verificando,
            Importando,
            Sincronizando,
            NoCelular,
        ] {
            ouvinte.pedido_mudou(id, s.into());
            tokio::time::sleep(Duration::from_millis(passo_ms)).await;
        }
    });
}

// ---- prova 4, lado do celular ------------------------------------------------------------------

const ALPN: &[u8] = b"audiophile/prova4/1";

fn caminho(conn: &iroh::endpoint::Connection) -> String {
    match conn.paths().iter().find(|p| p.is_selected()) {
        Some(p) => format!(
            "{}, RTT {:.0} ms",
            if p.is_relay() { "relay" } else { "direto" },
            p.rtt().as_secs_f64() * 1000.0
        ),
        None => "sem caminho".into(),
    }
}

#[derive(Clone)]
struct Protocolo(Arc<dyn Ouvinte>);

impl std::fmt::Debug for Protocolo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Protocolo")
    }
}

impl iroh::protocol::ProtocolHandler for Protocolo {
    async fn accept(&self, conn: iroh::endpoint::Connection) -> Result<(), iroh::protocol::AcceptError> {
        use iroh::protocol::AcceptError;
        let de = conn.remote_id().fmt_short().to_string();
        let (mut envio, mut recepcao) = conn.accept_bi().await?;
        let mut cab = [0u8; 8];
        recepcao.read_exact(&mut cab).await.map_err(AcceptError::from_err)?;
        let total = u64::from_le_bytes(cab);
        let mut h = blake3::Hasher::new();
        let mut buf = vec![0u8; 1 << 20];
        let (t0, mut aviso) = (Instant::now(), Instant::now());
        let mut bytes = 0u64;
        let relatorio = |bytes, blake3| Transferencia {
            de: de.clone(),
            bytes,
            total,
            segundos: t0.elapsed().as_secs_f64(),
            caminho: caminho(&conn),
            blake3,
        };
        while bytes < total {
            let falta = (total - bytes).min(buf.len() as u64) as usize;
            match recepcao.read(&mut buf[..falta]).await.map_err(AcceptError::from_err)? {
                Some(n) => {
                    h.update(&buf[..n]);
                    bytes += n as u64;
                }
                None => break,
            }
            if aviso.elapsed() > Duration::from_millis(200) {
                self.0.transferencia(relatorio(bytes, None));
                aviso = Instant::now();
            }
        }
        let resumo = h.finalize();
        envio
            .write_all(resumo.as_bytes())
            .await
            .map_err(AcceptError::from_err)?;
        envio.finish()?;
        self.0
            .transferencia(relatorio(bytes, Some(resumo.to_hex().to_string())));
        conn.closed().await;
        Ok(())
    }
}

/// Ponto iroh do celular, aceitando a transferência de teste da prova 4.
#[derive(uniffi::Object)]
pub struct Receptor {
    router: iroh::protocol::Router,
}

#[uniffi::export]
impl Receptor {
    /// Chave pública deste aparelho: é tudo que o outro lado precisa para chegar aqui.
    pub fn chave(&self) -> String {
        self.router.endpoint().id().to_string()
    }

    pub async fn fechar(&self) {
        let r = self.router.clone();
        let _ = RT.spawn(async move { r.shutdown().await }).await;
    }
}

#[uniffi::export]
pub async fn abrir_receptor(ouvinte: Arc<dyn Ouvinte>) -> Result<Arc<Receptor>, ErroNucleo> {
    RT.spawn(async move {
        let ep = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
            .bind()
            .await
            .map_err(|e| ErroNucleo::Iroh { detalhe: e.to_string() })?;
        let router = iroh::protocol::Router::builder(ep)
            .accept(ALPN, Protocolo(ouvinte))
            .spawn();
        router.endpoint().online().await;
        Ok(Arc::new(Receptor { router }))
    })
    .await
    .map_err(|e| ErroNucleo::Iroh { detalhe: e.to_string() })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estados_e_tons_atravessam() {
        let e = estados();
        assert_eq!(e.len(), 17);
        assert_eq!(
            e[12],
            EstadoPedido {
                nome: "concluido".into(),
                tom: Tom::Ok
            }
        );
    }

    #[test]
    fn permissao_e_checada_no_nucleo() {
        assert_eq!(
            autorizar(Comando::Pausar, vec![Permissao::ControleRemoto]).unwrap(),
            Permissao::ControleRemoto
        );
        assert!(matches!(
            autorizar(Comando::BuscarAlbum { termo: "x".into() }, vec![Permissao::Receber]),
            Err(ErroNucleo::SemPermissao {
                precisa: Permissao::Pedir
            })
        ));
    }
}
