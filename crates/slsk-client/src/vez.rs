//! A vez das buscas automáticas, e o aviso de que o servidor parou de responder às buscas.
//!
//! O servidor do Soulseek tem um canal próprio para buscas feitas sem a pessoa: a wishlist
//! (`WishlistSearch`, código 103). Ao entrar, ele diz de quanto em quanto tempo aceita uma
//! (`WishlistInterval`, código 104: quase sempre 12 minutos, 2 para quem tem privilégios), e os
//! clientes comuns (Nicotine+, SoulseekQt) mandam no máximo uma por intervalo. As buscas
//! automáticas do app (esteira, Spotify) usam só esse canal e dividem a vez com a wishlist da
//! pessoa (aba Buscar): uma busca por intervalo, somadas as duas. As buscas da pessoa continuam
//! imediatas e não gastam dessa vez.

use std::time::{Duration, Instant};

/// Folga a mais sobre o intervalo do servidor (relógios não batem ao segundo).
pub const FOLGA: Duration = Duration::from_secs(5);
/// Quanto uma busca da pessoa espera respostas antes de contar como vazia.
pub const ESPERA_VAZIA: Duration = Duration::from_secs(30);
/// Buscas da pessoa vazias em seguida (depois de outras terem dado resultado) que pausam as automáticas.
pub const VAZIAS_PARA_PAUSAR: u32 = 2;

/// De quem é a vez de buscar pela wishlist do servidor.
#[derive(Debug, Default, Clone)]
pub struct Vez {
    /// segundos entre buscas pela wishlist que o servidor mandou (0: fora da rede ou ainda não mandou)
    pub intervalo_s: u32,
    /// a última busca mandada pela wishlist (da pessoa ou do app); sobrevive a reconexões
    pub ultima: Option<Instant>,
    /// a próxima vez é da wishlist da pessoa (o app usou a anterior)
    pub vez_da_pessoa: bool,
    /// a pessoa tem itens automáticos na wishlist
    pub pessoa_tem: bool,
    /// buscas automáticas paradas (o servidor parece ter parado de responder às buscas)
    pub pausada: bool,
}

impl Vez {
    /// Quanto falta para a próxima busca pela wishlist poder sair (`Duration::ZERO`: já pode).
    pub fn falta(&self, agora: Instant) -> Duration {
        let passo = Duration::from_secs(u64::from(self.intervalo_s)) + FOLGA;
        match self.ultima {
            Some(t) => (t + passo).saturating_duration_since(agora),
            None => Duration::ZERO,
        }
    }

    /// Reserva a vez para uma busca automática do app. `Err` diz por que ainda não.
    pub fn reservar(&mut self, agora: Instant) -> Result<(), String> {
        if self.pausada {
            return Err("buscas automáticas pausadas: o Soulseek parou de responder às buscas".into());
        }
        if self.intervalo_s == 0 {
            return Err("esperando o servidor dizer o intervalo das buscas automáticas".into());
        }
        let falta = self.falta(agora);
        if !falta.is_zero() {
            return Err(format!(
                "próxima busca automática em {} min",
                falta.as_secs().div_ceil(60).max(1)
            ));
        }
        if self.vez_da_pessoa && self.pessoa_tem {
            return Err("a vez é da sua wishlist".into());
        }
        self.ultima = Some(agora);
        self.vez_da_pessoa = true;
        Ok(())
    }

    /// A wishlist da pessoa pode buscar agora? (o app pode ter usado a vez há pouco)
    pub fn pessoa_pode(&self, agora: Instant) -> bool {
        self.intervalo_s > 0 && self.falta(agora).is_zero()
    }

    /// Uma busca pela wishlist saiu (`da_pessoa`: da wishlist da aba Buscar).
    pub fn saiu(&mut self, agora: Instant, da_pessoa: bool) {
        self.ultima = Some(agora);
        if da_pessoa {
            self.vez_da_pessoa = false;
        }
    }
}

/// Vigia as buscas da pessoa: se elas começam a voltar vazias depois de terem dado resultado, o
/// servidor provavelmente parou de passar as buscas desta conta adiante.
#[derive(Debug)]
pub struct Vigia {
    /// buscas da pessoa ainda dentro da espera: (token, começo, resultados)
    abertas: Vec<(u32, Instant, usize)>,
    /// alguma busca desta sessão já deu resultado
    pub ja_deu: bool,
    pub vazias_seguidas: u32,
    /// já avisou que parou (e ainda não voltou)
    pub parado: bool,
    /// quanto esperar por respostas ([`ESPERA_VAZIA`]; os testes usam menos)
    pub espera: Duration,
}

impl Default for Vigia {
    fn default() -> Self {
        Self {
            abertas: Vec::new(),
            ja_deu: false,
            vazias_seguidas: 0,
            parado: false,
            espera: ESPERA_VAZIA,
        }
    }
}

/// O que mudou ao conferir as buscas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Veredito {
    /// buscas da pessoa seguidas sem resposta depois de outras terem dado: pausar as automáticas
    Parou(u32),
    /// voltou a dar resultado
    Voltou,
}

impl Vigia {
    pub fn comecou(&mut self, token: u32, agora: Instant) {
        self.abertas.push((token, agora, 0));
    }

    /// A pessoa fechou a busca: o que chegasse dela já não seria visto, então ela não prova nada.
    pub fn fechou(&mut self, token: u32) {
        self.abertas.retain(|b| b.0 != token);
    }

    /// A conexão caiu: as buscas no meio do caminho não têm como receber resposta e não contam.
    pub fn caiu(&mut self) {
        self.abertas.clear();
    }

    /// Chegaram resultados (de qualquer busca: as automáticas também provam que a rede responde).
    pub fn resultados(&mut self, token: u32) -> Option<Veredito> {
        if let Some(b) = self.abertas.iter_mut().find(|b| b.0 == token) {
            b.2 += 1;
        }
        let voltou = std::mem::take(&mut self.parado);
        self.ja_deu = true;
        self.vazias_seguidas = 0;
        voltou.then_some(Veredito::Voltou)
    }

    /// Fecha as buscas que deram o tempo; diz se agora parece bloqueio.
    pub fn conferir(&mut self, agora: Instant) -> Option<Veredito> {
        let espera = self.espera;
        self.abertas.retain(|&(_, t, n)| {
            if agora.duration_since(t) < espera {
                return true;
            }
            if n == 0 {
                self.vazias_seguidas += 1;
            }
            false
        });
        if self.ja_deu && !self.parado && self.vazias_seguidas >= VAZIAS_PARA_PAUSAR {
            self.parado = true;
            return Some(Veredito::Parou(self.vazias_seguidas));
        }
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn uma_busca_automatica_por_intervalo_e_a_wishlist_da_pessoa_tem_a_vez() {
        let t0 = Instant::now();
        let mut v = Vez::default();
        assert!(v.reservar(t0).is_err(), "sem o intervalo do servidor, nada");
        v.intervalo_s = 720;
        assert!(v.reservar(t0).is_ok());
        assert!(v.reservar(t0 + s(60)).is_err());
        assert!(v.reservar(t0 + s(720)).is_err(), "a folga conta");
        assert!(
            v.reservar(t0 + s(725)).is_ok(),
            "a pessoa não tem wishlist: o app segue"
        );
        // a pessoa tem wishlist: depois de uma do app, a próxima é dela
        v.pessoa_tem = true;
        let t1 = t0 + s(725 * 2);
        assert!(v.reservar(t1).is_err());
        assert!(v.pessoa_pode(t1));
        v.saiu(t1, true);
        assert!(v.reservar(t1 + s(100)).is_err(), "e espera o intervalo dela");
        assert!(v.reservar(t1 + s(725)).is_ok());
        // reconectar não zera a última: não há rajada ao voltar
        v.intervalo_s = 0;
        v.intervalo_s = 720;
        assert!(v.reservar(t1 + s(800)).is_err());
        v.pausada = true;
        assert!(v.reservar(t1 + s(99_999)).unwrap_err().contains("pausadas"));
    }

    #[test]
    fn buscas_da_pessoa_vazias_depois_de_resultados_avisam_e_resultado_novo_libera() {
        let t0 = Instant::now();
        let mut g = Vigia::default();
        // vazias antes de qualquer resultado: pode ser só a rede ou a porta, não pausa
        g.comecou(1, t0);
        g.comecou(2, t0);
        assert_eq!(g.conferir(t0 + s(31)), None);
        g.comecou(3, t0 + s(40));
        assert_eq!(g.resultados(3), None);
        assert_eq!(g.conferir(t0 + s(80)), None);
        g.comecou(4, t0 + s(100));
        assert_eq!(g.conferir(t0 + s(140)), None, "uma vazia só não basta");
        g.comecou(5, t0 + s(150));
        assert_eq!(g.conferir(t0 + s(170)), None, "ainda dentro da espera");
        assert_eq!(g.conferir(t0 + s(181)), Some(Veredito::Parou(2)));
        g.comecou(6, t0 + s(200));
        assert_eq!(g.conferir(t0 + s(231)), None, "avisa uma vez só");
        assert_eq!(g.resultados(6), Some(Veredito::Voltou));
    }
}
