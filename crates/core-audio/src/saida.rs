//! O que o player espera de uma saída de áudio, e a saída nula dos testes.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::dsp::{Ruido, para_inteiros};
use core_model::trava::Trava as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoAmostra {
    /// Ponto flutuante de 32 bits (o mixer do Windows no modo compartilhado).
    F32,
    /// Inteiro com `bits` válidos em `bytes` bytes, little-endian, alinhado à esquerda.
    Int { bits: u8, bytes: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatoSaida {
    pub taxa: u32,
    pub canais: usize,
    pub amostra: TipoAmostra,
    pub exclusivo: bool,
}

/// O que a fonte gostaria de receber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pedido {
    pub dispositivo: Option<String>,
    pub taxa: u32,
    pub canais: usize,
    /// bits da fonte inteira; `None` para fontes com perdas
    pub bits: Option<u32>,
    pub exclusivo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispositivo {
    pub id: String,
    pub nome: String,
    pub padrao: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ErroSaida {
    #[error("{0}")]
    Abrir(String),
    #[error("a saída sumiu ou parou de responder: {0}")]
    Perdida(String),
}

/// Uma saída aberta num formato.
pub trait Saida {
    fn formato(&self) -> FormatoSaida;
    /// Espera o driver pedir dados e diz quantos quadros cabem agora.
    fn esperar_espaco(&mut self) -> Result<usize, ErroSaida>;
    /// Escreve `amostras` (intercaladas, no formato da saída). Com `dither`, converte para inteiro com
    /// ruído TPDF; sem, a conversão é exata.
    fn escrever(&mut self, amostras: &[f32], dither: bool) -> Result<(), ErroSaida>;
    fn iniciar(&mut self) -> Result<(), ErroSaida>;
    fn parar(&mut self) -> Result<(), ErroSaida>;
    /// `false` só na saída nula dos testes rodando o mais rápido possível: aí o player espera os
    /// dados em vez de completar com silêncio.
    fn tempo_real(&self) -> bool {
        true
    }
}

/// Quem sabe listar, negociar e abrir saídas.
pub trait Abridor: Send + Sync {
    fn dispositivos(&self) -> Vec<Dispositivo>;
    /// O formato que a saída usaria para este pedido, sem abrir nada.
    fn negociar(&self, p: &Pedido) -> Result<FormatoSaida, ErroSaida>;
    fn abrir(&self, p: &Pedido, f: FormatoSaida) -> Result<Box<dyn Saida>, ErroSaida>;
}

/// Quanto se espera o outro player largar a saída exclusiva.
const VEZ_MAX: Duration = Duration::from_secs(2);

/// Dois players na mesma saída: em modo exclusivo ela é de um só, então quem abre espera o outro largar
/// (`Player::soltar_saida`, ou parar).
pub fn em_turnos(a: Box<dyn Abridor>, b: Box<dyn Abridor>) -> (Box<dyn Abridor>, Box<dyn Abridor>) {
    let (x, y): (Arc<AtomicUsize>, Arc<AtomicUsize>) = Default::default();
    (
        Box::new(EmTurnos {
            dentro: a,
            minhas: x.clone(),
            do_outro: y.clone(),
        }),
        Box::new(EmTurnos {
            dentro: b,
            minhas: y,
            do_outro: x,
        }),
    )
}

struct EmTurnos {
    dentro: Box<dyn Abridor>,
    /// saídas exclusivas abertas de cada lado
    minhas: Arc<AtomicUsize>,
    do_outro: Arc<AtomicUsize>,
}

impl Abridor for EmTurnos {
    fn dispositivos(&self) -> Vec<Dispositivo> {
        self.dentro.dispositivos()
    }

    fn negociar(&self, p: &Pedido) -> Result<FormatoSaida, ErroSaida> {
        self.dentro.negociar(p)
    }

    fn abrir(&self, p: &Pedido, f: FormatoSaida) -> Result<Box<dyn Saida>, ErroSaida> {
        let ate = Instant::now() + VEZ_MAX;
        while self.do_outro.load(Ordering::SeqCst) > 0 && Instant::now() < ate {
            std::thread::sleep(Duration::from_millis(5));
        }
        let dentro = self.dentro.abrir(p, f)?;
        let conta = f.exclusivo.then(|| self.minhas.clone());
        if let Some(c) = &conta {
            c.fetch_add(1, Ordering::SeqCst);
        }
        Ok(Box::new(NaVez {
            dentro: Some(dentro),
            conta,
        }))
    }
}

struct NaVez {
    dentro: Option<Box<dyn Saida>>,
    conta: Option<Arc<AtomicUsize>>,
}

impl NaVez {
    fn d(&mut self) -> &mut Box<dyn Saida> {
        self.dentro.as_mut().expect("só sai no fim")
    }
}

impl Saida for NaVez {
    fn formato(&self) -> FormatoSaida {
        self.dentro.as_ref().expect("só sai no fim").formato()
    }

    fn esperar_espaco(&mut self) -> Result<usize, ErroSaida> {
        self.d().esperar_espaco()
    }

    fn escrever(&mut self, amostras: &[f32], dither: bool) -> Result<(), ErroSaida> {
        self.d().escrever(amostras, dither)
    }

    fn iniciar(&mut self) -> Result<(), ErroSaida> {
        self.d().iniciar()
    }

    fn parar(&mut self) -> Result<(), ErroSaida> {
        self.d().parar()
    }

    fn tempo_real(&self) -> bool {
        self.dentro.as_ref().is_none_or(|d| d.tempo_real())
    }
}

impl Drop for NaVez {
    fn drop(&mut self) {
        // primeiro fecha de verdade, depois passa a vez
        self.dentro = None;
        if let Some(c) = &self.conta {
            c.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Converte para o tipo da saída e empacota em bytes little-endian.
pub fn empacotar(
    amostras: &[f32],
    tipo: TipoAmostra,
    ruido: Option<&mut Ruido>,
    ints: &mut Vec<i32>,
    bytes: &mut Vec<u8>,
) {
    bytes.clear();
    match tipo {
        TipoAmostra::F32 => {
            bytes.reserve(amostras.len() * 4);
            for s in amostras {
                bytes.extend_from_slice(&s.to_le_bytes());
            }
        }
        TipoAmostra::Int { bits, bytes: n } => {
            para_inteiros(amostras, u32::from(bits), ruido, ints);
            bytes.reserve(ints.len() * usize::from(n));
            for a in ints.iter() {
                let b = a.to_le_bytes();
                bytes.extend_from_slice(&b[4 - usize::from(n)..]);
            }
        }
    }
}

// ------------------------------------------------------------------------------------- saída nula

/// O que a saída nula recebeu: amostras em `f32` e, se o formato é inteiro, os inteiros entregues.
#[derive(Debug, Default)]
pub struct Captura {
    pub f32: Vec<f32>,
    pub inteiros: Vec<i32>,
    pub aberturas: Vec<FormatoSaida>,
}

/// Saída que não toca nada: para testes e para a CLI sem placa de som. Pode correr em tempo real
/// ou o mais rápido possível.
pub struct AbridorNulo {
    pub taxas_exclusivas: Vec<u32>,
    pub taxa_compartilhada: u32,
    pub canais: usize,
    pub tempo_real: bool,
    pub captura: Arc<Mutex<Captura>>,
}

impl AbridorNulo {
    pub fn novo(tempo_real: bool) -> Self {
        Self {
            taxas_exclusivas: vec![44_100, 48_000, 88_200, 96_000, 176_400, 192_000],
            taxa_compartilhada: 48_000,
            canais: 2,
            tempo_real,
            captura: Arc::default(),
        }
    }
}

impl Abridor for AbridorNulo {
    fn dispositivos(&self) -> Vec<Dispositivo> {
        vec![Dispositivo {
            id: "nula".into(),
            nome: "Saída nula".into(),
            padrao: true,
        }]
    }

    fn negociar(&self, p: &Pedido) -> Result<FormatoSaida, ErroSaida> {
        if p.exclusivo {
            let taxa = if self.taxas_exclusivas.contains(&p.taxa) {
                p.taxa
            } else {
                self.taxas_exclusivas[0]
            };
            let bits = match p.bits {
                Some(b) if b <= 16 => 16,
                _ => 24,
            };
            Ok(FormatoSaida {
                taxa,
                canais: p.canais.clamp(1, 8),
                amostra: TipoAmostra::Int {
                    bits,
                    bytes: if bits == 16 { 2 } else { 4 },
                },
                exclusivo: true,
            })
        } else {
            Ok(FormatoSaida {
                taxa: self.taxa_compartilhada,
                canais: self.canais,
                amostra: TipoAmostra::F32,
                exclusivo: false,
            })
        }
    }

    fn abrir(&self, _p: &Pedido, f: FormatoSaida) -> Result<Box<dyn Saida>, ErroSaida> {
        self.captura.trava().aberturas.push(f);
        Ok(Box::new(SaidaNula {
            f,
            tempo_real: self.tempo_real,
            captura: self.captura.clone(),
            ruido: Ruido::default(),
            ints: Vec::new(),
        }))
    }
}

struct SaidaNula {
    f: FormatoSaida,
    tempo_real: bool,
    captura: Arc<Mutex<Captura>>,
    ruido: Ruido,
    ints: Vec<i32>,
}

impl Saida for SaidaNula {
    fn formato(&self) -> FormatoSaida {
        self.f
    }

    fn esperar_espaco(&mut self) -> Result<usize, ErroSaida> {
        let periodo = (self.f.taxa / 100) as usize; // 10 ms
        if self.tempo_real {
            std::thread::sleep(Duration::from_millis(10));
        } else {
            std::thread::yield_now();
        }
        Ok(periodo)
    }

    fn escrever(&mut self, amostras: &[f32], dither: bool) -> Result<(), ErroSaida> {
        let mut c = self.captura.trava();
        c.f32.extend_from_slice(amostras);
        if let TipoAmostra::Int { bits, .. } = self.f.amostra {
            para_inteiros(
                amostras,
                u32::from(bits),
                dither.then_some(&mut self.ruido),
                &mut self.ints,
            );
            c.inteiros.extend_from_slice(&self.ints);
        }
        Ok(())
    }

    fn iniciar(&mut self) -> Result<(), ErroSaida> {
        Ok(())
    }

    fn parar(&mut self) -> Result<(), ErroSaida> {
        Ok(())
    }

    fn tempo_real(&self) -> bool {
        self.tempo_real
    }
}
