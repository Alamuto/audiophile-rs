//! Quando as verificações rodam sozinhas: desligado, todo dia ou toda semana a partir de um horário, ou quando o
//! PC está parado e na tomada (também a partir do horário, no máximo uma vez por dia).
//!
//! Tudo aqui é conta: quem chama diz a hora local de agora, quando rodou da última vez, há quanto tempo
//! ninguém mexe no PC e se ele está na tomada.

use serde::{Deserialize, Serialize};

/// Quanto tempo sem ninguém mexer conta como "parado".
pub const OCIOSO_MIN: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agenda {
    #[default]
    Desligado,
    Diario,
    Semanal,
    /// parado (sem teclado e mouse há [`OCIOSO_MIN`] minutos) e na tomada
    Ocioso,
}

impl Agenda {
    pub const TODAS: [Agenda; 4] = [Agenda::Desligado, Agenda::Diario, Agenda::Semanal, Agenda::Ocioso];

    pub fn nome(self) -> &'static str {
        match self {
            Agenda::Desligado => i18n::tr!("Desligado"),
            Agenda::Diario => i18n::tr!("Todo dia"),
            Agenda::Semanal => i18n::tr!("Toda semana"),
            Agenda::Ocioso => i18n::tr!("PC parado"),
        }
    }
}

/// O que o relógio e o PC dizem agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agora {
    /// segundos desde 1970
    pub epoca: i64,
    /// o deslocamento do fuso local, em segundos (a hora local = `epoca + fuso`)
    pub fuso: i64,
    /// minutos sem teclado nem mouse
    pub parado_min: u64,
    pub na_tomada: bool,
}

const DIA: i64 = 86_400;

/// O começo do "dia de verificar" de um instante: a última vez que deu `hora` no relógio local.
fn marco(epoca_local: i64, hora: u8) -> i64 {
    let h = i64::from(hora.min(23)) * 3600;
    let dia = epoca_local.div_euclid(DIA) * DIA;
    if epoca_local - dia >= h { dia + h } else { dia - DIA + h }
}

/// Está na hora? `ultima`: o fim da última verificação (época), se houve.
pub fn devida(agenda: Agenda, hora: u8, ultima: Option<i64>, a: Agora) -> bool {
    let local = a.epoca + a.fuso;
    let m = marco(local, hora);
    let ultima_local = ultima.map(|u| u + a.fuso);
    match agenda {
        Agenda::Desligado => false,
        // uma vez depois de cada vez que dá a hora
        Agenda::Diario => ultima_local.is_none_or(|u| u < m),
        // a semana conta da última vez: sete dias depois, a partir da hora
        Agenda::Semanal => ultima_local.is_none_or(|u| u < m && local - u >= 7 * DIA - 3600),
        Agenda::Ocioso => a.na_tomada && a.parado_min >= OCIOSO_MIN && ultima_local.is_none_or(|u| u < m),
    }
}

/// A hora local de agora e o fuso.
pub fn agora_local(parado_min: u64, na_tomada: bool) -> Agora {
    let ts = jiff::Timestamp::now();
    Agora {
        epoca: ts.as_second(),
        fuso: i64::from(jiff::tz::TimeZone::system().to_offset(ts).seconds()),
        parado_min,
        na_tomada,
    }
}

/// O PC está na tomada (sem bateria conta como na tomada).
pub fn na_tomada() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        // SAFETY: a estrutura é só números, e a função apenas a preenche.
        unsafe {
            let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
            GetSystemPowerStatus(&mut s) == 0 || s.ACLineStatus != 0
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    // 2026-12-22 00:00 UTC
    const D0: i64 = 1_797_897_600;

    fn em(dia: i64, h: i64, m: i64) -> Agora {
        Agora {
            epoca: D0 + dia * DIA + h * 3600 + m * 60,
            fuso: 0,
            parado_min: 0,
            na_tomada: true,
        }
    }

    #[test]
    fn desligado_nunca() {
        assert!(!devida(Agenda::Desligado, 3, None, em(0, 12, 0)));
    }

    #[test]
    fn diario_uma_vez_depois_da_hora() {
        // nunca rodou: já passou das 3 h de hoje
        assert!(devida(Agenda::Diario, 3, None, em(0, 4, 0)));
        // rodou às 3 h 10 de hoje: só amanhã depois das 3 h
        let ultima = Some(em(0, 3, 10).epoca);
        assert!(!devida(Agenda::Diario, 3, ultima, em(0, 23, 0)));
        assert!(!devida(Agenda::Diario, 3, ultima, em(1, 2, 59)));
        assert!(devida(Agenda::Diario, 3, ultima, em(1, 3, 0)));
        // o PC estava desligado às 3 h: roda quando ligar
        assert!(devida(Agenda::Diario, 3, ultima, em(1, 15, 0)));
        // rodou ontem às 23 h, a hora é 3 h: hoje às 2 h ainda não
        assert!(!devida(Agenda::Diario, 3, Some(em(0, 23, 0).epoca), em(1, 2, 0)));
    }

    #[test]
    fn semanal_sete_dias_depois() {
        let ultima = Some(em(0, 3, 5).epoca);
        assert!(!devida(Agenda::Semanal, 3, ultima, em(1, 3, 5)));
        assert!(!devida(Agenda::Semanal, 3, ultima, em(6, 23, 0)));
        assert!(devida(Agenda::Semanal, 3, ultima, em(7, 3, 0)));
        assert!(devida(Agenda::Semanal, 3, None, em(0, 3, 0)));
    }

    #[test]
    fn ocioso_so_parado_e_na_tomada() {
        let mut a = em(0, 14, 0);
        assert!(!devida(Agenda::Ocioso, 0, None, a), "mexendo no PC");
        a.parado_min = OCIOSO_MIN;
        assert!(devida(Agenda::Ocioso, 0, None, a));
        a.na_tomada = false;
        assert!(!devida(Agenda::Ocioso, 0, None, a), "na bateria");
        a.na_tomada = true;
        // já rodou hoje depois da hora
        assert!(!devida(Agenda::Ocioso, 0, Some(em(0, 9, 0).epoca), a));
        // a hora vale: com hora 20, às 14 h só se não rodou desde ontem às 20 h
        assert!(devida(Agenda::Ocioso, 20, Some(em(-1, 19, 0).epoca), a));
        assert!(!devida(Agenda::Ocioso, 20, Some(em(-1, 21, 0).epoca), a));
    }

    #[test]
    fn o_fuso_conta() {
        // 3 h em São Paulo (UTC-3) = 6 h UTC
        let mut a = em(0, 5, 0);
        a.fuso = -3 * 3600;
        assert!(
            !devida(Agenda::Diario, 3, Some(em(-1, 7, 0).epoca), a),
            "ainda 2 h local"
        );
        a.epoca += 3600;
        assert!(devida(Agenda::Diario, 3, Some(em(-1, 7, 0).epoca), a));
    }
}
