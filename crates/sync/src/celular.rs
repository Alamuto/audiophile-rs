//! O aparelho com estado numa pasta (R5.6): a chave dele, o PC pareado, a fila sem rede, até onde leu
//! os eventos e a pasta da música. É o que o aparelho de teste (`audiophile aparelho`) e o app do
//! celular (`mobile-ffi`) usam, para os dois fazerem exatamente o mesmo caminho.
//!
//! Arquivos na pasta: `aparelho.chave` (a identidade, 32 bytes), `pc.json` (o PC pareado e o cursor
//! dos eventos) e `fila.json` (a fila sem rede).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use core_model::trava::Trava as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::aparelho::{Cliente, Entregue, ler_chave};
use crate::pareamento::Convite;
use crate::ponto::{self, Rede};
use crate::protocolo::{ErroRemoto, EventoRemoto, InicioEventos, Operacao, codigos};
use crate::recepcao::{self, Progresso, Relatorio};

const CHAVE: &str = "aparelho.chave";
const PC: &str = "pc.json";
const FILA: &str = "fila.json";

/// O PC com quem este aparelho pareou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcPareado {
    /// A chave pública do PC.
    pub pc: String,
    pub nome: String,
    /// Endereços IP conhecidos (só a rede local precisa; pela internet basta a chave).
    #[serde(default)]
    pub enderecos: Vec<SocketAddr>,
    /// O relay próprio do PC, se ele tem um (R11.8).
    #[serde(default)]
    pub relay: Option<String>,
    /// Último evento lido (para retomar dali).
    #[serde(default)]
    pub cursor: i64,
}

fn erro(e: impl std::fmt::Display) -> ErroRemoto {
    ErroRemoto::novo(codigos::INTERNO, e.to_string())
}

fn gravar_json(arquivo: &Path, v: &impl Serialize) -> Result<(), ErroRemoto> {
    let tmp = arquivo.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(erro)?).map_err(erro)?;
    std::fs::rename(&tmp, arquivo).map_err(erro)
}

/// O aparelho aberto, já pareado (ou esperando a permissão no PC).
#[derive(Debug)]
pub struct Celular {
    dir: PathBuf,
    pc: Mutex<PcPareado>,
    cliente: Cliente,
}

impl Celular {
    /// O PC pareado guardado na pasta, se houver.
    pub fn pareado(dir: &Path) -> Option<PcPareado> {
        let b = std::fs::read(dir.join(PC)).ok()?;
        serde_json::from_slice(&b).ok()
    }

    /// A chave pública deste aparelho (cria a identidade na primeira vez).
    pub fn id(dir: &Path) -> Result<String, ErroRemoto> {
        Ok(ponto::chave(&dir.join(CHAVE)).map_err(erro)?.public().to_string())
    }

    /// Esquece o PC (o aparelho continua com a mesma identidade; parear de novo pede outro código).
    pub fn esquecer(dir: &Path) -> bool {
        std::fs::remove_file(dir.join(PC)).is_ok()
    }

    async fn conectar(dir: &Path, rede: Rede, pc: PcPareado) -> Result<Self, ErroRemoto> {
        let chave = ponto::chave(&dir.join(CHAVE)).map_err(erro)?;
        let mut addr = sync_addr(&pc)?;
        for a in &pc.enderecos {
            addr = addr.with_ip_addr(*a);
        }
        let cliente = Cliente::abrir(chave, rede, addr, Some(&dir.join(FILA)))
            .await
            .map_err(|e| ErroRemoto::novo(codigos::INDISPONIVEL, e))?;
        cliente.usar_relay(pc.relay.as_deref().and_then(ponto::ler_relay)).await;
        Ok(Self {
            dir: dir.to_owned(),
            pc: Mutex::new(pc),
            cliente,
        })
    }

    /// Pareia pelo link do QR (`audiophile:parear?...`). Fica pendente até o "Permitir" no PC; o PC
    /// fica guardado na pasta mesmo assim, para o aparelho perguntar depois (`Eu`).
    pub async fn parear(
        dir: &Path,
        rede: Rede,
        link: &str,
        nome: &str,
        tipo: &str,
        enderecos: Vec<SocketAddr>,
    ) -> Result<(Self, Value), ErroRemoto> {
        let convite = Convite::ler(link)
            .ok_or_else(|| ErroRemoto::novo(codigos::PEDIDO_INVALIDO, "link de pareamento inválido"))?;
        ler_chave(&convite.pc)?;
        std::fs::create_dir_all(dir).map_err(erro)?;
        let pc = PcPareado {
            pc: convite.pc.clone(),
            nome: convite.nome.clone(),
            enderecos,
            relay: None,
            cursor: 0,
        };
        let me = Self::conectar(dir, rede, pc).await?;
        let r = me.cliente.parear(&convite, nome, tipo).await;
        match r.and_then(|v| gravar_json(&dir.join(PC), &me.pc()).map(|()| v)) {
            Ok(v) => Ok((me, v)),
            Err(e) => {
                // o ponto que não vai ser usado se despede: largado, o iroh reclama e o PC espera por ele à toa
                me.encerrar().await;
                Err(e)
            }
        }
    }

    /// Abre o aparelho já pareado.
    pub async fn abrir(dir: &Path, rede: Rede) -> Result<Self, ErroRemoto> {
        let pc = Self::pareado(dir)
            .ok_or_else(|| ErroRemoto::novo(codigos::DESCONHECIDO, "este aparelho ainda não pareou com um PC"))?;
        Self::conectar(dir, rede, pc).await
    }

    pub fn pc(&self) -> PcPareado {
        self.pc.trava().clone()
    }

    pub fn cliente(&self) -> &Cliente {
        &self.cliente
    }

    pub async fn chamar(&self, op: Operacao) -> Result<Value, ErroRemoto> {
        let eu = matches!(op, Operacao::Eu);
        let v = self.cliente.chamar(op).await?;
        if eu {
            self.guardar_relay(&v).await;
            self.guardar_enderecos(&v).await;
        }
        Ok(v)
    }

    async fn guardar_relay(&self, v: &Value) {
        let relay = v
            .get("relay")
            .and_then(Value::as_str)
            .filter(|u| ponto::ler_relay(u).is_some())
            .map(str::to_owned);
        if self.pc.trava().relay == relay {
            return;
        }
        self.pc.trava().relay = relay.clone();
        let _ = gravar_json(&self.dir.join(PC), &self.pc());
        self.cliente
            .usar_relay(relay.as_deref().and_then(ponto::ler_relay))
            .await;
    }

    /// Os endereços diretos que o PC mandou no `eu`: no cliente (disca direto) e no `pc.json` (vale na
    /// próxima abertura, antes da primeira resposta).
    async fn guardar_enderecos(&self, v: &Value) {
        let Some(l) = v.get("enderecos").and_then(Value::as_array) else {
            return;
        };
        let enderecos: Vec<SocketAddr> = l.iter().filter_map(|e| e.as_str()?.parse().ok()).collect();
        if enderecos.is_empty() {
            return;
        }
        let mudou_aqui = {
            let mut pc = self.pc.trava();
            if pc.enderecos != enderecos {
                pc.enderecos = enderecos.clone();
                true
            } else {
                false
            }
        };
        if mudou_aqui {
            let _ = gravar_json(&self.dir.join(PC), &self.pc());
        }
        self.cliente.usar_enderecos(&enderecos).await;
    }

    /// Chama; sem rede, o que muda algo fica na fila (`Ok(Err(id))`).
    pub async fn chamar_ou_enfileirar(&self, op: Operacao) -> Result<Result<Value, String>, ErroRemoto> {
        self.cliente.chamar_ou_enfileirar(op).await
    }

    pub async fn esvaziar_fila(&self) -> Vec<Entregue> {
        self.cliente.esvaziar_fila().await
    }

    /// Acompanha os eventos a partir do último lido; o cursor fica guardado na pasta a cada evento
    /// (o app fechado no meio retoma dali). `f` devolve `false` para parar.
    pub async fn eventos(
        &self,
        inicio: impl FnMut(&InicioEventos),
        mut f: impl FnMut(&EventoRemoto) -> bool,
    ) -> Result<i64, ErroRemoto> {
        let arquivo = self.dir.join(PC);
        let desde = self.pc().cursor;
        let ultimo = self
            .cliente
            .eventos(desde, inicio, |e| {
                let pc = {
                    let mut g = self.pc.trava();
                    g.cursor = e.seq;
                    g.clone()
                };
                let _ = gravar_json(&arquivo, &pc);
                f(e)
            })
            .await?;
        let pc = {
            let mut g = self.pc.trava();
            g.cursor = ultimo;
            g.clone()
        };
        gravar_json(&arquivo, &pc)?;
        Ok(ultimo)
    }

    /// Uma rodada de sincronização para a pasta da música.
    pub async fn sincronizar(
        &self,
        pasta: &Path,
        remocao: impl Into<recepcao::Remocao>,
        progresso: &mut (impl FnMut(&Progresso) + ?Sized),
    ) -> Result<Relatorio, ErroRemoto> {
        recepcao::sincronizar(&self.cliente, pasta, remocao, progresso).await
    }

    /// Como [`Self::sincronizar`], sem baixar o que o aparelho já tem por outro caminho
    /// ([`recepcao::sincronizar_reconhecendo`]).
    pub async fn sincronizar_reconhecendo(
        &self,
        pasta: &Path,
        remocao: impl Into<recepcao::Remocao>,
        alheios: &std::collections::HashMap<String, usize>,
        livre: Option<u64>,
        progresso: &mut (impl FnMut(&Progresso) + ?Sized),
    ) -> Result<Relatorio, ErroRemoto> {
        recepcao::sincronizar_reconhecendo(&self.cliente, pasta, remocao, alheios, livre, progresso).await
    }

    /// A rede do aparelho mudou: veja [`Cliente::rede_mudou`].
    pub async fn rede_mudou(&self) {
        self.cliente.rede_mudou().await;
    }

    /// No relay: pergunta de novo os endereços do PC (o IPv6 dele pode ter aparecido ou mudado) e tenta o caminho
    /// direto, no máximo uma vez por minuto.
    pub async fn tentar_direto(&self) {
        if self.cliente.caminho().await != "relay" {
            return;
        }
        if self.chamar(Operacao::Eu).await.is_ok() {
            self.cliente.tentar_direto().await;
        }
    }

    /// "direto", "relay" ou "".
    pub async fn caminho(&self) -> &'static str {
        self.cliente.caminho().await
    }

    pub async fn fechar(self) {
        self.cliente.fechar().await;
    }

    /// Fecha sem consumir (o app divide o aparelho entre tarefas).
    pub async fn encerrar(&self) {
        self.cliente.encerrar().await;
    }
}

fn sync_addr(pc: &PcPareado) -> Result<iroh::EndpointAddr, ErroRemoto> {
    Ok(iroh::EndpointAddr::from(ler_chave(&pc.pc)?))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Atualizar o app não desfaz o pareamento: o `pc.json` de versões velhas (sem os campos que vieram depois)
    /// continua lido, e a identidade do aparelho continua a mesma entre aberturas.
    #[test]
    fn pareamento_de_versao_velha_continua() {
        let dir = std::env::temp_dir().join(format!("pareado-velho-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pc = iroh::SecretKey::generate().public().to_string();
        // o da 1.0: só a chave e o nome
        std::fs::write(dir.join(PC), format!(r#"{{"pc":"{pc}","nome":"PC de casa"}}"#)).unwrap();
        let p = Celular::pareado(&dir).expect("pareamento da 1.0 lido");
        assert_eq!(
            (p.pc.as_str(), p.nome.as_str(), p.cursor),
            (pc.as_str(), "PC de casa", 0)
        );
        // com um campo que uma versão mais nova acrescentou: também
        std::fs::write(
            dir.join(PC),
            format!(r#"{{"pc":"{pc}","nome":"PC de casa","enderecos":[],"relay":null,"cursor":7,"novo":1}}"#),
        )
        .unwrap();
        assert_eq!(Celular::pareado(&dir).unwrap().cursor, 7);
        let id = Celular::id(&dir).unwrap();
        assert_eq!(Celular::id(&dir).unwrap(), id, "a identidade não muda entre aberturas");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
