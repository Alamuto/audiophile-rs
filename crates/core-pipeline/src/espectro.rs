//! Detector de FLAC falso: arquivo sem perdas feito a partir de MP3, AAC ou Opus.
//!
//! Porte do `hub/spectral.py` do Audiophile em Python, sem o ffmpeg no caminho:
//! - três trechos de até 10 s (15%, 50% e 85% da faixa) são decodificados por dentro, misturados em mono
//!   e analisados por FFT de 1024 pontos com janela Blackman; o resultado são 512 faixas de frequência de
//!   0 Hz até o limite da amostragem, cada uma com um nível de 0 a 255 na mesma escala da imagem de
//!   espectro que o Python lia do ffmpeg (curva medida: ~1,42 nível por dB até −30 dB, mais íngreme acima; ver `docs/R4.md`),
//!   então os limiares calibrados lá valem iguais aqui;
//! - codificadores com perdas cortam tudo acima de um limite (MP3 128k ≈ 16 kHz, 192k ≈ 19 kHz,
//!   320k ≈ 20 kHz, Opus = 20 kHz): no espectro, um degrau abrupto até o chão que fica no chão até o fim;
//! - música de verdade cai devagar, ou só perto do limite da amostragem (filtro anti-aliasing ≥ 21 kHz).
//!
//! Também olha falso 24 bits (amostras que só usam 16 bits) e amostragem falsa (88,2 kHz ou mais sem
//! conteúdo acima de ~27 kHz). AAC 256 e LAME V0 guardam a banda até ~20 kHz e escapam (limitação
//! conhecida do método do corte). Por isso o padrão é só avisar; a quarentena por FLAC falso é opcional.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use core_audio::decodificar::Decodificador;
use rayon::prelude::*;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;
use serde::{Deserialize, Serialize};

/// Faixas de frequência (0..limite da amostragem).
pub const LINHAS: usize = 512;
const FFT: usize = LINHAS * 2;
/// Fatias de tempo: o nível de cada faixa é a média das fatias (como as colunas da imagem do Python).
const COLUNAS: usize = 96;
const SEGMENTO_S: f64 = 10.0;

// Limiares em níveis (na parte linear da curva, 1 nível ≈ 0,7 dB). Os mesmos números do Python, que foram calibrados nessa escala.
const CONTEUDO_MIN: f64 = 25.0; // abaixo disso a faixa é quieta demais para julgar
const DEGRAU_MIN: f64 = 30.0; // ≈ 21 dB entre logo abaixo e logo acima do corte
const CHAO_MAX: f64 = 15.0; // chão "limpo" (≈ −108 dB)
const CHAO_TOLERANCIA: f64 = 6.0; // ±4 dB em torno do chão
const PASSO_QUEDA: f64 = 10.0; // degrau persistente: ≈ 7 dB em ~250 Hz…
const PASSO_PROPORCAO: f64 = 0.15; // …e proporcional ao nível de antes
const PASSO_NIVEL_MIN: f64 = 10.0;
/// Corte abaixo disso: com perdas, sem dúvida razoável.
pub const COM_PERDAS_ABAIXO_HZ: f64 = 19_600.0;
/// Entre os dois: típico de MP3 320k e Opus, mas há masters assim.
pub const SUSPEITO_ABAIXO_HZ: f64 = 20_700.0;
const PRATELEIRA_PLANA: f64 = 1.5;
const PRATELEIRA_LARGURA_HZ: f64 = 2000.0;
const PRATELEIRA_SUBIDA: f64 = 10.0;
const PRATELEIRA_HZ: (f64, f64) = (18_500.0, 19_600.0);
/// 88,2 kHz ou mais sem nada acima disso: veio de 44,1/48 kHz.
const HIRES_TOPO_MIN_HZ: f64 = 27_000.0;

/// A versão do detector: suba quando o mesmo arquivo puder ganhar outro veredito. Os resultados guardados com
/// outra versão são refeitos.
pub const DETECTOR: u32 = 1;

/// Veredito de um arquivo ou do álbum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Veredito {
    Ok,
    Suspeito,
    ComPerdas,
    Indeterminado,
}

impl Veredito {
    pub fn chave(self) -> &'static str {
        match self {
            Veredito::Ok => "ok",
            Veredito::Suspeito => "suspeito",
            Veredito::ComPerdas => "com_perdas",
            Veredito::Indeterminado => "indeterminado",
        }
    }
}

/// Laudo de um arquivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LaudoArquivo {
    pub caminho: PathBuf,
    pub veredito: Veredito,
    /// "provável MP3 128–256 kbps"
    pub rotulo: String,
    pub corte_hz: Option<u32>,
    pub taxa: Option<u32>,
    pub bits: Option<u32>,
    pub bits_usados: Option<u32>,
    pub notas: Vec<String>,
    /// Os níveis (0–255) das [`LINHAS`] faixas de frequência, para a interface desenhar o espectro.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub niveis: Vec<u8>,
}

impl LaudoArquivo {
    pub(crate) fn new(caminho: &Path) -> Self {
        LaudoArquivo {
            caminho: caminho.to_path_buf(),
            veredito: Veredito::Indeterminado,
            rotulo: String::new(),
            corte_hz: None,
            taxa: None,
            bits: None,
            bits_usados: None,
            notas: Vec::new(),
            niveis: Vec::new(),
        }
    }
}

/// Laudo do álbum.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Laudo {
    pub arquivos: Vec<LaudoArquivo>,
}

impl Laudo {
    /// Maioria com perdas condena; uma faixa só deixa suspeito.
    pub fn veredito(&self) -> Veredito {
        let julgados: Vec<_> = self
            .arquivos
            .iter()
            .filter(|f| f.veredito != Veredito::Indeterminado)
            .collect();
        if julgados.is_empty() {
            return Veredito::Indeterminado;
        }
        let perdas = julgados.iter().filter(|f| f.veredito == Veredito::ComPerdas).count();
        let suspeitos = julgados.iter().filter(|f| f.veredito == Veredito::Suspeito).count();
        if perdas > 0 && perdas * 2 >= julgados.len() {
            Veredito::ComPerdas
        } else if perdas > 0 || suspeitos * 2 >= julgados.len() {
            Veredito::Suspeito
        } else {
            Veredito::Ok
        }
    }

    pub fn rotulo(&self) -> String {
        let v = self.veredito();
        match v {
            Veredito::ComPerdas | Veredito::Suspeito => {
                let rotulos: Vec<&str> = self
                    .arquivos
                    .iter()
                    .filter(|f| f.veredito == v && !f.rotulo.is_empty())
                    .map(|f| f.rotulo.as_str())
                    .collect();
                let n = self.arquivos.iter().filter(|f| f.veredito == v).count();
                // o rótulo mais comum (empate: o primeiro que aparece)
                let comum = rotulos
                    .iter()
                    .max_by_key(|r| {
                        (
                            rotulos.iter().filter(|x| x == r).count(),
                            std::cmp::Reverse(rotulos.iter().position(|x| x == *r)),
                        )
                    })
                    .copied();
                match comum {
                    Some(c) => format!("{c} ({n} de {} faixas)", self.arquivos.len()),
                    None => format!("{n} de {} faixas", self.arquivos.len()),
                }
            }
            Veredito::Ok => "espectro compatível com sem perdas".into(),
            Veredito::Indeterminado => "não deu para julgar".into(),
        }
    }

    /// Notas sem repetir, na ordem em que apareceram.
    pub fn notas(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for n in self.arquivos.iter().flat_map(|f| &f.notas) {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
        v
    }

    /// Para o laudo do pedido: só os arquivos que chamam atenção, com o caminho relativo a `base` (a
    /// pasta do álbum muda de lugar na quarentena e na importação; o nome dentro dela, não).
    pub fn json(&self, base: Option<&Path>) -> serde_json::Value {
        let arquivos: Vec<serde_json::Value> = self
            .arquivos
            .iter()
            .filter(|f| f.veredito != Veredito::Ok || !f.notas.is_empty())
            .map(|f| {
                let mut v = serde_json::json!(f);
                if let Some(rel) = base.and_then(|b| f.caminho.strip_prefix(b).ok()) {
                    v["caminho"] = serde_json::json!(rel.to_string_lossy().replace('\\', "/"));
                }
                v
            })
            .collect();
        serde_json::json!({
            "veredito": self.veredito().chave(),
            "rotulo": self.rotulo(),
            "notas": self.notas(),
            "arquivos": arquivos,
        })
    }
}

/// De onde provavelmente veio, pelo corte (lowpass padrão do LAME e dos codificadores comuns).
pub fn fonte_provavel(corte_hz: f64) -> &'static str {
    if corte_hz < 11_500.0 {
        "fonte de baixa qualidade (MP3 ≤ 64 kbps ou amostragem de 22 kHz convertida)"
    } else if corte_hz < 15_000.0 {
        "provável MP3 de 96–112 kbps ou menos"
    } else if corte_hz < 17_000.0 {
        "provável MP3 128–256 kbps"
    } else if corte_hz < 18_200.0 {
        "provável MP3 160 kbps ou AAC"
    } else if corte_hz < 19_600.0 {
        "provável MP3 192–256 kbps"
    } else {
        "provável MP3 320 kbps / Opus / AAC alto"
    }
}

/// Os kbps prováveis do arquivo com perdas de onde este veio (os mesmos degraus de [`fonte_provavel`]), para
/// comparar um FLAC falso com um arquivo com perdas de verdade.
pub fn kbps_da_fonte(corte_hz: Option<u32>) -> u32 {
    match corte_hz {
        Some(..11_500) => 64,
        Some(..15_000) => 96,
        Some(..17_000) | None => 128,
        Some(..18_200) => 160,
        Some(..19_600) => 192,
        Some(_) => 320,
    }
}

fn suavizar(n: &[f64]) -> Vec<f64> {
    (0..n.len())
        .map(|i| {
            let j = &n[i.saturating_sub(1)..(i + 2).min(n.len())];
            j.iter().sum::<f64>() / j.len() as f64
        })
        .collect()
}

fn mediana_ordenada(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// (frequência do corte de codificador com perdas, nível de conteúdo). `None` = sem corte.
///
/// Dois sinais, o que aparecer mais embaixo vale: degrau até o chão (o espectro cai em ≤ ~1 kHz até um
/// patamar plano que vai até o fim) e degrau persistente (queda vertical de ≥ ~5 dB em ~250 Hz que nunca
/// mais se recupera; o MP3 de 128–256 kbps corta a banda de cima em ~16 kHz mesmo deixando resíduo).
pub fn achar_corte(niveis: &[f64], nyquist: f64) -> (Option<f64>, f64) {
    let n = niveis.len();
    if n < 64 {
        return (None, 0.0);
    }
    let hz = nyquist / n as f64;
    let suave = suavizar(niveis);
    let (a, b) = (((2000.0 / hz) as usize).min(n), ((8000.0 / hz) as usize).min(n));
    let referencia = mediana_ordenada(suave[a..b.max(a)].to_vec());
    let achados: Vec<f64> = [degrau_ate_o_chao(&suave, hz), degrau_persistente(niveis, hz)]
        .into_iter()
        .flatten()
        .collect();
    (achados.into_iter().reduce(f64::min), referencia)
}

fn degrau_ate_o_chao(suave: &[f64], hz: f64) -> Option<f64> {
    let n = suave.len();
    let inicio = ((10_000.0 / hz) as usize).min(n);
    // o chão é medido no topo do espectro (depois de um MP3 decodificado em 16 bits ele não é zero)
    let chao = mediana_ordenada(suave[n - 4usize.max((600.0 / hz) as usize).min(n)..].to_vec());
    if chao > CHAO_MAX + 30.0 {
        return None; // topo cheio de conteúdo
    }
    // onde começa o trecho plano no chão que vai até o fim (tolerando ~3% de picos isolados)
    let mut comeco_chao = None;
    let mut picos = 0usize;
    for i in (inicio..n).rev() {
        if (suave[i] - chao).abs() > CHAO_TOLERANCIA {
            picos += 1;
            if suave[i] > chao + 2.0 * CHAO_TOLERANCIA || picos as f64 > 4f64.max((n - i) as f64 * 0.03) {
                break;
            }
        }
        comeco_chao = Some(i);
    }
    let comeco = comeco_chao?;
    if comeco >= n - 3usize.max((400.0 / hz) as usize) {
        return None; // conteúdo até (quase) o fim
    }
    // ~1 kHz abaixo do chão ainda tem conteúdo de verdade (queda curta = filtro de codificador)
    let lo = comeco.saturating_sub((1100.0 / hz) as usize);
    let hi = 1usize.max(comeco.saturating_sub((700.0 / hz) as usize));
    let abaixo = suave[lo..hi.max(lo)].iter().sum::<f64>() / 1usize.max(hi.saturating_sub(lo)) as f64;
    if abaixo < CONTEUDO_MIN || abaixo - chao < DEGRAU_MIN {
        return None;
    }
    let mut j = comeco;
    while j > lo && suave[j - 1] < abaixo - 6.0 {
        j -= 1;
    }
    Some(j as f64 * hz)
}

fn degrau_persistente(niveis: &[f64], hz: f64) -> Option<f64> {
    let n = niveis.len();
    let largura = 3usize.max((250.0 / hz) as usize);
    let inicio = ((14_000.0 / hz) as usize).max(largura);
    for i in inicio..n.saturating_sub(largura + 2) {
        let antes = niveis[i - largura..i].iter().sum::<f64>() / largura as f64;
        let depois = niveis[i + 1..i + 1 + largura].iter().sum::<f64>() / largura as f64;
        let queda = antes - depois;
        if antes < PASSO_NIVEL_MIN || queda < PASSO_QUEDA.max(antes * PASSO_PROPORCAO) {
            continue;
        }
        // vertical: quase toda a queda em ≤ 2 linhas (~90 Hz)
        if niveis[i - 1] - niveis[(i + 2).min(n - 1)] < queda * 0.6 {
            continue;
        }
        // persistente: nada acima volta perto do nível de antes
        let max_acima = niveis[i + 2..].iter().copied().fold(f64::MIN, f64::max);
        if max_acima > antes - queda * 0.5 {
            continue;
        }
        return Some(i as f64 * hz);
    }
    None
}

/// Prateleira plana que começa em 18,5–19,6 kHz e vai até o fim (MP3 de 256 kbps em música brilhante).
/// Só vale como suspeito: música quieta lá em cima desenha a mesma coisa.
pub fn achar_prateleira(niveis: &[f64], nyquist: f64) -> Option<f64> {
    let n = niveis.len();
    if n < 64 || nyquist - PRATELEIRA_HZ.1 < PRATELEIRA_LARGURA_HZ {
        return None;
    }
    let hz = nyquist / n as f64;
    let suave = suavizar(niveis);
    let chao = mediana_ordenada(suave[n - 4usize.max((600.0 / hz) as usize).min(n)..].to_vec());
    let mut i = n - 1;
    while i > 0 && (suave[i - 1] - chao).abs() <= PRATELEIRA_PLANA {
        i -= 1;
    }
    let comeco = i as f64 * hz;
    if !(PRATELEIRA_HZ.0..=PRATELEIRA_HZ.1).contains(&comeco) || nyquist - comeco < PRATELEIRA_LARGURA_HZ {
        return None;
    }
    let lo = i.saturating_sub((1100.0 / hz) as usize);
    let hi = 1usize.max(i.saturating_sub((700.0 / hz) as usize));
    let abaixo = suave[lo..hi.max(lo)].iter().sum::<f64>() / 1usize.max(hi.saturating_sub(lo)) as f64;
    (abaixo - chao >= PRATELEIRA_SUBIDA).then_some(comeco)
}

/// Frequência mais alta com algum conteúdo acima do chão (hi-res de verdade passa de 26 kHz).
pub fn topo_do_conteudo(niveis: &[f64], nyquist: f64) -> f64 {
    let hz = nyquist / niveis.len().max(1) as f64;
    niveis
        .iter()
        .rposition(|&v| v > CHAO_MAX)
        .map_or(0.0, |i| (i + 1) as f64 * hz)
}

/// Janela de Blackman.
fn janela() -> Vec<f32> {
    let n = FFT as f64;
    (0..FFT)
        .map(|i| {
            let x = std::f64::consts::TAU * i as f64 / (n - 1.0);
            (0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos()) as f32
        })
        .collect()
}

/// Curva medida do espectro do ffmpeg que o Python lia (`showspectrumpic`, `scale=log`, `color=green`,
/// em cinza): nível de um seno puro em cada intensidade (dB; 0 dB = seno de amplitude 1). Linear (~1,42
/// por dB) até −30 dB e mais íngreme acima, como a paleta "green". Ver `docs/R4.md`, R4.2.
const CURVA: &[(f64, f64)] = &[
    (-110.0, 8.0),
    (-100.0, 22.0),
    (-90.0, 36.0),
    (-80.0, 51.0),
    (-70.0, 65.0),
    (-60.0, 79.0),
    (-50.0, 93.0),
    (-40.0, 108.0),
    (-30.0, 122.0),
    (-20.0, 152.0),
    (-12.0, 186.0),
    (-6.0, 212.0),
    (0.0, 237.0),
];

/// dB → nível, interpolando a curva (e seguindo a reta das pontas fora dela).
fn nivel_do_db(db: f64) -> f64 {
    let k = CURVA.partition_point(|&(d, _)| d < db).clamp(1, CURVA.len() - 1);
    let ((d0, n0), (d1, n1)) = (CURVA[k - 1], CURVA[k]);
    (n0 + (db - d0) * (n1 - n0) / (d1 - d0)).clamp(0.0, 255.0)
}

/// Deslocamento ajustado contra o Python em conteúdo de música e ruído (o que o detector julga): sem ele,
/// a média dos níveis daqui ficava ~6 abaixo da imagem do ffmpeg. A curva acima foi medida com senos;
/// conteúdo largo se espalha pela janela de outro jeito, e o ffmpeg normaliza de outro jeito. Com o ajuste: diferença média −0,1 nível, desvio 0,35 (ver `docs/R4.md`, R4.2). Um seno
/// puro forte fica acima do que o ffmpeg mostraria, mas os limiares só trabalham abaixo de −30 dB.
const AJUSTE_DB: f64 = 4.0;

/// Nível (0–255) de cada uma das [`LINHAS`] faixas, a partir de amostras mono: para cada fatia de tempo,
/// a média das magnitudes dos quadros da fatia vira dB e depois nível; o resultado é a média das fatias.
pub fn niveis_de(mono: &[f32]) -> Option<Vec<f64>> {
    if mono.len() < FFT * 2 {
        return None;
    }
    let w = janela();
    let soma_w: f64 = w.iter().map(|&x| f64::from(x)).sum();
    // magnitude de um seno de amplitude 1 bem no centro de uma faixa: A·Σw/2
    let m_ref = soma_w / 2.0;
    let fft = FftPlanner::<f32>::new().plan_fft_forward(FFT);
    let mut buf = vec![Complex32::default(); FFT];
    let passo = FFT / 2;
    let quadros = (mono.len() - FFT) / passo + 1;
    let colunas = COLUNAS.min(quadros);
    let mut acumulado = vec![0f64; LINHAS];
    let mut mag = vec![0f64; LINHAS];
    for c in 0..colunas {
        let q0 = c * quadros / colunas;
        let q1 = ((c + 1) * quadros / colunas).max(q0 + 1);
        mag.iter_mut().for_each(|m| *m = 0.0);
        for q in q0..q1 {
            let ini = q * passo;
            for (k, b) in buf.iter_mut().enumerate() {
                *b = Complex32::new(mono[ini + k] * w[k], 0.0);
            }
            fft.process(&mut buf);
            for (m, b) in mag.iter_mut().zip(&buf) {
                *m += f64::from(b.norm());
            }
        }
        let nq = (q1 - q0) as f64;
        for (a, m) in acumulado.iter_mut().zip(&mag) {
            let db = 20.0 * (m / nq / m_ref).max(1e-12).log10();
            *a += nivel_do_db(db + AJUSTE_DB);
        }
    }
    Some(acumulado.into_iter().map(|v| v / colunas as f64).collect())
}

/// O que se lê do arquivo para julgar.
struct Leitura {
    taxa: u32,
    bits: Option<u32>,
    bits_usados: Option<u32>,
    mono: Vec<f32>,
}

/// Por que um arquivo não foi lido.
enum NaoLeu {
    Cancelado,
    Falhou(String),
}

fn ler(caminho: &Path, cancelar: &AtomicBool) -> Result<Leitura, NaoLeu> {
    let falhou = |e: core_audio::decodificar::ErroDecodificar| NaoLeu::Falhou(e.to_string());
    let mut d = Decodificador::abrir(caminho).map_err(falhou)?;
    let (taxa, canais, bits) = (d.taxa, d.canais.max(1), d.bits);
    if taxa == 0 {
        return Err(NaoLeu::Falhou("não consegui ler a amostragem".into()));
    }
    let duracao = d
        .duracao()
        .ok_or_else(|| NaoLeu::Falhou("não consegui ler a duração".into()))?;
    let seg = SEGMENTO_S.min((duracao / 3.0).max(1.0));
    let inicios: Vec<f64> = if duracao > seg * 1.5 {
        [0.15, 0.5, 0.85]
            .iter()
            .map(|p| (duracao * p - seg / 2.0).min(duracao - seg).max(0.0))
            .collect()
    } else {
        vec![0.0]
    };
    let por_trecho = (seg * f64::from(taxa)) as usize;
    let mut mono = Vec::with_capacity(por_trecho * inicios.len());
    // bits usados de verdade: OU de todas as amostras alinhadas à esquerda em 32 bits
    let mut ou: u32 = 0;
    let olhar_bits = bits.is_some_and(|b| b > 16);
    let mut tmp = Vec::new();
    for &ini in &inicios {
        if ini > 0.0 {
            d.buscar(ini).map_err(falhou)?;
        }
        let alvo = mono.len() + por_trecho;
        while mono.len() < alvo {
            if cancelar.load(Ordering::Relaxed) {
                return Err(NaoLeu::Cancelado);
            }
            tmp.clear();
            if d.ler(&mut tmp).map_err(falhou)? == 0 {
                break;
            }
            for q in tmp.chunks_exact(canais) {
                if olhar_bits {
                    for &a in q {
                        ou |= (f64::from(a) * 2_147_483_648.0) as i64 as i32 as u32;
                    }
                }
                mono.push(q.iter().sum::<f32>() / canais as f32);
                if mono.len() >= alvo {
                    break;
                }
            }
        }
    }
    let bits_usados = olhar_bits.then(|| if ou == 0 { 0 } else { 32 - ou.trailing_zeros() });
    Ok(Leitura {
        taxa,
        bits,
        bits_usados,
        mono,
    })
}

/// Os níveis de um arquivo, para calibrar (`audiophile espectro --niveis`).
pub fn niveis_do_arquivo(caminho: &Path) -> Option<Vec<f64>> {
    niveis_de(&ler(caminho, &AtomicBool::new(false)).ok()?.mono)
}

/// Analisa um arquivo.
pub fn analisar_arquivo(caminho: &Path, cancelar: &AtomicBool) -> LaudoArquivo {
    let mut r = LaudoArquivo::new(caminho);
    let l = match ler(caminho, cancelar) {
        Ok(l) => l,
        Err(NaoLeu::Cancelado) => return r,
        Err(NaoLeu::Falhou(e)) => {
            r.notas.push(format!("não deu para analisar: {e}"));
            return r;
        }
    };
    r.taxa = Some(l.taxa);
    r.bits = l.bits;
    r.bits_usados = l.bits_usados;
    if let (Some(b), Some(u)) = (l.bits, l.bits_usados)
        && b > 16
        && u > 0
        && u <= 16
    {
        r.notas.push(format!("falso {b} bits: as amostras usam só {u} bits"));
    }
    let Some(niveis) = niveis_de(&l.mono) else {
        r.notas.push("faixa curta demais para analisar o espectro".into());
        return r;
    };
    julgar(&mut r, &niveis, f64::from(l.taxa));
    r.niveis = niveis.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect();
    r
}

/// O julgamento a partir dos níveis (separado para testar com espectros desenhados à mão).
fn julgar(r: &mut LaudoArquivo, niveis: &[f64], taxa: f64) {
    let nyquist = taxa / 2.0;
    let (corte, referencia) = achar_corte(niveis, nyquist);
    if referencia < CONTEUDO_MIN && corte.is_none() {
        r.notas.push("faixa quieta demais para julgar o espectro".into());
        return;
    }
    r.corte_hz = corte.map(|c| c.round() as u32);
    let topo = topo_do_conteudo(niveis, nyquist);
    if taxa >= 88_200.0 && topo < HIRES_TOPO_MIN_HZ {
        r.notas.push(format!(
            "amostragem falsa: {} Hz com conteúdo só até {:.1} kHz (provável 44,1/48 kHz convertido)",
            taxa as u32,
            topo / 1000.0
        ));
    }
    let prateleira = if corte.is_none_or(|c| c >= SUSPEITO_ABAIXO_HZ) {
        achar_prateleira(niveis, nyquist)
    } else {
        None
    };
    match (corte, prateleira) {
        (Some(c), _) if c < COM_PERDAS_ABAIXO_HZ => {
            r.veredito = Veredito::ComPerdas;
            r.rotulo = fonte_provavel(c).into();
        }
        (Some(c), _) if c < SUSPEITO_ABAIXO_HZ => {
            r.veredito = Veredito::Suspeito;
            r.rotulo = fonte_provavel(c).into();
        }
        (_, Some(p)) => {
            r.corte_hz = Some(p.round() as u32);
            r.veredito = Veredito::Suspeito;
            r.rotulo = fonte_provavel(p).into();
        }
        _ => r.veredito = Veredito::Ok,
    }
}

/// Extensões sem perdas: só elas podem ser "FLAC falso" (MP3 de verdade não é).
pub fn sem_perdas(p: &Path) -> bool {
    let e = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(e.as_str(), "flac" | "wav" | "aiff" | "aif" | "ape" | "wv" | "alac")
}

/// Analisa os arquivos sem perdas, `tarefas` de cada vez, na ordem recebida.
pub fn analisar(arquivos: &[PathBuf], tarefas: usize, cancelar: &AtomicBool) -> Laudo {
    let alvos: Vec<&PathBuf> = arquivos.iter().filter(|p| sem_perdas(p)).collect();
    if alvos.is_empty() {
        return Laudo::default();
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(tarefas.clamp(1, alvos.len()))
        .build();
    let arquivos = match pool {
        Ok(p) => p.install(|| alvos.par_iter().map(|a| analisar_arquivo(a, cancelar)).collect()),
        Err(_) => alvos.iter().map(|a| analisar_arquivo(a, cancelar)).collect(),
    };
    Laudo { arquivos }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Espectro desenhado à mão (512 linhas até 22 050 Hz), como nos testes do Python.
    fn niveis(corte: Option<f64>, largura: f64, topo: f64, queda_de: Option<f64>) -> Vec<f64> {
        (0..512)
            .map(|i| {
                let f = i as f64 * 22_050.0 / 512.0;
                let mut v = topo;
                if let Some(q) = queda_de
                    && f > q
                {
                    v = (topo - (f - q) / 60.0).max(0.0);
                }
                if let Some(c) = corte
                    && f >= c
                {
                    v = (topo - (f - c) / largura * 80.0).max(0.0);
                }
                v
            })
            .collect()
    }

    fn perto(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() <= 150.0)
    }

    #[test]
    fn degrau_abrupto_vira_corte() {
        assert!(perto(
            achar_corte(&niveis(Some(16_000.0), 300.0, 75.0, None), 22_050.0).0,
            16_000.0
        ));
    }

    #[test]
    fn sem_degrau() {
        assert!(achar_corte(&niveis(None, 300.0, 75.0, None), 22_050.0).0.is_none());
    }

    #[test]
    fn queda_suave_nao_e_corte() {
        assert!(
            achar_corte(&niveis(None, 300.0, 75.0, Some(12_000.0)), 22_050.0)
                .0
                .is_none()
        );
    }

    #[test]
    fn filtro_anti_aliasing_perto_do_limite_nao_conta() {
        assert!(
            achar_corte(&niveis(Some(21_900.0), 300.0, 75.0, None), 22_050.0)
                .0
                .is_none()
        );
    }

    #[test]
    fn pico_isolado_no_chao_e_tolerado() {
        let mut lv = niveis(Some(16_000.0), 300.0, 75.0, None);
        lv[480] = 20.0;
        assert!(perto(achar_corte(&lv, 22_050.0).0, 16_000.0));
    }

    #[test]
    fn degrau_pequeno_do_mp3_192_em_16k() {
        let lv: Vec<f64> = (0..512)
            .map(|i| {
                let f = i as f64 * 22_050.0 / 512.0;
                if f < 16_050.0 {
                    62.0 - (f - 13_000.0).max(0.0) / 1000.0
                } else if f < 18_700.0 {
                    48.0 - (f - 16_050.0) / 75.0
                } else {
                    13.0
                }
            })
            .collect();
        assert!(perto(achar_corte(&lv, 22_050.0).0, 16_000.0));
    }

    #[test]
    fn oscilacao_de_musica_alta_nao_vira_degrau() {
        let lv: Vec<f64> = (0..512)
            .map(|i| 75.0 + if (i / 6) % 2 == 1 { 4.0 } else { -4.0 })
            .collect();
        assert!(achar_corte(&lv, 22_050.0).0.is_none());
    }

    fn prateleira(em: f64, chao: f64) -> Vec<f64> {
        (0..512)
            .map(|i| {
                let f = i as f64 * 22_050.0 / 512.0;
                if f < em {
                    80.0 - (f - 15_000.0).max(0.0) / 75.0
                } else {
                    chao
                }
            })
            .collect()
    }

    #[test]
    fn prateleira_do_mp3_256() {
        let lv = prateleira(19_400.0, 19.0);
        assert!(achar_corte(&lv, 22_050.0).0.is_none());
        assert!(perto(achar_prateleira(&lv, 22_050.0), 19_400.0));
    }

    #[test]
    fn prateleira_fora_da_faixa_nao_conta() {
        assert!(achar_prateleira(&niveis(None, 300.0, 75.0, Some(12_000.0)), 22_050.0).is_none());
        assert!(achar_prateleira(&prateleira(20_500.0, 19.0), 22_050.0).is_none());
        assert!(achar_prateleira(&niveis(None, 300.0, 75.0, None), 22_050.0).is_none());
    }

    #[test]
    fn rotulos() {
        assert!(fonte_provavel(10_800.0).contains("baixa qualidade"));
        assert!(fonte_provavel(16_500.0).contains("128"));
        assert!(fonte_provavel(19_000.0).contains("192"));
        assert!(fonte_provavel(20_000.0).contains("320"));
    }

    fn la(v: Veredito, rotulo: &str) -> LaudoArquivo {
        LaudoArquivo {
            veredito: v,
            rotulo: rotulo.into(),
            ..LaudoArquivo::new(Path::new("x"))
        }
    }

    #[test]
    fn veredito_do_album() {
        let r = Laudo {
            arquivos: vec![
                la(Veredito::ComPerdas, "provável MP3 128 kbps"),
                la(Veredito::ComPerdas, "provável MP3 128 kbps"),
                la(Veredito::Ok, ""),
            ],
        };
        assert_eq!(r.veredito(), Veredito::ComPerdas);
        assert!(r.rotulo().contains("2 de 3"), "{}", r.rotulo());
        let mut um = vec![la(Veredito::ComPerdas, "x")];
        um.extend((0..5).map(|_| la(Veredito::Ok, "")));
        assert_eq!(
            Laudo { arquivos: um }.veredito(),
            Veredito::Suspeito,
            "uma faixa só não condena o álbum"
        );
        assert_eq!(
            Laudo {
                arquivos: vec![la(Veredito::Indeterminado, "")]
            }
            .veredito(),
            Veredito::Indeterminado
        );
    }

    #[test]
    fn seno_puro_e_quieto_demais() {
        // um tom só: o meio do espectro (2–8 kHz) fica no chão
        let taxa = 44_100.0;
        let mono: Vec<f32> = (0..(taxa as usize * 3))
            .map(|i| ((i as f64 / taxa * 440.0 * std::f64::consts::TAU).sin() * 0.5) as f32)
            .collect();
        let lv = niveis_de(&mono).unwrap();
        let mut r = LaudoArquivo::new(Path::new("s"));
        julgar(&mut r, &lv, taxa);
        assert_eq!(r.veredito, Veredito::Indeterminado);
    }

    #[test]
    fn seno_segue_a_curva_medida() {
        assert_eq!(nivel_do_db(-30.0), 122.0);
        assert_eq!(nivel_do_db(0.0), 237.0);
        assert!((nivel_do_db(-35.0) - 115.0).abs() < 1e-9);
        assert_eq!(nivel_do_db(-200.0), 0.0);
        let taxa = 44_100.0;
        // a mesma frequência usada na medição da curva no ffmpeg; −40 dB, na parte linear da curva
        let f = 100.5 * taxa / FFT as f64;
        let mono: Vec<f32> = (0..(taxa as usize * 2))
            .map(|i| (0.01 * (i as f64 / taxa * f * std::f64::consts::TAU).sin()) as f32)
            .collect();
        let lv = niveis_de(&mono).unwrap();
        let (pico, nivel) = lv
            .iter()
            .copied()
            .enumerate()
            .fold((0, 0.0), |m, (i, v)| if v > m.1 { (i, v) } else { m });
        assert!(pico.abs_diff(100) <= 1, "{pico}");
        let esperado = nivel_do_db(-40.0 + AJUSTE_DB);
        // a janela perde ~1 dB entre duas faixas (≈1,5 nível)
        assert!((nivel - esperado).abs() < 2.0, "{nivel} vs {esperado}");
    }

    #[test]
    fn cancelado_nao_julga() {
        let t = crate::testes_comuns::Tmp::new("esp-cancel");
        let f = crate::testes_comuns::flac(&t.0.join("a.flac"), 1.0);
        let r = analisar_arquivo(&f, &AtomicBool::new(true));
        assert_eq!(r.veredito, Veredito::Indeterminado);
        assert!(r.notas.is_empty());
    }

    #[test]
    fn ruido_cortado_em_16_khz_e_mp3_e_inteiro_e_ok() {
        use crate::testes_comuns::{Tmp, flac_ruido};
        let t = Tmp::new("esp-ruido");
        let nada = AtomicBool::new(false);
        let falso = analisar_arquivo(&flac_ruido(&t.0.join("f.flac"), 4.0, Some(16_000.0)), &nada);
        assert_eq!(falso.veredito, Veredito::ComPerdas, "{falso:?}");
        assert!(falso.rotulo.contains("128"), "{}", falso.rotulo);
        assert!(
            falso.corte_hz.is_some_and(|c| c.abs_diff(16_000) < 150),
            "{:?}",
            falso.corte_hz
        );
        assert_eq!(falso.niveis.len(), LINHAS);
        let bom = analisar_arquivo(&flac_ruido(&t.0.join("b.flac"), 4.0, None), &nada);
        assert_eq!(bom.veredito, Veredito::Ok, "{bom:?}");
    }

    #[test]
    fn so_sem_perdas_entram() {
        let nada = AtomicBool::new(false);
        assert!(
            analisar(&[PathBuf::from("x.mp3"), PathBuf::from("y.opus")], 2, &nada)
                .arquivos
                .is_empty()
        );
    }
}
