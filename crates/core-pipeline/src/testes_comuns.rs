//! Ajudas dos testes: pasta temporária que se apaga sozinha e FLAC de verdade gerado na hora.

use std::path::{Path, PathBuf};

/// Pasta temporária única, apagada no fim do teste.
pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new(nome: &str) -> Self {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("audiophile-pipe-{nome}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// FLAC estéreo de 16 bits a 44,1 kHz com um tom, com MD5 no cabeçalho, gravado pelo [`crate::flac`].
pub fn flac(caminho: &Path, segundos: f64) -> PathBuf {
    let taxa = 44_100usize;
    let quadros = (segundos * taxa as f64) as usize;
    let mut amostras = Vec::with_capacity(quadros * 2);
    for i in 0..quadros {
        let t = i as f64 / taxa as f64;
        let v = ((t * 440.0 * std::f64::consts::TAU).sin() * 12_000.0
            + (t * 3_000.0 * std::f64::consts::TAU).sin() * 4_000.0) as i32;
        amostras.push(v);
        amostras.push(-v / 2);
    }
    gravar_flac(caminho, &amostras, &[])
}

/// FLAC estéreo 16/44,1 com as amostras e comentários dados.
pub fn gravar_flac(caminho: &Path, amostras: &[i32], comentarios: &[(&str, &str)]) -> PathBuf {
    let c: Vec<(String, String)> = comentarios.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    let mut w = crate::flac::EscritorFlac::novo(caminho, 44_100, 2, 16, &c, &[]).expect("criar");
    w.escrever(amostras).expect("escrever");
    w.terminar().expect("terminar")
}

/// FLAC de ruído (parecido com música no espectro: conteúdo até o fim da banda). Com `corte_hz`, tudo
/// acima é zerado de uma vez, como faz um codificador com perdas (MP3 128k ≈ 16 kHz): é o "FLAC falso"
/// dos testes, sem precisar de codificador de MP3.
pub fn flac_ruido(caminho: &Path, segundos: f64, corte_hz: Option<f64>) -> PathBuf {
    use rustfft::num_complex::Complex32;
    let taxa = 44_100usize;
    let quadros = (segundos * taxa as f64) as usize;
    let mut semente = 0x2545_f491_4f6c_dd1du64;
    let mut sinal: Vec<Complex32> = (0..quadros)
        .map(|_| {
            semente ^= semente << 13;
            semente ^= semente >> 7;
            semente ^= semente << 17;
            Complex32::new(((semente >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0, 0.0)
        })
        .collect();
    let mut plano = rustfft::FftPlanner::<f32>::new();
    plano.plan_fft_forward(quadros).process(&mut sinal);
    for (k, b) in sinal.iter_mut().enumerate() {
        let f = k.min(quadros - k) as f64 * taxa as f64 / quadros as f64;
        if corte_hz.is_some_and(|c| f >= c) {
            *b = Complex32::default();
        }
    }
    plano.plan_fft_inverse(quadros).process(&mut sinal);
    let escala = 6_000.0 / quadros as f32;
    let mut amostras = Vec::with_capacity(quadros * 2);
    for s in &sinal {
        let v = (s.re * escala).round().clamp(-32_768.0, 32_767.0) as i32;
        amostras.push(v);
        amostras.push(v);
    }
    gravar_flac(caminho, &amostras, &[])
}

/// WAV PCM com as amostras intercaladas dadas.
pub fn wav(caminho: &Path, taxa: u32, canais: u16, bits: u16, amostras: &[i32]) -> PathBuf {
    let bps = u32::from(bits / 8);
    let dados = amostras.len() as u32 * bps;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + dados).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&canais.to_le_bytes());
    v.extend_from_slice(&taxa.to_le_bytes());
    v.extend_from_slice(&(taxa * u32::from(canais) * bps).to_le_bytes());
    v.extend_from_slice(&(canais * bits / 8).to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&dados.to_le_bytes());
    for a in amostras {
        v.extend_from_slice(&a.to_le_bytes()[..bps as usize]);
    }
    if let Some(p) = caminho.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(caminho, v).unwrap();
    caminho.to_path_buf()
}

/// AIFF (big-endian) de 16 bits com as amostras intercaladas dadas.
pub fn aiff(caminho: &Path, taxa: u32, canais: u16, amostras: &[i32]) -> PathBuf {
    let quadros = amostras.len() as u32 / u32::from(canais);
    let dados = amostras.len() as u32 * 2;
    let mut comm = Vec::new();
    comm.extend_from_slice(&canais.to_be_bytes());
    comm.extend_from_slice(&quadros.to_be_bytes());
    comm.extend_from_slice(&16u16.to_be_bytes());
    // taxa em ponto flutuante estendido de 80 bits
    let mut exp = 16383 + 31;
    let mut mant = u64::from(taxa) << 32;
    while mant & (1 << 63) == 0 {
        mant <<= 1;
        exp -= 1;
    }
    comm.extend_from_slice(&(exp as u16).to_be_bytes());
    comm.extend_from_slice(&mant.to_be_bytes());
    let mut v = Vec::new();
    v.extend_from_slice(b"FORM");
    v.extend_from_slice(&(4 + 8 + comm.len() as u32 + 8 + 8 + dados).to_be_bytes());
    v.extend_from_slice(b"AIFFCOMM");
    v.extend_from_slice(&(comm.len() as u32).to_be_bytes());
    v.extend_from_slice(&comm);
    v.extend_from_slice(b"SSND");
    v.extend_from_slice(&(8 + dados).to_be_bytes());
    v.extend_from_slice(&[0; 8]);
    for a in amostras {
        v.extend_from_slice(&(*a as i16).to_be_bytes());
    }
    if let Some(p) = caminho.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(caminho, v).unwrap();
    caminho.to_path_buf()
}

/// JPEG de verdade (cinza), para capas.
pub fn jpeg(l: u32, a: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(l, a, image::Rgb([120, 120, 120]));
    let mut v = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 90)
        .encode_image(&img)
        .unwrap();
    v
}
