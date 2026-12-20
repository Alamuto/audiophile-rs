//! As estatísticas do que tocou, para a tela do PC. A conta é a de [`core_store::estatisticas`], a mesma do
//! celular.

use core_library::colecao::Colecao;
use core_store::estatisticas::{Estatisticas, contar};
use jiff::{ToSpan, ZonedDateTime};

use crate::{Motor, Res};

/// Quantos itens cada ranking devolve.
const RANKING: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Periodo {
    Semanas,
    Meses,
    #[default]
    Ano,
    Sempre,
}

impl Periodo {
    pub const TODOS: [Periodo; 4] = [Periodo::Semanas, Periodo::Meses, Periodo::Ano, Periodo::Sempre];

    /// O começo do período, em segundos Unix (0 = desde sempre).
    pub fn desde(self, agora: &ZonedDateTime) -> i64 {
        let z = match self {
            Periodo::Semanas => agora.checked_sub(28.days()),
            Periodo::Meses => agora.checked_sub(6.months()),
            Periodo::Ano => agora.first_of_year().and_then(|z| z.start_of_day()),
            Periodo::Sempre => return 0,
        };
        z.map_or(0, |z| z.timestamp().as_second())
    }
}

/// O que a tela mostra.
#[derive(Debug, Clone)]
pub struct Painel {
    pub conta: Estatisticas,
    /// Há um celular pareado: o que tocou nele não entra (ele só manda contagens, sem data).
    pub celular_de_fora: bool,
}

impl Motor {
    /// Conta o período. Bloqueia: chame fora da linha da interface. Lê por uma ligação própria, para um
    /// histórico grande (o do Spotify) não segurar o banco que a interface usa.
    pub fn estatisticas(&self, periodo: Periodo, colecao: Option<&Colecao>) -> Res<Painel> {
        let agora = ZonedDateTime::now();
        let historico = self
            .banco_da_varredura()?
            .historico_para_contar(periodo.desde(&agora))?;
        let faixas = colecao
            .iter()
            .flat_map(|c| c.faixas.iter().map(|f| (f.caminho.as_str(), f.artistas.as_slice())));
        let fuso =
            |s: i64| jiff::Timestamp::from_second(s).map_or(0, |t| i64::from(agora.time_zone().to_offset(t).seconds()));
        Ok(Painel {
            conta: contar(&historico, faixas, fuso, RANKING),
            celular_de_fora: !self.aparelhos_lista().is_empty(),
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeco_de_cada_periodo() {
        let agora: ZonedDateTime = "2026-08-31T10:00:00-03:00[America/Sao_Paulo]".parse().unwrap();
        let em = |s: &str| s.parse::<ZonedDateTime>().unwrap().timestamp().as_second();
        assert_eq!(
            Periodo::Semanas.desde(&agora),
            em("2026-08-03T10:00:00-03:00[America/Sao_Paulo]")
        );
        // fevereiro não tem 31
        assert_eq!(
            Periodo::Meses.desde(&agora),
            em("2026-02-28T10:00:00-03:00[America/Sao_Paulo]")
        );
        assert_eq!(
            Periodo::Ano.desde(&agora),
            em("2026-01-01T00:00:00-03:00[America/Sao_Paulo]")
        );
        assert_eq!(Periodo::Sempre.desde(&agora), 0);
    }
}
