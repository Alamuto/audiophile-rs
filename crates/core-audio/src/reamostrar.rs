//! Reamostragem por sinc com janela de Kaiser, polifásica com interpolação entre fases.
//! Só entra quando a saída não aceita a taxa da fonte (modo compartilhado, ou modo exclusivo recusado).
//! Passa-banda até 0,95 do Nyquist menor (fiel até 20 kHz em 44,1 kHz: erro < −100 dB) e rejeição de
//! ~140 dB acima (Kaiser β 14, 96 cruzamentos de zero de cada lado; medido em `zz_medir`). Era β 10 e
//! 32 cruzamentos: ~100 dB, e 19–20 kHz já caíam na transição.

const ZEROS: usize = 96; // cruzamentos de zero de cada lado
const FASES: usize = 512; // resolução da tabela por amostra de entrada
const BETA: f64 = 14.0;
const CORTE: f64 = 0.95;

fn bessel_i0(x: f64) -> f64 {
    let mut soma = 1.0;
    let mut termo = 1.0;
    let q = x * x / 4.0;
    for k in 1..50 {
        termo *= q / (k * k) as f64;
        soma += termo;
        if termo < soma * 1e-17 {
            break;
        }
    }
    soma
}

fn mdc(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { mdc(b, a % b) }
}

/// Fases exatas quando as taxas têm razão pequena (todas as taxas de áudio comuns têm).
struct Racional {
    /// saída / mdc
    l: usize,
    /// entrada / mdc
    m: usize,
    /// `l` fases × `2·largura` pesos
    pesos: Vec<f32>,
    fase: usize,
    base: usize,
}

const MAX_FASES: u64 = 4096;

pub struct Reamostrador {
    racional: Option<Racional>,
    canais: usize,
    /// passo na entrada por amostra de saída (taxa_entrada / taxa_saida)
    passo: f64,
    /// largura do núcleo em amostras de entrada, de cada lado
    largura: usize,
    escala: f64,
    tabela: Vec<f32>,
    hist: Vec<f32>,
    /// posição da próxima saída, em amostras de entrada, relativa a `hist[0]`
    t: f64,
    pub entrada: u32,
    pub saida: u32,
}

impl Reamostrador {
    pub fn novo(entrada: u32, saida: u32, canais: usize) -> Self {
        let razao = f64::from(saida) / f64::from(entrada);
        let escala = razao.min(1.0) * CORTE;
        let largura = (ZEROS as f64 / escala).ceil() as usize;
        let n = largura * FASES + 2;
        let i0b = bessel_i0(BETA);
        let tabela = (0..n)
            .map(|i| {
                let d = i as f64 / FASES as f64; // distância em amostras de entrada
                let x = d * escala;
                let sinc = if x == 0.0 {
                    1.0
                } else {
                    (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                };
                let r = d / largura as f64;
                let janela = if r >= 1.0 {
                    0.0
                } else {
                    bessel_i0(BETA * (1.0 - r * r).sqrt()) / i0b
                };
                (escala * sinc * janela) as f32
            })
            .collect();
        let g = mdc(u64::from(entrada), u64::from(saida));
        let (l, m) = (u64::from(saida) / g, u64::from(entrada) / g);
        let mut me = Self {
            racional: None,
            canais,
            passo: 1.0 / razao,
            largura,
            escala,
            tabela,
            // começa com silêncio antes do sinal, para a primeira saída cair na primeira entrada
            hist: vec![0.0; largura * canais],
            t: largura as f64,
            entrada,
            saida,
        };
        if l <= MAX_FASES {
            let (l, m) = (l as usize, m as usize);
            let taps = 2 * largura;
            let mut pesos = Vec::with_capacity(l * taps);
            for f in 0..l {
                let frac = f as f64 / l as f64;
                for k in (1 - largura as isize)..=(largura as isize) {
                    pesos.push(me.peso(k as f64 - frac));
                }
            }
            me.racional = Some(Racional {
                l,
                m,
                pesos,
                fase: 0,
                base: largura,
            });
        }
        me
    }

    fn peso(&self, d: f64) -> f32 {
        let p = d.abs() * FASES as f64;
        let i = p as usize;
        if i + 1 >= self.tabela.len() {
            return 0.0;
        }
        let f = (p - i as f64) as f32;
        self.tabela[i] + (self.tabela[i + 1] - self.tabela[i]) * f
    }

    fn produzir_racional(&mut self, saida: &mut Vec<f32>) {
        let c = self.canais;
        let l = self.largura;
        let taps = 2 * l;
        let r = self.racional.as_mut().expect("racional");
        let quadros = self.hist.len() / c;
        while r.base + l < quadros {
            let w = &r.pesos[r.fase * taps..(r.fase + 1) * taps];
            let ini = (r.base + 1 - l) * c;
            let h = &self.hist[ini..ini + taps * c];
            if c == 2 {
                let (mut a0, mut a1) = (0.0f32, 0.0f32);
                for (q, &wk) in h.as_chunks::<2>().0.iter().zip(w) {
                    a0 += q[0] * wk;
                    a1 += q[1] * wk;
                }
                saida.push(a0);
                saida.push(a1);
            } else {
                for ch in 0..c {
                    let mut a = 0.0f32;
                    for (k, &wk) in w.iter().enumerate() {
                        a += h[k * c + ch] * wk;
                    }
                    saida.push(a);
                }
            }
            r.fase += r.m;
            r.base += r.fase / r.l;
            r.fase %= r.l;
        }
        let livre = r.base.saturating_sub(l);
        if livre > 0 {
            self.hist.drain(..livre * c);
            r.base -= livre;
        }
    }

    fn produzir(&mut self, saida: &mut Vec<f32>) {
        if self.racional.is_some() {
            return self.produzir_racional(saida);
        }
        let c = self.canais;
        let quadros = self.hist.len() / c;
        let l = self.largura as isize;
        let mut acc = vec![0.0f32; c];
        while (self.t.floor() as isize + l) < quadros as isize {
            let base = self.t.floor() as isize;
            let frac = self.t - base as f64;
            acc.iter_mut().for_each(|a| *a = 0.0);
            for k in (1 - l)..=l {
                let w = self.peso(k as f64 - frac);
                let i = (base + k) as usize * c;
                for (ch, a) in acc.iter_mut().enumerate() {
                    *a += self.hist[i + ch] * w;
                }
            }
            saida.extend_from_slice(&acc);
            self.t += self.passo;
        }
        // descarta o histórico que nenhuma saída futura usa
        let livre = (self.t.floor() as isize - l).max(0) as usize;
        if livre > 0 {
            self.hist.drain(..livre * c);
            self.t -= livre as f64;
        }
    }

    pub fn processar(&mut self, entrada: &[f32], saida: &mut Vec<f32>) {
        self.hist.extend_from_slice(entrada);
        self.produzir(saida);
    }

    /// Fim do sinal: completa com silêncio para sair o que falta.
    pub fn terminar(&mut self, saida: &mut Vec<f32>) {
        let falta = self.largura * self.canais;
        self.hist.extend(std::iter::repeat_n(0.0, falta));
        self.produzir(saida);
    }

    pub fn escala(&self) -> f64 {
        self.escala
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn seno(hz: f64, taxa: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(taxa)).sin() as f32 * 0.5)
            .collect()
    }

    /// Erro do sinal reamostrado contra o seno ideal na taxa de saída, em dB relativos.
    fn erro_db(hz: f64, de: u32, para: u32) -> f64 {
        let n = de as usize;
        let mut r = Reamostrador::novo(de, para, 1);
        let mut s = Vec::new();
        r.processar(&seno(hz, de, n), &mut s);
        r.terminar(&mut s);
        let ideal = seno(hz, para, s.len());
        // ignora as bordas, onde o sinal começa e termina
        let (a, b) = (s.len() / 10, s.len() * 9 / 10);
        let err: f64 = s[a..b]
            .iter()
            .zip(&ideal[a..b])
            .map(|(x, y)| f64::from(x - y).powi(2))
            .sum();
        let sig: f64 = ideal[a..b].iter().map(|y| f64::from(*y).powi(2)).sum();
        10.0 * (err / sig).log10()
    }

    #[test]
    fn de_44_1_para_48_fiel() {
        assert!(erro_db(1000.0, 44_100, 48_000) < -125.0);
        assert!(erro_db(15_000.0, 44_100, 48_000) < -105.0);
        // o topo do audível também passa inteiro (antes 20 kHz já caía na transição)
        assert!(erro_db(20_000.0, 44_100, 48_000) < -100.0);
    }

    #[test]
    fn de_96_para_44_1_fiel_e_sem_dobra() {
        assert!(erro_db(5000.0, 96_000, 44_100) < -120.0);
        // 30 kHz não cabe em 44,1 kHz: tem de sumir, não dobrar para 14,1 kHz
        let mut r = Reamostrador::novo(96_000, 44_100, 1);
        let mut s = Vec::new();
        r.processar(&seno(30_000.0, 96_000, 96_000), &mut s);
        let rms = (s[4410..39690].iter().map(|x| x * x).sum::<f32>() / 35280.0).sqrt();
        assert!(20.0 * (rms / 0.3536).log10() < -130.0, "{rms}");
    }

    #[test]
    #[ignore = "medida de velocidade: só imprime"]
    fn zz_medir() {
        for (hz, de, para) in [
            (1000.0, 44_100, 48_000),
            (15_000.0, 44_100, 48_000),
            (19_000.0, 44_100, 48_000),
            (20_000.0, 44_100, 48_000),
            (5000.0, 96_000, 44_100),
            (1000.0, 48_000, 44_100),
            (1000.0, 44_100, 96_000),
        ] {
            eprintln!("{hz} {de}->{para}: {:.1} dB", erro_db(hz, de, para));
        }
        for hz in [22_300.0, 22_600.0, 23_000.0, 24_000.0, 30_000.0] {
            let mut r = Reamostrador::novo(96_000, 44_100, 1);
            let mut s = Vec::new();
            r.processar(&seno(hz, 96_000, 96_000), &mut s);
            let rms = (s[4410..39690].iter().map(|x| x * x).sum::<f32>() / 35280.0).sqrt();
            eprintln!("rejeição {hz}: {:.1} dB", 20.0 * (rms / 0.3536).log10());
        }
    }

    #[test]
    fn duracao_preservada_e_estereo_separado() {
        let mut r = Reamostrador::novo(44_100, 48_000, 2);
        let mut s = Vec::new();
        let mut entrada = Vec::new();
        for i in 0..44_100 {
            entrada.push(if i % 100 < 50 { 0.5 } else { -0.5 });
            entrada.push(0.0);
        }
        // em pedaços pequenos, como o motor entrega
        for pedaco in entrada.chunks(1000) {
            r.processar(pedaco, &mut s);
        }
        r.terminar(&mut s);
        let quadros = s.len() / 2;
        assert!((quadros as i64 - 48_000).abs() <= 2, "{quadros}");
        assert!(
            s.iter().skip(1).step_by(2).all(|x| x.abs() < 1e-6),
            "canal direito era silêncio"
        );
    }
}
