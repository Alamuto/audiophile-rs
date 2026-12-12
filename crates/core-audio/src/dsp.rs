//! Processamento: ReplayGain, equalizador, volume com rampa, *dither* e espectro do visualizador.
//! Cada etapa sabe dizer se está neutra; com todas neutras o caminho continua bit-perfect.

use std::f64::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

pub fn db_para_linear(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

// ---------------------------------------------------------------------------------------------- RG

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReplayGain {
    pub faixa_ganho: Option<f64>,
    pub faixa_pico: Option<f64>,
    pub album_ganho: Option<f64>,
    pub album_pico: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ModoRg {
    #[default]
    Desligado,
    Faixa,
    Album,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AjusteRg {
    pub modo: ModoRg,
    /// Somado ao ganho das faixas que têm ReplayGain.
    pub preamp_db: f64,
    /// Nunca deixar o pico passar de 0 dBFS.
    pub evitar_corte: bool,
}

impl Default for AjusteRg {
    fn default() -> Self {
        Self {
            modo: ModoRg::Desligado,
            preamp_db: 0.0,
            evitar_corte: true,
        }
    }
}

/// Ganho linear para uma faixa. Sem dados de ReplayGain, 1 (nada muda); no modo álbum sem dados de
/// álbum, usa os da faixa, e vice-versa.
pub fn ganho_rg(rg: &ReplayGain, a: &AjusteRg) -> f32 {
    let (g, p) = match a.modo {
        ModoRg::Desligado => return 1.0,
        ModoRg::Faixa => (rg.faixa_ganho.or(rg.album_ganho), rg.faixa_pico.or(rg.album_pico)),
        ModoRg::Album => (rg.album_ganho.or(rg.faixa_ganho), rg.album_pico.or(rg.faixa_pico)),
    };
    let Some(g) = g else { return 1.0 };
    let mut lin = db_para_linear(g + a.preamp_db);
    if a.evitar_corte
        && let Some(p) = p.filter(|p| *p > 0.0)
    {
        lin = lin.min(1.0 / p);
    }
    lin as f32
}

// ---------------------------------------------------------------------------------------------- EQ

/// Centros das 10 bandas, em Hz (os mesmos do Dopamine).
pub const BANDAS: [f64; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const LIMITE_DB: f32 = 12.0;

/// Predefinições: (nome, ganhos em dB por banda).
pub const PREDEFINICOES: &[(&str, [f32; 10])] = &[
    ("Plano", [0.0; 10]),
    ("Acústico", [4.5, 4.5, 3.5, 1.0, 1.5, 1.5, 3.0, 3.5, 3.0, 1.5]),
    ("Clássica", [4.5, 3.5, 3.0, 2.5, -1.5, -1.5, 0.0, 2.0, 3.0, 3.5]),
    ("Dance", [3.5, 6.5, 5.0, 0.0, 2.0, 3.5, 5.0, 4.5, 3.5, 0.0]),
    ("Eletrônica", [4.5, 4.0, 1.5, 0.0, -2.0, 2.0, 1.0, 1.5, 4.5, 5.0]),
    ("Graves", [5.5, 4.5, 4.0, 3.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (
        "Graves e agudos",
        [4.5, 4.0, 1.5, -1.5, -3.0, -3.0, -1.0, 1.5, 4.0, 5.0],
    ),
    ("Hip-hop", [5.0, 4.5, 1.5, 3.0, -1.0, -1.0, 1.5, -0.5, 2.0, 3.0]),
    ("Jazz", [4.0, 3.0, 1.5, 2.0, -1.5, -1.5, 0.0, 1.5, 3.0, 3.5]),
    ("Pop", [-1.5, -1.0, 0.0, 2.0, 4.0, 4.0, 2.0, 0.0, -1.0, -1.5]),
    ("Rock", [5.0, 4.0, 3.0, 1.5, -0.5, -1.0, 0.5, 2.5, 3.5, 4.5]),
    ("Vocal", [-1.5, -3.0, -3.0, 1.5, 3.5, 3.5, 3.0, 1.5, 0.0, -1.5]),
    ("Agudos", [0.0, 0.0, 0.0, 0.0, 0.0, 1.5, 3.0, 4.0, 5.0, 5.5]),
];

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Biquad {
    /// Filtro de pico do *Audio EQ Cookbook* (RBJ), Q ≈ 1,41 (uma oitava).
    fn pico(taxa: f64, centro: f64, ganho_db: f64) -> Self {
        let centro = centro.min(taxa * 0.45);
        let a = 10f64.powf(ganho_db / 40.0);
        let w = 2.0 * PI * centro / taxa;
        let alfa = w.sin() / (2.0 * std::f64::consts::SQRT_2);
        let a0 = 1.0 + alfa / a;
        Self {
            b0: ((1.0 + alfa * a) / a0) as f32,
            b1: ((-2.0 * w.cos()) / a0) as f32,
            b2: ((1.0 - alfa * a) / a0) as f32,
            a1: ((-2.0 * w.cos()) / a0) as f32,
            a2: ((1.0 - alfa / a) / a0) as f32,
        }
    }
}

pub struct Equalizador {
    taxa: u32,
    canais: usize,
    ganhos: [f32; 10],
    filtros: Vec<Biquad>,
    /// estado por banda × canal: (x1, x2, y1, y2)
    estado: Vec<[f32; 4]>,
    preamp: f32,
}

impl Equalizador {
    pub fn novo(taxa: u32, canais: usize) -> Self {
        let mut e = Self {
            taxa,
            canais,
            ganhos: [0.0; 10],
            filtros: Vec::new(),
            estado: Vec::new(),
            preamp: 1.0,
        };
        e.definir([0.0; 10]);
        e
    }

    pub fn ganhos(&self) -> [f32; 10] {
        self.ganhos
    }

    pub fn ativo(&self) -> bool {
        self.ganhos.iter().any(|g| g.abs() > 1e-3)
    }

    /// Troca os ganhos (limitados a ±12 dB). A pré-amplificação desce o tanto do maior reforço,
    /// para o equalizador nunca empurrar o sinal acima de 0 dBFS.
    pub fn definir(&mut self, ganhos: [f32; 10]) {
        self.ganhos = ganhos.map(|g| g.clamp(-LIMITE_DB, LIMITE_DB));
        self.filtros = BANDAS
            .iter()
            .zip(self.ganhos)
            .map(|(&c, g)| Biquad::pico(f64::from(self.taxa), c, f64::from(g)))
            .collect();
        if self.estado.len() != 10 * self.canais {
            self.estado = vec![[0.0; 4]; 10 * self.canais];
        }
        let reforco = self.ganhos.iter().copied().fold(0.0f32, f32::max);
        self.preamp = db_para_linear(-f64::from(reforco)) as f32;
    }

    /// Zera a memória dos filtros (troca de faixa por busca, troca de formato).
    pub fn limpar(&mut self) {
        self.estado.iter_mut().for_each(|s| *s = [0.0; 4]);
    }

    pub fn processar(&mut self, amostras: &mut [f32]) {
        if !self.ativo() {
            return;
        }
        let c = self.canais;
        if self.preamp != 1.0 {
            amostras.iter_mut().for_each(|s| *s *= self.preamp);
        }
        // banda a banda, canal a canal: o estado fica em registradores durante o bloco
        for (b, f) in self.filtros.iter().enumerate() {
            if self.ganhos[b].abs() <= 1e-3 {
                continue;
            }
            for ch in 0..c {
                let st = &mut self.estado[b * c + ch];
                let (mut x1, mut x2, mut y1, mut y2) = (st[0], st[1], st[2], st[3]);
                for s in amostras.iter_mut().skip(ch).step_by(c) {
                    let x = *s;
                    let y = f.b0 * x + f.b1 * x1 + f.b2 * x2 - f.a1 * y1 - f.a2 * y2;
                    x2 = x1;
                    x1 = x;
                    y2 = y1;
                    y1 = y;
                    *s = y;
                }
                *st = [x1, x2, y1, y2];
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- volume

/// Ganho com rampa: mudanças de volume, pausa e retomada sem estalo.
pub struct Rampa {
    atual: f32,
    alvo: f32,
    passo: f32,
}

impl Rampa {
    pub fn new(valor: f32) -> Self {
        Self {
            atual: valor,
            alvo: valor,
            passo: 0.0,
        }
    }

    /// Vai até `alvo` em `quadros` quadros.
    pub fn ir(&mut self, alvo: f32, quadros: usize) {
        // o mesmo alvo de novo não recomeça a rampa: chamada a cada bloco, recomeçar fazia a descida
        // virar uma curva que nunca chegava (a pausa jogava fora ~0,5 s de música; retorno R9, item 1)
        if alvo == self.alvo && quadros > 0 {
            return;
        }
        self.alvo = alvo;
        self.passo = (alvo - self.atual) / quadros.max(1) as f32;
        if quadros == 0 {
            self.atual = alvo;
        }
    }

    pub fn parada_em(&self, v: f32) -> bool {
        self.atual == v && self.alvo == v
    }

    pub fn atual(&self) -> f32 {
        self.atual
    }

    pub fn processar(&mut self, amostras: &mut [f32], canais: usize) {
        if self.atual == self.alvo {
            if self.atual != 1.0 {
                amostras.iter_mut().for_each(|s| *s *= self.atual);
            }
            return;
        }
        for q in amostras.chunks_exact_mut(canais) {
            if self.atual != self.alvo {
                self.atual += self.passo;
                if (self.passo > 0.0 && self.atual >= self.alvo) || (self.passo < 0.0 && self.atual <= self.alvo) {
                    self.atual = self.alvo;
                }
            }
            q.iter_mut().for_each(|s| *s *= self.atual);
        }
    }
}

// ---------------------------------------------------------------------------------------------- inteiros

/// Gerador barato e determinístico para o *dither* (xorshift).
pub struct Ruido(u32);

impl Default for Ruido {
    fn default() -> Self {
        Self(0x9E37_79B9)
    }
}

impl Ruido {
    fn proximo(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x as f32 / u32::MAX as f32
    }
}

/// `f32` → inteiro de `bits` bits alinhado à esquerda em 32. Com `dither`, ruído TPDF de ±1 LSB
/// antes de arredondar (para quando o sinal foi processado); sem, a conversão é exata para o que veio
/// de uma fonte de até 24 bits.
pub fn para_inteiros(entrada: &[f32], bits: u32, dither: Option<&mut Ruido>, saida: &mut Vec<i32>) {
    let escala = (1u64 << (bits - 1)) as f32;
    let max = escala - 1.0;
    let desloc = 32 - bits;
    saida.clear();
    saida.reserve(entrada.len());
    match dither {
        Some(r) => saida.extend(entrada.iter().map(|&x| {
            let d = r.proximo() - r.proximo();
            ((x * escala + d).round().clamp(-escala, max) as i32) << desloc
        })),
        None => saida.extend(
            entrada
                .iter()
                .map(|&x| ((x * escala).round().clamp(-escala, max) as i32) << desloc),
        ),
    }
}

// ---------------------------------------------------------------------------------------------- espectro

pub const JANELA_FFT: usize = 2048;

/// Últimas amostras tocadas (mono) e a FFT para o visualizador.
pub struct Espectro {
    anel: Vec<f32>,
    pos: usize,
    fft: Arc<dyn Fft<f32>>,
    hann: Vec<f32>,
}

impl Default for Espectro {
    fn default() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(JANELA_FFT);
        let hann = (0..JANELA_FFT)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (JANELA_FFT - 1) as f64).cos()) as f32)
            .collect();
        Self {
            anel: vec![0.0; JANELA_FFT],
            pos: 0,
            fft,
            hann,
        }
    }
}

impl Espectro {
    pub fn alimentar(&mut self, amostras: &[f32], canais: usize) {
        for q in amostras.chunks_exact(canais) {
            self.anel[self.pos] = q.iter().sum::<f32>() / canais as f32;
            self.pos = (self.pos + 1) % JANELA_FFT;
        }
    }

    pub fn silenciar(&mut self) {
        self.anel.iter_mut().for_each(|s| *s = 0.0);
    }

    /// `n` bandas em escala logarítmica de 30 Hz a 16 kHz, cada uma de 0 (−70 dB) a 1 (0 dB).
    pub fn bandas(&self, n: usize, taxa: u32) -> Vec<f32> {
        let mut buf: Vec<Complex32> = (0..JANELA_FFT)
            .map(|i| Complex32::new(self.anel[(self.pos + i) % JANELA_FFT] * self.hann[i], 0.0))
            .collect();
        self.fft.process(&mut buf);
        let hz_por_bin = taxa as f32 / JANELA_FFT as f32;
        let (lo, hi) = (30f32.ln(), 16_000f32.min(taxa as f32 / 2.0).ln());
        (0..n)
            .map(|b| {
                let f0 = (lo + (hi - lo) * b as f32 / n as f32).exp();
                let f1 = (lo + (hi - lo) * (b + 1) as f32 / n as f32).exp();
                let i0 = ((f0 / hz_por_bin).round() as usize).max(1);
                let i1 = ((f1 / hz_por_bin).round() as usize).max(i0 + 1).min(JANELA_FFT / 2);
                let pico = buf[i0..i1].iter().map(|c| c.norm()).fold(0.0f32, f32::max);
                // normaliza pela soma da janela de Hann (N/2) e leva para dB
                let db = 20.0 * (pico / (JANELA_FFT as f32 / 4.0)).max(1e-9).log10();
                ((db + 70.0) / 70.0).clamp(0.0, 1.0)
            })
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn replaygain_modos_e_anticlipping() {
        let rg = ReplayGain {
            faixa_ganho: Some(-6.0),
            faixa_pico: Some(0.9),
            album_ganho: Some(-8.0),
            album_pico: None,
        };
        let mut a = AjusteRg::default();
        assert_eq!(ganho_rg(&rg, &a), 1.0);
        a.modo = ModoRg::Faixa;
        assert!((ganho_rg(&rg, &a) - 0.501).abs() < 0.001);
        a.modo = ModoRg::Album;
        assert!((ganho_rg(&rg, &a) - 0.398).abs() < 0.001);
        // pré-amplificação de +12 dB passaria do pico: o anticlipping segura em 1/0,9
        a.modo = ModoRg::Faixa;
        a.preamp_db = 12.0;
        assert!((ganho_rg(&rg, &a) - 1.0 / 0.9).abs() < 1e-4);
        a.evitar_corte = false;
        assert!(ganho_rg(&rg, &a) > 1.9);
        assert_eq!(ganho_rg(&ReplayGain::default(), &a), 1.0);
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    fn seno(hz: f32, taxa: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / taxa as f32).sin() * 0.25)
            .collect()
    }

    #[test]
    fn equalizador_reforca_a_banda_certa_e_plano_nao_mexe() {
        let mut eq = Equalizador::novo(48_000, 1);
        let s = seno(1000.0, 48_000, 48_000);
        let mut v = s.clone();
        eq.processar(&mut v);
        assert_eq!(v, s, "plano é neutro, bit a bit");
        let mut g = [0.0; 10];
        g[5] = 6.0; // 1 kHz
        eq.definir(g);
        assert!(eq.ativo());
        let mut v = s.clone();
        eq.processar(&mut v);
        // +6 dB na banda e −6 dB de pré-amplificação: 1 kHz sai no mesmo nível
        let r = rms(&v[4800..]) / rms(&s[4800..]);
        assert!((r - 1.0).abs() < 0.03, "{r}");
        // 31 Hz fica 6 dB abaixo
        let s2 = seno(31.0, 48_000, 96_000);
        let mut v2 = s2.clone();
        eq.limpar();
        eq.processar(&mut v2);
        let r2 = rms(&v2[48_000..]) / rms(&s2[48_000..]);
        assert!((r2 - 0.501).abs() < 0.03, "{r2}");
    }

    #[test]
    fn rampa_chega_sem_degrau() {
        let mut r = Rampa::new(1.0);
        r.ir(0.0, 100);
        let mut v = vec![1.0; 200];
        r.processar(&mut v, 1);
        assert!(v.windows(2).all(|w| w[0] >= w[1] && w[0] - w[1] < 0.011));
        assert_eq!(v[150], 0.0);
        assert!(r.parada_em(0.0));
    }

    /// O player chama `ir` a cada bloco; a rampa tem de chegar no tempo pedido mesmo assim.
    #[test]
    fn rampa_chamada_a_cada_bloco_chega_no_tempo() {
        let mut r = Rampa::new(1.0);
        let mut blocos = 0;
        while !r.parada_em(0.0) && blocos < 100 {
            r.ir(0.0, 576);
            let mut v = vec![1.0; 480];
            r.processar(&mut v, 1);
            blocos += 1;
        }
        assert_eq!(blocos, 2, "12 ms de rampa em blocos de 10 ms");
    }

    #[test]
    fn inteiros_sem_dither_sao_exatos() {
        let orig: Vec<i32> = vec![-8_388_608, -1, 0, 1, 8_388_607, 1234567];
        let f: Vec<f32> = orig.iter().map(|&x| (x << 8) as f32 / 2_147_483_648.0).collect();
        let mut s = Vec::new();
        para_inteiros(&f, 24, None, &mut s);
        assert_eq!(s, orig.iter().map(|x| x << 8).collect::<Vec<_>>());
        let mut r = Ruido::default();
        para_inteiros(&f, 16, Some(&mut r), &mut s);
        assert!(s.iter().all(|x| x & 0xFFFF == 0));
    }

    #[test]
    fn espectro_acha_o_tom() {
        let mut e = Espectro::default();
        e.alimentar(&seno(1000.0, 48_000, 4096), 1);
        let b = e.bandas(32, 48_000);
        let maior = b.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let f0 = (30f32.ln() + (16_000f32.ln() - 30f32.ln()) * maior as f32 / 32.0).exp();
        let f1 = (30f32.ln() + (16_000f32.ln() - 30f32.ln()) * (maior + 1) as f32 / 32.0).exp();
        assert!(f0 <= 1000.0 && 1000.0 <= f1 * 1.05, "banda {maior}: {f0}..{f1}");
        assert!(b[maior] > 0.7);
    }
}
