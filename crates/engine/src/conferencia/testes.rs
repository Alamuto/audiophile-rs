use super::*;
use core_pipeline::espectro::Veredito;

use crate::Locais;

struct Amb(PathBuf);

impl Drop for Amb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn amb(nome: &str) -> (Amb, Motor) {
    let d = std::env::temp_dir().join(format!("conferencia-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("musica")).unwrap();
    let m = Motor::abrir(Locais::em(&d.join("dados"))).unwrap();
    m.mudar_config(|c| c.biblioteca.pastas = vec![d.join("musica")])
        .unwrap();
    (Amb(d), m)
}

/// Dois segundos de ruído (o detector pede agudos).
fn wav(p: &Path, semente: u32) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let n = 88_200u32;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]);
    b.extend(44_100u32.to_le_bytes());
    b.extend(88_200u32.to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend((n * 2).to_le_bytes());
    let mut x = semente.wrapping_mul(2_654_435_761) | 1;
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        b.extend(((x >> 17) as i16 / 2).to_le_bytes());
    }
    std::fs::write(p, b).unwrap();
}

/// Só o cabeçalho de um FLAC, com o MD5 do som.
fn flac(p: &Path, som: u8, resto: &[u8]) {
    let mut b = b"fLaC".to_vec();
    b.extend([0x80, 0, 0, 34]);
    b.extend([0; 18]);
    b.extend([som; 16]);
    b.extend(resto);
    std::fs::write(p, b).unwrap();
}

fn marcar(m: &Motor, p: &Path, v: Veredito, corte: u32) {
    let r = Registro {
        caminho: p.to_path_buf(),
        a: assinatura(p).unwrap(),
        som: som_do_flac(p),
        espectro: Some(Espectro {
            detector: espectro::DETECTOR,
            veredito: v,
            corte_hz: Some(corte),
            taxa: Some(44_100),
            bits: Some(16),
            bits_usados: Some(16),
        }),
        ..Registro::default()
    };
    m.na_guarda(|g| g.guardar(r));
}

#[test]
fn para_no_meio_e_continua_depois_de_fechar_o_app() {
    let (a, m) = amb("retoma");
    for i in 0..30 {
        wav(&a.0.join("musica").join(format!("{i:02}.wav")), i + 1);
    }
    m.indexar().unwrap();
    let faltam = m.conferencia_contar();
    assert_eq!(faltam.len(), 30);
    // parou depois de 11
    assert!(m.conferencia_rodar(faltam[..11].to_vec(), false));
    let c = m.conferencia_conta().unwrap();
    assert_eq!((c.total, c.conferidas), (30, 11));
    drop(m);

    let m = Motor::abrir(Locais::em(&a.0.join("dados"))).unwrap();
    let faltam = m.conferencia_contar();
    assert_eq!(faltam.len(), 19, "o que já foi conferido não volta");
    assert!(m.conferencia_rodar(faltam, false));
    let c = m.conferencia_conta().unwrap();
    assert_eq!((c.total, c.conferidas), (30, 30));
    assert!(m.conferencia_andamento().is_none());
}

#[test]
fn parar_vale_na_hora_e_o_estado_fica_no_disco() {
    let (a, m) = amb("parar");
    for i in 0..40 {
        wav(&a.0.join("musica").join(format!("{i:02}.wav")), i + 1);
    }
    m.indexar().unwrap();
    m.conferencia_comecar();
    let t = Instant::now();
    while m
        .conferencia_andamento()
        .is_none_or(|a| a.feitas.load(Ordering::Relaxed) < 2)
    {
        if m.conferencia_conta().is_some_and(|c| c.conferidas == 40) {
            return; // máquina rápida demais para parar no meio
        }
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(1));
    }
    m.conferencia_parar();
    while m.conferencia_andamento().is_some() {
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!m.conferencia_estado().andando, "a pessoa parou: não retoma sozinho");
    let c = m.conferencia_conta().unwrap();
    assert_eq!(m.conferencia_contar().len(), 40 - c.conferidas);
}

#[test]
fn so_analisa_de_novo_quando_o_arquivo_muda() {
    let (a, m) = amb("mudou");
    let p = a.0.join("musica").join("a.flac");
    flac(&p, 1, b"x");
    marcar(&m, &p, Veredito::ComPerdas, 16_000);
    assert!(m.conferido(&p).unwrap().falso());
    flac(&p, 2, b"outro som");
    assert_eq!(m.conferido(&p), None);
}

#[test]
fn o_mesmo_som_com_outras_etiquetas_aproveita_o_resultado() {
    let (a, m) = amb("som");
    let (velho, novo) = (a.0.join("chegou.flac"), a.0.join("musica").join("01 Faixa.flac"));
    flac(&velho, 7, b"x");
    marcar(&m, &velho, Veredito::ComPerdas, 16_000);
    m.conferencia_bom(std::slice::from_ref(&velho), true);
    std::fs::remove_file(&velho).unwrap();
    flac(&novo, 7, b"com etiquetas");
    let r = m.conferir_arquivo(&novo, false, &AtomicBool::new(false)).unwrap();
    assert!(r.falso() && r.bom && !r.com_problema(), "{r:?}");
}

#[test]
fn esta_bom_nao_avisa_de_novo_e_deixa_de_ser_falso() {
    let (a, m) = amb("bom");
    let p = a.0.join("musica").join("a.flac");
    flac(&p, 1, b"x");
    marcar(&m, &p, Veredito::ComPerdas, 19_000);
    assert_eq!(m.conferencia_falsos().0.into_values().collect::<Vec<_>>(), [192]);
    m.conferencia_bom(std::slice::from_ref(&p), true);
    assert!(m.conferencia_falsos().is_empty());
    assert!(!m.conferido(&p).unwrap().com_problema());
    m.conferencia_bom(std::slice::from_ref(&p), false);
    assert_eq!(m.conferencia_falsos().0.len(), 1);
}

#[test]
fn a_linha_cortada_pela_falta_de_luz_nao_estraga_as_outras() {
    let (a, m) = amb("luz");
    let (p, q) = (a.0.join("a.flac"), a.0.join("b.flac"));
    flac(&p, 1, b"x");
    flac(&q, 2, b"x");
    marcar(&m, &p, Veredito::Ok, 21_000);
    let j = a.0.join("dados").join("conferencia.jsonl");
    let mut b = std::fs::read(&j).unwrap();
    b.extend(b"{\"caminho\":\"C:/meio");
    std::fs::write(&j, b).unwrap();
    drop(m);
    let m = Motor::abrir(Locais::em(&a.0.join("dados"))).unwrap();
    assert!(m.conferido(&p).is_some());
    marcar(&m, &q, Veredito::Ok, 21_000);
    drop(m);
    let m = Motor::abrir(Locais::em(&a.0.join("dados"))).unwrap();
    assert!(m.conferido(&p).is_some() && m.conferido(&q).is_some());
}

#[test]
fn um_flac_falso_perde_do_mp3_de_verdade_na_colecao() {
    let (a, m) = amb("perde");
    let p = a.0.join("musica").join("a.flac");
    flac(&p, 1, b"x");
    m.indexar().unwrap();
    marcar(&m, &p, Veredito::ComPerdas, 16_000);
    let c = m.colecao().unwrap();
    assert_eq!(c.faixas[0].fonte_kbps, 128);
    assert!(!core_library::facetas::sem_perdas(&c.faixas[0]));
}

#[test]
fn as_novas_sozinhas_deixam_o_que_ja_estava_para_o_botao() {
    let (a, m) = amb("novas");
    let musica = a.0.join("musica");
    wav(&musica.join("velha.wav"), 1);
    m.indexar().unwrap();
    assert!(!m.config().biblioteca.conferir_novas, "desligada por padrão");
    m.conferencia_novas(true).unwrap();
    m.conferencia_mudar(|e| e.novas_desde = Some(agora_s() + 1));
    std::thread::sleep(Duration::from_millis(1100));
    wav(&musica.join("nova.wav"), 2);
    m.indexar().unwrap();
    assert!(m.conferencia_as_novas());
    assert!(m.conferido(&musica.join("nova.wav")).is_some());
    assert!(m.conferido(&musica.join("velha.wav")).is_none());
}

/// `CONFERIR_N=5000 cargo test -p engine --release conferencia::testes::medir -- --ignored --nocapture`
#[test]
#[ignore = "medição"]
fn medir() {
    let (a, m) = amb("medir");
    let n: u32 = std::env::var("CONFERIR_N")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(2000);
    for i in 0..n {
        wav(&a.0.join("musica").join(format!("{}/{i:05}.wav", i / 20)), i + 1);
    }
    m.indexar().unwrap();
    let t = Instant::now();
    let faltam = m.conferencia_contar();
    let contar = t.elapsed();
    let t = Instant::now();
    assert!(m.conferencia_rodar(faltam, false));
    let rodar = t.elapsed();
    let t = Instant::now();
    m.conferencia_contar();
    let de_novo = t.elapsed();
    let dados = a.0.join("dados");
    let peso = std::fs::metadata(dados.join("conferencia.jsonl")).unwrap().len();
    drop(m);
    let m = Motor::abrir(Locais::em(&dados)).unwrap();
    let t = Instant::now();
    m.conferencia_contar();
    println!(
        "{n} arquivos: contar {contar:?}; conferir {rodar:?}; contar com tudo pronto {de_novo:?}; ao abrir o app {:?}; {} KB no disco",
        t.elapsed(),
        peso / 1024
    );
}

/// Arquivos de verdade, só leitura (os resultados vão para uma pasta temporária):
/// `CONFERIR_PASTA=... CONFERIR_N=200 cargo test -p engine --release conferencia::testes::medir_pasta -- --ignored --nocapture`
#[test]
#[ignore = "medição"]
fn medir_pasta() {
    let Some(raiz) = std::env::var_os("CONFERIR_PASTA").map(PathBuf::from) else {
        return;
    };
    let n: usize = std::env::var("CONFERIR_N")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(200);
    let (_a, m) = amb("medir-pasta");
    let mut v = Vec::new();
    let mut pilha = vec![raiz];
    while let Some(d) = pilha.pop().filter(|_| v.len() < n) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                pilha.push(p);
            } else if espectro::sem_perdas(&p) && v.len() < n {
                v.push(p);
            }
        }
    }
    let gb = v.iter().filter_map(|p| p.metadata().ok()).map(|x| x.len()).sum::<u64>() as f64 / 1e9;
    let hd = v.first().and_then(|p| discos::e_hd(p));
    for sozinha in [false, true] {
        let parte: Vec<PathBuf> = v.iter().skip(usize::from(sozinha)).step_by(2).cloned().collect();
        let t = Instant::now();
        assert!(m.conferencia_rodar(parte.clone(), sozinha));
        let s = t.elapsed().as_secs_f64();
        println!(
            "{} arquivos (de {gb:.1} GB ao todo, HD: {hd:?}), sozinha: {sozinha}: {s:.1} s, {:.0} por minuto",
            parte.len(),
            parte.len() as f64 / s * 60.0
        );
    }
    let ruins = v.iter().filter_map(|p| m.conferido(p)).filter(Registro::ruim).count();
    println!("com problema: {ruins}");
}
