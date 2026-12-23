use std::io::{BufRead, BufReader};
use std::net::TcpListener;

use super::*;

/// Um site de mentira: caminho → (tipo, corpo). `->` no tipo é um desvio. Vive até o fim do processo.
pub fn servir(paginas: Vec<(&'static str, &'static str, Vec<u8>)>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    // faz as vezes de um site da internet: a recusa da rede local não vale para ele
    let porta = l.local_addr().unwrap().port();
    rede_publica::testes::LIBERADOS.lock().unwrap().insert(porta);
    let base = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut linha = String::new();
            let _ = r.read_line(&mut linha);
            let caminho = linha.split(' ').nth(1).unwrap_or("").to_owned();
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let (cabeca, corpo) = match paginas.iter().find(|p| p.0 == caminho) {
                Some((_, "->", c)) => (
                    format!("302 Found\r\nLocation: {}", String::from_utf8_lossy(c)),
                    &[][..],
                ),
                Some((_, t, c)) => (format!("200 OK\r\nContent-Type: {t}"), &c[..]),
                None => ("404 Not Found".to_owned(), &[][..]),
            };
            let n = corpo.len();
            let _ = write!(
                s,
                "HTTP/1.1 {cabeca}\r\nConnection: close\r\nContent-Length: {n}\r\n\r\n"
            );
            let _ = s.write_all(corpo);
        }
    });
    base
}

fn casa(nome: &str) -> (PathBuf, Plugins, PathBuf) {
    let d = std::env::temp_dir().join(format!("site-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let rec = d.join("rec");
    std::fs::create_dir_all(&rec).unwrap();
    let p = Plugins::em(&d);
    (d, p, rec)
}

fn nomes(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != ".plugins")
        .collect();
    v.sort();
    v
}

fn baixa(p: &Plugins, rec: &Path, link: &str, nome: &str, faixa: bool) -> Result<PathBuf, ErroRodar> {
    p.baixar_do_site(link, rec, nome, faixa, &AtomicBool::new(false), |_| {})
}

#[test]
fn a_pagina_oferece_e_vem_uma_versao_de_cada_musica() {
    let html = r#"<html><head><title>Banda &amp; Cia - Disco</title></head><body>
        <a class="x" href="/f/01%20Sol.mp3">mp3</a> <a href='/f/01%20Sol.flac'>flac</a>
        <a href=/f/02%20Lua.mp3>lua</a> <a href="/sobre">sobre</a> <a href="/f/arq.ogg">página</a>
        <audio src="/previa.mp3"></audio></body></html>"#;
    let base = servir(vec![
        ("/disco", "text/html", html.into()),
        ("/f/01%20Sol.flac", "audio/flac", b"sol".to_vec()),
        ("/f/02%20Lua.mp3", "audio/mpeg", b"lua".to_vec()),
        ("/f/arq.ogg", "text/html", b"<p>sobre o arquivo</p>".to_vec()),
    ]);
    let (d, p, rec) = casa("pagina");
    let r = baixa(&p, &rec, &format!("{base}/disco"), "", false).unwrap();
    assert_eq!(r.file_name().unwrap(), "Banda & Cia - Disco");
    assert_eq!(nomes(&r), ["01 Sol.flac", "02 Lua.mp3"]);
    // só uma delas
    let r = baixa(&p, &rec, &format!("{base}/disco"), "Banda Lua", true).unwrap();
    assert_eq!(nomes(&r), ["02 Lua.mp3"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn arquivo_direto_e_pacote_so_com_o_que_e_do_disco() {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for n in ["d/01.flac", "d/cover.jpg", "d/instalar.exe", "../fora.flac"] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"x").unwrap();
    }
    let base = servir(vec![
        ("/baixar?id=1", "audio/flac", b"sol".to_vec()),
        ("/disco.zip", "application/zip", z.finish().unwrap().into_inner()),
    ]);
    let (d, p, rec) = casa("zip");
    let r = baixa(&p, &rec, &format!("{base}/baixar?id=1"), "Banda Sol", true).unwrap();
    assert_eq!(nomes(&r), ["baixar.flac"]);
    let r = baixa(&p, &rec, &format!("{base}/disco.zip"), "", false).unwrap();
    assert_eq!(nomes(&r), ["d"]);
    assert_eq!(nomes(&r.join("d")), ["01.flac", "cover.jpg"]);
    assert!(!rec.join("fora.flac").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn as_regras_valem_para_o_link_e_para_onde_ele_leva() {
    let destino = servir(vec![("/a.flac", "audio/flac", b"x".to_vec())]).replace("127.0.0.1", "localhost");
    let base = servir(vec![
        ("/r", "->", format!("{destino}/a.flac").into_bytes()),
        ("/so-ouvir", "text/html", b"<audio src='/a.mp3'></audio>".to_vec()),
    ]);
    let (d, p, rec) = casa("regras");
    crate::plugins::regras::recusar_loja_de_teste(&p);
    let de = |l: &str| baixa(&p, &rec, l, "", false);
    assert!(matches!(
        de("https://ouvir.loja.example/album/1"),
        Err(ErroRodar::Recusado(_))
    ));
    assert!(matches!(de(&format!("{base}/so-ouvir")), Err(ErroRodar::Falhou(_))));
    // a pessoa recusa o lugar para onde o link desvia
    std::fs::create_dir_all(p.arquivo_de_regras().parent().unwrap()).unwrap();
    std::fs::write(
        p.arquivo_de_regras(),
        "[[regra]]\nnome='casa'\nsites=['localhost']\nefeito='recusar'\n",
    )
    .unwrap();
    assert!(matches!(de(&format!("{base}/r")), Err(ErroRodar::Recusado(_))));
    assert!(nomes(&rec).is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn o_acervo_so_entrega_o_que_nao_e_restrito() {
    let u = Url::parse("https://archive.org/details/item1?x=1").unwrap();
    assert_eq!(item_do_archive(&u).as_deref(), Some("item1"));
    assert!(item_do_archive(&Url::parse("https://outro.org/details/item1").unwrap()).is_none());
    let mut v = serde_json::json!({
        "metadata": {"title": "Disco", "creator": ["Banda"]},
        "files": [
            {"name": "CD 1/01 Sol.flac"}, {"name": "CD 1/01 Sol.mp3"},
            {"name": "02.flac", "private": "true"}, {"name": "x.xml"}
        ]
    });
    let p = do_archive("item1", &v);
    assert_eq!(p.titulo, "Banda - Disco");
    let e = escolher(p.ofertas);
    assert_eq!(e.len(), 1);
    assert_eq!(
        e[0].url.as_str(),
        "https://archive.org/download/item1/CD%201/01%20Sol.flac"
    );
    v["metadata"]["access-restricted-item"] = "true".into();
    assert!(do_archive("item1", &v).ofertas.is_empty());
}

/// Um aparelho da casa: conta quantas vezes bateram nele.
fn da_casa() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let n = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let conta = n.clone();
    std::thread::spawn(move || {
        for _ in l.incoming().flatten() {
            conta.fetch_add(1, Ordering::SeqCst);
        }
    });
    (base, n)
}

#[test]
fn nem_a_pagina_nem_um_desvio_levam_a_rede_local() {
    let (casa_ip, bateram) = da_casa();
    let casa_nome = casa_ip.replace("127.0.0.1", "localhost");
    let html = format!("<a href='{casa_ip}/a.flac'>a</a> <a href='{casa_nome}/b.flac'>b</a> <a href='/bom.flac'>c</a>");
    let base = servir(vec![
        ("/disco", "text/html", html.into_bytes()),
        ("/bom.flac", "audio/flac", b"bom".to_vec()),
        ("/d1", "->", format!("{casa_ip}/apagar").into_bytes()),
        ("/d2", "->", b"/d1".to_vec()),
        ("/roda", "->", b"/roda".to_vec()),
        ("/certo", "->", b"bom.flac".to_vec()),
    ]);
    let (d, p, rec) = casa("rede-local");
    let de = |l: &str| baixa(&p, &rec, l, "", false);
    // a página ainda serve pelo que tem na internet
    assert_eq!(nomes(&de(&format!("{base}/disco")).unwrap()), ["bom.flac"]);
    assert_eq!(nomes(&de(&format!("{base}/certo")).unwrap()), ["bom.flac"]);
    for l in [
        format!("{base}/d1"),
        format!("{base}/d2"),
        format!("{casa_ip}/a.flac"),
        format!("{casa_nome}/a.flac"),
    ] {
        assert!(matches!(de(&l), Err(ErroRodar::Recusado(_))), "{l}");
    }
    assert!(matches!(de(&format!("{base}/roda")), Err(ErroRodar::Falhou(_))));
    assert_eq!(bateram.load(Ordering::SeqCst), 0, "nenhum pedido chegou ao aparelho");
    let _ = std::fs::remove_dir_all(&d);
}
