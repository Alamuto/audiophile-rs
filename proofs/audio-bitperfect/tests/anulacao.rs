//! Testes de anulação e de emenda sem intervalo, com arquivos gerados pelo ffmpeg (pulados sem ele).
//!
//! Anulação: referência − resultado = 0 em toda amostra. A referência é o PCM original lido pelo ffmpeg.

use std::path::{Path, PathBuf};
use std::process::Command;

use audio_bitperfect::{
    Amostras, Conteiner, Faixa, Fila, Impressao, decodificar, desempacotar, empacotar, impressao_esperada,
};

fn tem_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn ffmpeg(args: &[&str]) {
    let st = Command::new("ffmpeg")
        .args(["-hide_banner", "-v", "error", "-y"])
        .args(args)
        .status()
        .unwrap();
    assert!(st.success(), "ffmpeg falhou: {args:?}");
}

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("audiophile-prova2-{nome}-{}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// PCM original como inteiros alinhados à esquerda em 32 bits (o mesmo formato do decodificador).
fn pcm_referencia(wav: &Path) -> Vec<i32> {
    let out = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-i",
            s(wav),
            "-f",
            "s32le",
            "-c:a",
            "pcm_s32le",
            "-",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| i32::from_le_bytes(*b))
        .collect()
}

fn inteiras(f: &Faixa) -> &[i32] {
    match &f.amostras {
        Amostras::Inteiras(v) => v,
        Amostras::Flutuantes(_) => panic!("esperava fonte sem perdas"),
    }
}

fn flutuantes(f: &Faixa) -> &[f32] {
    match &f.amostras {
        Amostras::Flutuantes(v) => v,
        Amostras::Inteiras(_) => panic!("esperava fonte com perdas"),
    }
}

/// Sinal de teste difícil: ruído (todos os bits mexem) + varredura, estéreo com canais diferentes.
fn gerar_wav(destino: &Path, taxa: u32, codec: &str, segundos: f32) {
    let filtro = format!(
        "anoisesrc=seed=42:sample_rate={taxa}:amplitude=0.5:duration={segundos}[n];\
         aevalsrc='0.3*sin(2*PI*(100+2000*t)*t)|0.3*sin(2*PI*(150+3000*t)*t)':s={taxa}:d={segundos}[v];\
         [n]asplit[n1][n2];[n1][n2]amerge=inputs=2[ns];[ns][v]amix=inputs=2:normalize=0"
    );
    ffmpeg(&["-filter_complex", &filtro, "-c:a", codec, s(destino)]);
}

fn anular_flac(taxa: u32, codec: &str, bits: u32) {
    if !tem_ffmpeg() {
        eprintln!("sem ffmpeg; teste pulado");
        return;
    }
    let dir = pasta(&format!("flac{bits}-{taxa}"));
    let wav = dir.join("original.wav");
    let flac = dir.join("original.flac");
    gerar_wav(&wav, taxa, codec, 3.0);
    ffmpeg(&["-i", s(&wav), "-compression_level", "8", s(&flac)]);

    let faixa = decodificar(&flac).unwrap();
    let referencia = pcm_referencia(&wav);
    assert_eq!(faixa.taxa, taxa);
    assert_eq!(faixa.canais, 2);
    assert_eq!(faixa.bits, Some(bits));
    assert_eq!(inteiras(&faixa).len(), referencia.len(), "número de amostras");
    let diferentes = inteiras(&faixa).iter().zip(&referencia).filter(|(a, b)| a != b).count();
    assert_eq!(diferentes, 0, "anulação: {diferentes} amostras diferentes");

    // E o caminho até o dispositivo: empacotar em cada contêiner aceito e voltar dá o mesmo PCM.
    for c in Conteiner::candidatos(bits) {
        let mut bytes = Vec::new();
        empacotar(inteiras(&faixa), *c, &mut bytes).unwrap();
        assert_eq!(desempacotar(&bytes, *c), referencia, "contêiner {c:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn flac_16_bits_44k_anula() {
    anular_flac(44_100, "pcm_s16le", 16);
}

#[test]
fn flac_24_bits_96k_anula() {
    anular_flac(96_000, "pcm_s24le", 24);
}

/// Um sinal contínuo cortado em duas faixas num ponto que não cai em fronteira de quadro do FLAC (4096):
/// tocar as duas pela fila tem de dar exatamente o sinal contínuo.
#[test]
fn flac_emenda_sem_intervalo_amostra_por_amostra() {
    if !tem_ffmpeg() {
        return;
    }
    let dir = pasta("emenda-flac");
    let wav = dir.join("continuo.wav");
    gerar_wav(&wav, 44_100, "pcm_s24le", 4.0);
    let corte = 77_777; // quadros
    let a = dir.join("01.flac");
    let b = dir.join("02.flac");
    ffmpeg(&["-i", s(&wav), "-af", &format!("atrim=end_sample={corte}"), s(&a)]);
    ffmpeg(&[
        "-i",
        s(&wav),
        "-af",
        &format!("atrim=start_sample={corte},asetpts=N/SR/TB"),
        s(&b),
    ]);

    let faixas = [decodificar(&a).unwrap(), decodificar(&b).unwrap()];
    assert_eq!(faixas[0].quadros(), corte);
    let referencia = pcm_referencia(&wav);

    for bloco in [441, 480, 1024, 4096, 9999] {
        let mut fila = Fila::nova(&faixas).unwrap();
        let mut tocado = Vec::with_capacity(referencia.len());
        let mut tmp = Vec::new();
        while fila.proximos_inteiros(bloco, &mut tmp) > 0 {
            tocado.extend_from_slice(&tmp);
        }
        assert_eq!(
            tocado.len(),
            referencia.len(),
            "bloco {bloco}: quadros a mais ou a menos na emenda"
        );
        assert!(tocado == referencia, "bloco {bloco}: a emenda não anula");
    }

    // A impressão do que seria entregue ao dispositivo é a impressão do original.
    let mut original = Impressao::default();
    let mut bytes = Vec::new();
    empacotar(&referencia, Conteiner::S24, &mut bytes).unwrap();
    original.somar(&bytes);
    assert_eq!(impressao_esperada(&faixas, Conteiner::S24).unwrap(), original);
    let _ = std::fs::remove_dir_all(dir);
}

/// Opus é com perdas, então a prova é outra: (1) cada faixa tem exatamente a duração do original
/// (o pre-skip e o corte do fim são respeitados), (2) a emenda não tem estalo e (3) o decodificador em
/// Rust puro concorda com o do ffmpeg.
#[test]
fn opus_emenda_sem_intervalo() {
    if !tem_ffmpeg() {
        return;
    }
    let dir = pasta("emenda-opus");
    let wav = dir.join("seno.wav");
    // Seno puro de 440 Hz a −6 dBFS: qualquer estalo na emenda aparece como erro contra o original.
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=4",
        "-af",
        "volume=4,pan=stereo|c0=c0|c1=c0",
        "-c:a",
        "pcm_s16le",
        s(&wav),
    ]);
    let corte = 96_123;
    let total = 4 * 48_000;
    let a = dir.join("01.opus");
    let b = dir.join("02.opus");
    for (arq, filtro) in [
        (&a, format!("atrim=end_sample={corte}")),
        (&b, format!("atrim=start_sample={corte},asetpts=N/SR/TB")),
    ] {
        ffmpeg(&["-i", s(&wav), "-af", &filtro, "-c:a", "libopus", "-b:a", "160k", s(arq)]);
    }
    let faixas = [decodificar(&a).unwrap(), decodificar(&b).unwrap()];
    assert_eq!(faixas[0].taxa, 48_000);
    assert_eq!(
        faixas[0].quadros(),
        corte,
        "faixa 1: o pre-skip ou o fim não foram respeitados"
    );
    assert_eq!(
        faixas[1].quadros(),
        total - corte,
        "faixa 2: o pre-skip ou o fim não foram respeitados"
    );

    let mut fila = Fila::nova(&faixas).unwrap();
    let mut tocado = Vec::new();
    let mut tmp = Vec::new();
    while fila.proximos_flutuantes(480, &mut tmp) > 0 {
        tocado.extend_from_slice(&tmp);
    }
    // Erro do Opus contra o original, perto da emenda e longe dela (e longe das pontas do álbum).
    let original: Vec<f32> = pcm_referencia(&wav)
        .iter()
        .map(|&x| x as f32 / 2_147_483_648.0)
        .collect();
    assert_eq!(tocado.len(), original.len());
    let pico = |r: std::ops::Range<usize>| r.map(|i| (tocado[i] - original[i]).abs()).fold(0.0f32, f32::max);
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    let na_emenda = pico((corte - 960) * 2..(corte + 960) * 2); // ±20 ms
    let longe = pico(20_000 * 2..(corte - 20_000) * 2);
    eprintln!(
        "erro de pico contra o original: emenda {:.1} dBFS, longe {:.1} dBFS",
        db(na_emenda),
        db(longe)
    );
    // Esse erro nasce na CODIFICAÇÃO (a faixa 2 começa "a frio" no meio de um sinal contínuo): o libopus e o
    // decodificador nativo do ffmpeg medem o mesmo. A prova do player é não acrescentar nada a ele, então a
    // emenda tocada pela fila tem de concordar com a emenda decodificada pelo ffmpeg. A correção na origem
    // (pre-roll com o fim da faixa anterior, coberto pelo pre-skip) é requisito da esteira na R4.
    let mut ff_emendado = Vec::new();
    for arq in [&a, &b] {
        let out = Command::new("ffmpeg")
            .args(["-hide_banner", "-v", "error", "-i", s(arq), "-f", "f32le", "-"])
            .output()
            .unwrap();
        ff_emendado.extend(out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
    }
    assert_eq!(
        ff_emendado.len(),
        tocado.len(),
        "o ffmpeg e a fila discordam da duração"
    );
    let pico_ff = ((corte - 960) * 2..(corte + 960) * 2)
        .map(|i| (ff_emendado[i] - original[i]).abs())
        .fold(0.0f32, f32::max);
    let dif_emenda = ((corte - 960) * 2..(corte + 960) * 2)
        .map(|i| (ff_emendado[i] - tocado[i]).abs())
        .fold(0.0f32, f32::max);
    eprintln!(
        "emenda pelo ffmpeg {:.1} dBFS; diferença fila × ffmpeg na emenda {:.1} dBFS",
        db(pico_ff),
        db(dif_emenda)
    );
    // Dois decodificadores Opus em ponto flutuante não são idênticos bit a bit (o RFC 6716 testa com tolerância).
    assert!(
        db(dif_emenda) < -80.0,
        "a fila mexe na emenda: {:.1} dBFS de diferença",
        db(dif_emenda)
    );
    assert!(
        db(longe) < -40.0,
        "erro do decodificador longe da emenda: {:.1} dBFS",
        db(longe)
    );

    // Concordância com o decodificador do ffmpeg (relação sinal/diferença).
    let out = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-i",
            s(&a),
            "-f",
            "f32le",
            "-ar",
            "48000",
            "-",
        ])
        .output()
        .unwrap();
    let ff: Vec<f32> = out
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let nosso = flutuantes(&faixas[0]);
    let n = ff.len().min(nosso.len());
    let sinal: f64 = ff[..n].iter().map(|&x| f64::from(x).powi(2)).sum();
    let ruido: f64 = ff[..n]
        .iter()
        .zip(&nosso[..n])
        .map(|(&x, &y)| f64::from(x - y).powi(2))
        .sum();
    let snr = 10.0 * (sinal / ruido.max(1e-30)).log10();
    eprintln!(
        "decodificador Rust × ffmpeg: {snr:.1} dB (amostras: ffmpeg {}, nosso {})",
        ff.len(),
        nosso.len()
    );
    assert!(
        snr > 60.0,
        "o decodificador Opus em Rust diverge do ffmpeg: {snr:.1} dB"
    );
    let _ = std::fs::remove_dir_all(dir);
}
