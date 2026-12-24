//! R7.10: o timer para dormir, o mesmo do celular: pausa daqui a 5, 15, 30, 45 ou 60 minutos, ou no fim
//! da faixa que está tocando. Vive no menu ⋯ (da barra e de cada faixa), na mesma posição nos dois apps.

use std::time::{Duration, Instant};

use crate::app::{Acao, Casca};
use crate::dialogos::ItemSuspenso;

/// Os minutos oferecidos (os mesmos do celular).
pub const MINUTOS: [u32; 5] = [5, 15, 30, 45, 60];

/// `Desligar`, `FimDaFaixa` ou `Minutos(n)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscolhaDormir {
    Desligar,
    FimDaFaixa,
    Minutos(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dormir {
    Em(Instant),
    /// pausa quando a faixa deste id acabar
    FimDaFaixa(i64),
}

/// O texto curto do que falta ("23 min", "no fim da faixa"); `None` com o timer desligado.
pub fn rotulo(d: Option<Dormir>, agora: Instant) -> Option<String> {
    match d? {
        Dormir::FimDaFaixa(_) => Some(tr!("no fim da faixa").into()),
        Dormir::Em(t) => {
            let falta = t.saturating_duration_since(agora).as_secs();
            Some(format!("{} min", (falta / 60 + 1).max(1)))
        }
    }
}

/// Já é hora de pausar? `pos`/`dur` em segundos, `id` a faixa que toca. No fim da faixa, pausa a
/// menos de 0,6 s do fim (o relógio da casca anda de meio em meio segundo).
pub fn hora_de_pausar(d: Dormir, agora: Instant, id: Option<i64>, pos: f64, dur: Option<f64>) -> bool {
    match d {
        Dormir::Em(t) => agora >= t,
        Dormir::FimDaFaixa(alvo) => match (id, dur) {
            (Some(i), Some(dur)) if i == alvo => dur - pos < 0.6,
            // a faixa já trocou (pulou, ou o relógio perdeu o fim): pausa agora
            (Some(i), _) => i != alvo,
            (None, _) => true,
        },
    }
}

impl Casca {
    /// As opções do timer (o submenu): os minutos, "no fim da faixa" e, ligado, "desligar".
    pub fn itens_dormir(&self) -> Vec<ItemSuspenso> {
        let mut v: Vec<ItemSuspenso> = MINUTOS
            .iter()
            .map(|&m| {
                ItemSuspenso::novo(
                    "timer",
                    trf!("{m} minutos", m = m),
                    Acao::Dormir(EscolhaDormir::Minutos(m)),
                )
            })
            .collect();
        v.push(ItemSuspenso::novo(
            "music",
            tr!("No fim da faixa"),
            Acao::Dormir(EscolhaDormir::FimDaFaixa),
        ));
        if self.barra.dormir.is_some() {
            v.push(ItemSuspenso::novo(
                "x",
                tr!("Desligar o timer"),
                Acao::Dormir(EscolhaDormir::Desligar),
            ));
        }
        v
    }

    /// "Timer para dormir" ou "Timer para dormir · 23 min".
    pub fn rotulo_dormir(&self) -> String {
        match rotulo(self.barra.dormir, Instant::now()) {
            Some(r) => trf!("Timer para dormir · {r}", r = r),
            None => tr!("Timer para dormir").into(),
        }
    }

    pub fn escolher_dormir(&mut self, e: EscolhaDormir) {
        self.barra.dormir = match e {
            EscolhaDormir::Desligar => None,
            EscolhaDormir::Minutos(m) => Some(Dormir::Em(Instant::now() + Duration::from_secs(u64::from(m) * 60))),
            EscolhaDormir::FimDaFaixa => self.atual.as_ref().map(|a| Dormir::FimDaFaixa(a.id)),
        };
        let aviso = match e {
            EscolhaDormir::Desligar => tr!("Timer desligado").to_owned(),
            EscolhaDormir::Minutos(m) => trf!("Pausa em {m} minutos", m = m),
            EscolhaDormir::FimDaFaixa if self.barra.dormir.is_some() => tr!("Pausa no fim da faixa").to_owned(),
            EscolhaDormir::FimDaFaixa => tr!("Nada tocando").to_owned(),
        };
        self.avisar(aviso, false);
    }

    /// No relógio de meio segundo: pausa quando der a hora. `true` se pausou.
    pub fn dormir_tique(&mut self) -> bool {
        let Some(d) = self.barra.dormir else { return false };
        let s = self.player.instantaneo();
        let id = s.faixa.as_ref().map(|f| f.item.id);
        let dur = s.faixa.as_ref().and_then(|f| f.duracao);
        if hora_de_pausar(d, Instant::now(), id, s.posicao, dur) {
            self.parar_trecho(false);
            self.player.pausar();
            self.barra.dormir = None;
            self.avisar(tr!("Boa noite: pausado pelo timer"), false);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hora_de_pausar_nos_dois_modos() {
        let t0 = Instant::now();
        let d = Dormir::Em(t0 + Duration::from_secs(60));
        assert!(!hora_de_pausar(d, t0, Some(1), 0.0, Some(200.0)));
        assert!(hora_de_pausar(
            d,
            t0 + Duration::from_secs(61),
            Some(1),
            0.0,
            Some(200.0)
        ));
        let f = Dormir::FimDaFaixa(7);
        assert!(!hora_de_pausar(f, t0, Some(7), 100.0, Some(200.0)));
        assert!(hora_de_pausar(f, t0, Some(7), 199.5, Some(200.0)));
        // pulou para outra faixa: pausa
        assert!(hora_de_pausar(f, t0, Some(8), 1.0, Some(200.0)));
        assert_eq!(rotulo(Some(f), t0).as_deref(), Some("no fim da faixa"));
        assert_eq!(
            rotulo(Some(Dormir::Em(t0 + Duration::from_secs(90))), t0).as_deref(),
            Some("2 min")
        );
        assert_eq!(rotulo(None, t0), None);
    }
}
