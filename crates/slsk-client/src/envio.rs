//! A fila de envios, com as regras do Nicotine+: um envio ativo por usuário; privilegiados e amigos
//! com prioridade passam na frente; depois, ordem de chegada ou rodízio entre usuários.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use crate::transferencia::{EstadoTransf, Falha, IdTransf, Prioridade, Transferencia, agora};

#[derive(Debug, Default)]
pub struct Fila {
    pub itens: BTreeMap<IdTransf, Transferencia>,
    /// ordem de chegada dos que estão na fila
    ordem: Vec<IdTransf>,
    /// rodízio: quem espera há mais tempo tem o menor número
    vez: HashMap<String, u64>,
    contador: u64,
    proximo: IdTransf,
}

impl Fila {
    pub fn novo(primeiro_id: IdTransf) -> Self {
        Self {
            proximo: primeiro_id,
            ..Self::default()
        }
    }

    /// Recoloca os envios concluídos gravados (os outros não voltam, como no Nicotine+).
    pub fn carregar(&mut self, lista: Vec<Transferencia>) {
        for mut t in lista {
            if t.estado != EstadoTransf::Concluida {
                continue;
            }
            t.id = self.proximo;
            self.proximo += 1;
            t.token = None;
            t.velocidade = 0;
            self.itens.insert(t.id, t);
        }
    }

    pub fn achar(&self, usuario: &str, caminho: &str) -> Option<IdTransf> {
        self.itens
            .values()
            .find(|t| t.usuario == usuario && t.caminho == caminho)
            .map(|t| t.id)
    }

    /// Já está na fila ou sendo enviado para este usuário.
    pub fn pendente(&self, usuario: &str, caminho: &str) -> bool {
        self.achar(usuario, caminho)
            .and_then(|id| self.itens.get(&id))
            .is_some_and(|t| t.estado.na_fila() || t.estado.ativa())
    }

    fn tem_ativo(&self, usuario: &str) -> bool {
        self.itens.values().any(|t| t.usuario == usuario && t.estado.ativa())
    }

    fn tem_fila(&self, usuario: &str) -> bool {
        self.ordem.iter().any(|id| self.itens[id].usuario == usuario)
    }

    /// Põe (ou repõe) na fila. Devolve o id.
    pub fn enfileirar(
        &mut self,
        usuario: &str,
        caminho: &str,
        local: PathBuf,
        tamanho: u64,
        prioridade: Prioridade,
    ) -> IdTransf {
        let estado = EstadoTransf::NaFila {
            prioridade,
            lugar: None,
        };
        let id = match self.achar(usuario, caminho) {
            Some(id) => {
                let t = self.itens.get_mut(&id).expect("achado");
                t.local = local;
                t.tamanho = tamanho;
                t.estado = estado;
                t.velocidade = 0;
                t.token = None;
                if t.feito >= tamanho {
                    t.feito = 0;
                    t.segundos = 0;
                }
                id
            }
            None => {
                let id = self.proximo;
                self.proximo += 1;
                self.itens.insert(
                    id,
                    Transferencia {
                        id,
                        usuario: usuario.to_owned(),
                        caminho: caminho.to_owned(),
                        local,
                        tamanho,
                        feito: 0,
                        velocidade: 0,
                        estado,
                        adicionada: agora(),
                        token: None,
                        segundos: 0,
                        atributos: Vec::new(),
                        arquivo: None,
                    },
                );
                id
            }
        };
        if !self.ordem.contains(&id) {
            self.ordem.push(id);
        }
        if !self.tem_ativo(usuario) && !self.vez.contains_key(usuario) {
            self.contador += 1;
            self.vez.insert(usuario.to_owned(), self.contador);
        }
        id
    }

    pub fn ativos(&self) -> usize {
        self.itens.values().filter(|t| t.estado.ativa()).count()
    }

    pub fn velocidade_total(&self) -> u64 {
        self.itens
            .values()
            .filter(|t| t.estado == EstadoTransf::Transferindo)
            .map(|t| t.velocidade)
            .sum()
    }

    /// (arquivos, bytes) na fila deste usuário.
    pub fn fila_do(&self, usuario: &str) -> (usize, u64) {
        self.ordem
            .iter()
            .map(|id| &self.itens[id])
            .filter(|t| t.usuario == usuario)
            .fold((0, 0), |(n, b), t| (n + 1, b + t.tamanho))
    }

    fn prioridade(&self, id: IdTransf) -> Prioridade {
        match self.itens[&id].estado {
            EstadoTransf::NaFila { prioridade, .. } => prioridade,
            _ => Prioridade::Normal,
        }
    }

    fn prioritarios(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self
            .ordem
            .iter()
            .filter(|id| self.prioridade(**id) > Prioridade::Normal)
            .map(|id| self.itens[id].usuario.as_str())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Tamanho da fila que mostramos a quem busca: privilegiados só contam a fila dos privilegiados.
    pub fn tamanho_para(&self, prioridade: Prioridade) -> u32 {
        if prioridade > Prioridade::Normal {
            return self
                .ordem
                .iter()
                .filter(|id| self.prioridade(**id) > Prioridade::Normal)
                .count() as u32;
        }
        self.ordem.len() as u32
    }

    /// O próximo a enviar (não tira da fila).
    pub fn candidato(&self, em_ordem: bool) -> Option<IdTransf> {
        let prioritarios = self.prioritarios();
        let pode = |u: &str| !self.tem_ativo(u) && (prioritarios.is_empty() || prioritarios.contains(&u));
        if em_ordem {
            return self.ordem.iter().copied().find(|id| pode(&self.itens[id].usuario));
        }
        let usuario = self
            .vez
            .iter()
            .filter(|(u, _)| pode(u) && self.tem_fila(u))
            .min_by_key(|(_, v)| **v)
            .map(|(u, _)| u.clone())?;
        self.ordem.iter().copied().find(|id| self.itens[id].usuario == usuario)
    }

    /// Tira da fila e marca como pedindo, com o token do pedido.
    pub fn ativar(&mut self, id: IdTransf, token: u32) {
        self.ordem.retain(|x| *x != id);
        if let Some(t) = self.itens.get_mut(&id) {
            t.estado = EstadoTransf::Pedindo;
            t.token = Some(token);
            t.velocidade = 0;
            self.vez.remove(&t.usuario);
        }
    }

    pub fn por_token(&self, usuario: &str, token: u32) -> Option<IdTransf> {
        self.itens
            .values()
            .find(|t| t.usuario == usuario && t.token == Some(token) && t.estado.ativa())
            .map(|t| t.id)
    }

    /// Termina (concluída ou falha) e devolve o usuário para o fim do rodízio.
    pub fn encerrar(&mut self, id: IdTransf, estado: EstadoTransf) {
        self.ordem.retain(|x| *x != id);
        let Some(t) = self.itens.get_mut(&id) else { return };
        t.estado = estado;
        t.velocidade = 0;
        t.token = None;
        let u = t.usuario.clone();
        self.vez.remove(&u);
        if self.tem_fila(&u) && !self.tem_ativo(&u) {
            self.contador += 1;
            self.vez.insert(u, self.contador);
        }
    }

    pub fn remover(&mut self, id: IdTransf) -> Option<Transferencia> {
        self.ordem.retain(|x| *x != id);
        let t = self.itens.remove(&id)?;
        if !self.tem_fila(&t.usuario) {
            self.vez.remove(&t.usuario);
        }
        Some(t)
    }

    /// Lugar na fila, como o Nicotine+ calcula (ordem de chegada ou rodízio).
    pub fn lugar(&self, id: IdTransf, em_ordem: bool) -> Option<u32> {
        if !self.ordem.contains(&id) {
            return None;
        }
        let t = &self.itens[&id];
        let privilegiado = self.prioridade(id) > Prioridade::Normal;
        if em_ordem {
            let mut pos = 0;
            for x in &self.ordem {
                if privilegiado && self.prioridade(*x) == Prioridade::Normal {
                    continue;
                }
                pos += 1;
                if *x == id {
                    return Some(pos);
                }
            }
            return None;
        }
        // rodízio: usuários na frente + posição dentro da fila do próprio usuário
        let mut por_usuario: BTreeMap<&str, (usize, bool)> = BTreeMap::new();
        for x in &self.ordem {
            let e = por_usuario.entry(self.itens[x].usuario.as_str()).or_insert((0, false));
            e.0 += 1;
            e.1 |= self.prioridade(*x) > Prioridade::Normal;
        }
        let proprio = self
            .ordem
            .iter()
            .filter(|x| self.itens[x].usuario == t.usuario)
            .position(|x| *x == id)?
            + 1;
        let lugar = if privilegiado {
            por_usuario.values().filter(|(_, p)| *p).count() + proprio
        } else {
            let na_frente: usize = por_usuario.values().filter(|(_, p)| *p).map(|(n, _)| n).sum();
            na_frente + por_usuario.len() + proprio
        };
        Some(lugar as u32)
    }

    /// Envios que caíram por tempo esgotado voltam para a fila (a cada 3 minutos, como o Nicotine+).
    pub fn repor_esgotados(&mut self) -> Vec<IdTransf> {
        let ids: Vec<IdTransf> = self
            .itens
            .values()
            .filter(|t| t.estado == EstadoTransf::Falhou(Falha::TempoEsgotado))
            .map(|t| t.id)
            .collect();
        for id in &ids {
            let t = &self.itens[id];
            let (u, c, l, s) = (t.usuario.clone(), t.caminho.clone(), t.local.clone(), t.tamanho);
            self.enfileirar(&u, &c, l, s, Prioridade::Normal);
        }
        ids
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn fila() -> Fila {
        let mut f = Fila::novo(1);
        for (u, c) in [("a", "a1"), ("a", "a2"), ("b", "b1"), ("c", "c1"), ("b", "b2")] {
            f.enfileirar(u, c, PathBuf::new(), 10, Prioridade::Normal);
        }
        f
    }

    #[test]
    fn ordem_de_chegada() {
        let mut f = fila();
        let id = f.candidato(true).unwrap();
        assert_eq!(f.itens[&id].caminho, "a1");
        f.ativar(id, 100);
        // "a" já tem um ativo: o próximo é de outro usuário
        let id2 = f.candidato(true).unwrap();
        assert_eq!(f.itens[&id2].caminho, "b1");
        assert_eq!(f.por_token("a", 100), Some(id));
        assert_eq!(f.por_token("b", 100), None);
        f.encerrar(id, EstadoTransf::Concluida);
        assert_eq!(f.itens[&f.candidato(true).unwrap()].caminho, "a2");
        assert_eq!(f.lugar(id2, true), Some(2));
    }

    #[test]
    fn rodizio_entre_usuarios() {
        let mut f = fila();
        let mut servidos = Vec::new();
        for token in 0..5 {
            let id = f.candidato(false).unwrap();
            servidos.push(f.itens[&id].caminho.clone());
            f.ativar(id, token);
            f.encerrar(id, EstadoTransf::Concluida);
        }
        assert_eq!(servidos, ["a1", "b1", "c1", "a2", "b2"]);
        assert!(f.candidato(false).is_none());
    }

    #[test]
    fn prioridade_passa_na_frente() {
        let mut f = fila();
        let p = f.enfileirar("vip", "v1", PathBuf::new(), 10, Prioridade::Privilegiado);
        assert_eq!(f.candidato(true), Some(p));
        assert_eq!(f.candidato(false), Some(p));
        assert_eq!(f.lugar(p, true), Some(1));
        assert_eq!(f.lugar(p, false), Some(2));
        assert_eq!(f.tamanho_para(Prioridade::Privilegiado), 1);
        assert_eq!(f.tamanho_para(Prioridade::Normal), 6);
    }

    #[test]
    fn repetidos_e_limites() {
        let mut f = fila();
        assert!(f.pendente("a", "a1"));
        assert_eq!(f.fila_do("a"), (2, 20));
        let id = f.achar("c", "c1").unwrap();
        f.ativar(id, 1);
        f.encerrar(id, EstadoTransf::Falhou(Falha::TempoEsgotado));
        assert!(!f.pendente("c", "c1"));
        assert_eq!(f.repor_esgotados(), vec![id]);
        assert!(f.pendente("c", "c1"));
        // repor reaproveita o registro
        assert_eq!(f.itens.len(), 5);
        f.remover(id);
        assert_eq!(f.itens.len(), 4);
    }
}
