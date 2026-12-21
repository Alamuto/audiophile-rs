//! O espectrograma da faixa inteira (tempo × frequência), para a pessoa ver o que o detector de FLAC falso
//! julgou. Só mostra: o veredito continua em [`crate::espectro`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use core_audio::decodificar::Decodificador;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;

/// Faixas de frequência, de 0 Hz até metade da amostragem.
pub const LINHAS: usize = 256;
const FFT: usize = 2048;
const JUNTAR: usize = FFT / 2 / LINHAS;
/// O chão da escala; 0 dB é um seno no volume máximo.
pub const CHAO_DB: f32 = -120.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Espectrograma {
    pub taxa: u32,
    pub duracao: f64,
    pub colunas: usize,
    /// `colunas × LINHAS`, coluna por coluna, do grave ao agudo; 0 = [`CHAO_DB`], 255 = 0 dB
    pub niveis: Vec<u8>,
}

impl Espectrograma {
    pub fn nivel(&self, coluna: usize, linha: usize) -> u8 {
        self.niveis[coluna * LINHAS + linha]
    }

    /// A imagem RGBA (agudo em cima), pintada por `cor` (nível → RGBA).
    pub fn pintar(&self, cor: impl Fn(u8) -> [u8; 4]) -> Vec<u8> {
        let paleta: Vec<[u8; 4]> = (0..=255).map(cor).collect();
        let mut v = Vec::with_capacity(self.colunas * LINHAS * 4);
        for l in (0..LINHAS).rev() {
            for c in 0..self.colunas {
                v.extend(paleta[usize::from(self.nivel(c, l))]);
            }
        }
        v
    }
}

/// Lê o arquivo inteiro. `colunas` é o máximo: faixa curta dá menos.
pub fn desenhar(caminho: &Path, colunas: usize, cancelar: &AtomicBool) -> Result<Espectrograma, String> {
    let mut d = Decodificador::abrir(caminho).map_err(|e| e.to_string())?;
    let (taxa, canais) = (d.taxa, d.canais.max(1));
    let duracao = d.duracao().filter(|d| *d > 0.0).ok_or("não consegui ler a duração")?;
    if taxa == 0 {
        return Err("não consegui ler a amostragem".into());
    }
    let total = (duracao * f64::from(taxa)) as usize;
    let mut m = Montagem::novo(total, colunas);
    let mut tmp = Vec::new();
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return Err("cancelado".into());
        }
        tmp.clear();
        if d.ler(&mut tmp).map_err(|e| e.to_string())? == 0 {
            break;
        }
        m.somar(tmp.chunks_exact(canais).map(|q| q.iter().sum::<f32>() / canais as f32));
    }
    let (colunas, niveis) = m.acabar().ok_or("faixa curta demais para desenhar o espectro")?;
    Ok(Espectrograma {
        taxa,
        duracao,
        colunas,
        niveis,
    })
}

/// Junta as janelas em colunas conforme o áudio chega, sem guardar a faixa na memória.
struct Montagem {
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    janela: Vec<f32>,
    passo: usize,
    por_coluna: usize,
    amostras: Vec<f32>,
    buf: Vec<Complex32>,
    soma: Vec<f32>,
    somadas: usize,
    niveis: Vec<u8>,
}

impl Montagem {
    fn novo(total: usize, colunas: usize) -> Self {
        let colunas = colunas.max(1);
        let quadros = total.saturating_sub(FFT) / (FFT / 2) + 1;
        // faixas longas pulam um pouco entre as janelas: a imagem é a mesma e a conta cai
        let passo = if quadros > colunas * 4 { FFT } else { FFT / 2 };
        let quadros = total.saturating_sub(FFT) / passo + 1;
        Montagem {
            fft: FftPlanner::new().plan_fft_forward(FFT),
            janela: (0..FFT)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
                .collect(),
            passo,
            por_coluna: quadros.div_ceil(colunas),
            amostras: Vec::with_capacity(FFT * 2),
            buf: vec![Complex32::default(); FFT],
            soma: vec![0.0; LINHAS],
            somadas: 0,
            niveis: Vec::new(),
        }
    }

    fn somar(&mut self, mono: impl Iterator<Item = f32>) {
        for a in mono {
            self.amostras.push(a);
            if self.amostras.len() == FFT {
                self.quadro();
                self.amostras.drain(..self.passo);
            }
        }
    }

    fn quadro(&mut self) {
        for ((b, a), w) in self.buf.iter_mut().zip(&self.amostras).zip(&self.janela) {
            *b = Complex32::new(a * w, 0.0);
        }
        self.fft.process(&mut self.buf);
        for (s, faixa) in self.soma.iter_mut().zip(self.buf[..FFT / 2].as_chunks::<JUNTAR>().0) {
            *s += faixa.iter().map(|c| c.norm_sqr()).fold(0.0, f32::max);
        }
        self.somadas += 1;
        if self.somadas == self.por_coluna {
            self.fechar_coluna();
        }
    }

    fn fechar_coluna(&mut self) {
        // um seno no máximo dá FFT/4 no centro da faixa (metade do ganho da janela Hann)
        let referencia = (FFT as f32 / 4.0).powi(2) * self.somadas as f32;
        for s in &mut self.soma {
            let db = 10.0 * (*s / referencia).max(1e-13).log10();
            self.niveis
                .push(((db - CHAO_DB) / -CHAO_DB * 255.0).round().clamp(0.0, 255.0) as u8);
            *s = 0.0;
        }
        self.somadas = 0;
    }

    fn acabar(mut self) -> Option<(usize, Vec<u8>)> {
        if self.somadas > 0 {
            self.fechar_coluna();
        }
        let n = self.niveis.len() / LINHAS;
        (n > 0).then_some((n, self.niveis))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn montar(total: usize, colunas: usize, f: impl Fn(usize) -> f32) -> (usize, Vec<u8>) {
        let mut m = Montagem::novo(total, colunas);
        m.somar((0..total).map(f));
        m.acabar().unwrap()
    }

    #[test]
    fn um_seno_acende_a_faixa_dele_no_volume_certo() {
        // 5512,5 Hz a 44,1 kHz = um quarto de nyquist
        let (n, v) = montar(44_100 * 4, 50, |i| (std::f32::consts::TAU * i as f32 / 8.0).sin());
        assert!((40..=50).contains(&n), "{n}");
        let coluna = &v[LINHAS * 10..LINHAS * 11];
        let maior = (0..LINHAS).max_by_key(|l| coluna[*l]).unwrap();
        assert_eq!(maior, LINHAS / 4);
        assert!(coluna[maior] >= 253, "{}", coluna[maior]);
        assert!(coluna[LINHAS - 1] < 60, "{}", coluna[LINHAS - 1]);
    }

    #[test]
    fn silencio_fica_no_chao_e_as_colunas_nunca_passam_do_pedido() {
        for total in [FFT, FFT * 3, 44_100 * 60, 44_100 * 400] {
            let (n, v) = montar(total, 120, |_| 0.0);
            assert!(n <= 120, "{total}: {n}");
            assert_eq!(v.len(), n * LINHAS);
            assert!(v.iter().all(|x| *x == 0));
        }
        assert!(Montagem::novo(100, 10).acabar().is_none());
    }

    #[test]
    fn a_imagem_tem_o_agudo_em_cima() {
        let mut niveis = vec![0; LINHAS * 2];
        niveis[LINHAS - 1] = 200;
        let e = Espectrograma {
            taxa: 44_100,
            duracao: 1.0,
            colunas: 2,
            niveis,
        };
        let px = e.pintar(|n| [n, 0, 0, 255]);
        assert_eq!(px.len(), 2 * LINHAS * 4);
        assert_eq!((px[0], px[4]), (200, 0));
    }
}
