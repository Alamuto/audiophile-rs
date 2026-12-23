//! Os aparelhos dentro do motor (R5): o servidor do canal iroh e as operações que ele atende.
//!
//! O servidor roda num runtime tokio próprio (duas linhas); as operações que mexem nos pedidos vão
//! para a linha da esteira ([`esteira::Comando::Remoto`]) e esperam a resposta, e as leituras vão
//! direto ao banco. O JSON das respostas usa as chaves da API v1 do hub (`contracts/hub-v1.md`), que é
//! o que o app do celular já sabe ler.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use core_model::trava::Trava as _;
use core_model::{Command, Event};
use core_pipeline::busca::Tipo;
use core_pipeline::estados::Estado;
use core_pipeline::pedidos::Pedido;
use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::protocolo::{AcaoBiblioteca, ErroRemoto, Operacao, Qualidade, TipoBusca, VERSAO, codigos};
use sync::selecao::Selecao;
use sync::servidor::{Aviso, ConfigServidor, Fonte, Hub, PedidoColecao, Servidor};
use tracing::{info, warn};

use crate::escolha::NaoGravou;
use crate::esteira::{AcaoRemota, Busca, Comando};
use crate::{Motor, Res};

/// Quanto o aparelho espera a esteira responder uma ação.
const ESPERA_ESTEIRA: Duration = Duration::from_secs(20);

/// O servidor ligado.
pub struct Remoto {
    rt: tokio::runtime::Runtime,
    servidor: Servidor,
    parar: Arc<AtomicBool>,
}

impl std::fmt::Debug for Remoto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Remoto").field("servidor", &self.servidor).finish()
    }
}

impl Remoto {
    pub fn servidor(&self) -> &Servidor {
        &self.servidor
    }

    /// Roda algo assíncrono do servidor a partir de uma linha comum.
    pub fn bloquear<F: std::future::Future>(&self, f: F) -> F::Output {
        self.rt.block_on(f)
    }
}

impl Drop for Remoto {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        self.rt.block_on(self.servidor.fechar());
    }
}

/// Onde o servidor guarda as coisas dele.
pub fn arquivos(dados: &Path) -> (PathBuf, PathBuf) {
    (dados.join("pc.chave"), dados.join("pareamento.json"))
}

/// O nome do PC no aparelho: o configurado, ou o do computador.
pub fn nome_do_pc(configurado: &str) -> String {
    let n = configurado.trim();
    if !n.is_empty() {
        return n.to_owned();
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Audiophile".into())
}

impl Motor {
    /// Liga (ou desliga, conforme `[rede] ligada`) o servidor dos aparelhos. `true` se ficou ligado.
    pub fn remoto_ligar(&self) -> Res<bool> {
        let rede = *self.0.rede_aparelhos.trava();
        self.remoto_ligar_com(rede)
    }

    /// A rede em que [`Motor::remoto_ligar`] abre o servidor (o padrão é `Internet`). A bancada passa
    /// `Loopback`: um clique em "ligar" não abre porta para fora nem faz o firewall do Windows perguntar.
    pub fn usar_rede_aparelhos(&self, rede: sync::ponto::Rede) {
        *self.0.rede_aparelhos.trava() = rede;
    }

    /// Como [`Motor::remoto_ligar`], escolhendo a rede (testes usam `Loopback`).
    pub fn remoto_ligar_com(&self, rede: sync::ponto::Rede) -> Res<bool> {
        let c = self.config();
        if !c.rede.ligada {
            self.remoto_desligar();
            return Ok(false);
        }
        if let Some(r) = self.remoto() {
            r.servidor.aceitar_pareamento(c.rede.aceitar_pareamento);
            r.rt.block_on(r.servidor.usar_relay(sync::ponto::ler_relay(&c.rede.relay)));
            return Ok(true);
        }
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("aparelhos")
            .enable_all()
            .build()?;
        let (chave, pareamento) = arquivos(&self.locais().dados);
        let cfg = ConfigServidor {
            chave,
            pareamento,
            banco: self.locais().banco(),
            nome: nome_do_pc(&c.rede.nome),
            rede,
        };
        let hub: Arc<dyn Hub> = Arc::new(HubMotor {
            m: self.clone(),
            buscas: Default::default(),
            servidos: Default::default(),
            catalogo: Default::default(),
        });
        let servidor = rt.block_on(Servidor::iniciar(cfg, hub)).map_err(crate::Erro::Arquivo)?;
        servidor.aceitar_pareamento(c.rede.aceitar_pareamento);
        rt.block_on(servidor.usar_relay(sync::ponto::ler_relay(&c.rede.relay)));
        info!("aparelhos: PC {} esperando", servidor.id());
        let parar = Arc::new(AtomicBool::new(false));
        let remoto = Arc::new(Remoto {
            rt,
            servidor,
            parar: parar.clone(),
        });
        // os eventos do motor viram eventos para os aparelhos
        let mut rx = self.assinar();
        let fraco = Arc::downgrade(&remoto);
        let motor = self.clone();
        std::thread::Builder::new()
            .name("aparelhos-eventos".into())
            .spawn(move || {
                use tokio::sync::broadcast::error::TryRecvError;
                while !parar.load(Ordering::Relaxed) {
                    match rx.try_recv() {
                        Ok(ev) => {
                            let Some(r) = fraco.upgrade() else { break };
                            if let Some(dados) = evento_para_aparelho(&motor, &ev) {
                                r.servidor.publicar(&dados);
                            }
                            // pedido convertido, ou aparelhos mudaram: quem deve receber?
                            // (Pronto chega como `SemCelular` no contrato)
                            if matches!(
                                ev,
                                Event::RequestChanged {
                                    state: core_model::RequestState::SemCelular,
                                    ..
                                } | Event::DevicesChanged
                            ) {
                                motor.sincronia_avaliar();
                            }
                        }
                        Err(TryRecvError::Lagged(_)) => {}
                        Err(TryRecvError::Closed) => break,
                        Err(TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(100)),
                    }
                }
            })?;
        self.vigiar_o_sono(remoto.parar.clone());
        *self.0.remoto.trava() = Some(remoto);
        self.avisar(Event::DevicesChanged);
        Ok(true)
    }

    pub fn remoto_desligar(&self) {
        let r = self.0.remoto.trava().take();
        if let Some(r) = r {
            // fecha já, mesmo que outra parte ainda segure uma cópia (o `Drop` só viria depois dela)
            r.parar.store(true, Ordering::Relaxed);
            r.rt.block_on(r.servidor.fechar());
            drop(r);
            self.avisar(Event::DevicesChanged);
        }
    }

    /// O servidor, se ligado.
    pub fn remoto(&self) -> Option<Arc<Remoto>> {
        self.0.remoto.trava().clone()
    }

    /// A interface conta o que está tocando (para o controle remoto mostrar).
    pub fn definir_tocando(&self, dados: Value) {
        *self.0.tocando.trava() = Some(dados);
    }

    /// Alguém (a interface) está ouvindo os comandos de reprodução.
    pub fn definir_controle_remoto(&self, sim: bool) {
        self.0.controle_remoto.store(sim, Ordering::Relaxed);
    }
}

/// O evento do motor como o aparelho vê (os tipos do SSE da API v1).
fn evento_para_aparelho(m: &Motor, ev: &Event) -> Option<Value> {
    match ev {
        Event::RequestChanged { id, .. } => {
            let id = format!("{id:012x}");
            let p = m.pedido(&id).ok().flatten()?;
            Some(json!({
                "type": "request.state", "id": p.id, "state": p.estado.chave(), "label": p.estado.rotulo(),
                "title": p.titulo, "origin": p.origem,
            }))
        }
        Event::LibraryScanFinished {
            added,
            changed,
            removed,
            ..
        } if added + changed + removed > 0 => {
            Some(json!({"type": "library.changed", "files": added + changed, "removed": removed}))
        }
        Event::Notice {
            title, message, warn, ..
        } => Some(json!({"type": "notice", "title": title, "message": message, "warn": warn})),
        _ => None,
    }
}

/// Teto de buscas por aparelho por hora (contra abuso; o ritmo fino é da esteira).
pub const BUSCAS_POR_HORA: usize = 120;

/// O que um aparelho pode pedir: hash → (arquivo, tamanho).
type Servidos = std::collections::HashMap<String, (PathBuf, u64)>;

fn ler_escolha(v: Value) -> Result<Selecao, ErroRemoto> {
    let s: Selecao = serde_json::from_value(v).map_err(|e| erro(codigos::PEDIDO_INVALIDO, format!("escolha: {e}")))?;
    s.validar().map_err(|e| erro(codigos::PEDIDO_INVALIDO, e))
}

/// O motor visto pelos aparelhos.
struct HubMotor {
    m: Motor,
    /// Buscas recentes por aparelho (limites).
    buscas: std::sync::Mutex<std::collections::HashMap<String, std::collections::VecDeque<std::time::Instant>>>,
    /// Do último manifesto de cada aparelho: hash → (arquivo, tamanho). Só isto pode ser pedido.
    servidos: std::sync::Mutex<std::collections::HashMap<String, Servidos>>,
    /// O último catálogo montado: as páginas seguintes saem dele, para não misturar duas listas.
    catalogo: std::sync::Mutex<Option<Arc<crate::escolha::Catalogo>>>,
}

fn erro(codigo: &str, msg: impl Into<String>) -> ErroRemoto {
    ErroRemoto::novo(codigo, msg)
}

/// Por que não há o que escolher: quase sempre, a pasta de prontos que não existe (ou o disco desligado).
fn sem_catalogo(m: &Motor, e: &crate::Erro) -> ErroRemoto {
    if m.config().esteira.prontos.is_dir() {
        interno(e)
    } else {
        erro(codigos::INDISPONIVEL, "o PC não achou a pasta de prontos")
    }
}

fn interno(e: impl std::fmt::Display) -> ErroRemoto {
    erro(codigos::INTERNO, e.to_string())
}

fn tipo(t: TipoBusca) -> Tipo {
    match t {
        TipoBusca::Album => Tipo::Album,
        TipoBusca::Faixa => Tipo::Faixa,
        TipoBusca::Artista => Tipo::Artista,
    }
}

/// Estados em que o pedido mostra os candidatos (para escolher ou trocar a fonte).
fn com_candidatos(e: Estado) -> bool {
    matches!(e, Estado::Escolhendo | Estado::NaFila | Estado::Baixando)
}

/// A visão de um pedido (o `request.json` da API v1).
pub fn vista_pedido(m: &Motor, p: &Pedido, detalhe: bool) -> Value {
    let mut v = json!({
        "id": p.id, "kind": p.tipo.chave(), "origin": p.origem, "state": p.estado.chave(), "label": p.estado.rotulo(),
        "title": p.titulo, "error": p.erro, "attempts": p.tentativas, "query": p.consulta,
        "created": p.criado, "updated": p.atualizado,
        "quality_warning": p.laudo.get("espectro").filter(|e| e.get("veredito").and_then(Value::as_str) != Some("ok"))
            .map(|e| json!({"verdict": e.get("veredito"), "label": e.get("rotulo")})),
    });
    if com_candidatos(p.estado) {
        v["candidates"] = p.laudo.get("candidatos").cloned().unwrap_or(json!([]));
    }
    if p.estado == Estado::Baixando
        && let Some(prog) = progresso(m, p)
    {
        v["progress"] = prog;
    }
    if detalhe {
        let mut laudo = p.laudo.clone();
        if let Some(o) = laudo.as_object_mut() {
            o.remove("candidatos");
        }
        v["report"] = laudo;
        v["timeline"] = m
            .linha_do_tempo(&p.id)
            .unwrap_or_default()
            .into_iter()
            .map(|e| json!({"ts": e.quando, "from": e.de.map(|x| x.chave()), "to": e.para.chave(), "reason": e.motivo, "data": e.dados}))
            .collect();
    }
    v
}

fn progresso(m: &Motor, p: &Pedido) -> Option<Value> {
    use core_pipeline::busca::{Rede, Situacao};
    if core_pipeline::esteira::vem_direto(p) {
        // o plugin só conta a fração
        let f = p.laudo.pointer("/direta/progresso").and_then(Value::as_f64)?;
        return Some(json!({"bytes": (f * 100.0) as u64, "total": 100, "files_done": 0, "files": 0, "speed": 0}));
    }
    let dl = p.laudo.get("download")?;
    let usuario = dl.get("usuario")?.as_str()?;
    let caminhos: Vec<&str> = dl
        .get("caminhos")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let rede = crate::rede::RedeMotor(m.clone());
    let minhas: Vec<_> = rede
        .transferencias(usuario)
        .into_iter()
        .filter(|t| caminhos.contains(&t.caminho.as_str()))
        .collect();
    let total = minhas
        .iter()
        .map(|t| t.tamanho)
        .sum::<u64>()
        .max(dl.get("total").and_then(Value::as_u64).unwrap_or(0));
    Some(json!({
        "bytes": minhas.iter().map(|t| t.feito.min(t.tamanho)).sum::<u64>(),
        "total": total,
        "files_done": minhas.iter().filter(|t| t.situacao == Situacao::Concluida).count(),
        "files": caminhos.len().max(minhas.len()),
        "speed": minhas.iter().map(|t| t.velocidade).sum::<u64>(),
    }))
}

impl HubMotor {
    /// Manda uma ação para a linha da esteira e espera a resposta.
    fn acao(&self, a: AcaoRemota) -> Result<Vec<String>, ErroRemoto> {
        let (tx, rx) = std::sync::mpsc::channel();
        if !self.m.esteira(Comando::Remoto(a, tx)) {
            return Err(erro(codigos::INDISPONIVEL, "a esteira está desligada no PC").repetivel(None));
        }
        match rx.recv_timeout(ESPERA_ESTEIRA) {
            Ok(Ok(ids)) => Ok(ids),
            Ok(Err((codigo, msg))) => Err(erro(&codigo, msg)),
            Err(_) => Err(erro(codigos::INDISPONIVEL, "a esteira não respondeu").repetivel(Some(10))),
        }
    }

    fn pedido(&self, id: &str) -> Result<Pedido, ErroRemoto> {
        self.m
            .pedido(id)
            .map_err(interno)?
            .ok_or_else(|| erro(codigos::NAO_ACHADO, format!("pedido não encontrado: {id}")))
    }

    fn vistas(&self, ids: &[String]) -> Value {
        ids.iter()
            .filter_map(|id| self.m.pedido(id).ok().flatten())
            .map(|p| vista_pedido(&self.m, &p, false))
            .collect()
    }

    /// Ação sobre um pedido: devolve o pedido como ficou.
    /// Pronto para ouvir: o celular toca pelos IDs, sem baixar; e se o pedido está marcado para baixar nele.
    fn para_ouvir(&self, a: &Aparelho, p: &Pedido, v: &mut Value) {
        v["no_celular"] = json!(self.m.pedidos_no_celular(&a.id).contains(&p.id));
        if !p.saidas.is_empty() {
            v["faixas"] = json!(self.m.faixas_do_pedido(p));
        }
    }

    fn sobre(&self, a: AcaoRemota) -> Result<Value, ErroRemoto> {
        let ids = self.acao(a)?;
        let id = ids.first().ok_or_else(|| interno("a esteira não devolveu o pedido"))?;
        Ok(vista_pedido(&self.m, &self.pedido(id)?, false))
    }

    /// O limite de busca do aparelho (chamado antes de cada busca nova): só o teto por hora, contra
    /// abuso. O ritmo fino (uma busca por vez, intervalo mínimo) é da esteira, que guarda o pedido em
    /// "buscando" e tenta de novo; recusar aqui fazia o pedido feito em sequência se perder no celular.
    fn limite_de_busca(&self, aparelho: &str) -> Result<(), ErroRemoto> {
        let agora = std::time::Instant::now();
        let mut g = self.buscas.trava();
        let q = g.entry(aparelho.to_owned()).or_default();
        while q
            .front()
            .is_some_and(|t| agora.duration_since(*t) > Duration::from_secs(3600))
        {
            q.pop_front();
        }
        if q.len() >= BUSCAS_POR_HORA {
            let falta = 3600 - q.front().map_or(0, |t| agora.duration_since(*t).as_secs()) as i64;
            return Err(erro(codigos::RITMO, "buscas demais nesta hora").repetivel(Some(falta.max(1))));
        }
        q.push_back(agora);
        Ok(())
    }

    /// O manifesto do aparelho (o que ele deve ter) e a lista do que ele pode pedir.
    fn manifesto(&self, a: &Aparelho, livre: Option<u64>) -> Result<sync::manifesto::Manifesto, ErroRemoto> {
        let man = self
            .m
            .manifesto_para_com(a, livre)
            .map_err(|e| erro(codigos::INDISPONIVEL, e.to_string()))?;
        let prontos = self.m.config().esteira.prontos.clone();
        let mapa: std::collections::HashMap<String, (PathBuf, u64)> = man
            .arquivos()
            .map(|x| (x.hash.clone(), (prontos.join(&x.caminho), x.tamanho)))
            .collect();
        self.servidos.trava().insert(a.id.clone(), mapa);
        Ok(man)
    }

    fn exigir_soulseek(&self) -> Result<(), ErroRemoto> {
        if self.m.soulseek_conectado() {
            Ok(())
        } else {
            Err(erro(codigos::SOULSEEK, "o PC não está conectado ao Soulseek").repetivel(Some(30)))
        }
    }

    /// Um link ou um plugin de baixar começam sem o Soulseek.
    fn exigir_fonte(&self, consulta: &str) -> Result<(), ErroRemoto> {
        if core_pipeline::esteira::e_link(consulta) || self.m.traz_por_plugin() {
            return Ok(());
        }
        self.exigir_soulseek()
    }

    fn estado(&self) -> Result<Value, ErroRemoto> {
        let m = &self.m;
        let pedidos = m.pedidos(1000).map_err(interno)?;
        let mut contagens = serde_json::Map::new();
        for p in &pedidos {
            let n = contagens.entry(p.estado.chave()).or_insert(json!(0));
            *n = json!(n.as_u64().unwrap_or(0) + 1);
        }
        let c = m.contagens().map_err(interno)?;
        let cursor = m.remoto().map(|r| r.servidor().publicar_ultimo()).unwrap_or(0);
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"), "api": VERSAO,
            "running": m.esteira_ligada(), "current": m.esteira_atual(),
            "soulseek": {"ok": m.soulseek_conectado()},
            "counts": contagens, "library": {"files": c.faixas, "albums": c.albuns},
            "cursor": cursor,
        }))
    }

    /// O álbum que o aparelho apontou: pelos arquivos dos prontos (como o celular os vê) ou por artista
    /// e álbum na coleção. Devolve a pasta da coleção e o nome do álbum.
    fn album_da_colecao(
        &self,
        arquivos: &[String],
        artista: &str,
        album: &str,
    ) -> Result<(PathBuf, String), ErroRemoto> {
        let c = self.m.config().esteira.clone();
        if c.colecao.as_os_str().is_empty() {
            return Err(erro(codigos::INDISPONIVEL, "a esteira não tem coleção escolhida"));
        }
        if let Some(rel) = arquivos.first() {
            // prontos/<rel>.opus → coleção/<rel>.<flac...>: a pasta é a mesma, relativa
            let rel = Path::new(rel.trim_start_matches(['/', '\\']));
            if rel.components().any(|x| matches!(x, std::path::Component::ParentDir)) {
                return Err(erro(codigos::PEDIDO_INVALIDO, "caminho inválido"));
            }
            let pasta = c.colecao.join(rel.parent().unwrap_or(Path::new("")));
            if !pasta.is_dir() {
                return Err(erro(codigos::NAO_ACHADO, "álbum fora da coleção"));
            }
            return Ok((pasta, album.to_owned()));
        }
        let j = self.m.ja_tenho(artista, album, "").map_err(interno)?;
        match j.pasta.filter(|_| j.na_colecao) {
            Some(rel) => Ok((c.colecao.join(rel), album.to_owned())),
            None => Err(erro(codigos::NAO_ACHADO, "álbum fora da coleção")),
        }
    }

    fn biblioteca(
        &self,
        acao: AcaoBiblioteca,
        arquivos: &[String],
        artista: &str,
        album: &str,
        confirmar: bool,
    ) -> Result<Value, ErroRemoto> {
        let (pasta, album) = self.album_da_colecao(arquivos, artista, album)?;
        let album_opt = Some(album.clone()).filter(|a| !a.is_empty());
        match acao {
            AcaoBiblioteca::Melhorar => {
                self.exigir_soulseek()?;
                let ids = self.acao(AcaoRemota::Melhorar(pasta, album_opt, false))?;
                Ok(json!({"status": "requested", "requests": self.vistas(&ids)}))
            }
            AcaoBiblioteca::Completar => {
                self.exigir_soulseek()?;
                let ids = self.acao(AcaoRemota::CompletarAlbum(pasta, album_opt))?;
                if ids.is_empty() {
                    Ok(json!({"status": "complete"}))
                } else {
                    Ok(json!({"status": "requested", "requests": self.vistas(&ids)}))
                }
            }
            AcaoBiblioteca::Apagar => {
                if !confirmar {
                    return Err(erro(codigos::PEDIDO_INVALIDO, "apagar exige confirmar"));
                }
                let a = core_pipeline::esteira::album_da_pasta(&pasta, album_opt.as_deref())
                    .ok_or_else(|| erro(codigos::NAO_ACHADO, "sem faixas legíveis"))?;
                let faixas: Vec<PathBuf> = a.faixas.iter().map(|f| f.caminho.clone()).collect();
                let lixeira = self
                    .m
                    .apagar_album(&faixas)
                    .map_err(|e| erro(codigos::CONFLITO, e.to_string()))?;
                Ok(json!({"status": "deleted", "tracks": faixas.len(), "trash": lixeira}))
            }
        }
    }

    /// Grava o que veio do aparelho onde a curadoria lê (`do-celular/`), como o Syncthing fazia.
    fn do_aparelho(&self, nome: &str, conteudo: &[u8]) -> Result<(), ErroRemoto> {
        let dir = self.m.do_celular_para_gravar();
        let alvo = dir.join(nome);
        if let Some(p) = alvo.parent() {
            std::fs::create_dir_all(p).map_err(interno)?;
        }
        let tmp = alvo.with_extension("tmp");
        std::fs::write(&tmp, conteudo).map_err(interno)?;
        std::fs::rename(&tmp, &alvo).map_err(interno)?;
        Ok(())
    }

    fn controle(&self, a: &Aparelho, cmd: Command) -> Result<Value, ErroRemoto> {
        if !self.m.0.controle_remoto.load(Ordering::Relaxed) {
            return Err(erro(codigos::INDISPONIVEL, "o PC está sem janela: nada para controlar"));
        }
        self.m.avisar(Event::RemoteCommand {
            device: a.id.clone(),
            command: cmd,
        });
        Ok(json!({"ok": true}))
    }
}

impl Hub for HubMotor {
    fn atender(&self, a: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        let m = &self.m;
        match op {
            Operacao::Estado => self.estado(),
            Operacao::Buscar {
                consulta,
                tipo: t,
                permitir_perdas,
            } => {
                if consulta.trim().is_empty() {
                    return Err(erro(codigos::PEDIDO_INVALIDO, "busca vazia"));
                }
                self.exigir_fonte(&consulta)?;
                self.limite_de_busca(&a.id)?;
                let b = Busca {
                    consulta,
                    tipo: tipo(t),
                    auto: false,
                    wishlist: false,
                    com_perdas: permitir_perdas,
                    origem: "celular".into(),
                    chave_idem: None,
                    faltam: Vec::new(),
                };
                self.sobre(AcaoRemota::Pedir(b))
            }
            Operacao::Busca { id, limite } => {
                let p = self.pedido(&id)?;
                let mut v = vista_pedido(m, &p, false);
                let cands = p.laudo.get("candidatos").cloned().unwrap_or(json!([]));
                let cands: Vec<Value> = cands.as_array().cloned().unwrap_or_default();
                let n = limite.unwrap_or(cands.len()).min(cands.len());
                v["candidates"] = Value::Array(cands[..n].to_vec());
                v["done"] = json!(p.estado != Estado::Buscando);
                self.para_ouvir(a, &p, &mut v);
                Ok(v)
            }
            Operacao::Candidato { id } => {
                for p in m.pedidos(300).map_err(interno)? {
                    if let Some(c) = p
                        .laudo
                        .get("candidatos")
                        .and_then(Value::as_array)
                        .and_then(|v| v.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(&id)))
                    {
                        let mut c = c.clone();
                        c["request_id"] = json!(p.id);
                        return Ok(c);
                    }
                }
                Err(erro(codigos::NAO_ACHADO, "candidato não encontrado"))
            }
            Operacao::Pedir { candidato: Some(c), .. } => {
                // o candidato é de um pedido esperando escolha: escolher nele
                for p in m.pedidos(300).map_err(interno)? {
                    let tem = p
                        .laudo
                        .get("candidatos")
                        .and_then(Value::as_array)
                        .is_some_and(|v| v.iter().any(|x| x.get("id").and_then(Value::as_str) == Some(&c)));
                    if tem {
                        self.exigir_soulseek()?;
                        return self.sobre(AcaoRemota::Escolher(p.id, c));
                    }
                }
                Err(erro(codigos::NAO_ACHADO, "candidato não encontrado"))
            }
            Operacao::Pedir {
                consulta,
                tipo: t,
                auto,
                wishlist,
                permitir_perdas,
                chave,
                no_celular,
                ..
            } => {
                let consulta = consulta.unwrap_or_default();
                if consulta.trim().is_empty() {
                    return Err(erro(codigos::PEDIDO_INVALIDO, "falta a consulta ou o candidato"));
                }
                if let Some(k) = &chave
                    && !(8..=80).contains(&k.len())
                {
                    return Err(erro(
                        codigos::PEDIDO_INVALIDO,
                        "chave de idempotência com 8 a 80 caracteres",
                    ));
                }
                self.exigir_fonte(&consulta)?;
                self.limite_de_busca(&a.id)?;
                let b = Busca {
                    consulta,
                    tipo: tipo(t),
                    auto: auto.unwrap_or(false),
                    wishlist,
                    com_perdas: permitir_perdas,
                    origem: "celular".into(),
                    chave_idem: chave,
                    faltam: Vec::new(),
                };
                let mut v = self.sobre(AcaoRemota::Pedir(b))?;
                if no_celular && let Some(id) = v["id"].as_str().map(str::to_owned) {
                    m.pedido_no_celular(&a.id, &id, true).map_err(interno)?;
                    v["no_celular"] = json!(true);
                }
                Ok(v)
            }
            Operacao::Pedidos { estados, limite, desde } => {
                let limite = limite.unwrap_or(100).clamp(1, 500);
                let todos = m.pedidos(1000).map_err(interno)?;
                let marcados = m.pedidos_no_celular(&a.id);
                let v: Vec<Value> = todos
                    .iter()
                    .filter(|p| estados.is_empty() || estados.iter().any(|e| e == p.estado.chave()))
                    .filter(|p| desde.is_none_or(|d| p.atualizado > d))
                    .take(limite)
                    .map(|p| {
                        let mut v = vista_pedido(m, p, false);
                        v["no_celular"] = json!(marcados.contains(&p.id));
                        v
                    })
                    .collect();
                let cursor = m.remoto().map(|r| r.servidor().publicar_ultimo()).unwrap_or(0);
                Ok(json!({"requests": v, "cursor": cursor}))
            }
            Operacao::Pedido { id } => {
                let p = self.pedido(&id)?;
                let mut v = vista_pedido(m, &p, true);
                self.para_ouvir(a, &p, &mut v);
                Ok(v)
            }
            Operacao::PedidoNoCelular { id, sim } => {
                let p = self.pedido(&id)?;
                m.pedido_no_celular(&a.id, &p.id, sim).map_err(interno)?;
                Ok(json!({"ok": true, "no_celular": sim}))
            }
            Operacao::Cancelar { id } => self.sobre(AcaoRemota::Cancelar(id)),
            Operacao::TentarDeNovo { id } => self.sobre(AcaoRemota::TentarDeNovo(id)),
            Operacao::AceitarQuarentena { id } => self.sobre(AcaoRemota::AceitarQuarentena(id)),
            Operacao::Escolher { id, candidato } => {
                self.exigir_soulseek()?;
                self.sobre(AcaoRemota::Escolher(id, candidato))
            }
            Operacao::ParaWishlist { id } => self.sobre(AcaoRemota::ParaWishlist(id)),
            Operacao::TrocarFonte { id, candidato } => {
                self.exigir_soulseek()?;
                self.sobre(AcaoRemota::TrocarFonte(id, candidato))
            }
            Operacao::JaTenho { artista, album, faixa } => {
                let j = m.ja_tenho(&artista, &album, &faixa).map_err(interno)?;
                Ok(json!({
                    "in_flacs": j.na_colecao, "in_prontos": j.nos_prontos, "quality": j.qualidade,
                    "path_rel": j.pasta, "tracks": j.faixas, "index_ready": true,
                }))
            }
            Operacao::Biblioteca {
                acao,
                arquivos,
                artista,
                album,
                confirmar,
            } => self.biblioteca(acao, &arquivos, &artista, &album, confirmar),
            Operacao::Faltando { artista } => {
                use core_pipeline::busca::faltando::{MusicBrainz, albuns_que_faltam};
                core_meta::musicbrainz::definir_contato(&m.config().esteira.contato_musicbrainz);
                let tenho = |a: &str, b: &str| m.ja_tenho(a, b, "").is_ok_and(|j| j.na_colecao);
                let lista = albuns_que_faltam(&MusicBrainz, &artista, &tenho)
                    .map_err(|e| erro(codigos::INDISPONIVEL, e.to_string()).repetivel(Some(60)))?;
                Ok(json!({
                    "artist": artista,
                    "albums": lista.iter().map(|a| json!({"title": a.titulo, "year": a.ano, "mbid": a.mbid})).collect::<Vec<_>>(),
                }))
            }
            Operacao::ReceberAlbum { artista, album } => {
                let r = m.receber_album(a, &artista, &album).map_err(interno)?;
                Ok(match r {
                    Some((pasta, faixas)) => json!({"found": true, "folder": pasta, "tracks": faixas}),
                    None => json!({"found": false}),
                })
            }
            Operacao::HistoricoPc { desde, limite } => {
                let limite = if limite == 0 { 5_000 } else { limite.min(20_000) } as usize;
                let h = m.com_banco(|b| b.historico_desde(desde, limite)).map_err(interno)?;
                let cheio = h.len() == limite;
                let ultimo = h.last().map_or(desde, |r| r.quando);
                // o que o próprio aparelho tocou ele já tem
                let h: Vec<_> = h.into_iter().filter(|r| r.aparelho != a.nome).collect();
                Ok(json!({
                    "plays": h.iter().map(|r| json!({
                        "when": r.quando,
                        "ms": r.tocado_ms,
                        "duration_ms": r.duracao_ms,
                        "title": r.titulo,
                        "artists": r.artistas,
                        "album": r.album,
                    })).collect::<Vec<_>>(),
                    "more": cheio,
                    "last": ultimo,
                }))
            }
            Operacao::EstatisticasPc => {
                let prontos = m.config().esteira.prontos.clone();
                let arq = prontos
                    .join(core_pipeline::curadoria::AUDIOFILO)
                    .join(core_pipeline::curadoria::estatisticas::NOME_PC);
                let mut v: Value = std::fs::read(&arq)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or(json!({"plays": [], "favorites": []}));
                v["available"] = json!(arq.is_file());
                Ok(v)
            }
            Operacao::EstatisticasAparelho { dados } => {
                if dados.get("v") != Some(&json!(1)) {
                    return Err(erro(codigos::PEDIDO_INVALIDO, "estatísticas: só a versão 1"));
                }
                let b = serde_json::to_vec_pretty(&dados).map_err(interno)?;
                self.do_aparelho(core_pipeline::curadoria::estatisticas::NOME_CELULAR, &b)?;
                let (achadas, total) = m.estatisticas_do_aparelho(&a.id, &dados).map_err(interno)?;
                Ok(json!({"ok": true, "matched": achadas, "total": total}))
            }
            Operacao::Remocao => {
                let u = m.curadoria_ultima();
                Ok(json!({
                    "enabled": m.config().esteira.remocao_propagada,
                    "last": u.as_ref().and_then(|r| r.remocao.as_ref()),
                    "pending_confirmation": u.as_ref().and_then(|r| r.remocao.as_ref()).is_some_and(|r| r.retidos > 0),
                }))
            }
            Operacao::Amigos => {
                let s = m.config().soulseek.clone();
                Ok(json!({
                    "user": s.usuario,
                    "friends": s.amigos.iter().map(|a| json!({
                        "name": a.nome, "note": a.nota, "seen": a.visto, "country": a.pais, "trusted": a.confiavel,
                    })).collect::<Vec<_>>(),
                }))
            }
            Operacao::Playlists => {
                let u = m.curadoria_ultima();
                Ok(json!({
                    "enabled": m.config().esteira.playlists_celular,
                    "last": u.as_ref().and_then(|r| r.playlists.as_ref()).map(|p| json!({
                        "written": p.gravadas, "removed": p.removidas, "imported": p.importadas,
                    })),
                }))
            }
            Operacao::PlaylistsAparelho { dados } => {
                // [{"nome": "...", "m3u8": "..."}]: cada uma vira do-celular/playlists/<nome>.m3u8
                let lista = dados
                    .get("playlists")
                    .and_then(Value::as_array)
                    .ok_or_else(|| erro(codigos::PEDIDO_INVALIDO, "faltam as playlists"))?;
                let mut n = 0;
                for p in lista {
                    let (Some(nome), Some(texto)) = (
                        p.get("nome").and_then(Value::as_str),
                        p.get("m3u8").and_then(Value::as_str),
                    ) else {
                        continue;
                    };
                    let nome = core_pipeline::curadoria::playlists::nome_de_playlist(nome);
                    if nome.is_empty() {
                        continue;
                    }
                    self.do_aparelho(&format!("playlists/{nome}.m3u8"), texto.as_bytes())?;
                    n += 1;
                }
                // a ponte roda já (na linha da esteira), sem esperar a rodada de 10 min
                m.esteira(Comando::Curar(false));
                Ok(json!({"received": n}))
            }
            Operacao::Tocar => self.controle(a, Command::Play),
            Operacao::Pausar => self.controle(a, Command::Pause),
            Operacao::Proxima => self.controle(a, Command::Next),
            Operacao::Anterior => self.controle(a, Command::Previous),
            Operacao::Volume { volume } => self.controle(a, Command::SetVolume(volume.clamp(0.0, 1.0))),
            Operacao::Tocando => Ok(m.0.tocando.trava().clone().unwrap_or(json!({"playing": false}))),
            Operacao::Manifesto { livre } => {
                let man = self.manifesto(a, livre)?;
                serde_json::to_value(&man).map_err(interno)
            }
            Operacao::Recebidos { arquivos, tudo } => {
                let lista: Vec<(String, String)> = arquivos.into_iter().map(|r| (r.caminho, r.hash)).collect();
                let n = lista.len();
                let novas = m
                    .com_banco(|b| b.sync_entregues_marcar(&a.id, &lista, tudo))
                    .map_err(interno)?;
                if novas > 0 {
                    m.avisar(Event::DeviceSynced {
                        id: a.id.clone(),
                        name: a.nome.clone(),
                        tracks: novas as u64,
                    });
                }
                let movidos = m.sincronia_avaliar();
                m.avisar(Event::DevicesChanged);
                Ok(json!({"ok": true, "files": n, "moved": movidos}))
            }
            Operacao::Selecao { selecao, base, sair } => {
                let s = ler_escolha(selecao)?;
                let base = base.map(ler_escolha).transpose()?;
                let s = m
                    .aparelho_escolher_de(&a.id, s, base.as_ref(), sair)
                    .map_err(|e| match e {
                        NaoGravou::Mudou(_) => erro(codigos::CONFLITO, "a escolha mudou no PC; confira de novo"),
                        NaoGravou::SaiMais(_) => erro(codigos::CONFLITO, "o que sai do celular mudou; confira de novo"),
                        NaoGravou::Erro(e) => interno(e),
                    })?;
                Ok(json!({"selecao": s.para_json(), "escolha": s.impressao()}))
            }
            Operacao::PreviaSelecao { selecao, base, livre } => {
                let minha = ler_escolha(selecao)?;
                let atual = Selecao::de(&a.selecao);
                // a do PC mudou desde que o celular a leu: junta as duas, e a pessoa confere o resultado
                let base = base.map(ler_escolha).transpose()?.unwrap_or_else(|| atual.clone());
                let juntou = base != atual;
                let s = if juntou {
                    Selecao::juntar(&base, &minha, &atual)
                } else {
                    minha
                };
                let p = m.previa_da_escolha_com(a, &s, livre).map_err(|e| sem_catalogo(m, &e))?;
                let mut v = serde_json::to_value(&p).map_err(interno)?;
                v["selecao"] = s.para_json();
                v["base"] = atual.para_json();
                v["escolha"] = json!(s.impressao());
                v["juntou"] = json!(juntou);
                Ok(v)
            }
            Operacao::Catalogo { versao, desde } => {
                if desde > 0 {
                    let g = self.catalogo.trava().clone();
                    return match g.filter(|c| c.versao == versao) {
                        Some(c) => Ok(c.pagina(desde)),
                        None => Err(erro(codigos::CONFLITO, "a coleção do PC mudou; recomece a lista")),
                    };
                }
                let c = Arc::new(m.catalogo_dos_prontos().map_err(|e| sem_catalogo(m, &e))?);
                let mut v = if c.versao == versao {
                    json!({"versao": c.versao, "igual": true})
                } else {
                    let mut v = c.pagina(0);
                    v["playlists"] = json!(c.playlists);
                    v["total_musicas"] = json!(c.musicas());
                    v["fora"] = json!(c.fora);
                    v
                };
                for (k, x) in m.catalogo_vivo(a, &c).as_object().into_iter().flatten() {
                    v[k] = x.clone();
                }
                *self.catalogo.trava() = Some(c);
                Ok(v)
            }
            Operacao::Capas { hashes } => Ok(m.capas_do_catalogo(&hashes)),
            Operacao::Preparar {
                tocando,
                de_fora,
                faixas,
                qualidade,
                qualidade_tocando,
            } => {
                m.aparelho_tocando(a, &tocando, de_fora.then_some(qualidade_tocando.unwrap_or(qualidade)));
                m.preparar_para_ouvir(&faixas, qualidade);
                Ok(json!({"ok": true}))
            }
            Operacao::Ouvidas { vezes } => {
                let n = m.registrar_ouvidas_do_aparelho(a, &vezes).map_err(interno)?;
                Ok(json!({"novas": n}))
            }
            Operacao::Amar { faixas, amada } => {
                let n = m.amar_do_catalogo(&faixas, amada).map_err(interno)?;
                Ok(json!({"mudou": n}))
            }
            Operacao::Conferir { arquivos } => Ok(json!({"tem": m.conferir_arquivos(&arquivos)})),
            // tratadas pelo servidor
            Operacao::Saude
            | Operacao::Parear { .. }
            | Operacao::Eu
            | Operacao::Eventos { .. }
            | Operacao::Arquivo { .. }
            | Operacao::Diagnostico
            | Operacao::Medir { .. }
            | Operacao::Colecao { .. }
            | Operacao::Capa { .. }
            | Operacao::Ouvir { .. }
            | Operacao::Aparelhos
            | Operacao::ConfirmarRemocao => Err(erro(codigos::PROIBIDO, "não por aqui")),
        }
    }

    fn arquivo(&self, a: &Aparelho, hash: &str) -> Option<(PathBuf, u64)> {
        let g = self.servidos.trava();
        let (p, t) = g.get(&a.id)?.get(hash)?.clone();
        // ainda é o mesmo arquivo?
        (std::fs::metadata(&p).ok()?.len() == t).then_some((p, t))
    }

    fn ouvir(&self, _a: &Aparelho, faixa: &str, q: Qualidade) -> Result<Fonte, ErroRemoto> {
        self.m.fonte_de(faixa, q)
    }

    fn colecao(&self, a: &Aparelho, p: &PedidoColecao) -> Result<(Value, Vec<u8>), ErroRemoto> {
        self.m.pagina_do_catalogo(a, p)
    }

    fn capa(&self, _a: &Aparelho, hash: &str, lado: u32) -> Option<Vec<u8>> {
        if !sync::catalogo::id_de_faixa(hash) {
            return None;
        }
        let dir = self.m.locais().capas();
        if lado <= core_library::capas::GRADE_PX {
            return core_library::capas::pequena(&dir, hash, lado.max(32));
        }
        std::fs::read(core_library::capas::miniatura(&dir, hash)).ok()
    }

    fn ouvindo(&self, a: &Aparelho, faixa: Option<(&str, Qualidade)>) {
        self.m.aparelho_ouvindo(a, faixa);
    }

    fn aviso(&self, a: Aviso) {
        match &a {
            Aviso::Pareou(ap) => {
                self.m.avisar(Event::Notice {
                    title: "Aparelho novo".into(),
                    message: format!("{} quer entrar. Permita em Aparelhos.", ap.nome),
                    warn: true,
                    about: core_model::NoticeAbout::Pairing,
                });
                if let Some(r) = self.m.remoto() {
                    r.servidor()
                        .publicar(&json!({"type": "device.pending", "id": ap.id, "name": ap.nome}));
                }
            }
            Aviso::Conectou { nome, caminho, .. } => info!("aparelhos: {nome} conectou ({caminho})"),
            Aviso::Desconectou { id } => info!("aparelhos: {id} desconectou"),
        }
        self.m.avisar(Event::DevicesChanged);
    }
}

/// Liga o servidor, se a configuração pedir; erros só vão para o registro.
pub fn ligar_se_pedido(m: &Motor) {
    if let Err(e) = m.remoto_ligar() {
        warn!("aparelhos: não liguei o servidor: {e}");
    }
}

/// O servidor de testes e da linha de comando precisa do nome dos estados.
pub fn estado_aparelho(a: &Aparelho) -> &'static str {
    a.estado.nome()
}
