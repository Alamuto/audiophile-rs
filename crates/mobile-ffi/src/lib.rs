//! O que o app Android enxerga do núcleo (UniFFI).
//!
//! Prova 5 da R0: tipos do núcleo atravessando para o Kotlin, um comando checado contra as
//! permissões, notícias do núcleo chegando ao Kotlin a partir de threads do Rust, e o receptor iroh
//! da prova 4 rodando dentro do celular.

use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use core_model::{Command, Permission, RequestState, SearchKind, Tone};

uniffi::setup_scaffolding!();

#[cfg(target_os = "android")]
mod contexto;
pub mod ouvir;
mod relatos;

pub mod biblioteca;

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
    Ouvir,
    Admin,
}

impl From<Permission> for Permissao {
    fn from(p: Permission) -> Self {
        match p {
            Permission::Request => Permissao::Pedir,
            Permission::RemoteControl => Permissao::ControleRemoto,
            Permission::Receive => Permissao::Receber,
            Permission::Listen => Permissao::Ouvir,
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

/// A chave com que o PC e o celular reconhecem o mesmo disco (1.0.1, ver `sync::manifesto`).
#[uniffi::export]
pub fn chave_album(artista: String, album: String) -> String {
    sync::manifesto::chave_aproximada(&artista, &album)
}

#[uniffi::export]
pub fn versao() -> String {
    format!("audiophile-nucleo {}", env!("CARGO_PKG_VERSION"))
}

/// Pela resposta do `eu` do PC: "" se os dois conversam, "celular" ou "pc" para o lado que tem de atualizar.
#[uniffi::export]
pub fn quem_atualizar(eu: String) -> String {
    let v: serde_json::Value = serde_json::from_str(&eu).unwrap_or_default();
    sync::protocolo::quem_atualiza(v.get("api").and_then(serde_json::Value::as_u64))
        .unwrap_or_default()
        .to_owned()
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

// ---- o aparelho (R5.6): a API que o app do celular usa ------------------------------------------
//
// O mesmo caminho do `audiophile aparelho` (`sync::celular`): a pasta do app guarda a identidade, o PC
// pareado, a fila sem rede e o cursor dos eventos. As operações vão como o JSON do fio
// (`{"op": "estado"}`, `{"op": "pedir", "consulta": "..."}`), para o app usar as mesmas rotas da API v1
// sem um tipo por operação; as respostas voltam em JSON.

/// Como o aparelho chega ao PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RedeAparelho {
    /// O normal: direto quando dá, relay quando não dá.
    Internet,
    /// Só pelo relay (diagnóstico).
    SoRelay,
    /// Só pela rede local, nos endereços dados.
    Local,
    /// Como `Local`, escutando só em 127.0.0.1 e ::1 (testes: o firewall do Windows não pergunta nada).
    Loopback,
}

impl From<RedeAparelho> for sync::ponto::Rede {
    fn from(r: RedeAparelho) -> Self {
        match r {
            RedeAparelho::Internet => Self::Internet,
            RedeAparelho::SoRelay => Self::SoRelay,
            RedeAparelho::Local => Self::Local,
            RedeAparelho::Loopback => Self::Loopback,
        }
    }
}

/// O erro do PC (ou do caminho até ele), com o código do contrato (`pending_approval`, `revoked`,
/// `unavailable`...).
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ErroAparelho {
    #[error("{codigo}: {mensagem}")]
    Remoto {
        codigo: String,
        mensagem: String,
        /// Vale tentar de novo depois.
        repetir: bool,
    },
}

impl From<sync::protocolo::ErroRemoto> for ErroAparelho {
    fn from(e: sync::protocolo::ErroRemoto) -> Self {
        ErroAparelho::Remoto {
            codigo: e.codigo,
            mensagem: e.mensagem,
            repetir: e.repetir,
        }
    }
}

fn invalido(m: impl std::fmt::Display) -> ErroAparelho {
    ErroAparelho::Remoto {
        codigo: sync::protocolo::codigos::PEDIDO_INVALIDO.into(),
        mensagem: m.to_string(),
        repetir: false,
    }
}

fn ler_op(json: &str) -> Result<sync::protocolo::Operacao, ErroAparelho> {
    serde_json::from_str(json).map_err(|e| invalido(format!("operação inválida: {e}")))
}

/// O PC com quem o aparelho pareou.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PcInfo {
    pub chave: String,
    pub nome: String,
}

/// O que `chamar_ou_enfileirar` fez: a resposta, ou o ID na fila sem rede.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Envio {
    pub resposta: Option<String>,
    pub na_fila: Option<String>,
}

/// Um item da fila mandado (ou recusado pelo PC).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Entregue {
    pub fila: String,
    pub op: String,
    pub resposta: Option<String>,
    pub erro: Option<String>,
}

/// Andamento da sincronização.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AndamentoSync {
    pub arquivos_feitos: u64,
    pub arquivos: u64,
    pub bytes_feitos: u64,
    pub bytes: u64,
    pub albuns_feitos: u64,
    pub albuns: u64,
    pub atual: String,
}

/// Como a rodada de sincronização terminou.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FimSync {
    pub baixados: u64,
    pub iguais: u64,
    pub adotados: u64,
    pub bytes: u64,
    pub albuns_novos: u64,
    pub versionados: u64,
    pub removidos: u64,
    /// Remoção grande esperando confirmação.
    pub bytes_removidos: u64,
    /// Saíram da escolha mas ficaram: o PC não confirmou ter o mesmo arquivo, ou ele mudou aqui.
    pub mantidos: u64,
    pub retidos: u64,
    /// Álbuns que o aparelho já tinha por outro caminho e não vieram de novo.
    pub ja_no_aparelho: u64,
    /// Cópias repetidas que nós tínhamos posto e saíram (vão para as versões por 30 dias).
    pub duplicatas_tiradas: u64,
    /// Parou no meio porque a escolha mudou ([`interromper_sync`]): falta outra rodada, já com a lista nova.
    pub interrompida: bool,
    /// De qual escolha era a lista (vazio: PC antigo). Vai de volta em [`SaidaConfirmada`].
    pub escolha: String,
    pub erros: Vec<String>,
}

/// A pessoa viu na prévia que saem até `arquivos` desta escolha, e disse que sim.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SaidaConfirmada {
    pub escolha: String,
    pub arquivos: u64,
}

/// A escolha mudou: a rodada em andamento nesta pasta para em até 250 ms, sem perder o que já chegou.
#[uniffi::export]
pub fn interromper_sync(pasta: String) {
    sync::recepcao::interromper(std::path::Path::new(&pasta));
}

/// O Kotlin implementa: o andamento da sincronização.
#[uniffi::export(with_foreign)]
pub trait OuvinteSync: Send + Sync {
    fn andamento(&self, a: AndamentoSync);
}

/// O Kotlin implementa: cada evento do PC (JSON com `seq`). Devolve `false` para parar.
#[uniffi::export(with_foreign)]
pub trait OuvinteEventos: Send + Sync {
    /// `recarregar`: o PC já apagou eventos que o aparelho não viu; releia o estado inteiro.
    fn inicio(&self, ultimo: i64, recarregar: bool);
    fn evento(&self, json: String) -> bool;
}

/// A chave pública deste aparelho (cria a identidade na primeira vez).
#[uniffi::export]
pub fn id_do_aparelho(pasta: String) -> Result<String, ErroAparelho> {
    Ok(sync::celular::Celular::id(std::path::Path::new(&pasta))?)
}

/// O PC pareado guardado na pasta.
#[uniffi::export]
pub fn pc_pareado(pasta: String) -> Option<PcInfo> {
    sync::celular::Celular::pareado(std::path::Path::new(&pasta)).map(|p| PcInfo {
        chave: p.pc,
        nome: p.nome,
    })
}

/// O que um link de pareamento diz, para a pessoa conferir antes (o nome é o que o link quis pôr).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConviteInfo {
    pub chave: String,
    pub nome: String,
    pub codigo: String,
}

/// Lê o link do QR sem falar com ninguém nem mudar o pareamento de agora.
#[uniffi::export]
pub fn ler_convite(link: String) -> Option<ConviteInfo> {
    sync::pareamento::Convite::ler(&link).map(|c| ConviteInfo {
        chave: c.pc,
        nome: c.nome,
        codigo: c.codigo,
    })
}

/// Esquece o PC (para parear com outro).
#[uniffi::export]
pub fn esquecer_pc(pasta: String) -> bool {
    sync::celular::Celular::esquecer(std::path::Path::new(&pasta))
}

/// O aparelho aberto (pareado, ou pendente esperando o "Permitir" no PC).
#[derive(uniffi::Object)]
pub struct Aparelho {
    pub(crate) cel: Arc<sync::celular::Celular>,
}

/// Pareia pelo link do QR. Devolve o aparelho e a resposta do PC (JSON; `estado` = `pendente`).
#[derive(uniffi::Record)]
pub struct Pareado {
    pub aparelho: Arc<Aparelho>,
    pub resposta: String,
}

#[uniffi::export]
pub async fn parear_aparelho(
    pasta: String,
    rede: RedeAparelho,
    link: String,
    nome: String,
    tipo: String,
    enderecos: Vec<String>,
    acao: u32,
) -> Result<Pareado, ErroAparelho> {
    let ends = enderecos
        .iter()
        .map(|e| e.parse().map_err(|_| invalido(format!("endereço inválido: {e}"))))
        .collect::<Result<Vec<std::net::SocketAddr>, _>>()?;
    RT.spawn(na_acao(acao, async move {
        let (cel, v) =
            sync::celular::Celular::parear(std::path::Path::new(&pasta), rede.into(), &link, &nome, &tipo, ends)
                .await?;
        Ok(Pareado {
            aparelho: Arc::new(Aparelho { cel: Arc::new(cel) }),
            resposta: v.to_string(),
        })
    }))
    .await
    .map_err(invalido)?
}

/// O que uma tarefa do núcleo faz fica ligado à ação do Kotlin que a pediu.
fn na_acao<F: Future>(acao: u32, f: F) -> feedback::trilha::NaOp<F> {
    feedback::trilha::na_op_de((acao > 0).then_some(acao), f)
}

/// Abre o aparelho já pareado.
#[uniffi::export]
pub async fn abrir_aparelho(pasta: String, rede: RedeAparelho) -> Result<Arc<Aparelho>, ErroAparelho> {
    RT.spawn(async move {
        let cel = sync::celular::Celular::abrir(std::path::Path::new(&pasta), rede.into()).await?;
        Ok(Arc::new(Aparelho { cel: Arc::new(cel) }))
    })
    .await
    .map_err(invalido)?
}

#[uniffi::export]
impl Aparelho {
    pub fn id(&self) -> String {
        self.cel.cliente().id()
    }

    pub fn pc(&self) -> PcInfo {
        let p = self.cel.pc();
        PcInfo {
            chave: p.pc,
            nome: p.nome,
        }
    }

    /// Uma operação (JSON do fio); a resposta em JSON. `acao`: a do registro que a pediu, ou 0.
    pub async fn chamar(&self, operacao: String, acao: u32) -> Result<String, ErroAparelho> {
        let op = ler_op(&operacao)?;
        let cel = self.cel.clone();
        RT.spawn(na_acao(acao, async move { Ok(cel.chamar(op).await?.to_string()) }))
            .await
            .map_err(invalido)?
    }

    /// Chama; sem rede, o que muda algo no PC fica na fila e sai sozinho depois.
    pub async fn chamar_ou_enfileirar(&self, operacao: String, acao: u32) -> Result<Envio, ErroAparelho> {
        let op = ler_op(&operacao)?;
        let cel = self.cel.clone();
        RT.spawn(na_acao(acao, async move {
            Ok(match cel.chamar_ou_enfileirar(op).await? {
                Ok(v) => Envio {
                    resposta: Some(v.to_string()),
                    na_fila: None,
                },
                Err(id) => Envio {
                    resposta: None,
                    na_fila: Some(id),
                },
            })
        }))
        .await
        .map_err(invalido)?
    }

    /// O que está na fila sem rede (JSON de cada chamada).
    pub fn fila(&self) -> Vec<String> {
        self.cel
            .cliente()
            .fila()
            .into_iter()
            .map(|i| serde_json::to_string(&i).unwrap_or_default())
            .collect()
    }

    /// Manda a fila (para no primeiro "sem rede").
    pub async fn esvaziar_fila(&self, acao: u32) -> Vec<Entregue> {
        let cel = self.cel.clone();
        RT.spawn(na_acao(acao, async move {
            cel.esvaziar_fila()
                .await
                .into_iter()
                .map(|e| Entregue {
                    fila: e.fila,
                    op: e.op.nome().to_owned(),
                    resposta: e.resultado.as_ref().ok().map(ToString::to_string),
                    erro: e.resultado.err().map(|x| format!("{}: {}", x.codigo, x.mensagem)),
                })
                .collect()
        }))
        .await
        .unwrap_or_default()
    }

    /// Acompanha os eventos do PC a partir do último lido, até o ouvinte devolver `false` ou o PC
    /// fechar. Devolve o último número visto.
    pub async fn seguir_eventos(&self, ouvinte: Arc<dyn OuvinteEventos>) -> Result<i64, ErroAparelho> {
        let cel = self.cel.clone();
        RT.spawn(async move {
            let o = ouvinte.clone();
            Ok(cel
                .eventos(
                    move |ini| o.inicio(ini.ultimo, ini.recarregar),
                    |e| ouvinte.evento(serde_json::to_string(e).unwrap_or_default()),
                )
                .await?)
        })
        .await
        .map_err(invalido)?
    }

    /// Uma rodada de sincronização para a pasta da música.
    /// `alheios`: [`crate::biblioteca::Biblioteca::albuns_alheios`] (o que o aparelho já tem e não veio
    /// do PC); vazio, reconhece só pelo caminho. A remoção grande só sai com `confirmar_remocao`, ou com a
    /// `saida` confirmada na prévia da mesma escolha. `livre`: os bytes livres no aparelho.
    #[allow(clippy::too_many_arguments)]
    pub async fn sincronizar(
        &self,
        pasta: String,
        confirmar_remocao: bool,
        saida: Option<SaidaConfirmada>,
        alheios: std::collections::HashMap<String, u32>,
        livre: Option<u64>,
        ouvinte: Arc<dyn OuvinteSync>,
        acao: u32,
    ) -> Result<FimSync, ErroAparelho> {
        use sync::recepcao::Remocao;
        let cel = self.cel.clone();
        let remocao = match saida {
            _ if confirmar_remocao => Remocao::Confirmada,
            Some(s) => Remocao::DaEscolha {
                escolha: s.escolha,
                arquivos: s.arquivos as usize,
            },
            None => Remocao::Trava,
        };
        let alheios: std::collections::HashMap<String, usize> =
            alheios.into_iter().map(|(k, n)| (k, n as usize)).collect();
        ate_o_fim(RT.spawn(na_acao(acao, async move {
            let r = cel
                .sincronizar_reconhecendo(
                    std::path::Path::new(&pasta),
                    remocao,
                    &alheios,
                    livre,
                    &mut |p: &sync::recepcao::Progresso| {
                        ouvinte.andamento(AndamentoSync {
                            arquivos_feitos: p.arquivos_feitos,
                            arquivos: p.arquivos,
                            bytes_feitos: p.bytes_feitos,
                            bytes: p.bytes,
                            albuns_feitos: p.albuns_feitos,
                            albuns: p.albuns,
                            atual: p.atual.clone(),
                        });
                    },
                )
                .await?;
            Ok(FimSync {
                baixados: r.baixados as u64,
                iguais: r.iguais as u64,
                adotados: r.adotados as u64,
                bytes: r.bytes,
                albuns_novos: r.albuns_novos as u64,
                versionados: r.versionados as u64,
                removidos: r.removidos as u64,
                bytes_removidos: r.bytes_removidos,
                mantidos: r.mantidos as u64,
                retidos: r.retidos as u64,
                ja_no_aparelho: r.ja_no_aparelho as u64,
                duplicatas_tiradas: r.duplicatas_tiradas as u64,
                interrompida: r.interrompida,
                escolha: r.escolha,
                erros: r.erros,
            })
        })))
        .await
        .map_err(invalido)?
    }

    /// O Android avisa que a rede mudou (o iroh não percebe sozinho lá): refaz os endereços e tenta o direto.
    pub async fn rede_mudou(&self) {
        let cel = self.cel.clone();
        let _ = RT.spawn(async move { cel.rede_mudou().await }).await;
    }

    /// "direto", "relay" ou "" (sem conexão).
    pub async fn caminho(&self) -> String {
        let cel = self.cel.clone();
        RT.spawn(async move { cel.caminho().await.to_owned() })
            .await
            .unwrap_or_default()
    }

    pub async fn fechar(&self) {
        let cel = self.cel.clone();
        let _ = RT.spawn(async move { cel.encerrar().await }).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct HubFalso;
    impl sync::servidor::Hub for HubFalso {
        fn atender(
            &self,
            ap: &sync::aparelhos::Aparelho,
            op: sync::protocolo::Operacao,
        ) -> Result<serde_json::Value, sync::protocolo::ErroRemoto> {
            Ok(serde_json::json!({"quem": ap.nome, "op": op.nome()}))
        }
    }

    /// A API do app de ponta a ponta, com um PC de verdade na rede local: parear pelo link, pendente,
    /// permitir, reabrir pela pasta e chamar com o JSON do fio.
    #[test]
    fn aparelho_pareia_e_chama_pelo_json() {
        let dir = std::env::temp_dir().join(format!("ffi-aparelho-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.clone();
        let pc = RT
            .block_on(async move {
                RT.spawn(sync::servidor::Servidor::iniciar(
                    sync::servidor::ConfigServidor {
                        chave: d.join("pc.chave"),
                        pareamento: d.join("pareamento.json"),
                        banco: d.join("biblioteca.db"),
                        nome: "PC".into(),
                        rede: sync::ponto::Rede::Loopback,
                    },
                    Arc::new(HubFalso),
                ))
                .await
            })
            .unwrap()
            .unwrap();
        let pasta = dir.join("app").to_string_lossy().into_owned();
        let ends: Vec<String> = pc.endereco().ip_addrs().map(ToString::to_string).collect();
        assert!(pc_pareado(pasta.clone()).is_none());
        let p = RT
            .block_on(parear_aparelho(
                pasta.clone(),
                RedeAparelho::Loopback,
                pc.convite().link(),
                "Pixel".into(),
                "celular".into(),
                ends,
                0,
            ))
            .unwrap();
        assert!(p.resposta.contains("pendente"));
        let id = id_do_aparelho(pasta.clone()).unwrap();
        assert_eq!(p.aparelho.id(), id);
        // pendente: o PC recusa com o código do contrato
        let e = RT
            .block_on(p.aparelho.chamar(r#"{"op":"estado"}"#.into(), 0))
            .unwrap_err();
        assert!(matches!(e, ErroAparelho::Remoto { ref codigo, .. } if codigo == "pending_approval"));
        RT.block_on(p.aparelho.fechar());
        assert!(pc.permitir(&id));
        let ap = RT
            .block_on(abrir_aparelho(pasta.clone(), RedeAparelho::Loopback))
            .unwrap();
        assert_eq!(ap.pc().nome, "PC");
        let r = RT.block_on(ap.chamar(r#"{"op":"estado"}"#.into(), 0)).unwrap();
        assert!(r.contains("Pixel"), "{r}");
        let e = RT.block_on(ap.chamar(r#"{"op":"nao_existe"}"#.into(), 0)).unwrap_err();
        assert!(matches!(e, ErroAparelho::Remoto { ref codigo, .. } if codigo == "invalid_request"));
        assert_eq!(RT.block_on(ap.caminho()), "direto");
        RT.block_on(ap.fechar());
        assert!(esquecer_pc(pasta.clone()));
        assert!(pc_pareado(pasta).is_none());
        RT.block_on(pc.fechar());
        let _ = std::fs::remove_dir_all(&dir);
    }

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

/// R7.12: idiomas. O Kotlin passa o código já resolvido ("en", "pt-BR"; "sistema" vira o do aparelho
/// lá, por `Locale`). Devolve o código em uso.
#[uniffi::export]
pub fn definir_idioma(codigo: String) -> String {
    i18n::definir(&codigo).to_owned()
}

/// A frase em português → no idioma atual (sem tradução, o próprio português). Variáveis `{x}` ficam
/// como `{x}` para o Kotlin trocar.
#[uniffi::export]
pub fn traduzir(pt: String) -> String {
    i18n::traduzir(&pt)
}

/// Os idiomas oferecidos: código, nome no próprio idioma e "1" se a tradução ainda está a revisar (R8.10).
#[uniffi::export]
pub fn idiomas() -> Vec<String> {
    i18n::IDIOMAS
        .iter()
        .map(|(k, n, _)| format!("{k}\t{n}\t{}", u8::from(i18n::a_revisar(k))))
        .collect()
}

/// Espera a tarefa; se quem espera desistir (o Kotlin cancelou: o Android parou o trabalho no limite de
/// tempo), ela para junto. Antes a rodada ficava órfã: seguia baixando sem ninguém ver e segurando a trava
/// da pasta até o prazo de 60 s sem bytes.
async fn ate_o_fim<T>(h: tokio::task::JoinHandle<T>) -> Result<T, tokio::task::JoinError> {
    struct Aborta(tokio::task::AbortHandle);
    impl Drop for Aborta {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _a = Aborta(h.abort_handle());
    h.await
}

#[cfg(test)]
mod testes_ate_o_fim {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn desistir_para_a_tarefa() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let chegou = Arc::new(AtomicBool::new(false));
        let c = chegou.clone();
        rt.block_on(async {
            let h = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(300)).await;
                c.store(true, Ordering::SeqCst);
            });
            // quem espera desiste antes (o Kotlin cancelou)
            let _ = tokio::time::timeout(Duration::from_millis(50), super::ate_o_fim(h)).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        });
        assert!(!chegou.load(Ordering::SeqCst), "a tarefa seguiu órfã");
        // e quem espera até o fim recebe o resultado
        assert_eq!(rt.block_on(super::ate_o_fim(rt.spawn(async { 7 }))).unwrap(), 7);
    }
}
