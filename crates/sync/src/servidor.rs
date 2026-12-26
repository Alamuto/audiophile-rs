//! O lado do PC: aceita os aparelhos pelo iroh, confere quem é e o que pode, e passa as operações ao
//! motor (a trait [`Hub`]). Porte do `hub/api.py` + `hub/pairing.py` + `hub/mailbox.py` sobre o canal.
//!
//! - Chave desconhecida só pode `saude` e `parear` (com o código do QR).
//! - Aparelho pendente só pode `eu` (para saber se já foi permitido).
//! - Revogado: tudo recusado, e as conexões abertas fecham na hora.
//! - Cada chamada relê o aparelho no banco, então permitir, revogar e mudar permissões valem já na
//!   próxima chamada.
//! - 60 chamadas por minuto por aparelho (os arquivos da sincronização não contam).
//! - Fila sem rede: chamada com `fila` é processada uma vez só por aparelho (30 dias) e vence em 14
//!   dias; erro que vale repetir (Soulseek fora) não marca, para o aparelho mandar de novo depois.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use core_store::Banco;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use tracing::{debug, warn};

use crate::aparelhos::{Aparelho, EstadoAparelho, PERMISSOES_PADRAO, escrever_permissoes};
use crate::pareamento::{Convite, Pareamento, Recusa, limpar_nome};
use crate::ponto::{self, Rede};
use crate::protocolo::{
    ALPN, Acesso, Chamada, ErroRemoto, EventoRemoto, InicioEventos, MEDIR_MAX, Operacao, Qualidade, Resposta, VERSAO,
    codigos, id_valido,
};
use crate::quadro;

/// Chamadas por minuto por aparelho (`RATE_PER_MINUTE` do Python).
pub const RITMO_POR_MINUTO: usize = 60;
/// Validade de uma chamada da fila sem rede (`MAX_AGE` da caixa postal).
pub const FILA_VALIDADE_S: i64 = 14 * 86_400;
/// Uma chamada tem este tempo para chegar inteira depois de aberto o fluxo (`IDLE_TIMEOUT`).
pub const ESPERA_CHAMADA: Duration = Duration::from_secs(30);
/// Pulso no fluxo de eventos, para o aparelho saber que o PC continua lá.
pub const PULSO: Duration = Duration::from_secs(15);
/// Pedaço da leitura de arquivos.
const BLOCO: usize = 256 * 1024;
/// Pedaço do streaming: pequeno, para o começo sair logo e uma troca de faixa não deixar muito no caminho.
const BLOCO_OUVIR: usize = 32 * 1024;
/// Faixas tocando ao mesmo tempo por aparelho (a de agora, a seguinte e uma busca de posição no meio).
pub const FLUXOS_POR_APARELHO: usize = 3;
/// Quanto um fluxo a mais espera a vez.
const ESPERA_VEZ: Duration = Duration::from_secs(5);
/// Sem um byte novo da conversão por este tempo: desiste.
const ESPERA_CONVERSAO: Duration = Duration::from_secs(30);
/// Prioridade do streaming no QUIC, acima das baixadas (0) na mesma conexão.
const PRIORIDADE_OUVIR: i32 = 10;

/// Conexões de quem não foi permitido (chaves novas, pendentes, revogados) ao mesmo tempo, de todas as origens:
/// criar uma chave não custa nada. Passando disto, sai a mais antiga: quem está pareando agora entra.
const MAX_DESCONHECIDAS: usize = 64;
/// Fluxos ao mesmo tempo numa conexão dessas.
const FLUXOS_DE_DESCONHECIDO: usize = 8;
/// O que uma conexão dessas pode ter a caminho sem ser lido (o de um aparelho permitido é bem maior).
const JANELA_DE_DESCONHECIDO: u32 = 256 * 1024;

/// O que o motor faz pelos aparelhos.
pub trait Hub: Send + Sync + 'static {
    /// Uma operação de um aparelho permitido (o acesso já foi conferido). Pode bloquear: roda fora
    /// das tarefas do iroh.
    fn atender(&self, aparelho: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto>;

    /// Algo que o PC deve mostrar (aparelho novo pedindo para entrar, conectou, desconectou).
    fn aviso(&self, _aviso: Aviso) {}

    /// O arquivo com este BLAKE3, se o aparelho pode recebê-lo (R5.3): caminho e tamanho.
    fn arquivo(&self, _aparelho: &Aparelho, _hash: &str) -> Option<(PathBuf, u64)> {
        None
    }

    /// De onde vêm os bytes de uma faixa nesta qualidade (R11.2). Só IDs do catálogo: nunca um caminho.
    fn ouvir(&self, _aparelho: &Aparelho, _faixa: &str, _q: Qualidade) -> Result<Fonte, ErroRemoto> {
        Err(ErroRemoto::novo(codigos::NAO_ACHADO, "sem streaming aqui"))
    }

    /// Uma página do catálogo da coleção (R11.1): o cabeçalho e o corpo comprimido.
    fn colecao(&self, _aparelho: &Aparelho, _p: &PedidoColecao) -> Result<(Value, Vec<u8>), ErroRemoto> {
        Err(ErroRemoto::novo(codigos::NAO_ACHADO, "sem catálogo aqui"))
    }

    /// Uma capa em JPEG, com até `lado` pixels.
    fn capa(&self, _aparelho: &Aparelho, _hash: &str, _lado: u32) -> Option<Vec<u8>> {
        None
    }

    /// Alguém começou (`Some`) ou parou de ouvir por streaming, para a tela e para o PC não dormir.
    fn ouvindo(&self, _aparelho: &Aparelho, _faixa: Option<(&str, Qualidade)>) {}
}

/// O pedido de uma página do catálogo ([`Operacao::Colecao`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PedidoColecao {
    pub era: String,
    pub versao: i64,
    pub depois: String,
    pub app: String,
}

/// Um arquivo que ainda está sendo convertido: quem converte avança, quem serve espera por mais bytes.
#[derive(Debug)]
pub struct Crescendo {
    tx: watch::Sender<Etapa>,
}

/// Até onde a conversão foi.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Etapa {
    Andando(u64),
    Pronto(u64),
    Falhou(String),
}

impl Default for Crescendo {
    fn default() -> Self {
        Self {
            tx: watch::channel(Etapa::Andando(0)).0,
        }
    }
}

impl Crescendo {
    /// Já há `bytes` no arquivo.
    pub fn avancou(&self, bytes: u64) {
        self.tx.send_replace(Etapa::Andando(bytes));
    }

    /// Terminou: o tamanho final, ou por que falhou.
    pub fn terminou(&self, r: Result<u64, String>) {
        self.tx.send_replace(match r {
            Ok(n) => Etapa::Pronto(n),
            Err(e) => Etapa::Falhou(e),
        });
    }

    /// O tamanho final, se já terminou bem.
    pub fn tamanho(&self) -> Option<u64> {
        match *self.tx.borrow() {
            Etapa::Pronto(n) => Some(n),
            _ => None,
        }
    }

    /// Quantos bytes já há (ou o tamanho final).
    pub fn bytes(&self) -> u64 {
        match *self.tx.borrow() {
            Etapa::Andando(n) | Etapa::Pronto(n) => n,
            Etapa::Falhou(_) => 0,
        }
    }

    /// Ainda convertendo?
    pub fn andando(&self) -> bool {
        matches!(*self.tx.borrow(), Etapa::Andando(_))
    }

    /// Espera haver mais que `tenho` bytes. `Ok(false)`: terminou e não há mais.
    async fn mais_que(&self, tenho: u64) -> Result<bool, String> {
        let mut rx = self.tx.subscribe();
        let r = tokio::time::timeout(ESPERA_CONVERSAO, async {
            rx.wait_for(|e| match e {
                Etapa::Andando(n) => *n > tenho,
                Etapa::Pronto(_) | Etapa::Falhou(_) => true,
            })
            .await
            .map(|e| e.clone())
        })
        .await;
        match r {
            Ok(Ok(Etapa::Andando(_))) => Ok(true),
            Ok(Ok(Etapa::Pronto(n))) => Ok(n > tenho),
            Ok(Ok(Etapa::Falhou(e))) => Err(e),
            Ok(Err(_)) => Err("a conversão foi abandonada".into()),
            Err(_) => Err("a conversão parou".into()),
        }
    }
}

/// De onde sai o som de uma faixa.
#[derive(Debug, Clone)]
pub struct Fonte {
    /// Aberto antes de responder: uma troca do arquivo no meio não mistura dois.
    pub arquivo: Arc<std::fs::File>,
    /// O tamanho, se o arquivo está completo.
    pub tamanho: Option<u64>,
    /// A conversão em andamento, quando não está.
    pub crescendo: Option<Arc<Crescendo>>,
    /// "audio/flac", "audio/ogg"...
    pub tipo: String,
    /// A qualidade que vai de fato (o original que o celular não toca vira Opus).
    pub qualidade: Qualidade,
    /// Muda quando o conteúdo muda.
    pub rev: String,
    pub duracao_ms: u64,
}

/// Lê de uma posição sem mexer na do arquivo (vários fluxos dividem a mesma abertura).
fn ler_em(f: &std::fs::File, buf: &mut [u8], em: u64) -> std::io::Result<usize> {
    #[cfg(windows)]
    {
        std::os::windows::fs::FileExt::seek_read(f, buf, em)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_at(f, buf, em)
    }
}

/// O que este PC sabe fazer além do protocolo de base (vai no `eu`).
pub const RECURSOS: &[&str] = &["escolha", "ouvir"];

/// Avisos para a tela do PC.
#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    /// Um aparelho pareou e espera "Permitir".
    Pareou(Aparelho),
    Conectou {
        id: String,
        nome: String,
        caminho: String,
    },
    Desconectou {
        id: String,
    },
}

/// Onde o servidor guarda as coisas dele.
#[derive(Debug, Clone)]
pub struct ConfigServidor {
    /// Chave privada do PC.
    pub chave: PathBuf,
    /// Código de pareamento em vigor.
    pub pareamento: PathBuf,
    /// O banco da biblioteca (aparelhos, fila, eventos).
    pub banco: PathBuf,
    /// Nome do PC mostrado no aparelho.
    pub nome: String,
    pub rede: Rede,
}

struct Nucleo {
    banco: Mutex<Banco>,
    pareamento: Mutex<Pareamento>,
    hub: Arc<dyn Hub>,
    nome: String,
    parear_ligado: AtomicBool,
    conexoes: Mutex<HashMap<String, Vec<Connection>>>,
    /// As de quem não estava permitido ao conectar, da mais antiga para a mais nova.
    desconhecidas: Mutex<VecDeque<Connection>>,
    eventos: watch::Sender<i64>,
    ritmo: Mutex<HashMap<String, VecDeque<Instant>>>,
    /// Fluxos de streaming abertos por aparelho.
    fluxos: Mutex<HashMap<String, Arc<tokio::sync::Semaphore>>>,
    /// O ponto iroh (para dizer ao aparelho os endereços diretos do PC).
    ep: iroh::Endpoint,
    /// O relay próprio do usuário, se houver.
    relay: Mutex<Option<iroh::RelayUrl>>,
}

/// Os endereços IP em que o PC atende agora, sem o de loopback. Vão no `eu`: a descoberta pública só
/// publica o relay, e os diretos eram trocados pelo próprio relay; com ele limitando o PC, um celular na
/// mesma rede ficava no relay o dia todo (14/12). Com estes, o celular disca direto.
fn enderecos_diretos(ep: &iroh::Endpoint) -> Vec<String> {
    juntar_diretos(ep.addr().ip_addrs().copied().collect(), &ep.bound_sockets(), || {
        local_ips().unwrap_or_default()
    })
}

/// O miolo de [`enderecos_diretos`]: os anunciados pelo iroh, mais as interfaces locais com a porta do IPv4
/// quando o PC escuta em todas, sem os que não servem ao aparelho. PC preso ao loopback (`Rede::Loopback`, os
/// testes): só ele existe, e é ele que vai.
fn juntar_diretos(
    mut v: Vec<std::net::SocketAddr>,
    ligados: &[std::net::SocketAddr],
    interfaces: impl FnOnce() -> Vec<std::net::IpAddr>,
) -> Vec<String> {
    let so_loopback = !ligados.is_empty() && ligados.iter().all(|s| s.ip().is_loopback());
    // a do IPv4: `local_ips` dá IPv4, e o iroh abre outro soquete, com outra porta, para o IPv6
    let porta = ligados
        .iter()
        .find(|s| s.is_ipv4() && s.ip().is_unspecified())
        .map(|s| s.port());
    if let Some(p) = porta {
        // as interfaces locais com a porta do iroh (o addr() pode ainda não ter as da rede local)
        for ip in interfaces() {
            v.push(std::net::SocketAddr::new(ip, p));
        }
    }
    v.retain(|a| {
        !a.ip().is_unspecified()
            && if so_loopback {
                a.ip().is_loopback()
            } else {
                ponto::serve_ao_aparelho(a.ip())
            }
    });
    v.sort();
    v.dedup();
    v.into_iter().map(|a| a.to_string()).collect()
}

/// Os IPs das interfaces desta máquina: um "connect" UDP (não manda nada) revela o IP de saída para a
/// rede local; é o que importa para o celular na mesma rede.
fn local_ips() -> std::io::Result<Vec<std::net::IpAddr>> {
    // escuta-todas: nada chega aqui (só escolhe a rota), e só roda com o PC já em todas as interfaces
    let s = std::net::UdpSocket::bind("0.0.0.0:0")?;
    s.connect("192.0.2.1:9")?;
    Ok(vec![s.local_addr()?.ip()])
}

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn interno(e: impl std::fmt::Display) -> ErroRemoto {
    ErroRemoto::novo(codigos::INTERNO, e.to_string())
}

/// Roda algo que pode parar (o banco ocupado espera até 5 s) sem levar junto as outras conexões da mesma linha do
/// tokio: o streaming de um aparelho não corta porque outro espera o banco.
fn pode_parar<T>(f: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor};
    match Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(f),
        _ => f(),
    }
}

impl Nucleo {
    fn com_banco<T>(&self, f: impl FnOnce(&mut Banco) -> T) -> T {
        pode_parar(|| f(&mut self.banco.trava()))
    }

    /// O código de pareamento. Depois de um pânico com ele na mão, a conta de tentativas pode estar errada: sai outro
    /// código, em vez de deixar tentar mais vezes o de agora.
    #[track_caller]
    fn pareamento(&self) -> MutexGuard<'_, Pareamento> {
        self.pareamento.trava_refeita(|p| p.trocar(agora()))
    }

    fn aparelho(&self, id: &str) -> Result<Option<Aparelho>, ErroRemoto> {
        Ok(self.com_banco(|b| b.aparelho(id)).map_err(interno)?.map(Aparelho::from))
    }

    fn permitido(&self, id: &str) -> bool {
        matches!(self.aparelho(id), Ok(Some(a)) if a.estado == EstadoAparelho::Permitido)
    }

    /// Guarda a conexão de quem não está permitido e fecha a mais antiga delas se passou do teto. Quem foi permitido
    /// depois de conectar só sai da conta.
    fn entrou_desconhecida(&self, conn: &Connection) {
        conn.set_receive_window(JANELA_DE_DESCONHECIDO.into());
        let sai = {
            let mut v = self.desconhecidas.trava();
            v.push_back(conn.clone());
            (v.len() > MAX_DESCONHECIDAS).then(|| v.pop_front()).flatten()
        };
        if let Some(c) = sai
            && !self.permitido(&c.remote_id().to_string())
        {
            c.close(2u32.into(), b"cheio");
        }
    }

    fn ritmo(&self, id: &str) -> Result<(), ErroRemoto> {
        let agora = Instant::now();
        let mut m = self.ritmo.trava();
        let q = m.entry(id.to_string()).or_default();
        while q
            .front()
            .is_some_and(|t| agora.duration_since(*t) > Duration::from_secs(60))
        {
            q.pop_front();
        }
        if q.len() >= RITMO_POR_MINUTO {
            let espera = 60 - q.front().map(|t| agora.duration_since(*t).as_secs()).unwrap_or(0) as i64;
            return Err(
                ErroRemoto::novo(codigos::RITMO, "chamadas demais; espere um pouco").repetivel(Some(espera.max(1)))
            );
        }
        q.push_back(agora);
        Ok(())
    }

    fn parear(&self, id: &str, codigo: &str, nome: &str, tipo: &str) -> Result<Value, ErroRemoto> {
        if !self.parear_ligado.load(Ordering::Relaxed) {
            return Err(ErroRemoto::novo(
                codigos::PROIBIDO,
                "o pareamento de aparelhos está desligado no PC",
            ));
        }
        match self.pareamento().conferir(codigo, agora()) {
            Ok(()) => {}
            Err(Recusa::CodigoErrado) => {
                return Err(ErroRemoto::novo(
                    codigos::CODIGO_ERRADO,
                    "código de pareamento errado ou vencido",
                ));
            }
            Err(Recusa::Tentativas { segundos }) => {
                return Err(
                    ErroRemoto::novo(codigos::RITMO, "tentativas demais; espere alguns minutos")
                        .repetivel(Some(segundos)),
                );
            }
            Err(Recusa::Desligado) => {
                return Err(ErroRemoto::novo(codigos::PROIBIDO, "pareamento desligado"));
            }
        }
        let nome = limpar_nome(nome);
        let tipo = match tipo {
            "pc" | "tablet" => tipo,
            _ => "celular",
        };
        let ja = self.aparelho(id)?;
        // A chave já provou quem é: um aparelho permitido que lê o QR de novo continua permitido (e
        // com as permissões que tinha). Revogado volta a pendente; novo entra pendente.
        let (estado, permissoes) = match &ja {
            Some(a) if a.estado == EstadoAparelho::Permitido => (EstadoAparelho::Permitido, a.permissoes.join(",")),
            _ => (EstadoAparelho::Pendente, escrever_permissoes(PERMISSOES_PADRAO)),
        };
        self.com_banco(|b| b.aparelho_parear(id, &nome, tipo, estado.nome(), &permissoes))
            .map_err(interno)?;
        let a = self.aparelho(id)?.ok_or_else(|| interno("o aparelho sumiu do banco"))?;
        if estado == EstadoAparelho::Pendente {
            self.hub.aviso(Aviso::Pareou(a.clone()));
        }
        Ok(json!({ "id": id, "estado": estado.nome(), "nome_pc": self.nome }))
    }

    /// Confere o acesso. `Ok(Some(aparelho))` para quem é conhecido.
    fn conferir(&self, id: &str, op: &Operacao) -> Result<Option<Aparelho>, ErroRemoto> {
        let acesso = op.acesso();
        if acesso == Acesso::Livre {
            return Ok(None);
        }
        let Some(a) = self.aparelho(id)? else {
            return Err(ErroRemoto::novo(
                codigos::DESCONHECIDO,
                "aparelho desconhecido: pareie pelo QR do PC",
            ));
        };
        match (a.estado, acesso) {
            (EstadoAparelho::Revogado, _) => Err(ErroRemoto::novo(
                codigos::REVOGADO,
                "este aparelho foi revogado no PC; pareie de novo",
            )),
            (_, Acesso::Conhecido) => Ok(Some(a)),
            (_, Acesso::SoPc) => Err(ErroRemoto::novo(codigos::PROIBIDO, "só no próprio PC")),
            (EstadoAparelho::Pendente, _) => Err(ErroRemoto::novo(
                codigos::NAO_APROVADO,
                "falta permitir este aparelho no PC",
            )),
            (EstadoAparelho::Permitido, Acesso::Exige(p)) if a.pode(p) => Ok(Some(a)),
            (EstadoAparelho::Permitido, _) => Err(ErroRemoto::novo(
                codigos::PROIBIDO,
                "o PC não deu esta permissão a este aparelho",
            )),
        }
    }

    /// Uma chamada curta (pergunta e resposta).
    async fn chamada(self: &Arc<Self>, id: &str, c: Chamada) -> Result<Value, ErroRemoto> {
        use feedback::trilha::{self, Valor};
        let (nome, dados) = trilha::acao(&c.op);
        // o número da ação no celular vem da rede: só entra se for isso mesmo
        let rastro = c.rastro.clone().filter(|r| feedback::limpo::rastro_ok(r));
        let op = trilha::comecar_do_app(
            "celular.pediu",
            &[
                ("qual", Valor::Limpo(nome)),
                ("dados", Valor::Limpo(dados)),
                ("aparelho", trilha::cod("aparelho", id).into()),
                ("rastro", rastro.map_or(Valor::Fixo("-"), Valor::Limpo)),
            ],
        );
        let _d = trilha::Dentro::de(Some(op));
        let r = trilha::na_op(self.responder(id, c));
        drop(_d);
        let r = r.await;
        match &r {
            Ok(_) => trilha::terminar(op, "", &[]),
            Err(e) => trilha::terminar(
                op,
                "falhou",
                &[
                    ("codigo", Valor::chave(&e.codigo)),
                    ("motivo", Valor::de_fora(&e.mensagem)),
                ],
            ),
        }
        r
    }

    async fn responder(self: &Arc<Self>, id: &str, c: Chamada) -> Result<Value, ErroRemoto> {
        if let Operacao::Saude = c.op {
            return Ok(json!({ "ok": true, "api": VERSAO, "nome_pc": self.nome }));
        }
        if let Operacao::Parear { codigo, nome, tipo } = &c.op {
            return self.parear(id, codigo, nome, tipo);
        }
        let a = self.conferir(id, &c.op)?;
        if let Operacao::Eu = c.op {
            let a = a.ok_or_else(|| interno("eu sem aparelho"))?;
            return Ok(
                json!({ "id": a.id, "nome": a.nome, "estado": a.estado, "permissoes": a.permissoes,
                              "nome_pc": self.nome, "enderecos": enderecos_diretos(&self.ep),
                              "relay": self.relay.trava().as_ref().map(ToString::to_string),
                              "selecao": crate::selecao::Selecao::de(&a.selecao).para_json(),
                              // o que este PC sabe fazer além do protocolo de base (o aparelho não tenta o que
                              // um PC antigo não entenderia)
                              "versao": env!("CARGO_PKG_VERSION"),
                              // os códigos das faixas no registro dos dois (docs/REGISTRO.md): não abre nada
                              "codigos": feedback::codigo::para_o_celular(),
                              // a versão do protocolo: o aparelho avisa "atualize" se não for a dele
                              "api": VERSAO,
                              "recursos": RECURSOS }),
            );
        }
        let a = a.ok_or_else(|| interno("sem aparelho"))?;
        if let Operacao::Diagnostico = c.op {
            let conn = self.conexoes.trava().get(id).and_then(|v| v.last().cloned());
            return Ok(json!({
                "versao": env!("CARGO_PKG_VERSION"),
                "rede": ponto::retrato(&self.ep),
                "caminho": conn.as_ref().map(ponto::caminho).unwrap_or(""),
                "atraso_ms": conn.as_ref().and_then(ponto::atraso_ms),
                "ip": conn.as_ref().map(ponto::versao_ip).unwrap_or(""),
                "ipv6": crate::ipv6::estado(&self.ep).chave(),
                "caminhos": conn.as_ref().map(ponto::caminhos_texto).unwrap_or_default(),
            }));
        }
        if !matches!(
            c.op,
            Operacao::Manifesto { .. }
                | Operacao::Recebidos { .. }
                | Operacao::Conferir { .. }
                | Operacao::Catalogo { .. }
                | Operacao::Capas { .. }
                | Operacao::Preparar { .. }
                | Operacao::Ouvidas { .. }
        ) {
            self.ritmo(id)?;
        }
        // fila sem rede
        if let Some(fila) = &c.fila {
            if !id_valido(fila) {
                return Err(ErroRemoto::novo(codigos::PEDIDO_INVALIDO, "ID da fila inválido"));
            }
            if !c.op.muda_algo() {
                return Err(ErroRemoto::novo(
                    codigos::PEDIDO_INVALIDO,
                    "esta operação não entra na fila sem rede",
                ));
            }
            if c.feita.is_some_and(|f| agora() - f > FILA_VALIDADE_S) {
                return Err(ErroRemoto::novo(codigos::VENCIDO, "pedido da fila com mais de 14 dias"));
            }
            let guardada = self.com_banco(|b| b.remoto_visto(id, fila)).map_err(interno)?;
            if let Some(r) = guardada {
                debug!("fila: {fila} de {id} já processado");
                return serde_json::from_str::<Resposta>(&r)
                    .map(Into::into)
                    .unwrap_or_else(|_| Ok(Value::Null));
            }
        }
        let hub = self.hub.clone();
        let a2 = a.clone();
        let op = c.op.clone();
        let acao = feedback::trilha::op();
        let r = tokio::task::spawn_blocking(move || {
            let _d = feedback::trilha::Dentro::de(acao);
            hub.atender(&a2, op)
        })
        .await
        .map_err(interno)?;
        if let Some(fila) = &c.fila
            && r.as_ref().err().is_none_or(|e| !e.repetir)
        {
            let guardar = serde_json::to_string(&Resposta::from(r.clone())).unwrap_or_default();
            if let Err(e) = self.com_banco(|b| b.remoto_marcar(id, fila, &guardar)) {
                warn!("fila: não marquei {fila}: {e}");
            }
        }
        r
    }

    /// O fluxo de eventos: o início, os guardados depois de `desde` e os novos, até o aparelho fechar.
    async fn eventos(self: &Arc<Self>, id: &str, desde: i64, s: &mut SendStream) -> Result<(), quadro::ErroQuadro> {
        let mut rx = self.eventos.subscribe();
        let ultimo = self.com_banco(|b| b.remoto_ultimo_evento()).unwrap_or(0);
        let (mut cursor, recarregar) = if desde <= 0 {
            (ultimo, false)
        } else {
            match self.com_banco(|b| b.remoto_eventos_desde(desde, 0)) {
                Ok(Some(_)) => (desde, false),
                _ => (ultimo, true),
            }
        };
        quadro::escrever(s, &InicioEventos { ultimo, recarregar }).await?;
        loop {
            let lote = self
                .com_banco(|b| b.remoto_eventos_desde(cursor, 200))
                .ok()
                .flatten()
                .unwrap_or_default();
            for (seq, dados) in &lote {
                let dados: Value = serde_json::from_str(dados).unwrap_or(Value::Null);
                quadro::escrever(s, &EventoRemoto { seq: *seq, dados }).await?;
                cursor = *seq;
            }
            if !lote.is_empty() {
                let _ = self.com_banco(|b| b.aparelho_cursor(id, cursor));
                if lote.len() == 200 {
                    continue;
                }
            }
            // ainda pode? (revogado ou sem permissão: fecha)
            if self.conferir(id, &Operacao::Eventos { desde: 0 }).is_err() {
                return Ok(());
            }
            match tokio::time::timeout(PULSO, rx.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return Ok(()),
                Err(_) => {
                    quadro::escrever(
                        s,
                        &EventoRemoto {
                            seq: cursor,
                            dados: json!({"tipo": "pulso"}),
                        },
                    )
                    .await?;
                }
            }
        }
    }

    /// Manda um arquivo pelo hash a partir de `desde` (R5.3): um quadro com o tamanho total e os
    /// bytes crus até o fim.
    async fn arquivo(self: &Arc<Self>, a: &Aparelho, hash: &str, desde: u64, s: &mut SendStream) -> Result<(), String> {
        let hub = self.hub.clone();
        let (a2, h2) = (a.clone(), hash.to_string());
        let achado = tokio::task::spawn_blocking(move || hub.arquivo(&a2, &h2))
            .await
            .map_err(|e| e.to_string())?;
        let Some((caminho, tamanho)) = achado else {
            let r: Resposta = Err(ErroRemoto::novo(
                codigos::NAO_ACHADO,
                "arquivo fora do que vai para este aparelho",
            ))
            .into();
            quadro::escrever(s, &r).await.map_err(|e| e.to_string())?;
            return Ok(());
        };
        let mut f = tokio::fs::File::open(&caminho).await.map_err(|e| e.to_string())?;
        let real = f.metadata().await.map_err(|e| e.to_string())?.len();
        if real != tamanho || desde > real {
            let r: Resposta = Err(ErroRemoto::novo(
                codigos::CONFLITO,
                "o arquivo mudou no PC; peça o manifesto de novo",
            ))
            .into();
            quadro::escrever(s, &r).await.map_err(|e| e.to_string())?;
            return Ok(());
        }
        let r: Resposta = Ok(json!({ "tamanho": real })).into();
        quadro::escrever(s, &r).await.map_err(|e| e.to_string())?;
        use tokio::io::AsyncSeekExt;
        f.seek(std::io::SeekFrom::Start(desde))
            .await
            .map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; BLOCO];
        loop {
            let n = f.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            s.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Uma faixa para ouvir (R11.2): o cabeçalho e os bytes a partir de `desde`, mesmo com a conversão andando.
    async fn ouvir(
        self: &Arc<Self>,
        a: &Aparelho,
        faixa: &str,
        q: Qualidade,
        desde: u64,
        rev: &str,
        s: &mut SendStream,
    ) -> Result<(), String> {
        let vez = {
            let mut m = self.fluxos.trava();
            m.entry(a.id.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(FLUXOS_POR_APARELHO)))
                .clone()
        };
        let recusar = async |s: &mut SendStream, e: ErroRemoto| {
            quadro::escrever(s, &Resposta::Erro(e)).await.map_err(|e| e.to_string())
        };
        let Ok(Ok(_vez)) = tokio::time::timeout(ESPERA_VEZ, vez.acquire_owned()).await else {
            let e = ErroRemoto::novo(codigos::RITMO, "faixas demais ao mesmo tempo").repetivel(Some(1));
            return recusar(s, e).await;
        };
        let hub = self.hub.clone();
        let (a2, f2) = (a.clone(), faixa.to_string());
        let fonte = match tokio::task::spawn_blocking(move || hub.ouvir(&a2, &f2, q)).await {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => return recusar(s, e).await,
            Err(e) => return recusar(s, interno(e)).await,
        };
        if !rev.is_empty() && rev != fonte.rev {
            return recusar(s, ErroRemoto::novo(codigos::CONFLITO, "a faixa mudou no PC")).await;
        }
        let tamanho = fonte
            .tamanho
            .or_else(|| fonte.crescendo.as_ref().and_then(|c| c.tamanho()));
        if tamanho.is_some_and(|t| desde > t) {
            return recusar(s, ErroRemoto::novo(codigos::PEDIDO_INVALIDO, "posição depois do fim")).await;
        }
        let _ = s.set_priority(PRIORIDADE_OUVIR);
        let r: Resposta = Ok(json!({
            "tamanho": tamanho, "tipo": fonte.tipo, "qualidade": fonte.qualidade, "rev": fonte.rev,
            "duracao_ms": fonte.duracao_ms,
        }))
        .into();
        quadro::escrever(s, &r).await.map_err(|e| e.to_string())?;
        self.hub.ouvindo(a, Some((faixa, fonte.qualidade)));
        let r = Self::mandar(&fonte, tamanho, desde, s).await;
        if r.is_err() {
            // sem isto o aparelho tomaria o fim do fluxo pelo fim da música
            let _ = s.reset(1u32.into());
        }
        r
    }

    async fn mandar(fonte: &Fonte, tamanho: Option<u64>, desde: u64, s: &mut SendStream) -> Result<(), String> {
        let mut em = desde;
        loop {
            if tamanho.is_some_and(|t| em >= t) {
                return Ok(());
            }
            let f = fonte.arquivo.clone();
            let lido = tokio::task::spawn_blocking(move || {
                let mut b = vec![0u8; BLOCO_OUVIR];
                ler_em(&f, &mut b, em).map(|n| {
                    b.truncate(n);
                    b
                })
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
            if !lido.is_empty() {
                s.write_all(&lido).await.map_err(|e| e.to_string())?;
                em += lido.len() as u64;
                continue;
            }
            match (&fonte.crescendo, tamanho) {
                (Some(c), None) => {
                    if !c.mais_que(em).await? {
                        return Ok(());
                    }
                }
                _ => return Err("o arquivo encolheu no PC".into()),
            }
        }
    }

    /// Um cabeçalho com o tamanho e o corpo inteiro.
    async fn corpo(s: &mut SendStream, r: Result<(Value, Vec<u8>), ErroRemoto>) -> Result<(), String> {
        let (r, corpo) = match r {
            Ok((mut v, corpo)) => {
                v["tamanho"] = json!(corpo.len());
                (Ok(v), corpo)
            }
            Err(e) => (Err(e), Vec::new()),
        };
        quadro::escrever(s, &Resposta::from(r))
            .await
            .map_err(|e| e.to_string())?;
        s.write_all(&corpo).await.map_err(|e| e.to_string())
    }

    /// As operações de streaming, que respondem com um fluxo.
    async fn longo(self: &Arc<Self>, a: &Aparelho, op: &Operacao, s: &mut SendStream) -> Result<(), String> {
        let hub = self.hub.clone();
        let a2 = a.clone();
        match op.clone() {
            Operacao::Arquivo { hash, desde } => self.arquivo(a, &hash, desde, s).await,
            Operacao::Ouvir {
                faixa,
                qualidade,
                desde,
                rev,
            } => self.ouvir(a, &faixa, qualidade, desde, &rev, s).await,
            Operacao::Colecao {
                era,
                versao,
                depois,
                app,
            } => {
                let p = PedidoColecao {
                    era,
                    versao,
                    depois,
                    app,
                };
                let r = tokio::task::spawn_blocking(move || hub.colecao(&a2, &p))
                    .await
                    .unwrap_or_else(|e| Err(interno(e)));
                Self::corpo(s, r).await
            }
            Operacao::Capa { hash, lado } => {
                let r = tokio::task::spawn_blocking(move || hub.capa(&a2, &hash, lado))
                    .await
                    .ok()
                    .flatten()
                    .map(|b| (json!({}), b))
                    .ok_or_else(|| ErroRemoto::novo(codigos::NAO_ACHADO, "capa não encontrada"));
                Self::corpo(s, r).await
            }
            Operacao::Medir { bytes } => {
                let n = bytes.min(MEDIR_MAX);
                quadro::escrever(s, &Resposta::from(Ok(json!({ "tamanho": n }))))
                    .await
                    .map_err(|e| e.to_string())?;
                let b = vec![0x5au8; BLOCO_OUVIR];
                let mut falta = n as usize;
                while falta > 0 {
                    let k = falta.min(b.len());
                    s.write_all(&b[..k]).await.map_err(|e| e.to_string())?;
                    falta -= k;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn fluxo(self: Arc<Self>, id: String, mut s: SendStream, mut r: RecvStream) {
        let c = match tokio::time::timeout(
            ESPERA_CHAMADA,
            quadro::ler_de::<Chamada>(&mut r, || self.permitido(&id)),
        )
        .await
        {
            Ok(Ok(Some(c))) => c,
            Ok(Ok(None)) | Err(_) => return,
            Ok(Err(e)) => {
                let resp: Resposta = Err(ErroRemoto::novo(codigos::PEDIDO_INVALIDO, e.to_string())).into();
                let _ = quadro::escrever(&mut s, &resp).await;
                let _ = s.finish();
                return;
            }
        };
        match c.op {
            Operacao::Eventos { desde } => match self.conferir(&id, &c.op) {
                Ok(_) => {
                    if let Err(e) = self.eventos(&id, desde, &mut s).await {
                        debug!("eventos de {id}: {e}");
                    }
                }
                Err(e) => {
                    let _ = quadro::escrever(&mut s, &Resposta::Erro(e)).await;
                }
            },
            Operacao::Arquivo { .. }
            | Operacao::Ouvir { .. }
            | Operacao::Colecao { .. }
            | Operacao::Capa { .. }
            | Operacao::Medir { .. } => match self.conferir(&id, &c.op) {
                Ok(Some(a)) => {
                    let ouvia = matches!(c.op, Operacao::Ouvir { .. });
                    if let Err(e) = self.longo(&a, &c.op, &mut s).await {
                        debug!("{} para {id}: {e}", c.op.nome());
                    }
                    if ouvia {
                        self.hub.ouvindo(&a, None);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = quadro::escrever(&mut s, &Resposta::Erro(e)).await;
                }
            },
            _ => {
                let resp: Resposta = self.chamada(&id, c).await.into();
                let _ = quadro::escrever(&mut s, &resp).await;
            }
        }
        let _ = s.finish();
    }
}

#[derive(Clone)]
struct Protocolo(Arc<Nucleo>);

impl std::fmt::Debug for Protocolo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Protocolo")
    }
}

impl ProtocolHandler for Protocolo {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let n = self.0.clone();
        let id = conn.remote_id().to_string();
        let conhecido = n.aparelho(&id).ok().flatten();
        if let Some(a) = &conhecido {
            let caminho = ponto::caminho(&conn);
            let _ = n.com_banco(|b| b.aparelho_visto(&id, caminho));
            // o diagnóstico do "ficou no relay": os caminhos agora e depois que o iroh tentou os diretos
            tracing::info!(
                "aparelhos: {} caminhos ao conectar: {}",
                a.nome,
                ponto::caminhos_texto(&conn)
            );
            {
                let (c, nome) = (conn.clone(), a.nome.clone());
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                    if c.close_reason().is_none() {
                        tracing::info!(
                            "aparelhos: {nome} caminhos depois de 20 s: {}",
                            ponto::caminhos_texto(&c)
                        );
                    }
                });
            }
            // revogado: a conexão fica, mas toda chamada recebe `revoked` (o aparelho mostra o motivo)
            if a.estado != EstadoAparelho::Revogado {
                n.hub.aviso(Aviso::Conectou {
                    id: id.clone(),
                    nome: a.nome.clone(),
                    caminho: caminho.into(),
                });
            }
        }
        n.conexoes.trava().entry(id.clone()).or_default().push(conn.clone());
        if !n.permitido(&id) {
            n.entrou_desconhecida(&conn);
        }
        let abertos = Arc::new(());
        while let Ok((mut s, mut r)) = conn.accept_bi().await {
            // `strong_count` conta também o daqui. Pergunta de novo a cada vez: pode ter sido permitido no meio
            if Arc::strong_count(&abertos) > FLUXOS_DE_DESCONHECIDO && !n.permitido(&id) {
                let _ = s.reset(1u32.into());
                let _ = r.stop(1u32.into());
                continue;
            }
            let (f, vez) = (n.clone().fluxo(id.clone(), s, r), abertos.clone());
            tokio::spawn(async move {
                f.await;
                drop(vez);
            });
        }
        n.desconhecidas.trava().retain(|c| c.stable_id() != conn.stable_id());
        {
            let mut m = n.conexoes.trava();
            if let Some(v) = m.get_mut(&id) {
                v.retain(|c| c.stable_id() != conn.stable_id());
                if v.is_empty() {
                    m.remove(&id);
                }
            }
        }
        if conhecido.is_some() {
            let _ = n.com_banco(|b| b.aparelho_visto(&id, ""));
            n.hub.aviso(Aviso::Desconectou { id });
        }
        Ok(())
    }
}

/// Tentativas de conexão que não dão para ler, por origem: (quantas, última ida ao registro).
#[derive(Default)]
struct Ilegiveis(Mutex<HashMap<String, (u64, Option<Instant>)>>);

impl Ilegiveis {
    /// Conta mais uma desta origem; devolve o total quando é hora de escrever no registro (a primeira, e
    /// depois no máximo uma vez por 10 min: em 18/12 foram 465 num dia).
    fn contar(&self, origem: &str) -> Option<u64> {
        let mut m = self.0.trava();
        // origens inventadas não enchem a memória
        if m.len() >= 256 && !m.contains_key(origem) {
            m.clear();
        }
        let e = m.entry(origem.to_owned()).or_default();
        e.0 += 1;
        if e.1.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(600)) {
            return None;
        }
        e.1 = Some(Instant::now());
        Some(e.0)
    }
}

/// Em que porta os relays do iroh respondem às medidas de endereço (QAD) que este ponto faz de tempos em tempos.
const PORTA_QAD: u16 = iroh::defaults::DEFAULT_RELAY_QUIC_PORT;

/// De onde veio um pacote que não abre, para o registro. Medido em 25/12: um ponto sem aparelho nenhum recebe um a cada
/// ~20 s, todos dos relays mais longes: a resposta à medida chega depois de o iroh a ter fechado.
fn origem_ilegivel(ip: std::net::SocketAddr) -> (String, bool) {
    if ip.port() == PORTA_QAD {
        (format!("medida de rede {}", ip.ip()), true)
    } else {
        (format!("direto {}", ip.ip()), false)
    }
}

/// O primeiro pacote que não abre nunca vira conexão. Sai aqui, calado e contado por origem. Aceito, o iroh o recusava do mesmo jeito, com um aviso por pacote e
/// sem limite, que enchia o registro e os "passos até aqui" dos relatos (relato 18).
fn filtro_de_entrada() -> iroh::protocol::IncomingFilter {
    let ilegiveis = Ilegiveis::default();
    Arc::new(move |i: &iroh::endpoint::Incoming| {
        if i.decrypt().is_none() {
            let (origem, medida) = match i.remote_addr() {
                iroh::endpoint::IncomingAddr::Ip(a) => origem_ilegivel(a),
                iroh::endpoint::IncomingAddr::Relay { endpoint_id, .. } => {
                    (format!("relay {}", endpoint_id.fmt_short()), false)
                }
                _ => ("outro".into(), false),
            };
            if let Some(n) = ilegiveis.contar(&origem) {
                if medida {
                    tracing::info!("aparelhos: resposta atrasada de {origem}, sem efeito ({n} desta origem)");
                } else {
                    tracing::warn!("aparelhos: tentativa de conexão ilegível de {origem} ({n} desta origem)");
                }
            }
            return iroh::protocol::IncomingFilterOutcome::Ignore;
        }
        iroh::protocol::IncomingFilterOutcome::Accept
    })
}

/// O servidor rodando. Fechar com [`Servidor::fechar`].
pub struct Servidor {
    router: Router,
    n: Arc<Nucleo>,
}

impl std::fmt::Debug for Servidor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Servidor").field("id", &self.id()).finish()
    }
}

impl Servidor {
    /// Abre o ponto iroh e começa a aceitar aparelhos. Precisa de um runtime tokio.
    pub async fn iniciar(cfg: ConfigServidor, hub: Arc<dyn Hub>) -> Result<Self, String> {
        let chave = ponto::chave(&cfg.chave).map_err(|e| format!("chave do PC: {e}"))?;
        let banco = Banco::abrir(&cfg.banco).map_err(|e| format!("banco: {e}"))?;
        let ultimo = banco.remoto_ultimo_evento().unwrap_or(0);
        let ep = ponto::abrir_na_porta(
            chave,
            cfg.rede,
            vec![ALPN.to_vec()],
            &cfg.chave.with_file_name("pc.porta"),
        )
        .await?;
        let n = Arc::new(Nucleo {
            ep: ep.clone(),
            banco: Mutex::new(banco),
            pareamento: Mutex::new(Pareamento::abrir(Some(&cfg.pareamento), agora())),
            hub,
            nome: cfg.nome,
            parear_ligado: AtomicBool::new(true),
            conexoes: Mutex::new(HashMap::new()),
            desconhecidas: Mutex::new(VecDeque::new()),
            eventos: watch::channel(ultimo).0,
            ritmo: Mutex::new(HashMap::new()),
            fluxos: Mutex::new(HashMap::new()),
            relay: Mutex::new(None),
        });
        let router = Router::builder(ep)
            .incoming_filter(filtro_de_entrada())
            .accept(ALPN, Protocolo(n.clone()))
            .spawn();
        Ok(Self { router, n })
    }

    /// A chave pública do PC (o endereço dele).
    pub fn id(&self) -> String {
        self.router.endpoint().id().to_string()
    }

    /// O endereço completo agora (chave + IPs + relay), para testes locais. O iroh abre um soquete IPv4 e
    /// outro IPv6, cada um com a sua porta: a do IPv6 só atende em `::1`, não em `127.0.0.1`.
    pub fn endereco(&self) -> iroh::EndpointAddr {
        let ep = self.router.endpoint();
        let mut a = ep.addr();
        for s in ep.bound_sockets() {
            let ip = match s.ip() {
                i if !i.is_unspecified() => s,
                std::net::IpAddr::V4(_) => (std::net::Ipv4Addr::LOCALHOST, s.port()).into(),
                std::net::IpAddr::V6(_) => (std::net::Ipv6Addr::LOCALHOST, s.port()).into(),
            };
            a = a.with_ip_addr(ip);
        }
        a
    }

    /// Espera estar alcançável pela internet (relay escolhido). Só faz sentido com `Rede::Internet`.
    pub async fn online(&self) {
        self.router.endpoint().online().await;
    }

    /// O relay próprio do usuário (R11.8), ou `None` para os públicos da n0. Vale na hora, e os aparelhos ficam
    /// sabendo pelo `eu`. Sem resposta dele em 30 s, os públicos voltam para a lista: ninguém fica sem caminho.
    pub async fn usar_relay(&self, u: Option<iroh::RelayUrl>) {
        let antes = std::mem::replace(&mut *self.n.relay.trava(), u.clone());
        if antes == u {
            return;
        }
        let ep = self.router.endpoint().clone();
        ponto::so_este_relay(&ep, u.as_ref(), antes.as_ref()).await;
        let Some(u) = u else { return };
        let n = Arc::downgrade(&self.n);
        tokio::spawn(async move {
            let mut faltas = 0;
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(n) = n.upgrade() else { return };
                if ep.is_closed() || n.relay.trava().as_ref() != Some(&u) {
                    return;
                }
                faltas = if ponto::ligado_ao_relay(&ep, &u) { 0 } else { faltas + 1 };
                if faltas == 6 {
                    tracing::warn!("aparelhos: o relay próprio não respondeu, os públicos voltaram para a lista");
                    ponto::relays_da_n0(&ep).await;
                    return;
                }
            }
        });
    }

    /// O relay próprio está ligado agora (`None`: não há um).
    pub fn relay_ligado(&self) -> Option<bool> {
        let u = self.n.relay.trava().clone()?;
        Some(ponto::ligado_ao_relay(self.router.endpoint(), &u))
    }

    /// O QR de agora.
    pub fn convite(&self) -> Convite {
        let (codigo, _) = self.n.pareamento().codigo(agora());
        Convite {
            pc: self.id(),
            codigo,
            nome: self.n.nome.clone(),
        }
    }

    /// Quando o código atual vence (segundos Unix).
    pub fn convite_vence(&self) -> i64 {
        self.n.pareamento().codigo(agora()).1
    }

    /// Outro código (o QR anterior para de valer).
    pub fn trocar_codigo(&self) {
        self.n.pareamento().trocar(agora());
    }

    /// Liga ou desliga novos pareamentos (os já pareados continuam).
    pub fn aceitar_pareamento(&self, sim: bool) {
        self.n.parear_ligado.store(sim, Ordering::Relaxed);
    }

    pub fn aparelhos(&self) -> Vec<Aparelho> {
        self.n
            .banco
            .trava()
            .aparelhos()
            .unwrap_or_default()
            .into_iter()
            .map(Aparelho::from)
            .collect()
    }

    pub fn permitir(&self, id: &str) -> bool {
        self.n.banco.trava().aparelho_estado(id, "permitido").unwrap_or(false)
    }

    /// Revoga e derruba as conexões abertas dele.
    pub fn revogar(&self, id: &str) -> bool {
        let ok = self.n.banco.trava().aparelho_estado(id, "revogado").unwrap_or(false);
        if let Some(v) = self.n.conexoes.trava().remove(id) {
            for c in v {
                c.close(1u32.into(), b"revogado");
            }
        }
        // acorda os fluxos de eventos para eles conferirem e fecharem
        self.n.eventos.send_modify(|_| {});
        ok
    }

    /// Tira da lista (revogando antes).
    pub fn esquecer(&self, id: &str) -> bool {
        self.revogar(id);
        self.n.banco.trava().aparelho_esquecer(id).unwrap_or(false)
    }

    pub fn mudar_permissoes(&self, id: &str, ps: &[core_model::Permission]) -> bool {
        let ok = self
            .n
            .banco
            .trava()
            .aparelho_permissoes(id, &escrever_permissoes(ps))
            .unwrap_or(false);
        self.n.eventos.send_modify(|_| {});
        ok
    }

    pub fn renomear(&self, id: &str, nome: &str) -> bool {
        self.n
            .banco
            .trava()
            .aparelho_renomear(id, &limpar_nome(nome))
            .unwrap_or(false)
    }

    /// Como este PC vê a rede dele (a tela "Diagnóstico da conexão").
    pub fn retrato(&self) -> ponto::Retrato {
        ponto::retrato(self.router.endpoint())
    }

    /// Como está o IPv6 deste PC (ajuda o celular a chegar direto).
    pub fn ipv6(&self) -> crate::ipv6::Estado {
        crate::ipv6::estado(self.router.endpoint())
    }

    /// O atraso até um aparelho conectado, em ms.
    pub fn atraso_ms(&self, id: &str) -> Option<u64> {
        let g = self.n.conexoes.trava();
        ponto::atraso_ms(g.get(id)?.last()?)
    }

    /// Quantas faixas o aparelho ainda pode abrir ao mesmo tempo ([`FLUXOS_POR_APARELHO`] com nenhuma aberta).
    pub fn vagas_de_ouvir(&self, id: &str) -> usize {
        let g = self.n.fluxos.trava();
        g.get(id).map_or(FLUXOS_POR_APARELHO, |s| s.available_permits())
    }

    /// Por onde um aparelho conectado fala: "local", "direto" ou "relay".
    pub fn lugar(&self, id: &str) -> Option<&'static str> {
        let g = self.n.conexoes.trava();
        Some(ponto::lugar(self.router.endpoint(), g.get(id)?.last()?))
    }

    /// Quem está conectado agora, com o caminho (direto ou relay).
    pub fn conectados(&self) -> Vec<(String, &'static str)> {
        self.n
            .conexoes
            .trava()
            .iter()
            .filter_map(|(id, v)| v.last().map(|c| (id.clone(), ponto::caminho(c))))
            .collect()
    }

    /// Publica um evento para os aparelhos (guardado com número, para retomar).
    pub fn publicar(&self, dados: &Value) -> i64 {
        let seq = self.n.banco.trava().remoto_evento(&dados.to_string()).unwrap_or(0);
        if seq > 0 {
            self.n.eventos.send_replace(seq);
        }
        seq
    }

    /// O número do último evento publicado (o `cursor` da API).
    pub fn publicar_ultimo(&self) -> i64 {
        *self.n.eventos.borrow()
    }

    /// Fecha tudo (conexões e ponto).
    pub async fn fechar(&self) {
        let _ = self.router.shutdown().await;
    }
}

#[cfg(test)]
mod testes {
    use super::juntar_diretos;
    use std::net::SocketAddr;

    fn a(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    /// A resposta atrasada do relay não passa por tentativa de conexão de alguém.
    #[test]
    fn a_resposta_do_relay_nao_e_tentativa_de_conexao() {
        assert_eq!(
            super::origem_ilegivel(a("192.0.2.7:7842")),
            ("medida de rede 192.0.2.7".into(), true)
        );
        assert_eq!(
            super::origem_ilegivel(a("192.0.2.7:50000")),
            ("direto 192.0.2.7".into(), false)
        );
        // a contagem segue por origem: a primeira vai ao registro, as seguintes esperam 10 min
        let i = super::Ilegiveis::default();
        assert_eq!((i.contar("x"), i.contar("x"), i.contar("y")), (Some(1), None, Some(1)));
    }

    /// Relato 18: o primeiro pacote que não abre sai calado; a conexão de verdade entra.
    #[tokio::test]
    async fn o_pacote_que_nao_abre_sai_calado_e_a_conexao_entra() {
        use crate::ponto::{Rede, abrir};
        use iroh::protocol::IncomingFilterOutcome as Sai;
        let ponto = |n: u8| {
            abrir(
                iroh::SecretKey::from_bytes(&[n; 32]),
                Rede::Loopback,
                vec![b"t".to_vec()],
            )
        };
        let (pc, cel) = (ponto(1).await.unwrap(), ponto(2).await.unwrap());
        let onde = pc.bound_sockets().into_iter().find(SocketAddr::is_ipv4).unwrap();
        let filtro = super::filtro_de_entrada();

        // um Initial do QUIC v1 bem formado por fora, com o miolo que chave nenhuma abre
        let mut lixo = vec![
            0xc3, 0, 0, 0, 1, 8, 1, 2, 3, 4, 5, 6, 7, 8, 8, 8, 7, 6, 5, 4, 3, 2, 1, 0,
        ];
        let resto = 1200 - lixo.len() - 2;
        lixo.extend((0x4000 | resto as u16).to_be_bytes());
        lixo.resize(1200, 0x5a);
        let s = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        // os bits reservados do cabeçalho saem ao acaso da chave, e com eles ligados o pacote cai antes: vão várias
        for n in 0..64 {
            lixo[6] = n;
            s.send_to(&lixo, onde).await.unwrap();
        }
        let espera = std::time::Duration::from_secs(10);
        let i = tokio::time::timeout(espera, pc.accept()).await.unwrap().unwrap();
        assert!(matches!(filtro(&i), Sai::Ignore));
        i.ignore();

        let alvo = iroh::EndpointAddr::new(pc.id()).with_ip_addr(onde);
        let liga = tokio::spawn({
            let cel = cel.clone();
            async move { cel.connect(alvo, b"t").await.is_ok() }
        });
        // o que sobrou do lixo passa na frente
        let (i, saida) = loop {
            let i = tokio::time::timeout(espera, pc.accept()).await.unwrap().unwrap();
            match filtro(&i) {
                Sai::Ignore => i.ignore(),
                outra => break (i, outra),
            }
        };
        assert!(matches!(saida, Sai::Accept));
        let c = tokio::time::timeout(espera, i).await.unwrap();
        assert!(c.is_ok() && liga.await.unwrap());
        cel.close().await;
        pc.close().await;
    }

    /// Com uma linha só no tokio, quem espera o banco não segura as outras tarefas.
    #[test]
    fn esperar_o_banco_nao_para_as_outras_conexoes() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let (manda, recebe) = std::sync::mpsc::channel();
        let espera = rt.spawn(async move {
            let outra = tokio::spawn(async move { manda.send(()).unwrap() });
            let andou = super::pode_parar(|| recebe.recv_timeout(std::time::Duration::from_secs(5)).is_ok());
            outra.await.unwrap();
            andou
        });
        assert!(rt.block_on(espera).unwrap(), "a outra tarefa só andou depois");
    }

    #[test]
    fn o_eu_manda_a_rede_local_e_nunca_o_loopback() {
        // o app: soquetes em todas as interfaces; o loopback e o fe80 ficam de fora, a rede local entra
        let v = juntar_diretos(
            vec![a("127.0.0.1:5000"), a("[fe80::1]:5001"), a("[2a01::7]:5001")],
            &[a("0.0.0.0:5000"), a("[::]:5001")],
            || vec!["192.168.0.20".parse().unwrap()],
        );
        assert_eq!(v, ["192.168.0.20:5000", "[2a01::7]:5001"]);
    }

    #[test]
    fn preso_ao_loopback_manda_o_loopback_sem_olhar_a_rede() {
        let ligados = [a("127.0.0.1:5000"), a("[::1]:5001")];
        let v = juntar_diretos(ligados.to_vec(), &ligados, || panic!("não olha as interfaces"));
        assert_eq!(v, ["127.0.0.1:5000", "[::1]:5001"]);
    }

    struct HubVazio;
    impl super::Hub for HubVazio {
        fn atender(&self, _: &super::Aparelho, _: super::Operacao) -> Result<super::Value, super::ErroRemoto> {
            Ok(super::Value::Null)
        }
    }

    /// Um pânico com o banco, as conexões ou o código na mão: os aparelhos continuam sendo atendidos, e o código de
    /// pareamento é outro (a conta de tentativas daquele podia ter se perdido).
    #[tokio::test(flavor = "multi_thread")]
    async fn panico_com_as_travas_na_mao_nao_derruba_o_servidor() {
        let dir = std::env::temp_dir().join(format!("servidor-travas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rede = crate::ponto::Rede::Loopback;
        let pc = super::Servidor::iniciar(
            super::ConfigServidor {
                chave: dir.join("pc.chave"),
                pareamento: dir.join("pareamento.json"),
                banco: dir.join("biblioteca.db"),
                nome: "PC".into(),
                rede,
            },
            std::sync::Arc::new(HubVazio),
        )
        .await
        .unwrap();
        let antes = pc.convite();
        let n = pc.n.clone();
        let r = std::thread::spawn(move || {
            let _b = n.banco.lock().unwrap();
            let _p = n.pareamento.lock().unwrap();
            let _c = n.conexoes.lock().unwrap();
            let _r = n.ritmo.lock().unwrap();
            panic!("com as travas na mão");
        });
        assert!(r.join().is_err());
        let convite = pc.convite();
        assert_ne!(convite.codigo, antes.codigo);
        let chave = crate::ponto::chave(&dir.join("celular.chave")).unwrap();
        let cel = crate::aparelho::Cliente::abrir(chave, rede, pc.endereco(), None)
            .await
            .unwrap();
        cel.parear(&convite, "celular", "celular").await.unwrap();
        assert!(pc.permitir(&cel.id()));
        cel.chamar(super::Operacao::Estado).await.unwrap();
        pc.fechar().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
