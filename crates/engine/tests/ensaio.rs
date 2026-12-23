//! Ensaio de ponta a ponta (R9.1, o "E2E v2"): as peças de verdade, só a rede trocada.
//!
//! - um servidor Soulseek falso e local (`slsk_net::falso`);
//! - "bia", um cliente Soulseek de verdade compartilhando álbuns FLAC gerados aqui;
//! - o motor de verdade num perfil de rascunho, com o Soulseek, a esteira e o canal ligados;
//! - o celular simulado (`sync::aparelho` + `sync::recepcao`) pelo iroh em `Rede::Loopback`.
//!
//! Os passos seguem o roteiro E2E antigo (plano de integração, 16.8), traduzidos para o sistema novo
//! (`docs/R9.md`). Rode em release: codificar Opus no build de depuração é lentíssimo.
//! `cargo test --release -p engine --test ensaio -- --nocapture`

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_pipeline::estados::Estado;
use engine::{Locais, Motor};
use serde_json::{Value, json};
use slsk_client::config::ConfigSoulseek;
use slsk_client::config::Pasta;
use slsk_client::{Cliente as ClienteSlsk, Evento, Pedido};
use slsk_net::falso::ServidorFalso;
use sync::aparelho::Cliente;
use sync::ponto::Rede;
use sync::protocolo::Operacao;

const ESPERA: Duration = Duration::from_secs(120);

// ---------------------------------------------------------------- áudio de teste

/// Ruído estéreo 16/44,1 (conteúdo até o fim da banda, como música); com `corte_hz`, tudo acima é
/// zerado, como faz um codificador com perdas: é o FLAC falso.
fn amostras_ruido(segundos: f64, corte_hz: Option<f64>, semente: u64, taxa: usize) -> Vec<i32> {
    use rustfft::num_complex::Complex32;
    let n = (segundos * taxa as f64) as usize;
    let mut s = semente | 1;
    let mut sinal: Vec<Complex32> = (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            Complex32::new(((s >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0, 0.0)
        })
        .collect();
    let mut plano = rustfft::FftPlanner::<f32>::new();
    plano.plan_fft_forward(n).process(&mut sinal);
    for (k, b) in sinal.iter_mut().enumerate() {
        let f = k.min(n - k) as f64 * taxa as f64 / n as f64;
        if corte_hz.is_some_and(|c| f >= c) {
            *b = Complex32::default();
        }
    }
    plano.plan_fft_inverse(n).process(&mut sinal);
    let escala = 6_000.0 / n as f32;
    let mut out = Vec::with_capacity(n * 2);
    for c in &sinal {
        let v = (c.re * escala).round().clamp(-32_768.0, 32_767.0) as i32;
        out.push(v);
        out.push(v);
    }
    out
}

struct Album<'a> {
    artista: &'a str,
    album: &'a str,
    ano: &'a str,
    faixas: &'a [&'a str],
    /// faixas (1..) que não vão para a pasta
    sem: &'a [usize],
    corte_hz: Option<f64>,
    /// 16/44,1 ou 24/96 (a "versão melhor")
    hires: bool,
    /// sufixo no nome da pasta (duas versões do mesmo álbum)
    marca: &'a str,
}

/// O que o Windows não aceita em nome de arquivo vira `_` (as tags ficam com o original).
fn nome_de_arquivo(s: &str) -> String {
    s.chars()
        .map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect()
}

/// Grava o álbum em `raiz/Artista - Álbum (ano)/NN Título.flac`, com as tags.
fn gravar_album(raiz: &Path, a: &Album) -> PathBuf {
    let pasta = raiz.join(nome_de_arquivo(&format!(
        "{} - {} ({}){}",
        a.artista, a.album, a.ano, a.marca
    )));
    std::fs::create_dir_all(&pasta).unwrap();
    let total = a.faixas.len().to_string();
    for (i, titulo) in a.faixas.iter().enumerate() {
        let n = i + 1;
        if a.sem.contains(&n) {
            continue;
        }
        let tags: Vec<(String, String)> = [
            ("ARTIST", a.artista),
            ("ALBUMARTIST", a.artista),
            ("ALBUM", a.album),
            ("TITLE", titulo),
            ("DATE", a.ano),
            ("TRACKNUMBER", &n.to_string()),
            ("TRACKTOTAL", &total),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        let destino = pasta.join(nome_de_arquivo(&format!("{n:02} {titulo}.flac")));
        let (taxa, bits) = if a.hires { (96_000, 24) } else { (44_100, 16) };
        let mut w = core_pipeline::flac::EscritorFlac::novo(&destino, taxa, 2, bits, &tags, &[]).unwrap();
        let semente = 0x9e37_79b9 ^ (n as u64) << 8 ^ a.album.len() as u64;
        let mut amostras = amostras_ruido(4.0, a.corte_hz, semente, taxa as usize);
        if a.hires {
            amostras.iter_mut().for_each(|v| *v *= 256);
        }
        w.escrever(&amostras).unwrap();
        w.terminar().unwrap();
    }
    pasta
}

// ---------------------------------------------------------------- o palco

struct Palco {
    dir: PathBuf,
    rt: tokio::runtime::Runtime,
    _servidor: ServidorFalso,
    _pares: Vec<ClienteSlsk>,
    motor: Motor,
    celular: Cliente,
    chave_celular: sync::SecretKey,
    pasta_celular: PathBuf,
}

fn base(nome: &str) -> PathBuf {
    // sobras de rodadas anteriores (o banco do motor fica aberto até o fim do teste); as de agora, não
    if let Ok(l) = std::fs::read_dir(std::env::temp_dir()) {
        for e in l.flatten() {
            let velha = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().unwrap_or_default() > Duration::from_secs(600));
            if velha && e.file_name().to_string_lossy().starts_with("audiophile-ensaio-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    let d = std::env::temp_dir().join(format!("audiophile-ensaio-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn config_slsk(fs: &ServidorFalso, usuario: &str, pasta: &Path) -> ConfigSoulseek {
    let mut c = ConfigSoulseek {
        servidor: "127.0.0.1".into(),
        porta_servidor: fs.porta(),
        usuario: usuario.into(),
        interface: "127.0.0.1".into(),
        porta_de: 0,
        porta_ate: 0,
        mapear_porta: false,
        ..ConfigSoulseek::default()
    };
    c.transferencias.pasta_downloads = pasta.join("downloads");
    c.transferencias.pasta_incompletos = pasta.join("incompletos");
    c.transferencias.pasta_recebidos = pasta.join("recebidos");
    c
}

/// Espera `f` virar verdade, olhando a cada 200 ms.
fn ate<T>(o_que: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let t0 = Instant::now();
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(t0.elapsed() < ESPERA, "não aconteceu a tempo: {o_que}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

impl Palco {
    fn montar(nome: &str, albuns: &[Album]) -> Self {
        Self::montar_com(nome, albuns, None)
    }

    /// `envio_kib`: os pares mandam devagar (para dar tempo de fechar o motor no meio do download).
    fn montar_com(nome: &str, albuns: &[Album], envio_kib: Option<u32>) -> Self {
        let dir = base(nome);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let servidor = rt.block_on(ServidorFalso::iniciar()).unwrap();

        // bia e caio compartilham os mesmos álbuns (a escolha automática quer o álbum em mais de um
        // par, ou um par de boa reputação: regra herdada do Audiophile antigo)
        let musica = dir.join("Musica");
        for a in albuns {
            gravar_album(&musica, a);
        }
        let mut pares = Vec::new();
        for nome in ["bia", "caio"] {
            let pasta = dir.join(nome);
            let mut cfg = config_slsk(&servidor, nome, &pasta);
            cfg.transferencias.compartilhadas = vec![Pasta {
                nome: "Musica".into(),
                caminho: musica.clone(),
            }];
            if let Some(kib) = envio_kib {
                cfg.transferencias.limite_envio = slsk_client::config::Limite::Principal;
                cfg.transferencias.envio_kib = kib;
                cfg.transferencias.limite_por_transferencia = true;
            }
            let c = ClienteSlsk::iniciar(cfg, pasta).unwrap();
            c.pedir(Pedido::Conectar { senha: "senha".into() });
            rt.block_on(async {
                let rx = c.eventos();
                let (mut conectado, mut varrido) = (false, false);
                tokio::time::timeout(ESPERA, async {
                    while !(conectado && varrido) {
                        match rx.recv().await.unwrap() {
                            Evento::Estado(slsk_client::Estado::Conectado { .. }) => conectado = true,
                            Evento::Compartilhamento { escaneando: false, .. } => varrido = true,
                            _ => {}
                        }
                    }
                })
                .await
                .expect("par não ficou pronto");
            });
            pares.push(c);
        }

        // o motor (ana), num perfil de rascunho
        let dados = dir.join("dados");
        let motor = Motor::abrir(Locais::em(&dados)).unwrap();
        let pasta_ana = dir.join("ana");
        std::fs::create_dir_all(dir.join("colecao")).unwrap();
        let cfg = config_slsk(&servidor, "", &pasta_ana);
        motor
            .mudar_config(|c| {
                c.soulseek = cfg;
                c.esteira.ligada = true;
                c.esteira.colecao = dir.join("colecao");
                c.esteira.prontos = dir.join("prontos");
                c.esteira.completar_metadados = false;
                c.esteira.letras_online = false;
                c.rede.ligada = true;
                c.rede.nome = "PC do ensaio".into();
                c.rede.sossego_s = 0;
            })
            .unwrap();
        // a conta entra como pelo diálogo da tela: a senha, o usuário e a conta ligada
        assert!(!motor.soulseek_configurado());
        motor.soulseek_senha("senha").unwrap();
        motor
            .soulseek_mudar(|c| {
                c.usuario = "ana".into();
                c.ligado = true;
            })
            .unwrap();
        Self::ligar(&motor, &rt);

        // o celular pareia e é permitido
        let pc = motor.remoto().unwrap().servidor().endereco();
        let pasta_celular = dir.join("celular");
        let chave_celular = sync::SecretKey::generate();
        let celular = rt.block_on(async {
            let ap = Cliente::abrir(
                chave_celular.clone(),
                Rede::Loopback,
                pc,
                Some(&dir.join("fila_celular.json")),
            )
            .await
            .unwrap();
            let conv = motor.remoto().unwrap().servidor().convite();
            ap.parear(&conv, "Celular do ensaio", "celular").await.unwrap();
            assert!(motor.remoto().unwrap().servidor().permitir(&ap.id()));
            ap
        });
        Self {
            dir,
            rt,
            _servidor: servidor,
            _pares: pares,
            motor,
            celular,
            chave_celular,
            pasta_celular,
        }
    }

    /// Soulseek conectado, esteira e canal ligados (a configuração já está no perfil).
    fn ligar(motor: &Motor, rt: &tokio::runtime::Runtime) {
        // a conta basta para os pedidos saírem, antes mesmo de conectar (é o que a tela tem ao abrir)
        assert!(motor.soulseek_configurado());
        let ev = motor.soulseek_ligar().unwrap();
        assert!(motor.soulseek_conectar());
        rt.block_on(async {
            tokio::time::timeout(ESPERA, async {
                loop {
                    if let Evento::Estado(slsk_client::Estado::Conectado { .. }) = ev.recv().await.unwrap() {
                        break;
                    }
                }
            })
            .await
            .expect("ana não conectou");
        });
        // ninguém lê os eventos do motor no ensaio: drenar para o canal não crescer
        std::thread::spawn(move || while ev.recv_blocking().is_ok() {});
        assert!(motor.esteira_ligar().unwrap());
        assert!(motor.remoto_ligar_com(Rede::Loopback).unwrap());
    }

    /// Fecha o motor inteiro (como fechar o app) e abre de novo no mesmo perfil; o celular reconecta.
    fn reabrir_motor(&mut self) {
        self.motor.remoto_desligar();
        self.motor.esteira_desligar();
        self.motor.soulseek_desligar();
        let dados = self.dir.join("dados");
        // as linhas de fundo do motor velho largam o banco aos poucos
        std::thread::sleep(Duration::from_secs(2));
        self.motor = Motor::abrir(Locais::em(&dados)).unwrap();
        Self::ligar(&self.motor, &self.rt);
        self.reconectar();
    }

    /// O celular abre de novo (mesma chave, mesma fila), com o endereço de agora do PC.
    fn reconectar(&mut self) {
        let pc = self.motor.remoto().expect("canal desligado").servidor().endereco();
        let novo = self
            .rt
            .block_on(Cliente::abrir(
                self.chave_celular.clone(),
                Rede::Loopback,
                pc,
                Some(&self.dir.join("fila_celular.json")),
            ))
            .unwrap();
        let velho = std::mem::replace(&mut self.celular, novo);
        self.rt.block_on(velho.fechar());
    }

    /// Um álbum que já estava no PC: entra pela pasta de recebidos, como um download manual antigo.
    fn semear(&self, a: &Album) -> String {
        let recebidos = self.motor.config().soulseek.transferencias.pasta_downloads.clone();
        let pasta = gravar_album(&recebidos, a);
        assert!(
            self.motor
                .esteira(engine::esteira::Comando::Avisar(pasta.clone(), "manual".into()))
        );
        let id = ate("pedido da semente", || {
            self.motor
                .pedidos(100)
                .unwrap()
                .into_iter()
                .find(|p| p.titulo.contains(a.album))
                .map(|p| p.id)
        });
        self.esperar_estado(&id, Estado::Pronto);
        id
    }

    fn prontos(&self) -> PathBuf {
        self.motor.config().esteira.prontos.clone()
    }

    fn chamar(&self, op: Operacao) -> Value {
        self.rt
            .block_on(self.celular.chamar(op))
            .unwrap_or_else(|e| panic!("chamada recusada: {e:?}"))
    }

    fn pedir_album(&self, consulta: &str) -> String {
        let r = self.chamar(Operacao::Pedir {
            candidato: None,
            consulta: Some(consulta.into()),
            tipo: Default::default(),
            auto: Some(true),
            wishlist: false,
            permitir_perdas: false,
            no_celular: false,
            chave: None,
        });
        r["id"]
            .as_str()
            .or_else(|| r["request"]["id"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| r["id"].to_string())
    }

    fn estado(&self, id: &str) -> Estado {
        self.motor.pedido(id).unwrap().expect("pedido sumiu").estado
    }

    /// Espera o download do pedido estar mesmo pela metade e diz quantos bytes chegaram. Não olha o rótulo
    /// `Baixando`: com a máquina cheia a esteira pode ir de `NaFila` a `Verificando` de uma vez, e quem espera o
    /// rótulo o perde. Se o download já acabou, falha na hora.
    fn esperar_pela_metade(&self, id: &str) -> u64 {
        ate(&format!("download do pedido {id} pela metade"), || {
            use core_pipeline::busca::Rede as _;
            let p = self.motor.pedido(id).unwrap().expect("pedido sumiu");
            assert!(
                matches!(
                    p.estado,
                    Estado::Novo | Estado::Buscando | Estado::Escolhendo | Estado::NaFila | Estado::Baixando
                ),
                "o download acabou antes de fecharmos: {:?}",
                p.estado
            );
            let dl = &p.laudo["download"];
            let (usuario, total) = (dl["usuario"].as_str()?, dl["total"].as_u64()?);
            // direto do cliente Soulseek, sem esperar a esteira olhar
            let bytes: u64 = engine::rede::RedeMotor(self.motor.clone())
                .transferencias(usuario)
                .iter()
                .filter(|t| {
                    dl["caminhos"]
                        .as_array()
                        .is_some_and(|c| c.iter().any(|c| c == t.caminho.as_str()))
                })
                .map(|t| t.feito)
                .sum();
            assert!(
                bytes < total,
                "o download acabou antes de fecharmos: {bytes} de {total}"
            );
            (bytes > 0).then_some(bytes)
        })
    }

    /// Espera o pedido chegar a `alvo`, imprimindo cada estado novo; falha se cair num estado final
    /// diferente.
    fn esperar_estado(&self, id: &str, alvo: Estado) -> Vec<Estado> {
        let mut vistos = Vec::new();
        let t0 = Instant::now();
        ate(&format!("pedido {id} em {alvo:?}"), || {
            let e = self.estado(id);
            if vistos.last() != Some(&e) {
                eprintln!("  pedido {id}: {e:?}");
                vistos.push(e);
            }
            // Pronto → Sincronizando → No celular: a sincronia do motor pode andar antes de olharmos
            let depois = match alvo {
                Estado::Pronto => &[Estado::Sincronizando, Estado::NoCelular][..],
                Estado::Sincronizando => &[Estado::NoCelular][..],
                _ => &[][..],
            };
            if e == alvo || depois.contains(&e) {
                return Some(());
            }
            if t0.elapsed() > ESPERA - Duration::from_secs(1) {
                let p = self.motor.pedido(id).unwrap().unwrap();
                panic!(
                    "pedido em {e:?}; laudo: {:#}; linha do tempo: {:#?}",
                    p.laudo,
                    self.motor.linha_do_tempo(id).unwrap()
                );
            }
            let finais = [
                Estado::Erro,
                Estado::Cancelado,
                Estado::SemResultado,
                Estado::Quarentena,
            ];
            assert!(
                !finais.contains(&e) || finais.contains(&alvo),
                "pedido parou em {e:?}; linha do tempo: {:#?}",
                self.motor.linha_do_tempo(id).unwrap()
            );
            None
        });
        vistos
    }

    fn sincronizar(&self) -> sync::recepcao::Relatorio {
        self.motor.sincronia_avaliar();
        self.rt
            .block_on(sync::recepcao::sincronizar(
                &self.celular,
                &self.pasta_celular,
                false,
                &mut |_| {},
            ))
            .unwrap()
    }

    fn opus_no_celular(&self) -> usize {
        self.no_celular().iter().filter(|a| a.ends_with(".opus")).count()
    }

    fn no_celular(&self) -> Vec<String> {
        let mut v = Vec::new();
        fn andar(p: &Path, raiz: &Path, v: &mut Vec<String>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let c = e.path();
                if c.is_dir() {
                    if !e.file_name().to_string_lossy().starts_with('.') {
                        andar(&c, raiz, v);
                    }
                } else {
                    v.push(c.strip_prefix(raiz).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        andar(&self.pasta_celular, &self.pasta_celular, &mut v);
        v.sort();
        v
    }
}

impl Drop for Palco {
    fn drop(&mut self) {
        self.motor.remoto_desligar();
        self.motor.esteira_desligar();
        self.motor.soulseek_desligar();
        if !std::thread::panicking() {
            // o banco ainda está aberto aqui (os campos só são soltos depois): o que sobrar, a próxima rodada
            // apaga (ver `base`)
            let _ = std::fs::remove_dir_all(&self.dir);
        } else {
            eprintln!("pasta do ensaio guardada: {}", self.dir.display());
        }
    }
}

const MEZZANINE: Album = Album {
    artista: "Massive Attack",
    album: "Mezzanine",
    ano: "1998",
    faixas: &["Angel", "Risingson", "Teardrop"],
    sem: &[],
    corte_hz: None,
    hires: false,
    marca: "",
};

const DUMMY: Album = Album {
    artista: "Portishead",
    album: "Dummy",
    ano: "1994",
    faixas: &["Mysterons", "Sour Times", "Strangers", "Glory Box"],
    sem: &[],
    corte_hz: None,
    hires: false,
    marca: "",
};

/// Feito de MP3: nada acima de 16 kHz.
const FALSO: Album = Album {
    artista: "Daft Punk",
    album: "Discovery",
    ano: "2001",
    faixas: &["One More Time", "Aerodynamic", "Digital Love"],
    sem: &[],
    corte_hz: Some(16_000.0),
    hires: false,
    marca: "",
};

// ---------------------------------------------------------------- passos

/// 16.8.1: pedido no celular → no celular, com os estados certos.
#[test]
fn pedido_do_celular_chega_ao_celular() {
    let p = Palco::montar("pedido", &[MEZZANINE]);
    let t0 = Instant::now();
    let id = p.pedir_album("Massive Attack Mezzanine");
    eprintln!("pedido {id} criado");
    let vistos = p.esperar_estado(&id, Estado::Pronto);
    eprintln!("pronto em {:.1} s; estados: {vistos:?}", t0.elapsed().as_secs_f64());
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    let arquivos = p.no_celular();
    eprintln!("no celular: {arquivos:#?}");
    assert_eq!(
        arquivos.iter().filter(|a| a.ends_with(".opus")).count(),
        3,
        "{arquivos:?}"
    );
    p.esperar_estado(&id, Estado::NoCelular);
    // o celular vê o pedido no estado final
    let v = p.chamar(Operacao::Pedido { id: id.clone() });
    eprintln!("o celular vê: {}", json!({"state": v["state"], "title": v["title"]}));
}

/// O "Pedir" da tela: o mesmo comando que o botão manda para a esteira, da resposta com o ID até o celular. Com a
/// conta do Soulseek desligada o pedido existe e espera, sem buscar, mesmo com o cliente ainda conectado.
#[test]
fn pedido_da_tela_chega_ao_celular() {
    let p = Palco::montar("tela", &[MEZZANINE, DUMMY]);
    let pedir = |consulta: &str| {
        let (comando, rx) = engine::esteira::pedir_do_app(consulta, core_pipeline::busca::Tipo::Album, true);
        assert!(p.motor.esteira(comando), "a esteira está ligada");
        rx.recv_timeout(ESPERA)
            .expect("a esteira não respondeu")
            .expect("pedido recusado")
    };
    let id = pedir("Massive Attack Mezzanine");
    assert_eq!(p.motor.pedido(&id).unwrap().unwrap().origem, "app");
    p.esperar_estado(&id, Estado::Pronto);
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(p.opus_no_celular(), 3, "{:?}", p.no_celular());
    p.esperar_estado(&id, Estado::NoCelular);

    p.motor.soulseek_mudar(|c| c.ligado = false).unwrap();
    assert!(p.motor.soulseek_conectado(), "o cliente continua na rede");
    let espera = pedir("Portishead Dummy");
    let laudo = p.motor.pedido(&espera).unwrap().unwrap().laudo;
    assert!(
        laudo.get("espera_soulseek").is_some(),
        "devia esperar a conta: {laudo:#}"
    );
    // ligada de novo, o mesmo pedido anda sozinho
    p.motor.soulseek_mudar(|c| c.ligado = true).unwrap();
    p.esperar_estado(&espera, Estado::Pronto);
}

/// 16.8.2: o que chegou fica no celular com o PC desligado, e sincronizar de novo não baixa nada.
#[test]
fn chegou_fica_sem_rede() {
    let mut p = Palco::montar("sem-rede", &[MEZZANINE]);
    let id = p.pedir_album("Massive Attack Mezzanine");
    p.esperar_estado(&id, Estado::Pronto);
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 3);
    p.motor.remoto_desligar();
    let tocar = p.pasta_celular.join("(1998) Mezzanine/01 Angel.opus");
    assert!(tocar.is_file(), "o arquivo fica no celular com o PC fora");
    assert!(
        p.rt.block_on(p.celular.chamar(Operacao::Estado)).is_err(),
        "PC fora: a chamada falha"
    );
    assert!(p.motor.remoto_ligar_com(Rede::Loopback).unwrap());
    p.reconectar();
    let r = p.sincronizar();
    assert_eq!(r.baixados, 0, "nada de novo para baixar: {r:?}");
}

/// 16.8.3: pedido feito sem rede fica na fila do celular e é feito ao reconectar.
#[test]
fn pedido_sem_rede_vai_ao_reconectar() {
    let mut p = Palco::montar("offline", &[DUMMY]);
    p.motor.remoto_desligar();
    let r =
        p.rt.block_on(p.celular.chamar_ou_enfileirar(Operacao::Pedir {
            candidato: None,
            consulta: Some("Portishead Dummy".into()),
            tipo: Default::default(),
            auto: Some(true),
            wishlist: false,
            permitir_perdas: false,
            no_celular: false,
            chave: Some("ensaio-offline-dummy".into()),
        }))
        .unwrap();
    assert!(r.is_err(), "sem PC o pedido vai para a fila: {r:?}");
    assert_eq!(p.celular.fila().len(), 1);
    assert!(p.motor.remoto_ligar_com(Rede::Loopback).unwrap());
    p.reconectar();
    assert_eq!(p.celular.fila().len(), 1, "a fila sobrevive ao celular fechar e abrir");
    let entregues = p.rt.block_on(p.celular.esvaziar_fila());
    assert_eq!(entregues.len(), 1, "{entregues:?}");
    assert!(p.celular.fila().is_empty());
    let id = ate("pedido da fila", || {
        p.motor
            .pedidos(10)
            .unwrap()
            .into_iter()
            .find(|x| x.titulo.contains("Dummy"))
            .map(|x| x.id)
    });
    p.esperar_estado(&id, Estado::Pronto);
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 4);
    p.esperar_estado(&id, Estado::NoCelular);
}

/// 16.8.4: download manual pela tela Soulseek → esteira → celular.
#[test]
fn download_manual_vai_ao_celular() {
    let p = Palco::montar("manual", &[DUMMY]);
    p.motor.soulseek_pedir(Pedido::BaixarPasta {
        usuario: "bia".into(),
        pasta: "Musica\\Portishead - Dummy (1994)".into(),
        destino: None,
        conhecidos: Vec::new(),
    });
    let id = ate("pedido do download manual", || {
        p.motor
            .pedidos(10)
            .unwrap()
            .into_iter()
            .find(|x| x.titulo.contains("Dummy"))
            .map(|x| x.id)
    });
    p.esperar_estado(&id, Estado::Pronto);
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 4);
    p.esperar_estado(&id, Estado::NoCelular);
}

/// 16.8.7: cancelar no celular um pedido que espera a escolha.
#[test]
fn cancelar_do_celular() {
    let p = Palco::montar("cancelar", &[MEZZANINE]);
    let r = p.chamar(Operacao::Pedir {
        candidato: None,
        consulta: Some("Massive Attack Mezzanine".into()),
        tipo: Default::default(),
        auto: Some(false),
        wishlist: false,
        permitir_perdas: false,
        no_celular: false,
        chave: None,
    });
    let id = r["id"].as_str().unwrap().to_owned();
    p.esperar_estado(&id, Estado::Escolhendo);
    p.chamar(Operacao::Cancelar { id: id.clone() });
    p.esperar_estado(&id, Estado::Cancelado);
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 0);
}

/// 16.8.8: versão melhor pedida no celular: a antiga vai para `_substituidos`, o Opus é refeito e o
/// celular recebe o novo.
#[test]
fn melhorar_a_qualidade() {
    let hires = Album {
        hires: true,
        marca: " [24-96]",
        ..MEZZANINE
    };
    let p = Palco::montar("melhorar", &[hires]);
    let semente = p.semear(&MEZZANINE);
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 3);
    p.esperar_estado(&semente, Estado::NoCelular);
    let angel = p
        .no_celular()
        .into_iter()
        .find(|a| a.ends_with("01 Angel.opus"))
        .expect("Angel no celular");
    let antes = std::fs::read(p.pasta_celular.join(&angel)).unwrap();
    let r = p.chamar(Operacao::Biblioteca {
        acao: sync::protocolo::AcaoBiblioteca::Melhorar,
        arquivos: vec![angel.clone()],
        artista: String::new(),
        album: String::new(),
        confirmar: false,
    });
    let id = r["requests"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{r:#}"))
        .to_owned();
    // versão melhor não baixa sozinha (como no Audiophile antigo): o celular mostra os candidatos e o
    // usuário escolhe
    p.esperar_estado(&id, Estado::Escolhendo);
    let candidato = ate("candidatos da versão melhor", || {
        let ped = p.motor.pedido(&id).unwrap()?;
        ped.laudo["candidatos"][0]["id"].as_str().map(str::to_owned)
    });
    let c = p.motor.pedido(&id).unwrap().unwrap();
    assert_eq!(
        c.laudo["candidatos"][0]["bits"], 24,
        "só ficam os melhores que a versão atual"
    );
    p.chamar(Operacao::Escolher {
        id: id.clone(),
        candidato,
    });
    p.esperar_estado(&id, Estado::Pronto);
    let colecao = p.motor.config().esteira.colecao.clone();
    let substituidos: Vec<_> = walk(&colecao)
        .into_iter()
        .filter(|x| x.contains("_substituidos"))
        .collect();
    eprintln!("substituídos: {substituidos:#?}");
    assert!(
        !substituidos.is_empty(),
        "a versão antiga vai para _substituidos: {:#?}",
        walk(&colecao)
    );
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{r:?}");
    let angel2 = p
        .no_celular()
        .into_iter()
        .find(|a| a.ends_with("01 Angel.opus"))
        .expect("Angel no celular");
    eprintln!("antes {angel}, depois {angel2}");
    let depois = std::fs::read(p.pasta_celular.join(&angel2)).unwrap();
    assert_ne!(antes, depois, "o celular ficou com o Opus refeito");
    // a versão antiga sai dos prontos sem esperar a carência da remoção propagada, e do celular na próxima
    // sincronização: o celular não fica com as duas
    let velho = p.prontos().join(&angel);
    ate("o Opus antigo sair dos prontos", || (!velho.exists()).then_some(()));
    p.sincronizar();
    let angels: Vec<String> = p
        .no_celular()
        .into_iter()
        .filter(|a| a.ends_with("Angel.opus"))
        .collect();
    assert_eq!(angels, [angel2], "só a versão nova no celular");
}

/// 16.8.9: apagar o álbum (pelo celular, com confirmação) → some do PC e do celular.
#[test]
fn apagar_album_sai_do_celular() {
    let p = Palco::montar("apagar", &[DUMMY]);
    let id = p.pedir_album("Portishead Dummy");
    p.esperar_estado(&id, Estado::Pronto);
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 4);
    let r = p.chamar(Operacao::Biblioteca {
        acao: sync::protocolo::AcaoBiblioteca::Apagar,
        arquivos: vec!["(1994) Dummy/01 Mysterons.opus".into()],
        artista: String::new(),
        album: String::new(),
        confirmar: true,
    });
    assert_eq!(r["status"], "deleted", "{r:#}");
    ate("o Opus sair dos prontos", || {
        (!p.prontos().join("(1994) Dummy").exists()).then_some(())
    });
    p.sincronizar();
    assert!(
        !p.no_celular().iter().any(|a| a.contains("Dummy")),
        "o álbum sai do celular: {:?}",
        p.no_celular()
    );
}

/// 16.8.6: fechar o app no meio do download e abrir de novo: o pedido continua de onde parou e chega ao
/// celular.
#[test]
fn fechar_no_meio_do_download_e_retomar() {
    // 4 faixas de ~1,4 MB a 64 KiB/s por par: dá tempo de sobra para fechar no meio
    let mut p = Palco::montar_com("retomar", &[DUMMY], Some(64));
    let id = p.pedir_album("Portishead Dummy");
    let parcial = p.esperar_pela_metade(&id);
    eprintln!("fechando com {parcial} bytes baixados");
    p.reabrir_motor();
    assert!(
        matches!(
            p.estado(&id),
            Estado::Baixando
                | Estado::NaFila
                | Estado::Verificando
                | Estado::Importando
                | Estado::Convertendo
                | Estado::Pronto
        ),
        "reaberto, o pedido continua: {:?}",
        p.estado(&id)
    );
    p.esperar_estado(&id, Estado::Pronto);
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{r:?}");
    assert_eq!(p.opus_no_celular(), 4);
}

/// 16.8.10: completar o álbum pelo celular: a faixa que faltava é pedida, entra na pasta do álbum e
/// chega ao celular.
#[test]
fn completar_album_pelo_celular() {
    let p = Palco::montar("completar", &[DUMMY]);
    p.motor.usar_catalogo(std::sync::Arc::new(CatalogoDummy));
    p.semear(&Album { sem: &[4], ..DUMMY });
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 3);
    let mysterons = p
        .no_celular()
        .into_iter()
        .find(|a| a.ends_with("01 Mysterons.opus"))
        .unwrap();
    let r = p.chamar(Operacao::Biblioteca {
        acao: sync::protocolo::AcaoBiblioteca::Completar,
        arquivos: vec![mysterons],
        artista: String::new(),
        album: String::new(),
        confirmar: false,
    });
    assert_eq!(r["status"], "requested", "{r:#}");
    let pedidos = r["requests"].as_array().unwrap();
    assert_eq!(pedidos.len(), 1, "só a Glory Box falta: {r:#}");
    let id = pedidos[0]["id"].as_str().unwrap().to_owned();
    // uma faixa avulsa pode precisar de escolha (confiança baixa): o usuário escolhe a primeira
    ate("pedido da faixa andar", || match p.estado(&id) {
        Estado::Escolhendo => {
            let ped = p.motor.pedido(&id).unwrap()?;
            let c = ped.laudo["candidatos"][0]["id"].as_str()?.to_owned();
            p.chamar(Operacao::Escolher {
                id: id.clone(),
                candidato: c,
            });
            Some(())
        }
        Estado::Buscando | Estado::Novo => None,
        _ => Some(()),
    });
    p.esperar_estado(&id, Estado::Pronto);
    let colecao = p.motor.config().esteira.colecao.clone();
    let faixas: Vec<String> = walk(&colecao)
        .into_iter()
        .filter(|f| f.contains("Dummy") && f.ends_with(".flac"))
        .collect();
    assert_eq!(faixas.len(), 4, "a faixa entra na pasta do álbum: {faixas:#?}");
    assert!(faixas.iter().any(|f| f.contains("Glory Box")), "{faixas:#?}");
    let pastas: std::collections::BTreeSet<_> = faixas
        .iter()
        .map(|f| Path::new(f).parent().unwrap().to_path_buf())
        .collect();
    assert_eq!(pastas.len(), 1, "uma pasta só: {faixas:#?}");
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 4, "{:?}", p.no_celular());
}

/// O MusicBrainz do ensaio (sem internet): só conhece o Dummy, com as 4 faixas.
struct CatalogoDummy;

impl CatalogoDummy {
    fn lancamento() -> Value {
        let faixas: Vec<Value> = DUMMY
            .faixas
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"number": (i + 1).to_string(), "position": i + 1, "title": t}))
            .collect();
        json!({
            "id": "dummy-1994", "title": "Dummy", "status": "Official", "score": 100,
            "media": [{"position": 1, "track-count": faixas.len(), "tracks": faixas}],
        })
    }
}

impl core_pipeline::busca::faltando::Catalogo for CatalogoDummy {
    fn lancamento(&self, mbid: &str) -> Result<Option<Value>, String> {
        Ok((mbid == "dummy-1994").then(Self::lancamento))
    }
    fn buscar_lancamentos(&self, _artista: &str, album: &str) -> Result<Value, String> {
        let achados = if album.eq_ignore_ascii_case("dummy") {
            vec![Self::lancamento()]
        } else {
            vec![]
        };
        Ok(json!({ "releases": achados }))
    }
    fn buscar_artistas(&self, _nome: &str) -> Result<Value, String> {
        Ok(json!({ "artists": [] }))
    }
    fn grupos(&self, _artista_mbid: &str) -> Result<Value, String> {
        Ok(json!({ "release-groups": [] }))
    }
}

/// 16.8.11: FLAC falso vai para a quarentena com o laudo.
#[test]
fn flac_falso_vai_para_a_quarentena() {
    let p = Palco::montar("falso", &[FALSO]);
    // de fábrica o FLAC falso só ganha um aviso (como no Audiophile antigo); o 16.8 pede a quarentena
    p.motor
        .mudar_config(|c| c.esteira.quarentena_flac_falso = true)
        .unwrap();
    p.motor.esteira_ligar().unwrap();
    let id = p.pedir_album("Daft Punk Discovery");
    p.esperar_estado(&id, Estado::Quarentena);
    let ped = p.motor.pedido(&id).unwrap().unwrap();
    eprintln!("laudo: {:#}", ped.laudo);
    assert!(ped.laudo.to_string().to_lowercase().contains("perdas") || ped.laudo.get("espectro").is_some());
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 0, "nada da quarentena vai ao celular");
}

/// 16.8.13 e 14: revogar recusa a próxima chamada; com o canal desligado o app segue só como player.
#[test]
fn revogar_e_desligar() {
    let p = Palco::montar("revogar", &[]);
    assert_eq!(p.chamar(Operacao::Eu)["estado"], "permitido");
    assert!(p.motor.remoto().unwrap().servidor().revogar(&p.celular.id()));
    let e = p.rt.block_on(p.celular.chamar(Operacao::Estado)).unwrap_err();
    eprintln!("revogado: {e:?}");
    p.motor.remoto_desligar();
    p.motor.mudar_config(|c| c.rede.ligada = false).unwrap();
    assert!(p.motor.remoto().is_none());
    assert!(p.motor.buscar("qualquer", 5).is_ok(), "a biblioteca segue funcionando");
}

fn walk(p: &Path) -> Vec<String> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        let c = e.path();
        if c.is_dir() {
            v.extend(walk(&c));
        } else {
            v.push(c.to_string_lossy().replace('\\', "/"));
        }
    }
    v
}

// ---------------------------------------------------------------- estresse da esteira

/// Muitos pedidos do celular de uma vez (como quem pede uma lista inteira): todos chegam ao celular,
/// cada um uma vez, sem nenhum parado no meio.
#[test]
fn muitos_pedidos_de_uma_vez() {
    // um a mais do que as buscas juntas; cada pedido custa os 10 s entre buscas do app
    let nomes: Vec<(String, String)> = (0..4).map(|i| (format!("Banda {i}"), format!("Disco {i}"))).collect();
    let faixas: &[&str] = &["Um", "Dois"];
    let albuns: Vec<Album> = nomes
        .iter()
        .map(|(ar, al)| Album {
            artista: ar,
            album: al,
            ano: "2001",
            faixas,
            sem: &[],
            corte_hz: None,
            hires: false,
            marca: "",
        })
        .collect();
    let p = Palco::montar("muitos", &albuns);
    let t0 = Instant::now();
    let ids: Vec<String> = nomes
        .iter()
        .map(|(ar, al)| p.pedir_album(&format!("{ar} {al}")))
        .collect();
    let unicos: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unicos.len(), ids.len(), "um pedido para cada álbum: {ids:?}");
    for id in &ids {
        p.esperar_estado(id, Estado::Pronto);
    }
    eprintln!("4 álbuns prontos em {:.1} s", t0.elapsed().as_secs_f64());
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(p.opus_no_celular(), 8, "{:?}", p.no_celular());
    for id in &ids {
        p.esperar_estado(id, Estado::NoCelular);
    }
    let colecao = p.motor.config().esteira.colecao.clone();
    let flacs = walk(&colecao).into_iter().filter(|f| f.ends_with(".flac")).count();
    assert_eq!(flacs, 8, "nada duplicado na coleção: {:#?}", walk(&colecao));
}

/// O mesmo álbum pedido duas vezes seguidas (toque duplo, ou o celular e o PC): a coleção fica com uma
/// cópia só e os dois pedidos terminam.
#[test]
fn mesmo_album_pedido_duas_vezes() {
    let p = Palco::montar("duas-vezes", &[DUMMY]);
    let a = p.pedir_album("Portishead Dummy");
    let b = p.pedir_album("Portishead Dummy");
    assert_eq!(a, b, "o pedido repetido é o mesmo que já anda");
    let finais = [
        Estado::Pronto,
        Estado::Sincronizando,
        Estado::NoCelular,
        Estado::Cancelado,
        Estado::Erro,
        Estado::SemResultado,
    ];
    for id in [&a, &b] {
        ate(&format!("pedido {id} terminar"), || {
            finais.contains(&p.estado(id)).then_some(())
        });
    }
    eprintln!("estados: {:?} {:?}", p.estado(&a), p.estado(&b));
    for id in [&a, &b] {
        for e in p.motor.linha_do_tempo(id).unwrap() {
            eprintln!("  {id}: {:?} -> {:?}: {}", e.de, e.para, e.motivo);
        }
    }
    let colecao = p.motor.config().esteira.colecao.clone();
    let flacs: Vec<String> = walk(&colecao)
        .into_iter()
        .filter(|f| f.ends_with(".flac") && !f.contains("_substituidos"))
        .collect();
    assert_eq!(flacs.len(), 4, "uma cópia só na coleção: {flacs:#?}");
    p.sincronizar();
    assert_eq!(p.opus_no_celular(), 4, "{:?}", p.no_celular());
    assert!(!a.is_empty() && finais.contains(&p.estado(&a)));
}

/// Nomes com o que o Windows não aceita e escritas não latinas, de ponta a ponta até o celular.
#[test]
fn nomes_dificeis_chegam_ao_celular() {
    let dificil = Album {
        artista: "Sigur Rós",
        album: "Ágætis byrjun: Edição/Remaster? «Ao Vivo»",
        ano: "1999",
        faixas: &[
            "Svefn-g-englar",
            "Starálfur / Versão \"Longa\"",
            "アーティスト・トラック",
        ],
        sem: &[],
        corte_hz: None,
        hires: false,
        marca: "",
    };
    let p = Palco::montar("nomes", &[dificil]);
    let id = p.pedir_album("Sigur Rós Ágætis byrjun");
    p.esperar_estado(&id, Estado::Pronto);
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    let no_celular = p.no_celular();
    eprintln!("no celular: {no_celular:#?}");
    assert_eq!(p.opus_no_celular(), 3, "{no_celular:?}");
    p.esperar_estado(&id, Estado::NoCelular);
}

/// Uma faixa corrompida no álbum do par: o pedido termina (com o problema no laudo), não fica parado.
#[test]
fn faixa_corrompida_nao_trava_o_pedido() {
    let p = Palco::montar("corrompida", &[]);
    // grava o álbum no compartilhamento dos pares e estraga a 2ª faixa antes deles varrerem de novo
    let musica = p.dir.join("Musica");
    let pasta = gravar_album(&musica, &MEZZANINE);
    let alvo = std::fs::read_dir(&pasta)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|x| x.to_string_lossy().contains("02"))
        .unwrap();
    let bytes = std::fs::read(&alvo).unwrap();
    let mut estragado = bytes[..bytes.len() / 2].to_vec();
    estragado.extend(std::iter::repeat_n(0xAB, 4096));
    std::fs::write(&alvo, estragado).unwrap();
    for c in &p._pares {
        c.pedir(Pedido::Reescanear);
    }
    std::thread::sleep(Duration::from_secs(3));
    let id = p.pedir_album("Massive Attack Mezzanine");
    let finais = [
        Estado::Pronto,
        Estado::NoCelular,
        Estado::Sincronizando,
        Estado::Quarentena,
        Estado::Erro,
        Estado::SemResultado,
    ];
    let mut escolhido = false;
    ate("o pedido terminar", || {
        let e = p.estado(&id);
        if e == Estado::Escolhendo && !escolhido {
            let ped = p.motor.pedido(&id).unwrap()?;
            let c = ped.laudo["candidatos"][0]["id"].as_str()?.to_owned();
            p.chamar(Operacao::Escolher {
                id: id.clone(),
                candidato: c,
            });
            escolhido = true;
        }
        finais.contains(&e).then_some(())
    });
    let ped = p.motor.pedido(&id).unwrap().unwrap();
    for e in p.motor.linha_do_tempo(&id).unwrap() {
        eprintln!("  {:?} -> {:?}: {}", e.de, e.para, e.motivo);
    }
    // nunca entra na coleção (nem vai ao celular) um álbum com faixa estragada sem avisar
    let r = p.sincronizar();
    eprintln!("estado {:?}; no celular {:?}; {r:?}", ped.estado, p.no_celular());
    if matches!(ped.estado, Estado::Pronto | Estado::Sincronizando | Estado::NoCelular) {
        assert!(
            ped.laudo.to_string().contains("02"),
            "pronto sem dizer da faixa estragada: {:#}",
            ped.laudo
        );
    }
}

/// O PC fecha com vários pedidos andando ao mesmo tempo (baixando devagar) e abre de novo: todos chegam.
#[test]
fn fechar_com_varios_pedidos_andando() {
    let mut p = Palco::montar_com("varios-retomar", &[DUMMY, MEZZANINE], Some(96));
    let a = p.pedir_album("Portishead Dummy");
    let b = p.pedir_album("Massive Attack Mezzanine");
    let parcial = p.esperar_pela_metade(&a);
    eprintln!("fechando com {parcial} bytes baixados");
    p.reabrir_motor();
    for id in [&a, &b] {
        p.esperar_estado(id, Estado::Pronto);
    }
    let r = p.sincronizar();
    assert!(r.erros.is_empty(), "{r:?}");
    assert_eq!(p.opus_no_celular(), 7, "{:?}", p.no_celular());
}

/// Muitos prontos de uma vez para o celular (a primeira sincronia de uma coleção grande), depois o PC
/// tira mais que o limite: o celular não apaga sem confirmar, e apaga quando confirmado.
#[test]
fn sincronia_grande_e_remocao_retida() {
    let p = Palco::montar("sincronia-grande", &[]);
    let prontos = p.prontos();
    let total = 600;
    for i in 0..total {
        let pasta = prontos.join(format!("({}) Álbum {}", 1980 + i / 10 % 40, i / 10));
        std::fs::create_dir_all(&pasta).unwrap();
        let mut bytes = vec![0u8; 20_000];
        bytes[..8].copy_from_slice(&(i as u64).to_le_bytes());
        std::fs::write(pasta.join(format!("{:02} Faixa.opus", i % 10 + 1)), bytes).unwrap();
    }
    let t0 = Instant::now();
    let r = p.sincronizar();
    eprintln!("primeira sincronia: {r:?} em {:.1} s", t0.elapsed().as_secs_f64());
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert_eq!(p.opus_no_celular(), total);
    let r = p.sincronizar();
    // só os arquivinhos de estado do PC (.audiofilo/*.json) podem vir de novo
    assert!(r.bytes < 10_000 && r.iguais >= total, "nada de novo: {r:?}");
    // o PC tira 30 álbuns (300 arquivos): passa do limite, fica retido
    for i in 0..30 {
        std::fs::remove_dir_all(prontos.join(format!("({}) Álbum {}", 1980 + i % 40, i))).unwrap();
    }
    let r = p.sincronizar();
    eprintln!("remoção grande: {r:?}");
    assert_eq!(r.removidos, 0, "{r:?}");
    assert!(r.retidos >= 300, "{r:?}");
    assert_eq!(p.opus_no_celular(), total);
    let r =
        p.rt.block_on(sync::recepcao::sincronizar(
            &p.celular,
            &p.pasta_celular,
            true,
            &mut |_| {},
        ))
        .unwrap();
    assert_eq!(r.removidos, 300, "{r:?}");
    assert_eq!(p.opus_no_celular(), total - 300);
}
