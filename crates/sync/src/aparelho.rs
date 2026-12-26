//! O lado do aparelho (celular, outro PC): conecta ao PC só pela chave, pareia, chama operações,
//! acompanha os eventos e guarda a fila sem rede. É o que o app Android usa pelo `mobile-ffi` (R6) e o
//! que o `audiophile aparelho` usa nos testes (R5.6).
//!
//! A fila sem rede substitui a caixa postal do Syncthing: o que muda algo no PC e não pôde ser mandado
//! fica num arquivo do aparelho, com um ID único e a hora, e sai sozinho quando o canal volta. O PC
//! processa cada ID uma vez só; depois de 14 dias o pedido vence.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::Duration;

use core_model::trava::Trava as _;
use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex as AMutex;

use crate::pareamento::Convite;
use crate::ponto::{self, Rede};
use crate::protocolo::{ALPN, Chamada, ErroRemoto, EventoRemoto, InicioEventos, Operacao, Resposta, codigos};
use crate::quadro;
use crate::servidor::FILA_VALIDADE_S;

/// Tempo para achar o PC (descoberta + furo de NAT ou relay).
pub const ESPERA_CONEXAO: Duration = Duration::from_secs(30);
/// Tempo para uma resposta (a busca no Soulseek responde na hora; o resto é rápido).
pub const ESPERA_RESPOSTA: Duration = Duration::from_secs(60);
/// Tempo para abrir um fluxo numa conexão aberta (sem crédito do PC = conexão morta que ainda não caiu).
pub const ESPERA_FLUXO: Duration = Duration::from_secs(10);
/// Sem nenhum pacote do PC por este tempo depois de trocar de rede, a conexão não seguiu.
const MUDA: Duration = Duration::from_secs(4);
/// ...e por este, se nem o relay religou.
const RELAY_PRESO: Duration = Duration::from_secs(2);
/// Quanto esperar pelos pacotes que já vinham quando a rede mudou, em `largar_se_muda`.
const A_CAMINHO: Duration = Duration::from_millis(300);
/// Tempo sem chegar um byte de um arquivo antes de desistir dele (o PC vivo mas parado: disco
/// dormindo, unidade de rede caída). A próxima rodada retoma da parte.
pub const ESPERA_BYTES: Duration = Duration::from_secs(60);
/// Sem nada nos eventos por este tempo (o PC manda um pulso a cada 15 s): a conexão morreu.
pub const ESPERA_EVENTOS: Duration = Duration::from_secs(45);

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// O celular reconhece este começo ("sem contato com o PC") para mostrar o PC fora do ar (Pc.kt, `SEM_CONTATO`).
fn sem_rede(e: impl std::fmt::Display) -> ErroRemoto {
    ErroRemoto::novo(codigos::INDISPONIVEL, format!("sem contato com o PC: {e}")).repetivel(None)
}

/// Uma chamada esperando na fila sem rede.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NaFila {
    pub chamada: Chamada,
    /// Última tentativa e o erro (para a tela mostrar).
    #[serde(default)]
    pub erro: Option<String>,
}

/// A fila sem rede, guardada num arquivo JSON do aparelho.
#[derive(Debug)]
pub struct Fila {
    arquivo: Option<PathBuf>,
    itens: Vec<NaFila>,
}

/// O que aconteceu com uma chamada da fila quando o canal voltou.
#[derive(Debug, Clone, PartialEq)]
pub struct Entregue {
    pub fila: String,
    pub op: Operacao,
    pub resultado: Result<Value, ErroRemoto>,
}

fn novo_id() -> String {
    let b = SecretKey::generate().to_bytes();
    b[..12].iter().map(|x| format!("{x:02x}")).collect()
}

impl Fila {
    pub fn abrir(arquivo: Option<&Path>) -> Self {
        let itens = arquivo
            .and_then(|a| std::fs::read(a).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            arquivo: arquivo.map(Path::to_path_buf),
            itens,
        }
    }

    fn gravar(&self) {
        if let Some(a) = &self.arquivo {
            if let Some(d) = a.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let tmp = a.with_extension("tmp");
            if let Ok(b) = serde_json::to_vec_pretty(&self.itens)
                && std::fs::write(&tmp, b).is_ok()
            {
                let _ = std::fs::rename(&tmp, a);
            }
        }
    }

    /// Põe na fila (só o que muda algo no PC) e devolve o ID.
    pub fn por(&mut self, op: Operacao) -> Option<String> {
        if !op.muda_algo() {
            return None;
        }
        let id = novo_id();
        self.itens.push(NaFila {
            chamada: Chamada {
                fila: Some(id.clone()),
                feita: Some(agora()),
                rastro: feedback::trilha::rastro(),
                op,
            },
            erro: None,
        });
        self.gravar();
        Some(id)
    }

    pub fn itens(&self) -> &[NaFila] {
        &self.itens
    }

    pub fn tirar(&mut self, id: &str) -> bool {
        let n = self.itens.len();
        self.itens.retain(|i| i.chamada.fila.as_deref() != Some(id));
        let mudou = self.itens.len() != n;
        if mudou {
            self.gravar();
        }
        mudou
    }

    /// Joga fora os vencidos (14 dias). Devolve quantos.
    pub fn podar(&mut self, agora: i64) -> usize {
        let n = self.itens.len();
        self.itens
            .retain(|i| i.chamada.feita.is_none_or(|f| agora - f <= FILA_VALIDADE_S));
        let tirados = n - self.itens.len();
        if tirados > 0 {
            self.gravar();
        }
        tirados
    }
}

/// O aparelho conectado (ou tentando) a um PC.
/// Depois de quantas tentativas seguidas sem achar o PC o ponto iroh é refeito ([`Cliente::refazer_ponto`]).
const FALHAS_PARA_REFAZER: u32 = 3;

pub struct Cliente {
    ep: Mutex<Endpoint>,
    chave: SecretKey,
    rede: Rede,
    /// Tentativas seguidas sem achar o PC.
    falhas: AtomicU32,
    refeitos: AtomicU32,
    encerrado: AtomicBool,
    pc: Mutex<EndpointAddr>,
    /// O relay próprio do PC, se ele tem um.
    relay: Mutex<Option<iroh::RelayUrl>>,
    /// A conexão de agora. Trava curta (nunca atravessa um `await`): ler o caminho ou reaproveitar a
    /// conexão não espera uma tentativa de 30 s em andamento.
    conn: Mutex<Option<Connection>>,
    /// Quando a conexão de agora abriu.
    ligada_em: Mutex<Option<std::time::Instant>>,
    /// Uma tentativa de conectar por vez; quem chegou durante ela recebe o mesmo resultado.
    ligando: AMutex<()>,
    /// A última tentativa que falhou (quando, erro); some quando a rede muda.
    falha: Mutex<Option<(std::time::Instant, ErroRemoto)>>,
    /// A rede mudou: a tentativa em andamento recomeça (a que começou com a rede cortada não ia achar).
    mudou: tokio::sync::Notify,
    fila: Mutex<Fila>,
    /// A última tentativa de trocar uma conexão no relay por uma direta (no máximo uma por minuto).
    tentou_direto: Mutex<Option<std::time::Instant>>,
    espera: Duration,
    espera_bytes: Duration,
}

impl std::fmt::Debug for Cliente {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cliente")
            .field("pc", &self.pc.trava().id)
            .finish_non_exhaustive()
    }
}

/// Lê a chave do PC (o texto do QR).
pub fn ler_chave(pc: &str) -> Result<EndpointId, ErroRemoto> {
    pc.trim()
        .parse()
        .map_err(|e| ErroRemoto::novo(codigos::PEDIDO_INVALIDO, format!("chave do PC inválida: {e}")))
}

impl Cliente {
    /// Abre o ponto do aparelho. `chave` é a identidade dele (guardada pelo app); `fila` o arquivo
    /// da fila sem rede.
    pub async fn abrir(chave: SecretKey, rede: Rede, pc: EndpointAddr, fila: Option<&Path>) -> Result<Self, String> {
        let ep = ponto::abrir(chave.clone(), rede, vec![]).await?;
        Ok(Self {
            ep: Mutex::new(ep),
            chave,
            rede,
            falhas: AtomicU32::new(0),
            refeitos: AtomicU32::new(0),
            encerrado: AtomicBool::new(false),
            pc: Mutex::new(pc),
            relay: Mutex::new(None),
            conn: Mutex::new(None),
            ligada_em: Mutex::new(None),
            ligando: AMutex::new(()),
            falha: Mutex::new(None),
            mudou: tokio::sync::Notify::new(),
            fila: Mutex::new(Fila::abrir(fila)),
            tentou_direto: Mutex::new(None),
            espera: ESPERA_CONEXAO,
            espera_bytes: ESPERA_BYTES,
        })
    }

    /// Outro tempo para achar o PC (o app encurta quando sabe que está sem rede).
    pub fn com_espera(mut self, espera: Duration) -> Self {
        self.espera = espera;
        self
    }

    /// Outro tempo sem bytes de um arquivo (testes).
    pub fn com_espera_bytes(mut self, espera: Duration) -> Self {
        self.espera_bytes = espera;
        self
    }

    /// Tempo sem chegar um byte de um arquivo antes de desistir dele.
    pub fn espera_bytes(&self) -> Duration {
        self.espera_bytes
    }

    fn ponto(&self) -> Endpoint {
        self.ep.trava().clone()
    }

    /// Quantas vezes o ponto iroh foi refeito.
    pub fn pontos_refeitos(&self) -> u32 {
        self.refeitos.load(Relaxed)
    }

    /// Fecha o ponto iroh e abre outro com a mesma identidade. O app do celular fica dias aberto; um ponto
    /// com as portas, o relay ou a descoberta presos num estado ruim não se curava sozinho, e só reabrir o
    /// app resolvia. Chamado com `ligando` na mão.
    async fn refazer_ponto(&self, espera: Duration) {
        let velho = self.ponto();
        // a mesma chave em dois pontos ao mesmo tempo confunde o relay: o velho sai antes
        let _ = tokio::time::timeout(espera, tokio::spawn(async move { velho.close().await })).await;
        if self.encerrado.load(Relaxed) {
            return;
        }
        match ponto::abrir(self.chave.clone(), self.rede, vec![]).await {
            Ok(novo) => {
                let relay = self.relay.trava().clone();
                if let Some(u) = relay {
                    ponto::juntar_relay(&novo, &u).await;
                }
                *self.ep.trava() = novo.clone();
                self.refeitos.fetch_add(1, Relaxed);
                // encerrou enquanto abria: este também sai
                if self.encerrado.load(Relaxed) {
                    novo.close().await;
                }
                tracing::info!("ponto de rede refeito depois de {} falhas", self.falhas.load(Relaxed));
            }
            Err(e) => tracing::warn!("não deu para refazer o ponto de rede: {e}"),
        }
    }

    fn viva(&self) -> Option<Connection> {
        self.conn
            .trava()
            .as_ref()
            .filter(|c| c.close_reason().is_none())
            .cloned()
    }

    /// A chave pública deste aparelho.
    pub fn id(&self) -> String {
        self.chave.public().to_string()
    }

    /// O relay próprio do PC (do `eu`): entra no endereço discado, ao lado do que a descoberta achar.
    pub async fn usar_relay(&self, u: Option<iroh::RelayUrl>) {
        let antes = std::mem::replace(&mut *self.relay.trava(), u.clone());
        if antes == u {
            return;
        }
        {
            let mut pc = self.pc.trava();
            let mut a = EndpointAddr::new(pc.id);
            for r in pc.relay_urls().filter(|r| Some(*r) != antes.as_ref()).chain(u.as_ref()) {
                a = a.with_relay_url(r.clone());
            }
            for e in pc.ip_addrs() {
                a = a.with_ip_addr(*e);
            }
            *pc = a;
        }
        let ep = self.ponto();
        if let Some(a) = &antes {
            ep.remove_relay(a).await;
        }
        if let Some(u) = &u {
            ponto::juntar_relay(&ep, u).await;
        }
    }

    /// Os endereços diretos do PC (do `eu`): entram no endereço discado. Se a conexão de agora está no
    /// relay e algum é novo, abre outra já com eles (a de agora fica para o que corre nela; as próximas
    /// chamadas vão na nova). Devolve se mudou algo.
    pub async fn usar_enderecos(&self, enderecos: &[std::net::SocketAddr]) -> bool {
        let novo = {
            let mut pc = self.pc.trava();
            let antes: std::collections::BTreeSet<_> = pc.ip_addrs().copied().collect();
            let mut a = EndpointAddr::new(pc.id);
            for u in pc.relay_urls() {
                a = a.with_relay_url(u.clone());
            }
            for e in enderecos {
                a = a.with_ip_addr(*e);
            }
            let depois: std::collections::BTreeSet<_> = a.ip_addrs().copied().collect();
            if antes != depois {
                *pc = a;
            }
            (antes != depois, pc.clone())
        };
        let (mudou, novo) = novo;
        if let Some(c) = self.viva()
            && ponto::caminho(&c) == "relay"
            && novo.ip_addrs().next().is_some()
        {
            {
                let mut t = self.tentou_direto.trava();
                if !mudou && t.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                    return false;
                }
                *t = Some(std::time::Instant::now());
            }
            let _g = self.ligando.lock().await;
            if let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(8), self.ponto().connect(novo, ALPN)).await {
                // espera o iroh escolher o caminho; só troca se a nova saiu do relay
                for _ in 0..10 {
                    if ponto::caminho(&n) == "direto" {
                        tracing::info!("caminho direto pelos endereços do PC");
                        *self.conn.trava() = Some(n);
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                n.close(0u32.into(), b"sem caminho direto");
            }
        }
        mudou
    }

    /// A conexão aberta (`true` se foi reaproveitada) ou uma nova.
    async fn conexao_de(&self, nova: bool) -> Result<(Connection, bool), ErroRemoto> {
        let antes = self.conn.trava().clone();
        if !nova && let Some(c) = self.viva() {
            return Ok((c, true));
        }
        let pedi = std::time::Instant::now();
        let _g = self.ligando.lock().await;
        // outra tarefa conectou enquanto esta esperava a vez
        if let Some(c) = self.viva()
            && antes.as_ref().is_none_or(|a| a.stable_id() != c.stable_id())
        {
            return Ok((c, false));
        }
        // outra tarefa acabou de falhar: o mesmo erro, sem mais 30 s de tentativa
        if let Some((quando, e)) = self.falha.trava().as_ref()
            && *quando >= pedi
        {
            return Err(e.clone());
        }
        let n = self.falhas.load(Relaxed);
        if !self.encerrado.load(Relaxed)
            && ((n > 0 && n.is_multiple_of(FALHAS_PARA_REFAZER)) || self.ponto().is_closed())
        {
            self.refazer_ponto(Duration::from_secs(5)).await;
        }
        let mut ep = self.ponto();
        let mut preso = None;
        // O prazo de refazer anda depois de cada vez: fixo em `pedi`, uma tentativa que passava dele (o 4G oscilando
        // a mantinha viva) refazia o ponto a cada volta, sem fim (relato 9). E a tentativa inteira tem um limite: cada
        // aviso de rede recomeça a espera, e sem ele a chamada podia nunca voltar.
        let mut refazer_em = pedi + self.espera * 10;
        let limite = pedi + self.espera * 3;
        let r = loop {
            let mudou = self.mudou.notified();
            let preso_em = preso.unwrap_or(refazer_em);
            let resta = limite.saturating_duration_since(std::time::Instant::now());
            tokio::select! {
                r = tokio::time::timeout(self.espera.min(resta), ep.connect(self.pc.trava().clone(), ALPN)) => break r
                    .map_err(|_| sem_rede(format!("não achei o PC em {} s", self.espera.as_secs())))
                    .and_then(|r| r.map_err(sem_rede)),
                // a rede mudou no meio: recomeça já, com o prazo inteiro
                // (sem conexão a perder, basta um segundo; e outra troca não adia o prazo)
                _ = mudou => preso = preso.or(Some(std::time::Instant::now() + Duration::from_secs(1))),
                // ...e o relay continua tentando pela rede velha (ver `largar_se_muda`)
                _ = tokio::time::sleep_until(preso_em.into()) => {
                    preso = None;
                    refazer_em = std::time::Instant::now() + self.espera * 10;
                    if !ponto::ligado_a_um_relay(&ep) && !self.encerrado.load(Relaxed) {
                        self.refazer_ponto(Duration::from_millis(500)).await;
                        ep = self.ponto();
                    }
                }
            }
        };
        match r {
            Ok(c) => {
                *self.falha.trava() = None;
                self.falhas.store(0, Relaxed);
                *self.conn.trava() = Some(c.clone());
                *self.ligada_em.trava() = Some(std::time::Instant::now());
                Ok((c, false))
            }
            Err(e) => {
                self.falhas.fetch_add(1, Relaxed);
                *self.falha.trava() = Some((std::time::Instant::now(), e.clone()));
                Err(e)
            }
        }
    }

    async fn abrir_bi(c: &Connection) -> Result<(iroh::endpoint::SendStream, iroh::endpoint::RecvStream), String> {
        match tokio::time::timeout(ESPERA_FLUXO, c.open_bi()).await {
            Ok(r) => r.map_err(|e| e.to_string()),
            Err(_) => Err("a conexão com o PC parou de responder".into()),
        }
    }

    /// Abre um fluxo; se a conexão reaproveitada tinha caído (o PC fechou, a rede trocou de Wi-Fi
    /// para 4G), reconecta uma vez.
    async fn fluxo(&self) -> Result<(iroh::endpoint::SendStream, iroh::endpoint::RecvStream), ErroRemoto> {
        let (c, reaproveitada) = self.conexao_de(false).await?;
        match Self::abrir_bi(&c).await {
            Ok(f) => Ok(f),
            Err(_) if reaproveitada => {
                c.close(0u32.into(), b"parada");
                let (c, _) = self.conexao_de(true).await?;
                Self::abrir_bi(&c).await.map_err(sem_rede)
            }
            Err(e) => Err(sem_rede(e)),
        }
    }

    /// A rede do aparelho mudou (entrou no Wi-Fi, caiu para o 4G). No Android o iroh não percebe sozinho
    /// (o monitor de rede dele é vazio lá): sem este aviso, só nas sondagens periódicas — minutos presos no
    /// relay ao chegar em casa. Com ele, refaz os endereços e tenta o caminho direto já.
    pub async fn rede_mudou(&self) {
        self.falha.trava().take();
        // rede nova: a tentativa de há pouco não diz nada desta
        self.tentou_direto.trava().take();
        self.ponto().network_change().await;
        self.mudou.notify_waiters();
        self.largar_se_muda().await;
    }

    /// Depois de trocar de rede a conexão costuma seguir sozinha no endereço novo. Quando não segue, ninguém avisa:
    /// tudo ficava preso nela até vencer por silêncio (até 28 s medidos numa rede que oscila). Pergunta algo ao PC e,
    /// se não chegar nem um pacote em `MUDA`, larga: quem estava esperando conecta de novo na hora.
    async fn largar_se_muda(&self) {
        let Some(c) = self.viva() else { return };
        let pergunta = async {
            let (mut s, mut r) = c.open_bi().await.ok()?;
            quadro::escrever(&mut s, &Chamada::agora(Operacao::Eu)).await.ok()?;
            s.finish().ok()?;
            quadro::ler::<Resposta>(&mut r).await.ok()
        };
        tokio::pin!(pergunta);
        // o que já estava a caminho quando a rede sumiu ainda chega: não prova que a conexão vive
        if tokio::time::timeout(A_CAMINHO, &mut pergunta).await.is_ok() {
            return;
        }
        let antes = c.stats().udp_rx.datagrams;
        let muda = |c: &Connection| c.stats().udp_rx.datagrams == antes;
        if tokio::time::timeout(RELAY_PRESO - A_CAMINHO, &mut pergunta)
            .await
            .is_ok()
        {
            return;
        }
        let ep = self.ponto();
        let refazer = muda(&c) && !ponto::ligado_a_um_relay(&ep);
        if !refazer && (tokio::time::timeout(MUDA - RELAY_PRESO, &mut pergunta).await.is_ok() || !muda(&c)) {
            return;
        }
        tracing::info!("a conexão não seguiu na rede nova: abrindo outra");
        // quem conectar enquanto isso espera o ponto novo
        let _g = refazer.then(|| self.ligando.try_lock().ok()).flatten();
        c.close(0u32.into(), b"parada");
        // o iroh começa a religar o relay assim que a rede velha some, ainda por ela, e o aviso da nova não interrompe:
        // são até 10 s presos (ou uma espera de até 16 s entre tentativas). Um ponto novo religa na hora.
        if _g.is_some() {
            self.refazer_ponto(Duration::from_millis(500)).await;
        }
    }

    /// "direto", "relay" ou "" (sem conexão).
    pub async fn caminho(&self) -> &'static str {
        match self.viva() {
            Some(c) => ponto::caminho(&c),
            None => "",
        }
    }

    /// Manda uma chamada e espera a resposta.
    pub async fn chamar_inteira(&self, c: &Chamada) -> Result<Value, ErroRemoto> {
        let t = std::time::Instant::now();
        let r = self.chamar_ja(c).await;
        // o que pede a cada poucos segundos se junta na trilha; o que falhou fica nos passos
        use feedback::trilha::{self, Tipo, Valor};
        let (nome, dados) = trilha::acao(&c.op);
        let mut campos = vec![
            ("qual", Valor::Limpo(nome)),
            ("dados", Valor::Limpo(dados)),
            ("caminho", self.caminho().await.into()),
            ("ms", t.elapsed().into()),
        ];
        let mut tipo = Tipo::App;
        match &r {
            Ok(v) => {
                campos.push(("res", "ok".into()));
                if let (Operacao::Eu, Some(k)) = (&c.op, v["codigos"].as_str()) {
                    feedback::codigo::do_pc(k);
                }
            }
            Err(e) => {
                tipo = Tipo::Aviso;
                campos.push(("res", "falhou".into()));
                campos.push(("codigo", Valor::chave(&e.codigo)));
                campos.push(("motivo", Valor::de_fora(&e.mensagem)));
            }
        }
        trilha::registrar(tipo, "pc.chamada", &campos);
        r
    }

    async fn chamar_ja(&self, c: &Chamada) -> Result<Value, ErroRemoto> {
        let tinha = self.viva().is_some();
        let r = match self.uma_vez(c).await {
            // a conexão guardada morreu no meio (o fluxo abriu, mas a resposta não veio): de novo,
            // numa conexão nova. O PC não processa duas vezes o que tem `fila`; o resto é leitura
            // ou ação que o motor confere (cancelar um cancelado é conflito, não duplicata).
            // ...mas se ela morreu por silêncio (a rede sumiu), outra tentativa só gastaria mais 30 s:
            // falha já (o que muda algo vai para a fila; o aviso de rede do Android reconecta)
            Err(e) if tinha && e.codigo == codigos::INDISPONIVEL && !self.morreu_calada() => {
                if let Some(c) = self.conn.trava().take() {
                    c.close(0u32.into(), b"parada");
                }
                self.uma_vez(c).await
            }
            r => r,
        };
        r?.into()
    }

    /// `Err`: o canal falhou. O erro que o PC respondeu vem dentro da `Resposta`: a conexão está boa e fica (um "não
    /// achei a pasta de prontos" passava por queda, e o celular reconectava sem parar).
    async fn uma_vez(&self, c: &Chamada) -> Result<Resposta, ErroRemoto> {
        let (mut s, mut r) = self.fluxo().await?;
        quadro::escrever(&mut s, c).await.map_err(sem_rede)?;
        s.finish().map_err(sem_rede)?;
        let resp = tokio::time::timeout(ESPERA_RESPOSTA, quadro::ler::<Resposta>(&mut r))
            .await
            .map_err(|_| sem_rede("o PC não respondeu"))?
            .map_err(sem_rede)?
            .ok_or_else(|| sem_rede("o PC fechou sem responder"))?;
        Ok(resp)
    }

    pub async fn chamar(&self, op: Operacao) -> Result<Value, ErroRemoto> {
        self.chamar_inteira(&Chamada::agora(op)).await
    }

    /// Chama; se o PC estiver fora de alcance e a operação mudar algo, guarda na fila.
    /// `Ok(Ok(valor))`: feito. `Ok(Err(id))`: ficou na fila com este ID. `Err(erro)`: o PC recusou
    /// (ou está fora e a operação não entra na fila).
    pub async fn chamar_ou_enfileirar(&self, op: Operacao) -> Result<Result<Value, String>, ErroRemoto> {
        match self.chamar(op.clone()).await {
            Ok(v) => Ok(Ok(v)),
            Err(e) if e.codigo == codigos::INDISPONIVEL && op.muda_algo() => {
                let id = self.fila.trava().por(op).ok_or(e)?;
                Ok(Err(id))
            }
            Err(e) => Err(e),
        }
    }

    /// Pareia com o convite do QR.
    pub async fn parear(&self, convite: &Convite, nome: &str, tipo: &str) -> Result<Value, ErroRemoto> {
        self.chamar(Operacao::Parear {
            codigo: convite.codigo.clone(),
            nome: nome.into(),
            tipo: tipo.into(),
        })
        .await
    }

    /// Manda o que está na fila. Para no primeiro "sem rede" (o resto espera a próxima vez).
    pub async fn esvaziar_fila(&self) -> Vec<Entregue> {
        self.fila.trava().podar(agora());
        let itens: Vec<NaFila> = self.fila.trava().itens().to_vec();
        let mut v = Vec::new();
        for i in itens {
            let id = i.chamada.fila.clone().unwrap_or_default();
            let r = self.chamar_inteira(&i.chamada).await;
            match &r {
                Err(e) if e.repetir => {
                    if let Some(x) = self
                        .fila
                        .trava()
                        .itens
                        .iter_mut()
                        .find(|x| x.chamada.fila.as_deref() == Some(&id))
                    {
                        x.erro = Some(e.mensagem.clone());
                    }
                    if e.codigo == codigos::INDISPONIVEL {
                        break;
                    }
                }
                _ => {
                    self.fila.trava().tirar(&id);
                    v.push(Entregue {
                        fila: id,
                        op: i.chamada.op.clone(),
                        resultado: r,
                    });
                }
            }
        }
        self.fila.trava().gravar();
        v
    }

    pub fn fila(&self) -> Vec<NaFila> {
        self.fila.trava().itens().to_vec()
    }

    /// Acompanha os eventos: chama `f` com cada um até o PC fechar ou `f` devolver `false`.
    /// Devolve o último número visto (para retomar dali).
    pub async fn eventos(
        &self,
        desde: i64,
        mut inicio: impl FnMut(&InicioEventos),
        mut f: impl FnMut(&EventoRemoto) -> bool,
    ) -> Result<i64, ErroRemoto> {
        let (mut s, mut r) = self.fluxo().await?;
        quadro::escrever(&mut s, &Chamada::agora(Operacao::Eventos { desde }))
            .await
            .map_err(sem_rede)?;
        s.finish().map_err(sem_rede)?;
        // o primeiro quadro é o início, ou um erro (sem permissão)
        let primeiro: Value = tokio::time::timeout(ESPERA_RESPOSTA, quadro::ler(&mut r))
            .await
            .map_err(|_| sem_rede("o PC não respondeu"))?
            .map_err(sem_rede)?
            .ok_or_else(|| sem_rede("o PC fechou"))?;
        if primeiro.get("r").is_some() {
            let resp: Resposta = serde_json::from_value(primeiro).map_err(sem_rede)?;
            let r: Result<Value, ErroRemoto> = resp.into();
            r?;
            return Ok(desde);
        }
        let ini: InicioEventos = serde_json::from_value(primeiro).map_err(sem_rede)?;
        inicio(&ini);
        let mut ultimo = if ini.recarregar { ini.ultimo } else { desde.max(0) };
        loop {
            let lido = tokio::time::timeout(ESPERA_EVENTOS, quadro::ler::<EventoRemoto>(&mut r))
                .await
                .map_err(|_| sem_rede("o PC parou de mandar eventos"))?;
            match lido {
                Ok(Some(e)) => {
                    ultimo = e.seq;
                    if e.dados.get("tipo").and_then(Value::as_str) == Some("pulso") {
                        continue;
                    }
                    if !f(&e) {
                        return Ok(ultimo);
                    }
                }
                Ok(None) => return Ok(ultimo),
                Err(e) => return Err(sem_rede(e)),
            }
        }
    }

    /// Abre um fluxo longo: o cabeçalho e o que vem depois dele.
    pub async fn abrir_fluxo(&self, op: Operacao) -> Result<(Value, iroh::endpoint::RecvStream), ErroRemoto> {
        let (mut s, mut r) = self.fluxo().await?;
        quadro::escrever(&mut s, &Chamada::agora(op)).await.map_err(sem_rede)?;
        s.finish().map_err(sem_rede)?;
        // o mesmo prazo dos bytes: o PC abrindo o arquivo num disco que dorme
        let resp: Resposta = tokio::time::timeout(self.espera_bytes, quadro::ler(&mut r))
            .await
            .map_err(|_| sem_rede(format!("o PC parou de mandar por {} s", self.espera_bytes.as_secs())))?
            .map_err(sem_rede)?
            .ok_or_else(|| sem_rede("o PC fechou"))?;
        Ok((Result::<Value, ErroRemoto>::from(resp)?, r))
    }

    /// Abre um fluxo de arquivo: devolve o tamanho total e o fluxo para ler os bytes (R5.3).
    pub async fn abrir_arquivo(&self, hash: &str, desde: u64) -> Result<(u64, iroh::endpoint::RecvStream), ErroRemoto> {
        let op = Operacao::Arquivo {
            hash: hash.into(),
            desde,
        };
        let (v, r) = self.abrir_fluxo(op).await?;
        Ok((v.get("tamanho").and_then(Value::as_u64).unwrap_or(0), r))
    }

    /// Um fluxo longo inteiro na memória (página do catálogo, capa): o cabeçalho e o corpo.
    pub async fn baixar_corpo(&self, op: Operacao, max: usize) -> Result<(Value, Vec<u8>), ErroRemoto> {
        let (v, mut r) = self.abrir_fluxo(op).await?;
        let n = v.get("tamanho").and_then(Value::as_u64).unwrap_or(0) as usize;
        if n > max {
            return Err(ErroRemoto::novo(
                codigos::PEDIDO_INVALIDO,
                format!("resposta grande demais ({n} bytes)"),
            ));
        }
        let mut b = Vec::with_capacity(n);
        let mut buf = vec![0u8; 64 * 1024];
        while b.len() < n {
            match tokio::time::timeout(self.espera_bytes, r.read(&mut buf)).await {
                Ok(Ok(Some(k))) => b.extend_from_slice(&buf[..k]),
                Ok(Ok(None)) => break,
                Ok(Err(e)) => return Err(sem_rede(e)),
                Err(_) => return Err(sem_rede("o PC parou de mandar")),
            }
        }
        if b.len() != n {
            return Err(sem_rede("a resposta veio pela metade"));
        }
        Ok((v, b))
    }

    /// A velocidade do caminho de agora, em kbit/s, recebendo `bytes` do PC (até 15 s).
    pub async fn medir(&self, bytes: u64) -> Result<u32, ErroRemoto> {
        let (_, mut r) = self.abrir_fluxo(Operacao::Medir { bytes }).await?;
        let t0 = std::time::Instant::now();
        let mut n = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        while t0.elapsed() < Duration::from_secs(15) {
            match tokio::time::timeout(Duration::from_secs(10), r.read(&mut buf)).await {
                Ok(Ok(Some(k))) => n += k as u64,
                Ok(Ok(None)) => break,
                Ok(Err(e)) => return Err(sem_rede(e)),
                Err(_) => break,
            }
        }
        let _ = r.stop(0u32.into());
        Ok((n as f64 * 8.0 / 1000.0 / t0.elapsed().as_secs_f64().max(0.001)) as u32)
    }

    /// "local", "direto", "relay" ou "" (sem conexão).
    pub fn lugar(&self) -> &'static str {
        let Some(c) = self.viva() else { return "" };
        let ep = self.ponto();
        let l = ponto::lugar(&ep, &c);
        // uma VPN dos dois lados (Tailscale) pode ser o único caminho vivo mesmo em casa: os dois na mesma sub-rede
        // e respondendo rápido
        if l == "direto" && ponto::atraso_ms(&c).is_some_and(|ms| ms < 30) {
            let meus: Vec<_> = ep.addr().ip_addrs().map(|a| a.ip()).collect();
            let dele: Vec<_> = self.pc.trava().ip_addrs().map(|a| a.ip()).collect();
            if ponto::mesma_sub_rede(&meus, &dele) {
                return "local";
            }
        }
        l
    }

    /// Há quanto tempo a conexão está aberta. Uma recém-nascida quase sempre começa pelo relay e passa ao direto logo depois.
    pub fn idade(&self) -> Option<Duration> {
        self.viva()?;
        self.ligada_em.trava().map(|t| t.elapsed())
    }

    /// O atraso de ida e volta do caminho de agora, em ms.
    pub fn atraso_ms(&self) -> Option<u64> {
        ponto::atraso_ms(&self.viva()?)
    }

    /// "ipv4", "ipv6" ou "" (relay ou sem conexão).
    pub fn versao_ip(&self) -> &'static str {
        self.viva().map(|c| ponto::versao_ip(&c)).unwrap_or("")
    }

    /// Como este aparelho vê a rede dele (a tela "Diagnóstico da conexão").
    pub fn retrato(&self) -> ponto::Retrato {
        ponto::retrato(&self.ponto())
    }

    /// Preso no relay, tenta de novo os endereços diretos do PC (no máximo uma vez por minuto).
    pub async fn tentar_direto(&self) {
        let v: Vec<_> = self.pc.trava().ip_addrs().copied().collect();
        if !v.is_empty() {
            self.usar_enderecos(&v).await;
        }
    }

    fn morreu_calada(&self) -> bool {
        self.conn
            .trava()
            .as_ref()
            .and_then(|c| c.close_reason())
            .is_some_and(|r| matches!(r, iroh::endpoint::ConnectionError::TimedOut))
    }

    /// Fecha a conexão de agora (a próxima chamada conecta de novo).
    pub fn soltar(&self) {
        if let Some(c) = self.conn.trava().take() {
            c.close(0u32.into(), b"solta");
        }
    }

    pub async fn fechar(self) {
        self.encerrar().await;
    }

    /// Fecha a conexão e o ponto sem consumir o cliente (quem divide o cliente entre tarefas).
    pub async fn encerrar(&self) {
        self.encerrado.store(true, Relaxed);
        let c = self.conn.trava().take();
        if let Some(c) = c {
            c.close(0u32.into(), b"tchau");
        }
        self.ponto().close().await;
    }
}
