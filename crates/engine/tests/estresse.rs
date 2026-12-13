//! Estresse de biblioteca grande: as peças de verdade (motor, banco, varredura, observador, manifesto)
//! com uma coleção gerada aqui, dez vezes a do dono (~5 mil faixas).
//!
//! Lento e pesado em disco: fica fora da bateria normal. Rode em release:
//! `cargo test --release -p engine --test estresse -- --ignored --nocapture`
//! `AUDIOPHILE_ESTRESSE_FAIXAS` muda o tamanho (padrão 50 000).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use engine::{Locais, Motor};

fn faixas_alvo() -> usize {
    std::env::var("AUDIOPHILE_ESTRESSE_FAIXAS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(50_000)
}

fn base(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("audiophile-estresse-{nome}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Nomes de artista com o que aparece numa coleção de verdade: acentos, escritas não latinas,
/// pontuação que o Windows não aceita em nome de arquivo (só nas tags), "feat." e separadores.
fn nome_artista(i: usize) -> String {
    match i % 9 {
        0 => format!("Artista {i}"),
        1 => format!("Ção Ãçúcar {i}"),
        2 => format!("アーティスト {i}"),
        3 => format!("AC/DC Tributo {i}"),
        4 => format!("Banda {i} feat. Convidado {}", i + 1),
        5 => format!("Ëmïl & Ørjan {i}"),
        6 => format!("Группа {i}"),
        7 => format!("The \"Quoted\" {i}?"),
        _ => format!("Duo {i}; Outro {i}"),
    }
}

fn limpar(s: &str) -> String {
    s.chars()
        .map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect()
}

/// Gera a coleção (artista/álbum/faixa.flac, silêncio curto com tags completas). Reaproveita se já
/// existir com o mesmo tamanho.
fn gerar_colecao(raiz: &Path, faixas: usize) -> usize {
    let marca = raiz.join(format!(".gerada-{faixas}"));
    if marca.exists() {
        return faixas;
    }
    let _ = std::fs::remove_dir_all(raiz);
    let por_album = 10;
    let albuns_por_artista = 4;
    let artistas = faixas.div_ceil(por_album * albuns_por_artista);
    let t0 = Instant::now();
    let mut n = 0;
    let silencio = vec![0i32; 2 * 441];
    'fim: for a in 0..artistas {
        let artista = nome_artista(a);
        for b in 0..albuns_por_artista {
            let album = format!("Álbum {b} de {}", a % 97);
            let pasta = raiz
                .join(limpar(&artista))
                .join(format!("({}) {}", 1960 + (a + b) % 60, limpar(&album)));
            std::fs::create_dir_all(&pasta).unwrap();
            for f in 1..=por_album {
                let tags: Vec<(String, String)> = [
                    ("ARTIST", artista.as_str()),
                    ("ALBUMARTIST", artista.as_str()),
                    ("ALBUM", album.as_str()),
                    ("TITLE", &format!("Faixa {f} – {}", a * 31 + f)),
                    ("DATE", &format!("{}", 1960 + (a + b) % 60)),
                    ("TRACKNUMBER", &f.to_string()),
                    ("GENRE", ["Rock", "MPB", "Jazz", "Electronic"][a % 4]),
                ]
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
                let destino = pasta.join(format!("{f:02} Faixa {f}.flac"));
                let mut w = core_pipeline::flac::EscritorFlac::novo(&destino, 44_100, 2, 16, &tags, &[]).unwrap();
                w.escrever(&silencio).unwrap();
                w.terminar().unwrap();
                n += 1;
                if n >= faixas {
                    break 'fim;
                }
            }
        }
    }
    eprintln!("coleção gerada: {n} faixas em {:.1} s", t0.elapsed().as_secs_f64());
    std::fs::write(&marca, b"").unwrap();
    n
}

/// Os prontos de mentira (arquivos .opus pequenos, um por faixa), para o manifesto e o hash.
fn gerar_prontos(raiz: &Path, faixas: usize) {
    let marca = raiz.join(format!(".gerada-{faixas}"));
    if marca.exists() {
        return;
    }
    let _ = std::fs::remove_dir_all(raiz);
    let mut n = 0;
    'fim: for a in 0.. {
        let pasta = raiz.join(format!(
            "({}) {} - Álbum {}",
            1960 + a % 60,
            limpar(&nome_artista(a / 4)),
            a % 4
        ));
        std::fs::create_dir_all(&pasta).unwrap();
        for f in 1..=10 {
            let mut bytes = vec![0u8; 3000];
            bytes[..8].copy_from_slice(&(n as u64).to_le_bytes());
            std::fs::write(pasta.join(format!("{f:02} Faixa {f}.opus")), bytes).unwrap();
            n += 1;
            if n >= faixas {
                break 'fim;
            }
        }
    }
    std::fs::write(&marca, b"").unwrap();
}

/// Mede o pior tempo de `com_banco` (o que a tela, a esteira e o celular fazem) enquanto `f` roda.
fn pior_espera_do_banco<T>(m: &Motor, f: impl FnOnce() -> T) -> (T, Duration) {
    let parar = Arc::new(AtomicBool::new(false));
    let pior = Arc::new(AtomicU64::new(0));
    let (m2, p2, w2) = (m.clone(), parar.clone(), pior.clone());
    let sonda = std::thread::spawn(move || {
        while !p2.load(Ordering::Relaxed) {
            let t = Instant::now();
            let _ = m2.com_banco(|b| b.contagens());
            w2.fetch_max(t.elapsed().as_micros() as u64, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let r = f();
    parar.store(true, Ordering::Relaxed);
    sonda.join().unwrap();
    (r, Duration::from_micros(pior.load(Ordering::Relaxed)))
}

fn s(d: Duration) -> String {
    format!("{:.2} s", d.as_secs_f64())
}

#[test]
#[ignore = "estresse: pesado, rode à parte em release"]
fn biblioteca_grande() {
    let n = faixas_alvo();
    let dir = base("biblioteca");
    let colecao = dir.join("colecao");
    let prontos = dir.join("prontos");
    let total = gerar_colecao(&colecao, n);
    gerar_prontos(&prontos, n);

    let dados = dir.join("dados");
    let _ = std::fs::remove_dir_all(&dados);
    let m = Motor::abrir(Locais::em(&dados)).unwrap();
    m.mudar_config(|c| {
        c.biblioteca.pastas = vec![colecao.clone()];
        c.esteira.prontos = prontos.clone();
        c.rede.sossego_s = 0;
    })
    .unwrap();

    // 1. primeira varredura (tudo novo) e a de abrir o app (nada mudou)
    let t = Instant::now();
    let (r, pior) = pior_espera_do_banco(&m, || m.indexar().unwrap());
    let fria = t.elapsed();
    assert_eq!(r[0].1.encontrados, total);
    assert_eq!(r[0].1.erros_leitura, 0, "faixas com erro de leitura");
    eprintln!(
        "varredura inicial: {total} faixas em {} · pior espera do banco {}",
        s(fria),
        s(pior)
    );
    assert!(
        pior < Duration::from_secs(1),
        "a tela esperou o banco {} na varredura inicial",
        s(pior)
    );

    let t = Instant::now();
    let (r, pior) = pior_espera_do_banco(&m, || m.indexar().unwrap());
    let morna = t.elapsed();
    assert_eq!(r[0].1.novos + r[0].1.alterados + r[0].1.removidos, 0);
    eprintln!(
        "varredura sem mudanças: {} · pior espera do banco {}",
        s(morna),
        s(pior)
    );
    assert!(pior < Duration::from_secs(1));

    // 2. a coleção montada para as telas e a busca
    let t = Instant::now();
    let col = m.colecao().unwrap();
    eprintln!(
        "coleção montada: {} faixas, {} álbuns, {} artistas em {}",
        col.faixas.len(),
        col.albuns.len(),
        col.artistas(core_library::colecao::TipoArtista::Album).len(),
        s(t.elapsed())
    );
    assert_eq!(col.faixas.len(), total);
    for q in ["Faixa 7", "ção", "アーティスト", "Группа 12", "zzzz-nada"] {
        let t = Instant::now();
        let achados = m.buscar(q, 50).unwrap();
        eprintln!(
            "busca {q:?}: {} em {:.1} ms",
            achados.len(),
            t.elapsed().as_secs_f64() * 1000.0
        );
        assert!(t.elapsed() < Duration::from_secs(1), "busca {q:?} lenta");
    }

    // 3. o observador: um álbum novo entra sozinho, sem rever a coleção inteira
    let obs = m.observar().unwrap();
    let rx = m.assinar();
    let novo = colecao.join("Novo Artista").join("(2026) Novo Álbum");
    std::fs::create_dir_all(&novo).unwrap();
    let silencio = vec![0i32; 2 * 441];
    for f in 1..=3 {
        let tags = vec![
            ("ARTIST".to_owned(), "Novo Artista".to_owned()),
            ("ALBUM".to_owned(), "Novo Álbum".to_owned()),
            ("TITLE".to_owned(), format!("Nova {f}")),
        ];
        let mut w =
            core_pipeline::flac::EscritorFlac::novo(&novo.join(format!("0{f}.flac")), 44_100, 2, 16, &tags, &[])
                .unwrap();
        w.escrever(&silencio).unwrap();
        w.terminar().unwrap();
    }
    let t = Instant::now();
    let mut rx = rx;
    loop {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "o observador não viu o álbum novo"
        );
        if m.contagens().unwrap().faixas as usize == total + 3 {
            break;
        }
        while rx.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!("álbum novo visto pelo observador em {}", s(t.elapsed()));
    drop(obs);
    std::fs::remove_dir_all(colecao.join("Novo Artista")).unwrap();
    m.indexar().unwrap();

    // 4. o manifesto de um celular que recebe tudo (hash de cada pronto na primeira vez, depois do cache)
    m.com_banco(|b| b.aparelho_parear("estresse", "Celular", "celular", "permitido", "receber"))
        .unwrap();
    let a: sync::aparelhos::Aparelho = m.com_banco(|b| b.aparelho("estresse")).unwrap().unwrap().into();
    let t = Instant::now();
    let (man, pior) = pior_espera_do_banco(&m, || m.manifesto_para(&a).unwrap());
    let arquivos: usize = man.albuns.iter().map(|x| x.arquivos.len()).sum();
    eprintln!(
        "manifesto (frio): {arquivos} arquivos em {} · pior espera do banco {}",
        s(t.elapsed()),
        s(pior)
    );
    assert!(arquivos >= total, "manifesto incompleto: {arquivos}");
    let t = Instant::now();
    let _ = m.manifesto_para(&a).unwrap();
    let quente = t.elapsed();
    eprintln!("manifesto (cache): {}", s(quente));
    let t = Instant::now();
    m.sincronia_avaliar();
    eprintln!("sincronia_avaliar: {}", s(t.elapsed()));
    let t = Instant::now();
    let json = serde_json::to_vec(&man).unwrap();
    eprintln!(
        "manifesto em JSON: {:.1} MB ({})",
        json.len() as f64 / 1e6,
        s(t.elapsed())
    );

    drop(m);
    let _ = std::fs::remove_dir_all(&dados);
}
