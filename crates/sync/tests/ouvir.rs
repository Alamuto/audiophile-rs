//! O streaming de ponta a ponta (R11): permissão, medição, página do catálogo, faixa que ainda está sendo
//! convertida, o proxy local do celular (intervalos, senha, retomada) e redes ruins simuladas.

#[path = "cabo/mod.rs"]
mod cabo;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cabo::Cabo;
use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::celular::Celular;
use sync::ponto::Rede;
use sync::protocolo::{ErroRemoto, Operacao, Qualidade, codigos};
use sync::proxy::Proxy;
use sync::servidor::{ConfigServidor, Crescendo, FLUXOS_POR_APARELHO, Fonte, Hub, PedidoColecao, Servidor};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Default)]
struct PcMusica {
    dir: PathBuf,
    /// Conversões em andamento: id → o arquivo que cresce.
    crescendo: Mutex<Option<Arc<Crescendo>>>,
    rev: Mutex<String>,
    tocando: AtomicUsize,
}

impl Hub for PcMusica {
    fn atender(&self, _a: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        if matches!(op, Operacao::Catalogo { .. }) {
            return Err(ErroRemoto::novo(
                codigos::INDISPONIVEL,
                "o PC não achou a pasta de prontos",
            ));
        }
        Ok(json!({"feito": op.nome()}))
    }

    fn ouvir(&self, _a: &Aparelho, faixa: &str, q: Qualidade) -> Result<Fonte, ErroRemoto> {
        let nada = || ErroRemoto::novo(codigos::NAO_ACHADO, "faixa");
        let crescendo = (faixa == "cresce").then(|| self.crescendo.lock().unwrap().clone().unwrap());
        let f = std::fs::File::open(self.dir.join(format!("{faixa}.bin"))).map_err(|_| nada())?;
        Ok(Fonte {
            tamanho: crescendo.is_none().then(|| f.metadata().unwrap().len()),
            arquivo: Arc::new(f),
            crescendo,
            tipo: "audio/ogg".into(),
            qualidade: q,
            rev: self.rev.lock().unwrap().clone(),
            duracao_ms: 1000,
        })
    }

    fn colecao(&self, _a: &Aparelho, p: &PedidoColecao) -> Result<(Value, Vec<u8>), ErroRemoto> {
        Ok((json!({"versao": p.versao + 1, "app": p.app}), vec![7; 1000]))
    }

    fn ouvindo(&self, _a: &Aparelho, faixa: Option<(&str, Qualidade)>) {
        if faixa.is_some() {
            self.tocando.fetch_add(1, Ordering::SeqCst);
        }
    }
}

struct Cena {
    dir: PathBuf,
    hub: Arc<PcMusica>,
    pc: Servidor,
    cel: Arc<Celular>,
}

fn som(n: usize) -> Vec<u8> {
    let mut x = 0x1234_5678_9abc_def1u64;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

/// PC e celular pareados; com `cabo`, o único caminho entre eles é ele.
async fn cena(nome: &str, com_cabo: bool) -> (Cena, Option<Cabo>) {
    let dir = std::env::temp_dir().join(format!("ouvir-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let hub = Arc::new(PcMusica {
        dir: dir.clone(),
        ..Default::default()
    });
    let pc = Servidor::iniciar(
        ConfigServidor {
            chave: dir.join("pc.chave"),
            pareamento: dir.join("pareamento.json"),
            banco: dir.join("biblioteca.db"),
            nome: "PC".into(),
            rede: Rede::Fixo("127.0.0.1:0".parse().unwrap()),
        },
        hub.clone(),
    )
    .await
    .unwrap();
    let direto = *pc.endereco().ip_addrs().find(|a| a.ip().is_loopback()).unwrap();
    let (cabo, rede, onde) = if com_cabo {
        let c = Cabo::ligar(direto).await;
        let a = c.addr;
        (Some(c), Rede::Fixo("[::1]:0".parse().unwrap()), a)
    } else {
        (None, Rede::Loopback, direto)
    };
    let (cel, _) = Celular::parear(
        &dir.join("cel"),
        rede,
        &pc.convite().link(),
        "Pixel",
        "celular",
        vec![onde],
    )
    .await
    .unwrap();
    assert!(pc.permitir(&cel.cliente().id()));
    let c = Cena {
        dir,
        hub,
        pc,
        cel: Arc::new(cel),
    };
    (c, cabo)
}

impl Cena {
    fn faixa(&self, id: &str, n: usize) -> Vec<u8> {
        let b = som(n);
        std::fs::write(self.dir.join(format!("{id}.bin")), &b).unwrap();
        b
    }

    async fn fim(self) {
        self.cel.encerrar().await;
        self.pc.fechar().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Http {
    codigo: u16,
    cab: String,
    corpo: Vec<u8>,
    primeiro: Duration,
    /// Terminou como o cabeçalho prometia (tamanho certo ou o pedaço final).
    inteiro: bool,
}

/// Um cliente HTTP mínimo. `ler_ate`: fecha depois destes bytes do corpo.
async fn http(url: &str, metodo: &str, range: Option<&str>) -> Http {
    let resto = url.strip_prefix("http://").unwrap();
    let (host, caminho) = resto.split_once('/').unwrap();
    let t0 = Instant::now();
    let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
    let r = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
    s.write_all(format!("{metodo} /{caminho} HTTP/1.1\r\nHost: {host}\r\n{r}\r\n").as_bytes())
        .await
        .unwrap();
    let mut b = Vec::new();
    let mut buf = vec![0u8; 65536];
    let mut primeiro = Duration::ZERO;
    let mut fim_cab = None;
    loop {
        let n = s.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        b.extend_from_slice(&buf[..n]);
        if fim_cab.is_none() {
            fim_cab = b.windows(4).position(|w| w == b"\r\n\r\n");
        }
        if primeiro.is_zero() && fim_cab.is_some_and(|i| b.len() > i + 4) {
            primeiro = t0.elapsed();
        }
    }
    let i = fim_cab.expect("sem cabeçalho");
    let cab = String::from_utf8(b[..i].to_vec()).unwrap();
    let mut corpo = b[i + 4..].to_vec();
    let mut inteiro = true;
    if cab.contains("chunked") {
        let (mut fora, mut p) = (Vec::new(), &corpo[..]);
        inteiro = false;
        while let Some(j) = p.windows(2).position(|w| w == b"\r\n") {
            let n = usize::from_str_radix(std::str::from_utf8(&p[..j]).unwrap(), 16).unwrap();
            if n == 0 {
                inteiro = true;
                break;
            }
            fora.extend_from_slice(&p[j + 2..(j + 2 + n).min(p.len())]);
            p = p.get(j + 4 + n..).unwrap_or(&[]);
        }
        corpo = fora;
    } else if let Some(l) = cab.lines().find_map(|l| l.strip_prefix("Content-Length: ")) {
        inteiro = metodo == "HEAD" || l.parse::<usize>().unwrap() == corpo.len();
    }
    Http {
        codigo: cab.split(' ').nth(1).unwrap().parse().unwrap(),
        cab,
        corpo,
        primeiro,
        inteiro,
    }
}

#[tokio::test]
async fn permissao_medir_diagnostico_e_catalogo() {
    let (c, _) = cena("base", false).await;
    let ap = c.cel.cliente();
    assert!(ap.medir(1 << 20).await.unwrap() > 0);
    let d = ap.chamar(Operacao::Diagnostico).await.unwrap();
    assert_eq!(d["caminho"], "direto", "{d}");
    assert!(d["rede"].is_object() && d["atraso_ms"].is_number());
    let op = Operacao::Colecao {
        era: String::new(),
        versao: 4,
        depois: String::new(),
        app: "2.0.0".into(),
    };
    let (v, corpo) = ap.baixar_corpo(op, 1 << 20).await.unwrap();
    assert_eq!((v["versao"].as_i64(), corpo), (Some(5), vec![7; 1000]));
    let capa = Operacao::Capa {
        hash: "x".into(),
        lado: 600,
    };
    assert_eq!(
        ap.baixar_corpo(capa, 1 << 20).await.unwrap_err().codigo,
        codigos::NAO_ACHADO
    );
    // sem a permissão "ouvir", nada de streaming; o diagnóstico e a sincronização continuam
    let ouvir = || Operacao::Ouvir {
        faixa: "a".into(),
        qualidade: Qualidade::Original,
        desde: 0,
        rev: String::new(),
    };
    c.faixa("a", 1000);
    assert!(ap.abrir_fluxo(ouvir()).await.is_ok());
    c.pc.mudar_permissoes(&ap.id(), &[core_model::Permission::Receive]);
    assert_eq!(ap.abrir_fluxo(ouvir()).await.unwrap_err().codigo, codigos::PROIBIDO);
    assert_eq!(ap.medir(1000).await.unwrap_err().codigo, codigos::PROIBIDO);
    assert!(ap.chamar(Operacao::Diagnostico).await.is_ok());
    c.fim().await;
}

#[tokio::test]
async fn proxy_serve_intervalos_e_recusa_quem_nao_sabe_a_senha() {
    let (c, _) = cena("proxy", false).await;
    let b = c.faixa("abc", 700_000);
    let p = Proxy::iniciar(c.cel.clone()).await.unwrap();
    let url = format!("{}/abc?q=original", p.base());
    let r = http(&url, "GET", None).await;
    assert_eq!((r.codigo, r.inteiro), (200, true), "{}", r.cab);
    assert!(r.corpo == b && r.cab.contains("Accept-Ranges: bytes"));
    let r = http(&url, "GET", Some("bytes=699000-")).await;
    assert_eq!(r.codigo, 206);
    assert!(r.cab.contains("Content-Range: bytes 699000-699999/700000"), "{}", r.cab);
    assert_eq!(r.corpo, b[699_000..]);
    let r = http(&url, "GET", Some("bytes=10-19")).await;
    assert_eq!(r.corpo, b[10..20]);
    let r = http(&url, "HEAD", None).await;
    assert_eq!((r.codigo, r.corpo.len()), (200, 0));
    assert_eq!(http(&url, "GET", Some("bytes=700000-")).await.codigo, 416);
    assert_eq!(http(&format!("{}/nada", p.base()), "GET", None).await.codigo, 404);
    let sem = url.replace(p.base().rsplit('/').next().unwrap(), "0123456789abcdef0123456789abcdef");
    assert_eq!(http(&sem, "GET", None).await.codigo, 403);
    assert!(c.hub.tocando.load(Ordering::SeqCst) >= 3);
    drop(p);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let host = url.strip_prefix("http://").unwrap().split('/').next().unwrap();
    assert!(
        tokio::net::TcpStream::connect(host).await.is_err(),
        "o proxy fecha com o dono"
    );
    c.fim().await;
}

/// A conversão anda enquanto o celular ouve: tudo chega, sem tamanho no começo e com o fim certo.
#[tokio::test]
async fn faixa_sendo_convertida_chega_inteira() {
    let (c, _) = cena("cresce", false).await;
    let b = som(400_000);
    let cr = Arc::new(Crescendo::default());
    *c.hub.crescendo.lock().unwrap() = Some(cr.clone());
    let caminho = c.dir.join("cresce.bin");
    std::fs::write(&caminho, &b[..20_000]).unwrap();
    cr.avancou(20_000);
    let p = Proxy::iniciar(c.cel.clone()).await.unwrap();
    let url = format!("{}/cresce", p.base());
    let (b2, cr2) = (b.clone(), cr.clone());
    let converte = tokio::spawn(async move {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(caminho).unwrap();
        for i in (20_000..b2.len()).step_by(38_000) {
            tokio::time::sleep(Duration::from_millis(60)).await;
            let j = (i + 38_000).min(b2.len());
            f.write_all(&b2[i..j]).unwrap();
            cr2.avancou(j as u64);
        }
        cr2.terminou(Ok(b2.len() as u64));
    });
    let r = http(&url, "GET", None).await;
    assert!(r.cab.contains("chunked"), "{}", r.cab);
    assert!(
        r.primeiro < Duration::from_millis(400),
        "não esperou a conversão toda: {:?}",
        r.primeiro
    );
    assert!(r.inteiro && r.corpo == b);
    converte.await.unwrap();
    // pronta: já com o tamanho
    assert!(http(&url, "GET", None).await.cab.contains("Content-Length: 400000"));
    // conversão que falha no meio não passa por fim da música
    let cr = Arc::new(Crescendo::default());
    cr.avancou(400_000);
    *c.hub.crescendo.lock().unwrap() = Some(cr.clone());
    drop(p);
    let p = Proxy::iniciar_com(c.cel.clone(), Duration::from_millis(500))
        .await
        .unwrap();
    let falha = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cr.terminou(Err("disco".into()));
    };
    let url = format!("{}/cresce", p.base());
    let (r, ()) = tokio::join!(http(&url, "GET", None), falha);
    assert!(!r.inteiro);
    c.fim().await;
}

/// O 4G some no meio da música e volta: o player recebe todos os bytes, sem erro.
#[tokio::test]
async fn queda_no_meio_continua_do_byte() {
    let (c, cabo) = cena("queda", true).await;
    let cabo = cabo.unwrap();
    let b = c.faixa("abc", 1_500_000);
    let p = Proxy::iniciar(c.cel.clone()).await.unwrap();
    cabo.banda.store(400_000, Ordering::Relaxed);
    let url = format!("{}/abc?q=original", p.base());
    let corta = async {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        cabo.cortar(true);
        tokio::time::sleep(Duration::from_secs(10)).await;
        cabo.cortar(false);
    };
    let (r, ()) = tokio::join!(http(&url, "GET", None), corta);
    assert!(r.inteiro && r.corpo == b, "{} de {}", r.corpo.len(), b.len());
    let n = p.numeros();
    assert!(n.retomadas >= 1 && n.falhas == 0, "{n:?}");
    c.fim().await;
}

/// "Não achei a pasta de prontos" é resposta do PC, não queda: a conexão, e o que corre nela, continuam.
#[tokio::test]
async fn erro_do_pc_nao_derruba_a_conexao() {
    let (c, _) = cena("erro", false).await;
    // maior que a janela do canal (16 MB): o fim só chega se a conexão continuar
    let b = c.faixa("abc", 40_000_000);
    let op = Operacao::Ouvir {
        faixa: "abc".into(),
        qualidade: Qualidade::Original,
        desde: 0,
        rev: String::new(),
    };
    let (_, mut musica) = c.cel.cliente().abrir_fluxo(op).await.unwrap();
    let e = c
        .cel
        .chamar(Operacao::Catalogo {
            versao: String::new(),
            desde: 0,
        })
        .await
        .unwrap_err();
    assert_eq!(e.codigo, codigos::INDISPONIVEL);
    let (mut n, mut buf) = (0, vec![0u8; 65536]);
    while let Some(k) = musica.read(&mut buf).await.expect("a música continua") {
        n += k;
    }
    assert_eq!(n, b.len());
    c.fim().await;
}

/// Trocou de rede: a conexão que responde fica; a que emudeceu é largada em segundos, não ao vencer por silêncio.
#[tokio::test]
async fn trocar_de_rede_larga_a_conexao_muda() {
    let (c, cabo) = cena("muda", true).await;
    let cabo = cabo.unwrap();
    c.cel.chamar(Operacao::Diagnostico).await.unwrap();
    c.cel.rede_mudou().await;
    assert_eq!(c.cel.caminho().await, "direto", "a conexão boa continua");
    cabo.cortar(true);
    let t = Instant::now();
    c.cel.rede_mudou().await;
    assert_eq!(c.cel.caminho().await, "", "a muda foi largada");
    assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
    cabo.cortar(false);
    let t = Instant::now();
    c.cel.chamar(Operacao::Diagnostico).await.unwrap();
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    c.fim().await;
}

/// Se o arquivo mudou no PC durante a queda, a retomada não emenda duas versões.
#[tokio::test]
async fn arquivo_trocado_no_meio_nao_se_mistura() {
    let (c, _) = cena("troca", false).await;
    c.faixa("abc", 1000);
    *c.hub.rev.lock().unwrap() = "2".into();
    let op = Operacao::Ouvir {
        faixa: "abc".into(),
        qualidade: Qualidade::Original,
        desde: 500,
        rev: "1".into(),
    };
    assert_eq!(
        c.cel.cliente().abrir_fluxo(op).await.unwrap_err().codigo,
        codigos::CONFLITO
    );
    c.fim().await;
}

/// 4G simulado (100 ms de ida e volta, 1% de perda, 3 Mbit/s): começa rápido e sustenta mais que o som pede.
#[tokio::test]
async fn quatro_g_simulado() {
    let (c, cabo) = cena("4g", true).await;
    let cabo = cabo.unwrap();
    let b = c.faixa("abc", 1_200_000); // 60 s em 160 kbit/s
    let p = Proxy::iniciar(c.cel.clone()).await.unwrap();
    cabo.atraso.store(50, Ordering::Relaxed);
    cabo.perda.store(10, Ordering::Relaxed);
    cabo.banda.store(3_000_000 / 8, Ordering::Relaxed);
    let t0 = Instant::now();
    let r = http(&format!("{}/abc", p.base()), "GET", None).await;
    let total = t0.elapsed();
    println!(
        "4G simulado: primeiro byte {:?}, 60 s de som em {total:?}, {:?}",
        r.primeiro,
        p.numeros()
    );
    assert!(r.corpo == b);
    assert!(r.primeiro < Duration::from_secs(1), "{:?}", r.primeiro);
    // a perda é sorteada: medido, de 12 a 35 s. O que importa é ganhar da música com folga
    assert!(total < Duration::from_secs(45), "{total:?}");
    assert!(p.numeros().velocidade_kbps > 160);
    c.fim().await;
}

/// Pular várias faixas seguidas não prende as vagas de streaming do aparelho: cada uma largada no meio devolve a dela.
/// Conta as vagas, não o tempo: os prazos daqui só impedem o teste de ficar parado para sempre.
#[tokio::test]
async fn pular_muitas_faixas_nao_trava() {
    let (c, _) = cena("pular", false).await;
    // maior que tudo o que cabe no caminho: largada no meio, ela só acaba se o PC souber que foi largada
    let b = c.faixa("abc", 24_000_000);
    let p = Proxy::iniciar(c.cel.clone()).await.unwrap();
    let url = format!("{}/abc?q=original", p.base());
    let (host, caminho) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let id = c.cel.cliente().id();
    let livres = || c.pc.vagas_de_ouvir(&id);
    let todas = async |quando: String| {
        let espera = tokio::time::timeout(Duration::from_secs(60), async {
            while livres() < FLUXOS_POR_APARELHO {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        assert!(espera.await.is_ok(), "{quando}: {} vagas livres", livres());
    };
    for n in 0..12 {
        let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
        s.write_all(format!("GET /{caminho} HTTP/1.1\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut um = [0u8; 200];
        let lido = s.read(&mut um).await.unwrap();
        let inicio = String::from_utf8_lossy(&um[..lido]).into_owned();
        assert!(inicio.starts_with("HTTP/1.1 200"), "faixa {n}: {inicio}");
        // parada no meio (ninguém lê o resto), ela ocupa a vaga; largada, devolve
        assert!(livres() < FLUXOS_POR_APARELHO, "faixa {n}: não ocupou vaga");
        drop(s);
        // as primeiras são puladas sem esperar, como quem aperta "próxima" depressa
        if n >= 6 {
            todas(format!("faixa {n} largada")).await;
        }
    }
    todas("depois das 12".into()).await;
    let r = http(&url, "GET", None).await;
    assert!(r.codigo == 200 && r.inteiro && r.corpo == b, "{}", r.cab);
    todas("depois de tocar inteira".into()).await;
    c.fim().await;
}
