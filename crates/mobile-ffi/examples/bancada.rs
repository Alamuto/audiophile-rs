//! Os dados da bancada do celular (docs/BANCADA-CELULAR.md): um PC inventado com o motor de verdade e um celular já
//! pareado com ele, os dois em pastas à parte e só no loopback. Nada aqui vem de uma coleção real.
//!
//!   bancada dados PASTA FAIXAS     cria PASTA/pc (coleção, banco), PASTA/musica e PASTA/files (o celular)
//!   bancada pc PASTA [convite]     liga o PC de PASTA e fica de pé até o fim da entrada; diz `PRONTO porta link`

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use audiophile_nucleo::biblioteca::{FaseVarredura, OuvinteVarredura, abrir_biblioteca};
use audiophile_nucleo::{RedeAparelho, parear_aparelho};
use engine::{Locais, Motor};

/// Os nomes que costumam quebrar uma tela: compridos, sem espaço, de outras escritas, com sinais, quase vazios.
const NOMES: &[&str] = &[
    "Lontra Azul",
    "Ágata Ñandú e os Çabiás",
    "Quando o Guarda-chuva Esqueceu de Fechar e Choveu Dentro da Sala Inteira até Quinta-feira",
    "Paralelepipedonanicomicroscopicossilicovulcanico",
    "青いカワウソと雲を数える会",
    "قطة زرقاء تعد النجوم",
    "חתול כחול סופר עננים",
    "🦦🎧 Emoji 🎶🔥",
    "X",
    "…",
    "Синяя выдра считает облака",
    "파란 수달 밴드",
    "นากสีฟ้านับเมฆ",
    "Sinal & Ruído / Lado \"B\" <3 100%",
    "e\u{301}cole de\u{301}compose\u{301}e",
    "Zé",
];

fn nome(i: usize) -> String {
    let n = NOMES[i % NOMES.len()];
    if i < NOMES.len() {
        n.to_owned()
    } else {
        format!("{n} {}", i / NOMES.len() + 1)
    }
}

/// Um nome que cabe num arquivo.
fn de_arquivo(n: &str) -> String {
    let s: String = n
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .take(60)
        .collect();
    let s = s.trim_matches(['.', ' ', '…']).to_owned();
    if s.is_empty() { "sem nome".into() } else { s }
}

/// Um tom baixinho, diferente em cada faixa: comprime bem, e o som que sai dá para conferir.
fn flac(p: &Path, tags: &[(&str, String)], segundos: usize, tom: usize) {
    const TAXA: usize = 8_000;
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let t: Vec<_> = tags.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect();
    let mut w = core_pipeline::flac::EscritorFlac::novo(p, TAXA as u32, 1, 16, &t, &[]).unwrap();
    let meia = 8 + tom % 24;
    let onda: Vec<i32> = (0..segundos * TAXA)
        .map(|i| if i / meia % 2 == 0 { 600 } else { -600 })
        .collect();
    w.escrever(&onda).unwrap();
    w.terminar().unwrap();
}

fn capa(p: &Path, i: usize) {
    let (r, g, b) = ((i * 67 % 256) as u8, (i * 131 % 256) as u8, (i * 29 % 256) as u8);
    image::RgbImage::from_fn(300, 300, |x, y| {
        let k = u32::midpoint(x, y) as u8 / 4;
        image::Rgb([r.wrapping_add(k), g.saturating_sub(k), b ^ (k / 2)])
    })
    .save(p)
    .unwrap();
}

struct Mudo;
impl OuvinteVarredura for Mudo {
    fn andamento(&self, _: FaseVarredura, _: u32, _: u32) {}
}

fn motor(dir: &Path) -> Motor {
    std::fs::create_dir_all(dir.join("pc/prontos")).unwrap();
    let m = Motor::abrir(Locais::em(&dir.join("pc/dados"))).unwrap();
    m.mudar_config(|c| {
        c.rede.ligada = true;
        c.esteira.colecao = dir.join("pc/col");
        c.esteira.prontos = dir.join("pc/prontos");
        c.biblioteca.pastas = vec![dir.join("pc/col")];
    })
    .unwrap();
    m
}

fn dados(dir: &Path, n: usize) {
    let _ = std::fs::remove_dir_all(dir);
    let col = dir.join("pc/col");
    // o banco do celular guarda os caminhos: para o emulador, os do Android
    let musica = std::env::var_os("BANCADA_MUSICA").map_or_else(|| dir.join("musica"), PathBuf::from);
    std::fs::create_dir_all(&musica).unwrap();
    // 10 faixas por disco, 3 discos por artista; o primeiro disco tem 60 faixas, o último só uma
    let mut k = 0;
    let mut disco = 0;
    while k < n {
        let artista = nome(disco / 3);
        let album = if disco % 7 == 3 {
            artista.clone()
        } else {
            nome(disco * 5 + 2)
        };
        let pasta = format!("{}/{:03} {}", de_arquivo(&artista), disco, de_arquivo(&album));
        let quantas = if disco == 0 { 60 } else { 10 }.min(n - k);
        for f in 0..quantas {
            let titulo = nome(k * 3 + disco);
            let mut tags = vec![
                (
                    "ARTIST",
                    if k.is_multiple_of(9) {
                        format!("{artista}; {}", nome(k / 9 + 1))
                    } else {
                        artista.clone()
                    },
                ),
                ("ALBUMARTIST", artista.clone()),
                ("ALBUM", album.clone()),
                ("TITLE", titulo.clone()),
                ("TRACKNUMBER", (f + 1).to_string()),
                ("GENRE", nome(disco % 11)),
            ];
            if !disco.is_multiple_of(5) {
                tags.push(("DATE", (1950 + disco % 77).to_string()));
            }
            if k.is_multiple_of(4) {
                let linhas: Vec<_> = (0..30)
                    .map(|l| format!("[{:02}:{:02}.00]{}", l * 4 / 60, l * 4 % 60, nome(l + k)))
                    .collect();
                tags.push(("LYRICS", linhas.join("\n")));
            }
            let segundos = if n > 2_000 { 1 } else { 20 + k * 37 % 200 };
            let arq = format!("{:02} {}.flac", f + 1, de_arquivo(&titulo));
            let no_pc = col.join(&pasta).join(&arq);
            flac(&no_pc, &tags, segundos, k);
            // um terço também está no celular; e há o que é só dele
            if k.is_multiple_of(3) {
                let aqui = musica.join(&pasta).join(&arq);
                std::fs::create_dir_all(aqui.parent().unwrap()).unwrap();
                std::fs::copy(&no_pc, &aqui).unwrap();
            }
            k += 1;
        }
        if disco % 4 != 1 {
            capa(&col.join(&pasta).join("cover.jpg"), disco);
            if musica.join(&pasta).is_dir() {
                std::fs::copy(
                    col.join(&pasta).join("cover.jpg"),
                    musica.join(&pasta).join("cover.jpg"),
                )
                .unwrap();
            }
        }
        disco += 1;
    }
    for i in 0..if n == 0 { 0 } else { 12 } {
        let tags = [
            ("ARTIST", nome(i)),
            ("ALBUM", "Só no celular".to_owned()),
            ("TITLE", nome(i + 3)),
        ];
        flac(&musica.join(format!("soltas/{i:02}.flac")), &tags, 15 + i, i);
    }

    // um arquivo gravado sem etiqueta nenhuma
    for i in 0..if n == 0 { 0 } else { 3 } {
        flac(&musica.join(format!("soltas/gravacao-{i}.flac")), &[], 9, i);
    }

    let m = motor(dir);
    m.indexar().unwrap();
    assert!(m.remoto_ligar_com(sync::ponto::Rede::Loopback).unwrap());
    let r = m.remoto().unwrap();
    let ends = r.servidor().endereco().ip_addrs().map(ToString::to_string).collect();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let files = dir.join("files");
    let p = rt
        .block_on(parear_aparelho(
            files.join("aparelho").to_string_lossy().into_owned(),
            RedeAparelho::Loopback,
            r.servidor().convite().link(),
            "Celular da bancada".into(),
            "celular".into(),
            ends,
            0,
        ))
        .unwrap();
    assert!(r.servidor().permitir(&p.aparelho.id()));
    let bib = abrir_biblioteca(files.to_string_lossy().into_owned()).unwrap();
    bib.varrer(vec![musica.to_string_lossy().into_owned()], false, Arc::new(Mudo))
        .unwrap();
    let l = rt.block_on(bib.clone().atualizar_do_pc(p.aparelho.clone(), 0)).unwrap();
    let c = bib.colecao().unwrap();
    let caminhos: Vec<String> = c.faixas.iter().map(|f| f.caminho.clone()).collect();
    for (i, cam) in caminhos.iter().enumerate().take(150) {
        for _ in 0..1 + i % 3 {
            bib.tocou(cam.clone(), 60_000).unwrap();
        }
    }
    if n > 0 {
        bib.amar(caminhos.iter().step_by(7).take(90).cloned().collect(), true)
            .unwrap();
        for i in 0..14 {
            bib.criar_playlist(
                nome(i),
                caminhos
                    .iter()
                    .skip(i * 5)
                    .step_by(3)
                    .take(i * i * 2)
                    .cloned()
                    .collect(),
            )
            .unwrap();
        }
    }
    println!(
        "{} faixas, {} álbuns, {} artistas; do PC {}",
        c.faixas.len(),
        c.albuns.len(),
        c.artistas.len(),
        l.total
    );
    m.remoto_desligar();
}

fn pc(dir: &Path) {
    let m = motor(dir);
    assert!(m.remoto_ligar_com(sync::ponto::Rede::Loopback).unwrap());
    let r = m.remoto().unwrap();
    let porta = r
        .servidor()
        .endereco()
        .ip_addrs()
        .next()
        .map_or(0, std::net::SocketAddr::port);
    println!("PRONTO {porta} {}", r.servidor().convite().link());
    std::io::stdout().flush().unwrap();
    for l in std::io::stdin().lock().lines() {
        match l.unwrap_or_default().as_str() {
            "desliga" => m.remoto_desligar(),
            // aceita quem pediu para parear
            "permite" => {
                if let Some(r) = m.remoto() {
                    for a in r.servidor().aparelhos() {
                        r.servidor().permitir(&a.id);
                    }
                }
            }
            "liga" => drop(m.remoto_ligar_com(sync::ponto::Rede::Loopback)),
            "fim" => break,
            _ => {}
        }
        println!("feito");
        let _ = std::io::stdout().flush();
    }
    m.remoto_desligar();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["dados", p, n] => dados(Path::new(p), n.parse().expect("quantas faixas")),
        ["pc", p] => pc(Path::new(p)),
        _ => {
            eprintln!("bancada dados PASTA FAIXAS | bancada pc PASTA");
            std::process::exit(2);
        }
    }
}
