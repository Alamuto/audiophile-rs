//! Tetos contra quem abusa da porta de escuta, que recebe gente de fora sem senha nenhuma: quantas conexões podem
//! chegar (ao todo e por IP) e quanta memória as mensagens não pedidas podem ocupar somadas.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, PoisonError};

use slsk_proto::pares::Par;

use crate::quadro;

/// Conexões entrantes vivas ao mesmo tempo. Uma busca popular traz centenas de pares de uma vez.
pub(crate) const MAX_ENTRANTES: usize = 2048;
/// As de um mesmo IP. Vários usuários dividem o IP de uma VPN ou de uma operadora.
pub(crate) const MAX_POR_IP: usize = 64;
/// Memória das mensagens de pares em leitura ou esperando a vez, somadas, fora as respostas que pedimos.
pub(crate) const MAX_EM_LEITURA: usize = 128 * 1024 * 1024;

const LISTA: u32 = 5;
const PERFIL: u32 = 16;

/// Conta as conexões entrantes vivas.
#[derive(Clone, Debug, Default)]
pub(crate) struct Entrantes(Arc<Mutex<HashMap<Ipv4Addr, usize>>>);

/// O lugar de uma conexão entrante; devolvido quando ela acaba.
#[derive(Debug)]
pub(crate) struct Vaga {
    de: Entrantes,
    ip: Ipv4Addr,
}

impl Entrantes {
    /// `None`: cheio, a conexão deve ser fechada.
    pub fn entrar(&self, ip: Ipv4Addr) -> Option<Vaga> {
        let mut m = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let deste = m.get(&ip).copied().unwrap_or(0);
        if deste >= MAX_POR_IP || m.values().sum::<usize>() >= MAX_ENTRANTES {
            return None;
        }
        m.insert(ip, deste + 1);
        Some(Vaga { de: self.clone(), ip })
    }
}

impl Drop for Vaga {
    fn drop(&mut self) {
        let mut m = self.de.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = m.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.ip);
            }
        }
    }
}

/// Bytes de mensagens de pares na memória agora.
#[derive(Clone, Debug, Default)]
pub(crate) struct Orcamento(Arc<Mutex<usize>>);

/// A parte de uma mensagem no orçamento; devolvida quando a mensagem é tratada ou abandonada.
#[derive(Debug)]
pub struct Reserva {
    de: Orcamento,
    bytes: usize,
}

impl Orcamento {
    pub fn reserva(&self) -> Reserva {
        Reserva {
            de: self.clone(),
            bytes: 0,
        }
    }
}

impl Reserva {
    /// Chegaram mais `n` bytes. `false`: não cabem.
    pub(crate) fn mais(&mut self, n: usize) -> bool {
        let mut t = self.de.0.lock().unwrap_or_else(PoisonError::into_inner);
        if *t + n > MAX_EM_LEITURA {
            return false;
        }
        *t += n;
        self.bytes += n;
        true
    }
}

impl Drop for Reserva {
    fn drop(&mut self) {
        *self.de.0.lock().unwrap_or_else(PoisonError::into_inner) -= self.bytes;
    }
}

/// As respostas grandes que pedimos (lista de compartilhados, perfil): só elas podem ser grandes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pedidos(Arc<Mutex<HashSet<(String, u32)>>>);

impl Pedidos {
    fn m(&self) -> std::sync::MutexGuard<'_, HashSet<(String, u32)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Vamos mandar `msg`: se ela pede uma resposta grande, a resposta passa a ser esperada.
    pub fn mandando(&self, usuario: &str, msg: &Par) {
        let resposta = match msg {
            Par::SharedFileListRequest(_) => LISTA,
            Par::UserInfoRequest(_) => PERFIL,
            _ => return,
        };
        self.m().insert((usuario.to_owned(), resposta));
    }

    /// Chegou uma mensagem inteira. `false`: é uma resposta grande que ninguém pediu.
    pub fn chegou(&self, usuario: &str, codigo: u32) -> bool {
        !matches!(codigo, LISTA | PERFIL) || self.m().remove(&(usuario.to_owned(), codigo))
    }

    /// O usuário não respondeu.
    pub fn desistir(&self, usuario: &str) {
        self.m().retain(|(u, _)| u != usuario);
    }

    pub fn limpar(&self) {
        self.m().clear();
    }

    fn espera(&self, usuario: &str, codigo: u32) -> bool {
        matches!(codigo, LISTA | PERFIL) && self.m().contains(&(usuario.to_owned(), codigo))
    }
}

/// O que vale para ler as mensagens de uma conexão P.
#[derive(Clone, Debug)]
pub(crate) struct Leitura {
    pub usuario: String,
    pub pedidos: Pedidos,
    pub orcamento: Orcamento,
}

impl Leitura {
    /// O tamanho máximo da mensagem e, se ela não foi pedida, a parte dela no orçamento.
    pub fn limite(&self, codigo: u32) -> (usize, Option<Reserva>) {
        if self.pedidos.espera(&self.usuario, codigo) {
            return (quadro::limite_par(codigo), None);
        }
        let max = quadro::limite_par(codigo).min(quadro::LIMITE_MEDIO);
        (max, Some(self.orcamento.reserva()))
    }
}

#[cfg(test)]
mod testes {
    use slsk_proto::pares::{SharedFileListRequest, UserInfoRequest};

    use super::*;

    fn ip(n: u32) -> Ipv4Addr {
        Ipv4Addr::from(0x0a00_0000 + n)
    }

    #[test]
    fn conexoes_por_ip_e_ao_todo() {
        let e = Entrantes::default();
        let mut v: Vec<Vaga> = (0..MAX_POR_IP).map(|_| e.entrar(ip(1)).unwrap()).collect();
        assert!(e.entrar(ip(1)).is_none(), "um IP só não toma tudo");
        v.pop();
        v.push(e.entrar(ip(1)).expect("a que saiu devolveu o lugar"));
        let mut n = 2;
        while v.len() < MAX_ENTRANTES {
            v.push(e.entrar(ip(n)).unwrap());
            n += 1;
        }
        assert!(e.entrar(ip(n)).is_none(), "o teto geral");
        v.clear();
        assert!(e.0.lock().unwrap().is_empty(), "nada fica para trás");
    }

    #[test]
    fn so_a_resposta_pedida_pode_ser_grande() {
        let p = Pedidos::default();
        let l = Leitura {
            usuario: "bia".into(),
            pedidos: p.clone(),
            orcamento: Orcamento::default(),
        };
        assert_eq!(l.limite(5).0, quadro::LIMITE_MEDIO);
        p.mandando("outro", &SharedFileListRequest {}.into());
        p.mandando("bia", &UserInfoRequest {}.into());
        assert_eq!(l.limite(5).0, quadro::LIMITE_MEDIO, "pedida a outro, ou outra coisa");
        p.mandando("bia", &SharedFileListRequest {}.into());
        assert_eq!(l.limite(5).0, quadro::LIMITE_GRANDE);
        assert_eq!(l.limite(40).0, quadro::LIMITE_PEQUENO);
        assert!(p.chegou("bia", 5));
        assert!(!p.chegou("bia", 5), "uma resposta por pedido");
        assert!(p.chegou("bia", 9), "as outras mensagens não dependem de pedido");
        p.desistir("bia");
        assert!(!p.chegou("bia", 16));
        assert!(p.chegou("outro", 5));
    }

    #[tokio::test]
    async fn orcamento_conta_so_o_que_chegou_e_devolve() {
        let o = Orcamento::default();
        let mut cheia = o.reserva();
        assert!(cheia.mais(MAX_EM_LEITURA - 10));
        let quadro_de = |n: u32| {
            let mut b = (n + 4).to_le_bytes().to_vec();
            b.extend_from_slice(&9u32.to_le_bytes());
            b.resize(8 + n as usize, 7);
            b
        };
        let b = quadro_de(11);
        let e = quadro::ler_par(&mut &b[..], |_| (1000, Some(o.reserva())), || ()).await;
        assert!(e.is_err(), "não cabe");
        let b = quadro_de(10);
        let (_, corpo, r) = quadro::ler_par(&mut &b[..], |_| (1000, Some(o.reserva())), || ())
            .await
            .unwrap();
        assert_eq!(corpo.len(), 10);
        assert_eq!(*o.0.lock().unwrap(), MAX_EM_LEITURA);
        drop((r, cheia));
        assert_eq!(*o.0.lock().unwrap(), 0);
    }
}
