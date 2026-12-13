//! O que envios e downloads têm em comum: o registro de uma transferência e o envio de bytes com
//! limite de velocidade.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Identificador de uma transferência (estável enquanto o cliente roda e na lista gravada).
pub type IdTransf = u64;

/// Por que uma transferência parou sem terminar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Falha {
    /// cancelada aqui ou do outro lado
    Cancelada,
    UsuarioSaiu,
    /// o outro lado não respondeu a tempo (tenta de novo sozinho)
    TempoEsgotado,
    ConexaoFechada,
    /// arquivo local sumiu, sem permissão, disco cheio...
    ErroLocal(String),
    /// o outro lado recusou, com o motivo que mandou
    Recusada(String),
    /// barrada pelos filtros de download
    Filtrada,
    /// não deu para criar a pasta de destino
    PastaDestino(String),
}

impl Falha {
    pub fn texto(&self) -> String {
        match self {
            Self::Cancelada => "Cancelada".into(),
            Self::UsuarioSaiu => "Usuário saiu".into(),
            Self::TempoEsgotado => "Tempo esgotado".into(),
            Self::ConexaoFechada => "Conexão fechada".into(),
            Self::ErroLocal(e) => format!("Erro no arquivo local: {e}"),
            Self::Recusada(m) => format!("Recusada: {m}"),
            Self::Filtrada => "Filtrada".into(),
            Self::PastaDestino(e) => format!("Erro na pasta de destino: {e}"),
        }
    }
}

/// Prioridade na fila de envios.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prioridade {
    #[default]
    Normal,
    /// amigo com prioridade (ou todos os amigos, com "amigos primeiro")
    Amigo,
    /// usuário com privilégios no servidor
    Privilegiado,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoTransf {
    NaFila {
        prioridade: Prioridade,
        /// lugar na fila do outro lado (downloads) ou na nossa (envios), quando conhecido
        lugar: Option<u32>,
    },
    /// pedido feito, esperando resposta ou conexão
    Pedindo,
    Transferindo,
    Pausada,
    Concluida,
    Falhou(Falha),
}

impl EstadoTransf {
    pub fn ativa(&self) -> bool {
        matches!(self, Self::Pedindo | Self::Transferindo)
    }
    pub fn na_fila(&self) -> bool {
        matches!(self, Self::NaFila { .. })
    }
    pub fn terminada(&self) -> bool {
        matches!(self, Self::Concluida | Self::Falhou(_))
    }
}

/// Uma transferência (envio ou download).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transferencia {
    pub id: IdTransf,
    pub usuario: String,
    /// caminho virtual (como está na rede)
    pub caminho: String,
    /// envios: o arquivo real; downloads: a pasta de destino
    pub local: PathBuf,
    pub tamanho: u64,
    /// bytes já transferidos (posição no arquivo)
    pub feito: u64,
    /// bytes por segundo agora
    pub velocidade: u64,
    pub estado: EstadoTransf,
    /// segundos desde 1970 em que entrou na lista
    pub adicionada: u64,
    #[serde(skip)]
    pub token: Option<u32>,
    /// segundos gastos transferindo (soma das tentativas)
    pub segundos: u64,
    /// atributos de áudio vindos da busca (downloads)
    #[serde(default)]
    pub atributos: Vec<(u32, u32)>,
    /// downloads: o arquivo final, depois de concluído
    #[serde(default)]
    pub arquivo: Option<PathBuf>,
}

impl Transferencia {
    pub fn nome(&self) -> &str {
        self.caminho.rsplit('\\').next().unwrap_or(&self.caminho)
    }
    pub fn pasta(&self) -> &str {
        self.caminho.rsplit_once('\\').map_or("", |(p, _)| p)
    }
    pub fn progresso(&self) -> f32 {
        if self.tamanho == 0 {
            return if matches!(self.estado, EstadoTransf::Concluida) {
                1.0
            } else {
                0.0
            };
        }
        (self.feito as f64 / self.tamanho as f64).clamp(0.0, 1.0) as f32
    }
}

/// Limite de velocidade compartilhado: bytes por segundo para cada transferência (0: sem limite).
#[derive(Clone, Debug, Default)]
pub struct Limite(Arc<AtomicU64>);

impl Limite {
    pub fn definir(&self, bytes_por_segundo: u64) {
        self.0.store(bytes_por_segundo, Ordering::Relaxed);
    }
    pub fn valor(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Divide o limite total entre as transferências ativas, como o Nicotine+ (mínimo de 1 KiB/s cada).
pub fn limite_por_transferencia(kib: u32, ativas: usize, por_transferencia: bool) -> u64 {
    let total = u64::from(kib) * 1024;
    if total < 1024 {
        return 0;
    }
    if por_transferencia || ativas <= 1 {
        return total;
    }
    (total / ativas as u64).max(1024)
}

/// Mede a velocidade em janelas curtas.
#[derive(Debug)]
pub struct Medidor {
    inicio: Instant,
    bytes: u64,
    pub velocidade: u64,
}

impl Default for Medidor {
    fn default() -> Self {
        Self {
            inicio: Instant::now(),
            bytes: 0,
            velocidade: 0,
        }
    }
}

impl Medidor {
    pub fn somar(&mut self, n: u64) -> bool {
        self.bytes += n;
        let dt = self.inicio.elapsed();
        if dt >= Duration::from_millis(500) {
            self.velocidade = (self.bytes as f64 / dt.as_secs_f64()) as u64;
            self.bytes = 0;
            self.inicio = Instant::now();
            return true;
        }
        false
    }
}

/// Segura o ritmo para não passar do limite (janela de 1/4 s).
#[derive(Debug)]
pub struct Ritmo {
    inicio: Instant,
    bytes: u64,
}

impl Default for Ritmo {
    fn default() -> Self {
        Self {
            inicio: Instant::now(),
            bytes: 0,
        }
    }
}

impl Ritmo {
    pub async fn esperar(&mut self, n: u64, limite: u64) {
        if limite == 0 {
            self.bytes = 0;
            self.inicio = Instant::now();
            return;
        }
        self.bytes += n;
        let janela = Duration::from_millis(250);
        let cota = (limite / 4).max(1);
        if self.bytes >= cota {
            let devido = Duration::from_secs_f64(self.bytes as f64 / limite as f64);
            let passou = self.inicio.elapsed();
            if devido > passou {
                tokio::time::sleep(devido - passou).await;
            }
            self.bytes = 0;
            self.inicio = Instant::now();
        } else if self.inicio.elapsed() > janela * 4 {
            self.bytes = 0;
            self.inicio = Instant::now();
        }
    }
}

/// Tamanho do bloco: menor quando o limite é baixo, para o ritmo ficar suave.
pub fn bloco(limite: u64) -> usize {
    if limite == 0 {
        return 128 * 1024;
    }
    ((limite / 8) as usize).clamp(1024, 128 * 1024)
}

/// Manda o arquivo pela conexão F a partir de `offset`. `progresso` recebe (posição, velocidade).
/// Termina quando o outro lado fecha depois de receber tudo.
pub async fn enviar_arquivo(
    mut conexao: TcpStream,
    caminho: PathBuf,
    offset: u64,
    tamanho: u64,
    limite: Limite,
    mut progresso: impl FnMut(u64, u64),
) -> Result<(), Falha> {
    if offset > tamanho {
        return Err(Falha::Recusada(format!("posição {offset} além do fim")));
    }
    let mut f = tokio::fs::File::open(&caminho)
        .await
        .map_err(|e| Falha::ErroLocal(e.to_string()))?;
    f.seek(std::io::SeekFrom::Start(offset))
        .await
        .map_err(|e| Falha::ErroLocal(e.to_string()))?;
    let mut pos = offset;
    let mut medidor = Medidor::default();
    let mut ritmo = Ritmo::default();
    let mut buf = vec![0u8; 128 * 1024];
    while pos < tamanho {
        let lim = limite.valor();
        let quer = bloco(lim).min((tamanho - pos) as usize);
        let n = f
            .read(&mut buf[..quer])
            .await
            .map_err(|e| Falha::ErroLocal(e.to_string()))?;
        if n == 0 {
            return Err(Falha::ErroLocal("o arquivo diminuiu durante o envio".into()));
        }
        // quem baixa parou de ler (conexão viva, buffer cheio): não prende o envio para sempre
        match tokio::time::timeout(SEM_BYTES, conexao.write_all(&buf[..n])).await {
            Ok(r) => r.map_err(|_| Falha::ConexaoFechada)?,
            Err(_) => return Err(Falha::TempoEsgotado),
        }
        pos += n as u64;
        if medidor.somar(n as u64) {
            progresso(pos, medidor.velocidade);
        }
        ritmo.esperar(n as u64, lim).await;
    }
    progresso(pos, medidor.velocidade);
    let _ = conexao.flush().await;
    // espera o outro lado fechar (confirma que recebeu); quem baixa fecha ao completar
    let mut lixo = [0u8; 64];
    let _ = tokio::time::timeout(Duration::from_secs(60), async {
        while let Ok(n) = conexao.read(&mut lixo).await {
            if n == 0 {
                break;
            }
        }
    })
    .await;
    Ok(())
}

/// Recebe o arquivo pela conexão F no incompleto: continua de onde parou (ou do zero, com
/// `truncar`), diz a posição a quem envia e lê até o fim. `inicio` recebe a posição de partida.
pub async fn receber_arquivo(
    conexao: TcpStream,
    incompleto: PathBuf,
    tamanho: u64,
    truncar: bool,
    limite: Limite,
    inicio: impl FnOnce(u64),
    progresso: impl FnMut(u64, u64),
) -> Result<(), Falha> {
    receber_com_espera(
        conexao, incompleto, tamanho, truncar, limite, inicio, progresso, SEM_BYTES,
    )
    .await
}

/// Quanto tempo sem um byte, com a conexão aberta, até desistir (o incompleto fica e a próxima
/// tentativa continua de onde parou). Antes, quem enviava e parava sem fechar prendia o download.
pub const SEM_BYTES: Duration = Duration::from_secs(60);

#[allow(clippy::too_many_arguments)]
async fn receber_com_espera(
    mut conexao: TcpStream,
    incompleto: PathBuf,
    tamanho: u64,
    truncar: bool,
    limite: Limite,
    inicio: impl FnOnce(u64),
    mut progresso: impl FnMut(u64, u64),
    espera: Duration,
) -> Result<(), Falha> {
    use tokio::io::AsyncWriteExt as _;
    if let Some(d) = incompleto.parent() {
        tokio::fs::create_dir_all(d)
            .await
            .map_err(|e| Falha::PastaDestino(e.to_string()))?;
    }
    let mut f = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&incompleto)
        .await
        .map_err(|e| Falha::PastaDestino(e.to_string()))?;
    if truncar {
        f.set_len(0).await.map_err(|e| Falha::ErroLocal(e.to_string()))?;
    }
    let mut pos = f.metadata().await.map_err(|e| Falha::ErroLocal(e.to_string()))?.len();
    if pos > tamanho {
        // incompleto maior que o arquivo: não serve, recomeça
        f.set_len(0).await.map_err(|e| Falha::ErroLocal(e.to_string()))?;
        pos = 0;
    }
    inicio(pos);
    if pos >= tamanho {
        return Ok(());
    }
    conexao
        .write_all(&pos.to_le_bytes())
        .await
        .map_err(|_| Falha::ConexaoFechada)?;
    let mut medidor = Medidor::default();
    let mut ritmo = Ritmo::default();
    let mut buf = vec![0u8; 128 * 1024];
    while pos < tamanho {
        let lim = limite.valor();
        let quer = bloco(lim).min((tamanho - pos) as usize);
        let n = match tokio::time::timeout(espera, conexao.read(&mut buf[..quer])).await {
            Ok(r) => r.map_err(|_| Falha::ConexaoFechada)?,
            Err(_) => {
                let _ = f.flush().await;
                return Err(Falha::TempoEsgotado);
            }
        };
        if n == 0 {
            let _ = f.flush().await;
            return Err(Falha::ConexaoFechada);
        }
        f.write_all(&buf[..n])
            .await
            .map_err(|e| Falha::ErroLocal(e.to_string()))?;
        pos += n as u64;
        if medidor.somar(n as u64) {
            progresso(pos, medidor.velocidade);
        }
        ritmo.esperar(n as u64, lim).await;
    }
    f.flush().await.map_err(|e| Falha::ErroLocal(e.to_string()))?;
    f.sync_all().await.map_err(|e| Falha::ErroLocal(e.to_string()))?;
    progresso(pos, medidor.velocidade);
    Ok(())
}

pub fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn divisao_do_limite() {
        assert_eq!(limite_por_transferencia(0, 3, false), 0);
        assert_eq!(limite_por_transferencia(300, 1, false), 300 * 1024);
        assert_eq!(limite_por_transferencia(300, 3, false), 100 * 1024);
        assert_eq!(limite_por_transferencia(300, 3, true), 300 * 1024);
        assert_eq!(limite_por_transferencia(2, 10, false), 1024);
    }

    #[tokio::test]
    async fn quem_envia_parado_no_meio_nao_prende_o_download() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let end = l.local_addr().unwrap();
        // quem envia: lê a posição, manda 100 KB de 1 MB e fica calado com a conexão aberta
        let par = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut pos = [0u8; 8];
            s.read_exact(&mut pos).await.unwrap();
            s.write_all(&vec![7u8; 100_000]).await.unwrap();
            tokio::time::sleep(Duration::from_secs(30)).await;
            drop(s);
        });
        let dir = std::env::temp_dir().join(format!("slsk-parado-{}", std::process::id()));
        let inc = dir.join("f.incompleto");
        let _ = std::fs::remove_file(&inc);
        let c = TcpStream::connect(end).await.unwrap();
        let t = Instant::now();
        let r = receber_com_espera(
            c,
            inc.clone(),
            1_000_000,
            false,
            Limite::default(),
            |_| {},
            |_, _| {},
            Duration::from_millis(500),
        )
        .await;
        assert_eq!(r, Err(Falha::TempoEsgotado));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        // o que chegou fica para a próxima tentativa continuar
        assert_eq!(std::fs::metadata(&inc).unwrap().len(), 100_000);
        par.abort();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn ritmo_segura_a_velocidade() {
        let mut r = Ritmo::default();
        let t = Instant::now();
        // 64 KiB a 128 KiB/s: ~0,5 s
        for _ in 0..16 {
            r.esperar(4096, 128 * 1024).await;
        }
        let dt = t.elapsed();
        assert!(dt >= Duration::from_millis(400), "{dt:?}");
        assert!(dt < Duration::from_millis(1500), "{dt:?}");
    }
}
