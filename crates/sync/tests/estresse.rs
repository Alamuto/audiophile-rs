//! Estresse da ligação celular ↔ PC: PC parado no meio de um arquivo, PC fora do ar com várias
//! chamadas, conexão que morre calada, banda curta e perda de pacotes, PC que dorme no meio da
//! sincronia, dois aparelhos ao mesmo tempo e a fila sem rede com o PC lento.
//!
//! O "cabo" é um proxy UDP entre o aparelho e o PC: dá para cortar, limitar a banda, atrasar e perder
//! pacotes. Os tempos medidos saem com `--nocapture`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sync::aparelho::Cliente;
use sync::aparelhos::Aparelho;
use sync::manifesto::{self, Regras};
use sync::ponto::{self, Rede};
use sync::protocolo::{ALPN, Chamada, ErroRemoto, Operacao, Resposta, codigos};
use sync::quadro;
use sync::recepcao::{self, Progresso, TRABALHO};
use sync::servidor::{ConfigServidor, Hub, Servidor};
use tokio::net::UdpSocket;

// ---------- o cabo ----------

/// Proxy UDP: o aparelho fala com `addr`, o cabo repassa ao PC.
struct Cabo {
    addr: SocketAddr,
    cortado: Arc<AtomicBool>,
    /// bytes por segundo em cada sentido (0 = sem limite)
    banda: Arc<AtomicU64>,
    /// pacotes perdidos por mil
    perda: Arc<AtomicU32>,
    /// atraso de ida, em ms
    atraso: Arc<AtomicU64>,
}

impl Cabo {
    async fn ligar(pc: SocketAddr) -> Self {
        // o aparelho só tem IPv6 e o PC só IPv4: o único caminho é este cabo (senão o iroh acha o
        // endereço do PC dentro da conexão e passa por fora)
        let lado_ap = Arc::new(UdpSocket::bind("[::1]:0").await.unwrap());
        let lado_pc = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let addr = lado_ap.local_addr().unwrap();
        let cortado = Arc::new(AtomicBool::new(false));
        let banda = Arc::new(AtomicU64::new(0));
        let perda = Arc::new(AtomicU32::new(0));
        let atraso = Arc::new(AtomicU64::new(0));
        let aparelho: Arc<Mutex<Option<SocketAddr>>> = Default::default();
        // aparelho → PC
        {
            let (de, para, ap) = (lado_ap.clone(), lado_pc.clone(), aparelho.clone());
            let tx = sentido(para, cortado.clone(), banda.clone(), perda.clone(), atraso.clone(), 1);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                loop {
                    // no Windows um ICMP "porta fechada" vira erro no próximo recv: segue
                    let r = de.recv_from(&mut buf).await;
                    let Ok((n, de_onde)) = r else { continue };
                    *ap.lock().unwrap() = Some(de_onde);
                    let _ = tx.send((buf[..n].to_vec(), pc));
                }
            });
        }
        // PC → aparelho
        {
            let (de, para, ap) = (lado_pc.clone(), lado_ap.clone(), aparelho.clone());
            let tx = sentido(para, cortado.clone(), banda.clone(), perda.clone(), atraso.clone(), 2);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                loop {
                    let r = de.recv_from(&mut buf).await;
                    let Ok((n, _)) = r else { continue };
                    let alvo = *ap.lock().unwrap();
                    if let Some(a) = alvo {
                        let _ = tx.send((buf[..n].to_vec(), a));
                    }
                }
            });
        }
        Self {
            addr,
            cortado,
            banda,
            perda,
            atraso,
        }
    }

    fn cortar(&self, c: bool) {
        self.cortado.store(c, Ordering::SeqCst);
    }
}

/// Um sentido do cabo: fila com ritmo (banda), atraso, perda e um buffer de roteador (256 KB).
fn sentido(
    sock: Arc<UdpSocket>,
    cortado: Arc<AtomicBool>,
    banda: Arc<AtomicU64>,
    perda: Arc<AtomicU32>,
    atraso: Arc<AtomicU64>,
    semente: u64,
) -> tokio::sync::mpsc::UnboundedSender<(Vec<u8>, SocketAddr)> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Vec<u8>, SocketAddr)>();
    let na_fila = Arc::new(AtomicU64::new(0));
    let (tx2, mut rx2) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>, SocketAddr)>();
    // entrada: decide perda, ritmo e hora de saída
    {
        let na_fila = na_fila.clone();
        tokio::spawn(async move {
            let mut livre = Instant::now();
            let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ semente;
            while let Some((p, para)) = rx.recv().await {
                if cortado.load(Ordering::SeqCst) {
                    continue;
                }
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                if (x % 1000) < perda.load(Ordering::Relaxed) as u64 {
                    continue;
                }
                let agora = Instant::now();
                let b = banda.load(Ordering::Relaxed);
                if b > 0 {
                    if na_fila.load(Ordering::Relaxed) > 256 * 1024 {
                        continue; // buffer cheio: o roteador joga fora
                    }
                    livre = livre.max(agora) + Duration::from_secs_f64(p.len() as f64 / b as f64);
                } else {
                    livre = agora;
                }
                let sai = livre + Duration::from_millis(atraso.load(Ordering::Relaxed));
                na_fila.fetch_add(p.len() as u64, Ordering::Relaxed);
                let _ = tx2.send((sai, p, para));
            }
        });
    }
    // saída, na ordem e na hora: uma linha própria esperando com o relógio fino (o timer do tokio no
    // Windows tem ~15 ms e soltava os pacotes em rajadas, o que enchia o buffer do UDP e falseava a medida)
    std::thread::spawn(move || {
        while let Some((sai, p, para)) = rx2.blocking_recv() {
            while Instant::now() < sai {
                if sai - Instant::now() > Duration::from_millis(2) {
                    std::thread::sleep(Duration::from_micros(500));
                } else {
                    std::hint::spin_loop();
                }
            }
            na_fila.fetch_sub(p.len() as u64, Ordering::Relaxed);
            let _ = sock.try_send_to(&p, para);
        }
    });
    tx
}

// ---------- o PC (de teste) ----------

#[derive(Default)]
struct PcTeste {
    prontos: PathBuf,
    servidos: Mutex<HashMap<String, (PathBuf, u64)>>,
    /// o disco "dorme": `arquivo` demora isto
    atraso_arquivo: Mutex<Option<Duration>>,
    /// cada pedido demora isto (PC ocupado)
    atraso_pedido: Mutex<Duration>,
    pedidos: AtomicUsize,
    manifestos: AtomicUsize,
}

impl Hub for PcTeste {
    fn atender(&self, _a: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        match op {
            Operacao::Manifesto => {
                self.manifestos.fetch_add(1, Ordering::SeqCst);
                let (albuns, extras, adiados) = manifesto::listar(&self.prontos, &Regras::default(), i64::MAX / 2);
                let m = manifesto::montar(
                    albuns,
                    extras,
                    adiados,
                    |_, _| true,
                    |a| manifesto::hash_arquivo(&a.abs).ok(),
                );
                self.servidos.lock().unwrap().extend(
                    m.arquivos()
                        .map(|x| (x.hash.clone(), (self.prontos.join(&x.caminho), x.tamanho))),
                );
                Ok(serde_json::to_value(m).unwrap())
            }
            Operacao::Recebidos { .. } | Operacao::Estado => Ok(json!({"ok": true})),
            Operacao::Pedir { .. } => {
                let d = *self.atraso_pedido.lock().unwrap();
                std::thread::sleep(d);
                self.pedidos.fetch_add(1, Ordering::SeqCst);
                Ok(json!({"id": "x"}))
            }
            _ => Err(ErroRemoto::novo(codigos::PROIBIDO, "x")),
        }
    }

    fn arquivo(&self, _a: &Aparelho, hash: &str) -> Option<(PathBuf, u64)> {
        let d = *self.atraso_arquivo.lock().unwrap();
        if let Some(d) = d {
            std::thread::sleep(d);
        }
        self.servidos.lock().unwrap().get(hash).cloned()
    }
}

fn escrever(p: &Path, b: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}

fn audio(semente: u64, n: usize) -> Vec<u8> {
    let mut x = semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

/// Biblioteca: `albuns` álbuns de `faixas` faixas de `tamanho` bytes.
fn biblioteca(prontos: &Path, albuns: usize, faixas: usize, tamanho: usize) {
    for a in 0..albuns {
        for f in 0..faixas {
            escrever(
                &prontos.join(format!("Artista {a}/Album {a}/{f:02} Faixa.opus")),
                &audio((a * 1000 + f) as u64 + 1, tamanho),
            );
        }
    }
}

struct Pc {
    dir: PathBuf,
    srv: Servidor,
    hub: Arc<PcTeste>,
}

async fn pc(nome: &str, albuns: usize, faixas: usize, tamanho: usize) -> Pc {
    pc_em(
        nome,
        albuns,
        faixas,
        tamanho,
        Rede::Fixo("127.0.0.1:0".parse().unwrap()),
    )
    .await
}

async fn pc_em(nome: &str, albuns: usize, faixas: usize, tamanho: usize, rede: Rede) -> Pc {
    let dir = std::env::temp_dir().join(format!("estresse-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prontos = dir.join("prontos");
    biblioteca(&prontos, albuns, faixas, tamanho);
    let hub = Arc::new(PcTeste {
        prontos,
        ..Default::default()
    });
    let srv = Servidor::iniciar(
        ConfigServidor {
            chave: dir.join("pc.chave"),
            pareamento: dir.join("pareamento.json"),
            banco: dir.join("biblioteca.db"),
            nome: "PC".into(),
            rede,
        },
        hub.clone(),
    )
    .await
    .unwrap();
    Pc { dir, srv, hub }
}

impl Pc {
    /// Um aparelho pareado; pelo cabo, se houver.
    async fn aparelho(&self, cabo: Option<&Cabo>, espera: Duration) -> Cliente {
        let mut addr = self.srv.endereco();
        let mut rede = Rede::Local;
        if let Some(c) = cabo {
            addr = iroh::EndpointAddr::new(addr.id).with_ip_addr(c.addr);
            rede = Rede::Fixo("[::1]:0".parse().unwrap());
        }
        let ap = Cliente::abrir(sync::SecretKey::generate(), rede, addr, None)
            .await
            .unwrap()
            .com_espera(espera)
            .com_espera_bytes(Duration::from_secs(3));
        ap.parear(&self.srv.convite(), "Pixel", "celular").await.unwrap();
        self.srv.permitir(&ap.id());
        ap
    }

    fn addr_udp(&self) -> SocketAddr {
        self.srv
            .endereco()
            .ip_addrs()
            .find(|a| a.ip().is_loopback() && a.is_ipv4())
            .copied()
            .unwrap()
    }

    async fn fim(self) {
        self.srv.fechar().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn iguais(prontos: &Path, celular: &Path) -> usize {
    let mut n = 0;
    for e in walk(prontos) {
        let rel = e.strip_prefix(prontos).unwrap();
        assert_eq!(std::fs::read(&e).ok(), std::fs::read(celular.join(rel)).ok(), "{rel:?}");
        n += 1;
    }
    n
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(walk(&p));
            } else {
                v.push(p);
            }
        }
    }
    v
}

fn partes(celular: &Path) -> u64 {
    walk(&celular.join(TRABALHO).join("parcial"))
        .iter()
        .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum()
}

async fn rodada(ap: &Cliente, celular: &Path) -> (Result<recepcao::Relatorio, ErroRemoto>, Duration, Progresso) {
    let t = Instant::now();
    let mut ultimo = Progresso::default();
    let r = recepcao::sincronizar(ap, celular, false, &mut |p: &Progresso| ultimo = p.clone()).await;
    (r, t.elapsed(), ultimo)
}

// ---------- PC falso que para no meio do arquivo ----------

/// Responde o manifesto de verdade; nos arquivos manda o cabeçalho e `ate` bytes e para (sem fechar:
/// a conexão segue viva, respondendo aos keep-alives).
async fn pc_que_para(prontos: PathBuf, ate: usize) -> (iroh::Endpoint, iroh::EndpointAddr) {
    let ep = ponto::abrir(sync::SecretKey::generate(), Rede::Local, vec![ALPN.to_vec()])
        .await
        .unwrap();
    let mut addr = ep.addr();
    for s in ep.bound_sockets() {
        if s.is_ipv4() {
            addr = addr.with_ip_addr(SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), s.port()));
        }
    }
    let ep2 = ep.clone();
    tokio::spawn(async move {
        while let Some(inc) = ep2.accept().await {
            let prontos = prontos.clone();
            tokio::spawn(async move {
                let Ok(conn) = inc.await else { return };
                while let Ok((mut s, mut r)) = conn.accept_bi().await {
                    let prontos = prontos.clone();
                    tokio::spawn(async move {
                        let Ok(Some(c)) = quadro::ler::<Chamada>(&mut r).await else {
                            return;
                        };
                        match c.op {
                            Operacao::Manifesto => {
                                let (al, ex, ad) = manifesto::listar(&prontos, &Regras::default(), i64::MAX / 2);
                                let m = manifesto::montar(
                                    al,
                                    ex,
                                    ad,
                                    |_, _| true,
                                    |a| manifesto::hash_arquivo(&a.abs).ok(),
                                );
                                let r: Resposta = Ok(serde_json::to_value(m).unwrap()).into();
                                let _ = quadro::escrever(&mut s, &r).await;
                                let _ = s.finish();
                            }
                            Operacao::Arquivo { .. } => {
                                let (al, ex, ad) = manifesto::listar(&prontos, &Regras::default(), i64::MAX / 2);
                                let m = manifesto::montar(
                                    al,
                                    ex,
                                    ad,
                                    |_, _| true,
                                    |a| manifesto::hash_arquivo(&a.abs).ok(),
                                );
                                let t = m.arquivos().next().unwrap().tamanho;
                                let r: Resposta = Ok(json!({ "tamanho": t })).into();
                                let _ = quadro::escrever(&mut s, &r).await;
                                let _ = s.write_all(&vec![7u8; ate]).await;
                                tokio::time::sleep(Duration::from_secs(3600)).await;
                            }
                            _ => {
                                let r: Resposta = Ok(json!({"ok": true})).into();
                                let _ = quadro::escrever(&mut s, &r).await;
                                let _ = s.finish();
                            }
                        }
                    });
                }
            });
        }
    });
    (ep, addr)
}

// ---------- os casos ----------

/// 1. PC vivo mas parado no meio de um arquivo: a rodada desiste no prazo, guarda o que veio e solta a
/// trava (a próxima começa na hora). Antes: presa para sempre.
#[tokio::test]
async fn pc_parado_no_meio_do_arquivo_nao_prende_a_rodada() {
    let dir = std::env::temp_dir().join(format!("estresse-parado-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prontos = dir.join("prontos");
    biblioteca(&prontos, 1, 1, 400_000);
    let (ep, addr) = pc_que_para(prontos, 100_000).await;
    let ap = Cliente::abrir(sync::SecretKey::generate(), Rede::Local, addr, None)
        .await
        .unwrap()
        .com_espera_bytes(Duration::from_secs(2));
    let cel = dir.join("celular");
    for i in 0..3 {
        let (r, t, _) = rodada(&ap, &cel).await;
        let e = r.unwrap_err();
        println!("parado no meio, rodada {i}: {:.1} s — {}", t.as_secs_f64(), e.mensagem);
        assert_eq!(e.codigo, codigos::INDISPONIVEL);
        assert!(t < Duration::from_secs(6), "{t:?}");
        // a parte guarda o que veio (retoma dali); cada rodada traz mais 100 KB
        assert_eq!(partes(&cel), 100_000 * (i + 1) as u64);
    }
    ap.fechar().await;
    ep.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// 1b. Disco do PC dormindo antes do cabeçalho do arquivo: mesmo prazo.
#[tokio::test]
async fn disco_do_pc_dormindo_nao_prende_a_rodada() {
    let p = pc("disco", 1, 2, 50_000).await;
    let ap = p.aparelho(None, Duration::from_secs(5)).await;
    let cel = p.dir.join("celular");
    *p.hub.atraso_arquivo.lock().unwrap() = Some(Duration::from_secs(30));
    let (r, t, _) = rodada(&ap, &cel).await;
    println!("disco dormindo: {:.1} s — {:?}", t.as_secs_f64(), r.as_ref().err());
    assert!(r.is_err() && t < Duration::from_secs(8), "{t:?}");
    *p.hub.atraso_arquivo.lock().unwrap() = None;
    let (r, _, _) = rodada(&ap, &cel).await;
    assert!(r.unwrap().erros.is_empty());
    assert_eq!(iguais(&p.hub.prontos, &cel), 2);
    ap.fechar().await;
    p.fim().await;
}

/// 2. PC fora do ar: várias chamadas ao mesmo tempo falham juntas (uma tentativa só), e o caminho
/// responde na hora no meio da tentativa. Antes: uma atrás da outra (N × 30 s), caminho preso junto.
#[tokio::test]
async fn pc_fora_varias_chamadas_falham_juntas() {
    let p = pc("fora", 1, 1, 1000).await;
    let cabo = Cabo::ligar(p.addr_udp()).await;
    let ap = Arc::new(p.aparelho(Some(&cabo), Duration::from_secs(3)).await);
    ap.soltar();
    cabo.cortar(true);
    let t = Instant::now();
    let mut tarefas = Vec::new();
    for _ in 0..8 {
        let ap = ap.clone();
        tarefas.push(tokio::spawn(async move { ap.chamar(Operacao::Estado).await }));
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let tc = Instant::now();
    assert_eq!(ap.caminho().await, "");
    let caminho = tc.elapsed();
    for t in tarefas {
        assert_eq!(t.await.unwrap().unwrap_err().codigo, codigos::INDISPONIVEL);
    }
    let total = t.elapsed();
    println!(
        "PC fora: 8 chamadas falharam em {:.1} s; caminho respondeu em {} ms",
        total.as_secs_f64(),
        caminho.as_millis()
    );
    assert!(caminho < Duration::from_millis(100), "{caminho:?}");
    assert!(total < Duration::from_secs(5), "{total:?}");
    // o cabo volta: a próxima chamada conecta
    cabo.cortar(false);
    ap.chamar(Operacao::Estado).await.unwrap();
    p.fim().await;
}

/// 2b. Tentativa que começou com a rede cortada (app em segundo plano no Android 15): quando a rede
/// volta e o app avisa, ela recomeça na hora, e quem esperava não herda a falha velha.
#[tokio::test]
async fn rede_volta_no_meio_da_tentativa() {
    let p = pc("volta", 1, 1, 1000).await;
    let cabo = Cabo::ligar(p.addr_udp()).await;
    let ap = Arc::new(p.aparelho(Some(&cabo), Duration::from_secs(20)).await);
    ap.soltar();
    cabo.cortar(true);
    let t = Instant::now();
    let tentativa = {
        let ap = ap.clone();
        tokio::spawn(async move { ap.chamar(Operacao::Estado).await })
    };
    tokio::time::sleep(Duration::from_secs(3)).await;
    // quem chega agora espera a mesma tentativa
    let outra = {
        let ap = ap.clone();
        tokio::spawn(async move { ap.chamar(Operacao::Estado).await })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    cabo.cortar(false);
    ap.rede_mudou().await;
    tentativa.await.unwrap().unwrap();
    outra.await.unwrap().unwrap();
    let total = t.elapsed();
    println!(
        "rede voltou no meio da tentativa: as duas chamadas ok em {:.1} s (prazo da tentativa: 20 s)",
        total.as_secs_f64()
    );
    assert!(total < Duration::from_secs(8), "{total:?}");
    p.fim().await;
}

/// 3. A conexão morre calada (Wi-Fi sumiu sem aviso): quanto até a chamada falhar, e quanto até voltar
/// quando a rede volta.
#[tokio::test]
async fn conexao_morta_calada_falha_no_prazo() {
    let p = pc("calada", 1, 1, 1000).await;
    let cabo = Cabo::ligar(p.addr_udp()).await;
    let ap = p.aparelho(Some(&cabo), Duration::from_secs(5)).await;
    ap.chamar(Operacao::Estado).await.unwrap();
    cabo.cortar(true);
    let t = Instant::now();
    let e = ap.chamar(Operacao::Estado).await.unwrap_err();
    let caiu = t.elapsed();
    println!("conexão calada: falhou em {:.1} s — {}", caiu.as_secs_f64(), e.mensagem);
    cabo.cortar(false);
    let t = Instant::now();
    ap.chamar(Operacao::Estado).await.unwrap();
    println!("rede voltou: chamada ok em {} ms", t.elapsed().as_millis());
    assert!(caiu < Duration::from_secs(40), "{caiu:?}");
    p.fim().await;
}

/// 5. Banda curta (2 MB/s, 40 ms) e perda: a sincronia anda perto do limite e chega tudo certo.
#[tokio::test]
async fn banda_curta_e_perda() {
    let p = pc("banda", 4, 5, 1_000_000).await; // 20 MB
    let cabo = Cabo::ligar(p.addr_udp()).await;
    cabo.banda.store(2_000_000, Ordering::SeqCst);
    cabo.atraso.store(40, Ordering::SeqCst);
    let ap = p.aparelho(Some(&cabo), Duration::from_secs(10)).await;
    let cel = p.dir.join("celular");
    let (r, t, prog) = rodada(&ap, &cel).await;
    let r = r.unwrap();
    let mbs = prog.bytes as f64 / t.as_secs_f64() / 1e6;
    println!(
        "2 MB/s, 40 ms: {} arquivos, {:.1} MB em {:.1} s = {mbs:.2} MB/s",
        r.baixados,
        prog.bytes as f64 / 1e6,
        t.as_secs_f64()
    );
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(iguais(&p.hub.prontos, &cel), 20);
    // máquina de CI lenta: o que importa é não despencar (com perda alta cai para ~0,1)
    assert!(mbs > 0.4, "{mbs}");
    // 5 MB com 1 % de perda
    let cel2 = p.dir.join("celular2");
    let _ = std::fs::remove_dir_all(p.hub.prontos.join("Artista 1"));
    let _ = std::fs::remove_dir_all(p.hub.prontos.join("Artista 2"));
    let _ = std::fs::remove_dir_all(p.hub.prontos.join("Artista 3"));
    cabo.perda.store(10, Ordering::SeqCst);
    let (r, t, prog) = rodada(&ap, &cel2).await;
    let r = r.unwrap();
    println!(
        "+1 % perda: {:.1} MB em {:.1} s = {:.2} MB/s",
        prog.bytes as f64 / 1e6,
        t.as_secs_f64(),
        prog.bytes as f64 / t.as_secs_f64() / 1e6
    );
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(iguais(&p.hub.prontos, &cel2), 5);
    ap.fechar().await;
    p.fim().await;
}

/// 6. Fila sem rede com o PC lento: 10 pedidos guardados, o PC leva 1 s para cada.
#[tokio::test]
async fn fila_grande_com_pc_lento() {
    let p = pc("fila", 1, 1, 1000).await;
    let cabo = Cabo::ligar(p.addr_udp()).await;
    let ap = p.aparelho(Some(&cabo), Duration::from_secs(2)).await;
    ap.soltar();
    cabo.cortar(true);
    for i in 0..10 {
        let r = ap
            .chamar_ou_enfileirar(Operacao::Pedir {
                candidato: None,
                consulta: Some(format!("album {i}")),
                tipo: Default::default(),
                auto: None,
                wishlist: false,
                permitir_perdas: false,
                chave: None,
            })
            .await
            .unwrap();
        assert!(r.is_err(), "devia ir para a fila");
    }
    assert_eq!(ap.fila().len(), 10);
    cabo.cortar(false);
    *p.hub.atraso_pedido.lock().unwrap() = Duration::from_secs(1);
    let t = Instant::now();
    let entregues = ap.esvaziar_fila().await;
    println!("fila de 10 com PC a 1 s/pedido: {:.1} s", t.elapsed().as_secs_f64());
    assert_eq!(entregues.len(), 10);
    assert_eq!(p.hub.pedidos.load(Ordering::SeqCst), 10);
    assert!(ap.fila().is_empty());
    // o PC recebeu na ordem e uma vez só: de novo não manda nada
    assert!(ap.esvaziar_fila().await.is_empty());
    ap.fechar().await;
    p.fim().await;
}

/// 9. Dois aparelhos sincronizando ao mesmo tempo do mesmo PC, com chamadas no meio.
#[tokio::test]
async fn dois_aparelhos_ao_mesmo_tempo() {
    let p = pc("dois", 5, 4, 300_000).await;
    let a = Arc::new(p.aparelho(None, Duration::from_secs(5)).await);
    let b = Arc::new(p.aparelho(None, Duration::from_secs(5)).await);
    let (ca, cb) = (p.dir.join("cel-a"), p.dir.join("cel-b"));
    let t = Instant::now();
    let pa = {
        let (a, ca) = (a.clone(), ca.clone());
        tokio::spawn(async move { rodada(&a, &ca).await.0 })
    };
    let pb = {
        let (b, cb) = (b.clone(), cb.clone());
        tokio::spawn(async move { rodada(&b, &cb).await.0 })
    };
    // chamadas no meio da transferência não esperam por ela
    let mut pior = Duration::ZERO;
    for _ in 0..20 {
        let tc = Instant::now();
        a.chamar(Operacao::Estado).await.unwrap();
        pior = pior.max(tc.elapsed());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (ra, rb) = (pa.await.unwrap().unwrap(), pb.await.unwrap().unwrap());
    println!(
        "dois aparelhos: {} + {} arquivos em {:.1} s; chamada no meio, pior {} ms",
        ra.baixados,
        rb.baixados,
        t.elapsed().as_secs_f64(),
        pior.as_millis()
    );
    assert!(ra.erros.is_empty() && rb.erros.is_empty());
    assert_eq!(iguais(&p.hub.prontos, &ca), 20);
    assert_eq!(iguais(&p.hub.prontos, &cb), 20);
    assert!(pior < Duration::from_secs(3), "{pior:?}");
    p.fim().await;
}

/// 10. O PC dorme no meio da sincronia: um soluço de 10 s (abaixo dos 15 s em que a conexão morre)
/// passa sem erro; um sono longo derruba a rodada no prazo, e a próxima retoma da parte (não baixa de
/// novo o que já veio).
#[tokio::test]
async fn pc_dorme_no_meio() {
    let p = pc("dorme", 1, 2, 8_000_000).await; // 16 MB
    let cabo = Cabo::ligar(p.addr_udp()).await;
    cabo.banda.store(2_000_000, Ordering::SeqCst);
    // soluço: corta 10 s no meio, com o prazo de bytes de verdade
    let longo = p
        .aparelho(Some(&cabo), Duration::from_secs(5))
        .await
        .com_espera_bytes(sync::aparelho::ESPERA_BYTES);
    let cel = p.dir.join("cel-soluco");
    let r = {
        let cel = cel.clone();
        tokio::spawn(async move { rodada(&longo, &cel).await })
    };
    tokio::time::sleep(Duration::from_secs(2)).await;
    cabo.cortar(true);
    tokio::time::sleep(Duration::from_secs(10)).await;
    cabo.cortar(false);
    let (r, t, _) = r.await.unwrap();
    println!(
        "soluço de 10 s: {:.1} s, {:?}",
        t.as_secs_f64(),
        r.as_ref().map(|r| r.baixados)
    );
    assert_eq!(r.unwrap().baixados, 2);
    let ap = Arc::new(p.aparelho(Some(&cabo), Duration::from_secs(5)).await);
    let cel = p.dir.join("cel-dorme");
    let r = {
        let (ap, cel) = (ap.clone(), cel.clone());
        tokio::spawn(async move { rodada(&ap, &cel).await })
    };
    tokio::time::sleep(Duration::from_secs(3)).await;
    cabo.cortar(true);
    let (r, t, _) = r.await.unwrap();
    let guardado = partes(&cel);
    println!(
        "dormiu: rodada caiu em {:.1} s ({}) com {:.1} MB guardados",
        t.as_secs_f64(),
        r.as_ref().err().map(|e| e.mensagem.as_str()).unwrap_or("?"),
        guardado as f64 / 1e6
    );
    assert!(r.is_err());
    assert!(guardado > 200_000);
    tokio::time::sleep(Duration::from_secs(40)).await;
    cabo.cortar(false);
    let t = Instant::now();
    let (r, _, _) = rodada(&ap, &cel).await;
    let r = r.unwrap();
    println!(
        "acordou: completou em {:.1} s, trouxe {:.1} MB (de 16)",
        t.elapsed().as_secs_f64(),
        r.bytes as f64 / 1e6
    );
    assert!(r.erros.is_empty());
    assert!(
        r.bytes <= 16_000_000 - guardado + 300_000,
        "baixou de novo: {}",
        r.bytes
    );
    assert_eq!(iguais(&p.hub.prontos, &cel), 2);
    p.fim().await;
}

#[tokio::test]
#[ignore]
async fn zz_matriz_banda() {
    let p = pc("matriz", 1, 5, 1_000_000).await; // 5 MB
    let cabo = Cabo::ligar(p.addr_udp()).await;
    let ap = p.aparelho(Some(&cabo), Duration::from_secs(10)).await;
    for (i, (banda, atraso, perda)) in [
        (0, 0, 0),
        (0, 40, 0),
        (2_000_000, 40, 0),
        (2_000_000, 40, 5),
        (2_000_000, 40, 10),
        (2_000_000, 40, 30),
        (2_000_000, 10, 10),
    ]
    .into_iter()
    .enumerate()
    {
        cabo.banda.store(banda, Ordering::SeqCst);
        cabo.atraso.store(atraso, Ordering::SeqCst);
        cabo.perda.store(perda, Ordering::SeqCst);
        let cel = p.dir.join(format!("m{i}"));
        let t = Instant::now();
        let mut ultimo = Progresso::default();
        let r = tokio::time::timeout(
            Duration::from_secs(60),
            recepcao::sincronizar(&ap, &cel, false, &mut |p: &Progresso| ultimo = p.clone()),
        )
        .await;
        let mb = (ultimo.bytes_feitos + partes(&cel)) as f64 / 1e6;
        println!(
            "banda {banda} atraso {atraso} perda {perda}‰: {:.2} MB em {:.1} s = {:.2} MB/s {}",
            mb,
            t.elapsed().as_secs_f64(),
            mb / t.elapsed().as_secs_f64(),
            if r.is_err() { "(cortado em 60 s)" } else { "" }
        );
    }
}

/// 5. Pelo relay público da n0 (o caminho do 4G sem furo): quanto rende de verdade. Precisa de internet.
#[tokio::test]
#[ignore]
async fn zz_relay_de_verdade() {
    let p = pc_em("relay", 4, 5, 1_000_000, Rede::SoRelay).await; // 20 MB
    p.srv.online().await;
    let ap = Cliente::abrir(sync::SecretKey::generate(), Rede::SoRelay, p.srv.endereco(), None)
        .await
        .unwrap();
    ap.parear(&p.srv.convite(), "Pixel", "celular").await.unwrap();
    p.srv.permitir(&ap.id());
    println!("caminho: {}", ap.caminho().await);
    let cel = p.dir.join("celular");
    let (r, t, prog) = rodada(&ap, &cel).await;
    let r = r.unwrap();
    println!(
        "relay n0: {} arquivos, {:.1} MB em {:.1} s = {:.2} MB/s",
        r.baixados,
        prog.bytes as f64 / 1e6,
        t.as_secs_f64(),
        prog.bytes as f64 / t.as_secs_f64() / 1e6
    );
    assert_eq!(iguais(&p.hub.prontos, &cel), 20);
    ap.fechar().await;
    p.fim().await;
}

/// Velocidade da transferência direta: álbuns grandes e muitos arquivos pequenos, sem cabo (o mesmo
/// computador) e pelo cabo com o atraso de um Wi-Fi de casa. `cargo test --release -p sync --test
/// estresse zz_velocidade -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn zz_velocidade() {
    async fn medir(rotulo: &str, p: &Pc, ap: &Cliente, nome: &str) {
        let t = Instant::now();
        let _ = ap.chamar(Operacao::Manifesto).await.unwrap();
        let tm = t.elapsed().as_secs_f64();
        let cel = p.dir.join(nome);
        let (r, d, _) = rodada(ap, &cel).await;
        let r = r.unwrap();
        let mb = r.bytes as f64 / 1e6;
        let s = d.as_secs_f64();
        println!(
            "{rotulo}: {} arquivos, {mb:.0} MB em {s:.2} s = {:.1} MB/s (manifesto {tm:.2} s)",
            r.baixados,
            mb / s
        );
        assert_eq!(iguais(&p.hub.prontos, &cel), r.baixados);
    }
    let grandes = pc("vel-grandes", 3, 12, 5_000_000).await; // 180 MB
    let ap = grandes.aparelho(None, Duration::from_secs(10)).await;
    medir("grandes, direto", &grandes, &ap, "c1").await;
    let cabo = Cabo::ligar(grandes.addr_udp()).await;
    let apc = grandes.aparelho(Some(&cabo), Duration::from_secs(10)).await;
    medir("grandes, cabo sem atraso", &grandes, &apc, "c2").await;
    cabo.atraso.store(3, Ordering::SeqCst);
    medir("grandes, cabo 3 ms", &grandes, &apc, "c3").await;
    cabo.atraso.store(10, Ordering::SeqCst);
    medir("grandes, cabo 10 ms", &grandes, &apc, "c4").await;
    grandes.fim().await;

    let pequenos = pc("vel-pequenos", 20, 10, 200_000).await; // 40 MB em 200 arquivos
    let ap = pequenos.aparelho(None, Duration::from_secs(10)).await;
    medir("pequenos, direto", &pequenos, &ap, "c1").await;
    let cabo = Cabo::ligar(pequenos.addr_udp()).await;
    let apc = pequenos.aparelho(Some(&cabo), Duration::from_secs(10)).await;
    cabo.atraso.store(3, Ordering::SeqCst);
    medir("pequenos, cabo 3 ms", &pequenos, &apc, "c3").await;
    pequenos.fim().await;
}

/// Só o caminho direto (sem o cabo), para medir com o atraso do próprio sistema (`tc netem` no Linux).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn zz_velocidade_direta() {
    let rotulo = std::env::var("ROTULO").unwrap_or_default();
    let n = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    for (nome, albuns, faixas, tamanho) in [
        ("grandes", n("ALBUNS", 3), 12, 5_000_000),
        ("pequenos", n("PEQUENOS", 20), 10, 200_000),
    ] {
        let p = pc(&format!("vd-{nome}"), albuns, faixas, tamanho).await;
        let ap = p.aparelho(None, Duration::from_secs(30)).await;
        let cel = p.dir.join("cel");
        let (r, d, _) = rodada(&ap, &cel).await;
        let r = r.unwrap();
        let mb = r.bytes as f64 / 1e6;
        println!(
            "[{rotulo}] {nome}: {} arquivos, {mb:.0} MB em {:.2} s = {:.1} MB/s",
            r.baixados,
            d.as_secs_f64(),
            mb / d.as_secs_f64()
        );
        assert_eq!(iguais(&p.hub.prontos, &cel), r.baixados);
        p.fim().await;
    }
}
