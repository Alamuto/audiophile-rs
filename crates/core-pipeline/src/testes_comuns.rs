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

/// FLAC estéreo de 16 bits a 44,1 kHz com um tom, com MD5 no cabeçalho. A duração é arredondada para
/// blocos inteiros de 4096 quadros: o último bloco curto do `flacenc` não abre no symphonia (o ffmpeg
/// aceita), e o que se testa aqui é a esteira, não esse detalhe.
pub fn flac(caminho: &Path, segundos: f64) -> PathBuf {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let taxa = 44_100usize;
    let quadros = ((segundos * taxa as f64) as usize).div_ceil(4096) * 4096;
    let mut amostras = Vec::with_capacity(quadros * 2);
    for i in 0..quadros {
        let t = i as f64 / taxa as f64;
        let v = ((t * 440.0 * std::f64::consts::TAU).sin() * 12_000.0
            + (t * 3_000.0 * std::f64::consts::TAU).sin() * 4_000.0) as i32;
        amostras.push(v);
        amostras.push(-v / 2);
    }
    let cfg = flacenc::config::Encoder::default().into_verified().expect("config");
    let fonte = flacenc::source::MemSource::from_samples(&amostras, 2, 16, taxa);
    let fluxo = flacenc::encode_with_fixed_block_size(&cfg, fonte, cfg.block_size).expect("codificar");
    let mut sink = flacenc::bitsink::ByteSink::new();
    fluxo.write(&mut sink).expect("escrever");
    if let Some(p) = caminho.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(caminho, sink.as_slice()).unwrap();
    caminho.to_path_buf()
}
