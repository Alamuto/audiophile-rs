//! A sincronização com os aparelhos do lado do motor (R5.3): o manifesto de cada aparelho e os
//! pedidos passando de Pronto a Sincronizando e a No celular conforme os aparelhos confirmam.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use core_model::{Event, RequestState};
use core_pipeline::estados::Estado;
use core_pipeline::pedidos::Pedidos;
use core_store::Banco;
use sync::aparelhos::Aparelho;
use sync::manifesto::{self, Manifesto, Regras};
use tracing::warn;

use crate::esteira::Comando;
use crate::{Erro, Motor, Res};

/// Arquivo mexido há menos que isto adia o álbum (o conversor ainda pode estar escrevendo).
pub const QUIETO_S: i64 = 60;

fn agora_s() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// O caminho relativo aos prontos, com `/`.
pub fn rel_de(prontos: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(prontos).ok()?;
    Some(
        r.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

impl Motor {
    /// O BLAKE3 de um arquivo dos prontos, pelo cache (recalculado se o tamanho ou a data mudaram).
    pub fn hash_de(&self, a: &manifesto::Achado) -> Option<String> {
        let chave = a.abs.to_string_lossy().into_owned();
        if let Ok(Some(h)) = self.com_banco(|b| b.sync_hash(&chave, a.tamanho, a.modificado)) {
            return Some(h);
        }
        let h = manifesto::hash_arquivo(&a.abs).ok()?;
        let _ = self.com_banco(|b| b.sync_guardar_hash(&chave, a.tamanho, a.modificado, &h));
        Some(h)
    }

    fn hash_do_caminho(&self, p: &Path, prontos: &Path) -> Option<String> {
        let md = std::fs::metadata(p).ok()?;
        let modificado = md
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64;
        self.hash_de(&manifesto::Achado {
            rel: rel_de(prontos, p)?,
            abs: p.to_path_buf(),
            tamanho: md.len(),
            modificado,
        })
    }

    /// O aparelho quer este álbum? (A escolha do que vai é a R5.4; por enquanto, tudo.)
    pub fn aparelho_quer(&self, _a: &Aparelho, _pasta: &str) -> bool {
        true
    }

    /// O que o aparelho deve ter agora.
    pub fn manifesto_para(&self, a: &Aparelho) -> Res<Manifesto> {
        let c = self.config();
        let prontos = c.esteira.prontos.clone();
        if prontos.as_os_str().is_empty() || !prontos.is_dir() {
            return Err(Erro::Arquivo("o PC não tem pasta de prontos".into()));
        }
        let regras = Regras {
            ignorar: c.rede.ignorar.clone(),
            quieto_s: QUIETO_S,
            ocupadas: Vec::new(),
        };
        let (albuns, extras, adiados) = manifesto::listar(&prontos, &regras, agora_s());
        let m = manifesto::montar(albuns, extras, adiados, |pasta, _| self.aparelho_quer(a, pasta), |x| {
            self.hash_de(x)
        });
        Ok(m)
    }

    fn aparelhos_que_recebem(&self) -> Vec<Aparelho> {
        let todos: Vec<Aparelho> = match self.remoto() {
            Some(r) => r.servidor().aparelhos(),
            None => self
                .com_banco(|b| b.aparelhos())
                .unwrap_or_default()
                .into_iter()
                .map(Aparelho::from)
                .collect(),
        };
        todos
            .into_iter()
            .filter(|a| a.pode(core_model::Permission::Receive))
            .collect()
    }

    /// Passa os pedidos convertidos para "Sincronizando" (algum aparelho deve receber) ou "No celular"
    /// (um aparelho que deve receber tem todos os arquivos, com o hash de agora). Devolve quantos
    /// mudaram.
    pub fn sincronia_avaliar(&self) -> usize {
        let prontos = self.config().esteira.prontos;
        if prontos.as_os_str().is_empty() {
            return 0;
        }
        let aparelhos = self.aparelhos_que_recebem();
        let entregues: HashMap<String, HashMap<String, String>> = aparelhos
            .iter()
            .map(|a| (a.id.clone(), self.com_banco(|b| b.sync_entregues(&a.id)).unwrap_or_default()))
            .collect();
        let Ok(pedidos) = self.pedidos(1000) else { return 0 };
        let mut moves: Vec<(String, Vec<Estado>, String)> = Vec::new();
        for p in pedidos
            .iter()
            .filter(|p| matches!(p.estado, Estado::Pronto | Estado::Sincronizando))
        {
            let saidas: Vec<(String, PathBuf)> = p
                .saidas
                .iter()
                .filter_map(|s| Some((rel_de(&prontos, s)?, s.clone())))
                .collect();
            if saidas.is_empty() {
                continue;
            }
            let pasta = saidas[0].0.rsplit_once('/').map_or("", |x| x.0).to_owned();
            let querem: Vec<&Aparelho> = aparelhos.iter().filter(|a| self.aparelho_quer(a, &pasta)).collect();
            if querem.is_empty() {
                if p.estado == Estado::Sincronizando {
                    moves.push((p.id.clone(), vec![Estado::Pronto], "nenhum aparelho recebe".into()));
                }
                continue;
            }
            let hashes: Vec<Option<String>> = saidas.iter().map(|(_, abs)| self.hash_do_caminho(abs, &prontos)).collect();
            let quem_tem = querem.iter().find(|a| {
                let e = &entregues[&a.id];
                saidas
                    .iter()
                    .zip(&hashes)
                    .all(|((rel, _), h)| h.as_ref().is_some_and(|h| e.get(rel) == Some(h)))
            });
            match (p.estado, quem_tem) {
                (Estado::Pronto, Some(a)) => moves.push((
                    p.id.clone(),
                    vec![Estado::Sincronizando, Estado::NoCelular],
                    format!("em {}", a.nome),
                )),
                (Estado::Sincronizando, Some(a)) => {
                    moves.push((p.id.clone(), vec![Estado::NoCelular], format!("em {}", a.nome)))
                }
                (Estado::Pronto, None) => {
                    let nomes: Vec<&str> = querem.iter().map(|a| a.nome.as_str()).collect();
                    moves.push((p.id.clone(), vec![Estado::Sincronizando], format!("para {}", nomes.join(", "))))
                }
                _ => {}
            }
        }
        let n = moves.len();
        for (id, passos, motivo) in moves {
            for para in passos {
                self.mover_pedido(&id, para, &motivo);
            }
        }
        n
    }

    /// Move um pedido pela linha da esteira (que avisa a interface); com a esteira desligada, direto
    /// no banco.
    fn mover_pedido(&self, id: &str, para: Estado, motivo: &str) {
        if self.esteira(Comando::Mover(id.into(), para, motivo.into())) {
            return;
        }
        let r = Banco::abrir(&self.locais().banco())
            .map_err(|e| e.to_string())
            .and_then(|b| Pedidos::new(b).mover(id, para, motivo).map_err(|e| e.to_string()));
        match r {
            Ok(p) => self.avisar(Event::RequestChanged {
                id: p.id_numerico(),
                state: RequestState::from(p.estado),
            }),
            Err(e) => warn!("sincronização: {id}: {e}"),
        }
    }
}
