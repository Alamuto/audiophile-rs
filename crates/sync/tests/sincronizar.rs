//! A sincronização de ponta a ponta: um PC falso que monta o manifesto dos prontos e um aparelho que
//! recebe numa pasta, só por IP local.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sync::aparelho::Cliente;
use sync::aparelhos::Aparelho;
use sync::manifesto::{self, Regras};
use sync::ponto::Rede;
use sync::protocolo::{ErroRemoto, Operacao, codigos};
use sync::recepcao::{self, Indice, MAX_REMOVER, Progresso, TRABALHO};
use sync::servidor::{ConfigServidor, Hub, Servidor};

struct PcFalso {
    prontos: PathBuf,
    servidos: Mutex<HashMap<String, (PathBuf, u64)>>,
    recebidos: Mutex<Vec<(usize, bool)>>,
    /// Corta o envio de arquivos depois de N bytes (simula a rede caindo).
    entregues: Mutex<HashMap<String, String>>,
    /// Pastas sendo escritas (pedido convertendo).
    ocupadas: Mutex<Vec<PathBuf>>,
    /// Só estas músicas (álbum parcial); vazio: tudo.
    so: Mutex<Vec<String>>,
    /// Como responde ao [`Operacao::Conferir`]: com o que há no disco, como um PC antigo, ou sem rede.
    confere: Mutex<Confere>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Confere {
    #[default]
    Disco,
    Antigo,
    Cai,
    /// Responde uma vez e some: a queda no meio de liberar espaço.
    CaiNoMeio,
}

impl Hub for PcFalso {
    fn atender(&self, _a: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        match op {
            Operacao::Manifesto { .. } => {
                let (mut albuns, extras, adiados) = manifesto::listar(
                    &self.prontos,
                    &Regras {
                        ocupadas: self.ocupadas.lock().unwrap().clone(),
                        ..Default::default()
                    },
                    i64::MAX / 2,
                );
                let so = self.so.lock().unwrap().clone();
                let no_pc: HashMap<String, usize> = albuns
                    .iter()
                    .map(|(p, v)| (p.clone(), v.iter().filter(|x| !x.rel.ends_with("jpg")).count()))
                    .collect();
                if !so.is_empty() {
                    for (_, v) in &mut albuns {
                        v.retain(|x| so.contains(&x.rel));
                    }
                    albuns.retain(|(_, v)| !v.is_empty());
                }
                let mut m = manifesto::montar(
                    albuns,
                    extras,
                    adiados,
                    |_, _| true,
                    |a| manifesto::hash_arquivo(&a.abs).ok(),
                );
                m.escolha = "x".into();
                // o PC de verdade lê artista e álbum das tags; aqui, da pasta "Artista/Álbum"
                for al in &mut m.albuns {
                    if let Some((ar, nome)) = al.pasta.split_once('/') {
                        let k = manifesto::chave_aproximada(ar, nome);
                        if so.is_empty() {
                            al.chave = k;
                        } else {
                            al.chave_parcial = k;
                            al.musicas_no_pc = no_pc.get(&al.pasta).copied();
                        }
                    }
                }
                *self.servidos.lock().unwrap() = m
                    .arquivos()
                    .map(|x| (x.hash.clone(), (self.prontos.join(&x.caminho), x.tamanho)))
                    .collect();
                Ok(serde_json::to_value(m).unwrap())
            }
            Operacao::Recebidos { arquivos, tudo } => {
                self.recebidos.lock().unwrap().push((arquivos.len(), tudo));
                let mut e = self.entregues.lock().unwrap();
                if tudo {
                    e.clear();
                }
                for a in arquivos {
                    e.insert(a.caminho, a.hash);
                }
                Ok(json!({"ok": true}))
            }
            Operacao::Conferir { arquivos } => {
                let modo = {
                    let mut c = self.confere.lock().unwrap();
                    if *c == Confere::CaiNoMeio {
                        std::mem::replace(&mut *c, Confere::Cai)
                    } else {
                        *c
                    }
                };
                match modo {
                    Confere::Disco | Confere::CaiNoMeio => {
                        let tem: Vec<bool> = arquivos
                            .iter()
                            .map(|a| manifesto::hash_arquivo(&self.prontos.join(&a.caminho)).is_ok_and(|h| h == a.hash))
                            .collect();
                        Ok(json!({ "tem": tem }))
                    }
                    Confere::Antigo => Err(ErroRemoto::novo(codigos::PEDIDO_INVALIDO, "unknown variant")),
                    Confere::Cai => Err(ErroRemoto::novo(codigos::INDISPONIVEL, "caiu")),
                }
            }
            _ => Err(ErroRemoto::novo(codigos::PROIBIDO, "x")),
        }
    }

    fn arquivo(&self, _a: &Aparelho, hash: &str) -> Option<(PathBuf, u64)> {
        self.servidos.lock().unwrap().get(hash).cloned()
    }
}

fn escrever(p: &Path, b: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}

/// Bytes de áudio falsos, grandes o bastante para vários pedaços.
fn audio(semente: u8, n: usize) -> Vec<u8> {
    (0..n)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(semente))
        .collect()
}

struct Cena {
    dir: PathBuf,
    pc: Servidor,
    hub: Arc<PcFalso>,
    ap: Cliente,
    celular: PathBuf,
}

async fn cena(nome: &str) -> Cena {
    let dir = std::env::temp_dir().join(format!("sincronizar-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prontos = dir.join("prontos");
    escrever(
        &prontos.join("Massive Attack/Mezzanine/01 Angel.opus"),
        &audio(1, 700_000),
    );
    escrever(
        &prontos.join("Massive Attack/Mezzanine/02 Risingson.opus"),
        &audio(2, 300_000),
    );
    escrever(&prontos.join("Massive Attack/Mezzanine/cover.jpg"), b"jpg");
    escrever(&prontos.join("Portishead/Dummy/01 Mysterons.opus"), &audio(3, 200_000));
    escrever(&prontos.join(".audiofilo/biblioteca.json"), b"{\"v\":1}");
    escrever(
        &prontos.join("Playlists/Estrada.m3u8"),
        b"#EXTM3U\nPortishead/Dummy/01 Mysterons.opus\n",
    );
    let hub = Arc::new(PcFalso {
        prontos,
        servidos: Default::default(),
        recebidos: Default::default(),
        entregues: Default::default(),
        ocupadas: Default::default(),
        so: Default::default(),
        confere: Default::default(),
    });
    let pc = Servidor::iniciar(
        ConfigServidor {
            chave: dir.join("pc.chave"),
            pareamento: dir.join("pareamento.json"),
            banco: dir.join("biblioteca.db"),
            nome: "PC".into(),
            rede: Rede::Loopback,
        },
        hub.clone(),
    )
    .await
    .unwrap();
    let ap = Cliente::abrir(sync::SecretKey::generate(), Rede::Loopback, pc.endereco(), None)
        .await
        .unwrap();
    ap.parear(&pc.convite(), "Pixel", "celular").await.unwrap();
    pc.permitir(&ap.id());
    let celular = dir.join("celular").join("Music");
    Cena {
        dir,
        pc,
        hub,
        ap,
        celular,
    }
}

impl Cena {
    async fn rodada(&self) -> recepcao::Relatorio {
        let mut ultimo = Progresso::default();
        let r = recepcao::sincronizar(&self.ap, &self.celular, false, &mut |p: &Progresso| ultimo = p.clone())
            .await
            .unwrap();
        assert_eq!(ultimo.arquivos_feitos, ultimo.arquivos, "{ultimo:?}");
        assert_eq!(ultimo.bytes_feitos, ultimo.bytes, "{ultimo:?}");
        assert_eq!(ultimo.albuns_feitos, ultimo.albuns, "{ultimo:?}");
        r
    }

    async fn fim(self) {
        self.ap.fechar().await;
        self.pc.fechar().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn mesmo(a: &Path, b: &Path) -> bool {
    std::fs::read(a).ok() == std::fs::read(b).ok()
}

#[tokio::test]
async fn primeira_rodada_traz_tudo_e_a_segunda_nada() {
    let c = cena("tudo").await;
    let r = c.rodada().await;
    assert_eq!(r.baixados, 6, "{r:?}");
    assert_eq!(r.albuns_novos, 2);
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    let p = &c.hub.prontos;
    for rel in [
        "Massive Attack/Mezzanine/01 Angel.opus",
        "Massive Attack/Mezzanine/02 Risingson.opus",
        "Massive Attack/Mezzanine/cover.jpg",
        "Portishead/Dummy/01 Mysterons.opus",
        ".audiofilo/biblioteca.json",
        "Playlists/Estrada.m3u8",
    ] {
        assert!(mesmo(&p.join(rel), &c.celular.join(rel)), "{rel}");
    }
    // nada pela metade sobrou
    let parcial = c.celular.join(TRABALHO).join("parcial");
    assert_eq!(std::fs::read_dir(&parcial).map(|d| d.count()).unwrap_or(0), 0);
    // o PC soube a cada álbum e no fim a lista inteira
    let rec = c.hub.recebidos.lock().unwrap().clone();
    assert_eq!(rec, vec![(3, false), (1, false), (6, true)]);
    assert_eq!(c.hub.entregues.lock().unwrap().len(), 6);
    // segunda rodada: nada a baixar
    let r = c.rodada().await;
    assert_eq!((r.baixados, r.iguais, r.bytes), (0, 6, 0));
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rodadas_ao_mesmo_tempo_nao_se_atrapalham() {
    // 1.0.4 no celular: o botão, a periódica, o "agora" e o aviso do PC abriam rodadas juntas; todas
    // gravavam na mesma parte, o hash não conferia e nada chegava
    let c = cena("juntas").await;
    let rodada = || async {
        recepcao::sincronizar(&c.ap, &c.celular, false, &mut |_: &Progresso| {})
            .await
            .unwrap()
    };
    let (a, b, d) = tokio::join!(rodada(), rodada(), rodada());
    for r in [&a, &b, &d] {
        assert!(r.erros.is_empty(), "{:?}", r.erros);
    }
    assert_eq!(a.baixados + b.baixados + d.baixados, 6, "{a:?} {b:?} {d:?}");
    let p = &c.hub.prontos;
    for rel in [
        "Massive Attack/Mezzanine/01 Angel.opus",
        "Massive Attack/Mezzanine/02 Risingson.opus",
        "Portishead/Dummy/01 Mysterons.opus",
    ] {
        assert!(mesmo(&p.join(rel), &c.celular.join(rel)), "{rel}");
    }
    c.fim().await;
}

#[tokio::test]
async fn retoma_a_parte_e_adota_o_que_ja_estava_la() {
    let c = cena("retoma").await;
    // o que chegou pelo Syncthing: mesmo arquivo, fora do índice
    let rel = "Portishead/Dummy/01 Mysterons.opus";
    escrever(&c.celular.join(rel), &std::fs::read(c.hub.prontos.join(rel)).unwrap());
    // meio Angel já baixado de uma rodada que caiu
    let angel = std::fs::read(c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus")).unwrap();
    let h = blake3::hash(&angel).to_hex().to_string();
    escrever(
        &c.celular.join(TRABALHO).join("parcial").join(format!("{h}.part")),
        &angel[..400_000],
    );
    let r = c.rodada().await;
    assert_eq!(r.adotados, 1, "{r:?}");
    assert_eq!(r.baixados, 5);
    // só o que faltava do Angel veio pela rede
    let total: u64 = [700_000u64, 300_000, 3, 7, 43].iter().sum::<u64>() - 400_000;
    assert_eq!(r.bytes, total);
    assert!(mesmo(
        &c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus"),
        &c.celular.join("Massive Attack/Mezzanine/01 Angel.opus")
    ));
    c.fim().await;
}

#[tokio::test]
async fn parte_estragada_e_baixada_de_novo() {
    let c = cena("estragada").await;
    let angel = std::fs::read(c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus")).unwrap();
    let h = blake3::hash(&angel).to_hex().to_string();
    let mut ruim = angel[..400_000].to_vec();
    ruim[1000] ^= 0xFF;
    escrever(
        &c.celular.join(TRABALHO).join("parcial").join(format!("{h}.part")),
        &ruim,
    );
    let r = c.rodada().await;
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    assert!(mesmo(
        &c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus"),
        &c.celular.join("Massive Attack/Mezzanine/01 Angel.opus")
    ));
    c.fim().await;
}

#[tokio::test]
async fn versao_melhor_guarda_a_antiga_e_removido_sai() {
    let c = cena("versao").await;
    c.rodada().await;
    // versão melhor do Mezzanine (E2E 8): o Angel muda
    escrever(
        &c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus"),
        &audio(9, 650_000),
    );
    // o Dummy foi apagado no PC (E2E 9)
    std::fs::remove_dir_all(c.hub.prontos.join("Portishead")).unwrap();
    let r = c.rodada().await;
    assert_eq!(r.baixados, 1, "{r:?}");
    assert_eq!(r.versionados, 1);
    assert_eq!(r.removidos, 1);
    assert!(mesmo(
        &c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus"),
        &c.celular.join("Massive Attack/Mezzanine/01 Angel.opus")
    ));
    assert!(!c.celular.join("Portishead").exists(), "pasta vazia também sai");
    let versoes = c.celular.join(TRABALHO).join("versoes");
    let dia = std::fs::read_dir(&versoes).unwrap().next().unwrap().unwrap().path();
    let antiga = dia.join("Massive Attack").join("Mezzanine").join("01 Angel.opus");
    assert_eq!(std::fs::read(antiga).unwrap(), audio(1, 700_000));
    assert!(
        !Indice::ler(&c.celular)
            .arquivos
            .contains_key("Portishead/Dummy/01 Mysterons.opus")
    );
    c.fim().await;
}

#[tokio::test]
async fn musica_do_usuario_nunca_sai_e_remocao_grande_espera() {
    let c = cena("trava").await;
    // música que já estava no celular (não veio do PC)
    let minha = c.celular.join("Minhas/gravacao.mp3");
    escrever(&minha, b"minha");
    c.rodada().await;
    assert!(minha.is_file());
    // finge que o índice tem mais que o limite de arquivos que somem
    let mut idx = Indice::ler(&c.celular);
    for i in 0..=MAX_REMOVER {
        idx.arquivos.insert(format!("Velho/{i}.opus"), (1, "h".into()));
    }
    std::fs::write(
        c.celular.join(TRABALHO).join("indice.json"),
        serde_json::to_vec(&idx).unwrap(),
    )
    .unwrap();
    let r = c.rodada().await;
    assert_eq!(r.retidos, MAX_REMOVER + 1);
    assert_eq!(r.removidos, 0);
    // confirmado: sai
    let r = recepcao::sincronizar(&c.ap, &c.celular, true, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!(r.retidos, 0);
    assert!(minha.is_file(), "o que não veio do PC nunca é tocado");
    c.fim().await;
}

#[tokio::test]
async fn sem_permissao_de_receber_nao_sincroniza() {
    let c = cena("permissao").await;
    c.pc.mudar_permissoes(&c.ap.id(), &[core_model::Permission::Request]);
    let e = recepcao::sincronizar(&c.ap, &c.celular, false, &mut |_: &Progresso| {})
        .await
        .unwrap_err();
    assert_eq!(e.codigo, codigos::PROIBIDO);
    // e um hash fora do manifesto nunca é servido
    c.pc.mudar_permissoes(&c.ap.id(), &[core_model::Permission::Receive]);
    let e = c.ap.abrir_arquivo(&"0".repeat(64), 0).await.unwrap_err();
    assert_eq!(e.codigo, codigos::NAO_ACHADO);
    c.fim().await;
}

#[tokio::test]
async fn vai_tudo_dos_prontos_como_o_syncthing() {
    let c = cena("syncthing").await;
    let p = &c.hub.prontos;
    // o que o Syncthing mandava e o manifesto antigo deixava de fora
    escrever(
        &p.join("Favoritas.m3u"),
        b"#EXTM3U
Portishead/Dummy/01 Mysterons.opus
",
    );
    escrever(&p.join("solto.opus"), &audio(5, 1000));
    escrever(
        &p.join("Massive Attack/Mezzanine/Mezzanine.m3u"),
        b"01 Angel.opus
",
    );
    escrever(&p.join(".audiofilo/estatisticas-pc.json"), b"{}");
    // e o que ele não mandava
    escrever(&p.join("Massive Attack/Mezzanine/03 Teardrop.part.opus"), b"meio");
    escrever(&p.join(".audiofilo/tmp/x.json"), b"{}");
    escrever(
        &p.join(".stignore"),
        b"*.part.*
",
    );
    let r = c.rodada().await;
    assert!(r.erros.is_empty(), "{:?}", r.erros);
    for rel in [
        "Favoritas.m3u",
        "solto.opus",
        "Massive Attack/Mezzanine/Mezzanine.m3u",
        ".audiofilo/estatisticas-pc.json",
    ] {
        assert!(mesmo(&p.join(rel), &c.celular.join(rel)), "{rel}");
    }
    for rel in [
        "Massive Attack/Mezzanine/03 Teardrop.part.opus",
        ".audiofilo/tmp/x.json",
        ".stignore",
    ] {
        assert!(!c.celular.join(rel).exists(), "{rel}");
    }
    c.fim().await;
}

#[tokio::test]
async fn album_sendo_regravado_nao_sai_do_celular() {
    let c = cena("regravado").await;
    c.rodada().await;
    let angel = c.celular.join("Massive Attack/Mezzanine/01 Angel.opus");
    assert!(angel.is_file());
    // o PC está convertendo a versão melhor: o álbum fica fora desta rodada
    c.hub
        .ocupadas
        .lock()
        .unwrap()
        .push(c.hub.prontos.join("Massive Attack/Mezzanine"));
    let r = c.rodada().await;
    assert_eq!(r.removidos, 0, "{r:?}");
    assert!(angel.is_file());
    assert!(
        Indice::ler(&c.celular)
            .arquivos
            .contains_key("Massive Attack/Mezzanine/01 Angel.opus")
    );
    // terminou: vem a versão nova
    c.hub.ocupadas.lock().unwrap().clear();
    escrever(
        &c.hub.prontos.join("Massive Attack/Mezzanine/01 Angel.opus"),
        &audio(7, 500_000),
    );
    let r = c.rodada().await;
    assert_eq!((r.baixados, r.versionados), (1, 1), "{r:?}");
    assert_eq!(std::fs::read(&angel).unwrap(), audio(7, 500_000));
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn album_que_o_aparelho_ja_tem_por_outro_caminho_nao_vem() {
    let c = cena("alheio").await;
    // o aparelho já tinha o Mezzanine noutra pasta, noutra conversão (veio do app antigo)
    escrever(&c.celular.join("Antigo/MASSIVE ATTACK - Mezzanine [1998]/a.mp3"), b"x");
    escrever(&c.celular.join("Antigo/MASSIVE ATTACK - Mezzanine [1998]/b.mp3"), b"y");
    let alheios = HashMap::from([(
        manifesto::chave_aproximada("Massive Attack", "Mezzanine (Remastered)"),
        2usize,
    )]);
    let r = recepcao::sincronizar_reconhecendo(&c.ap, &c.celular, false, &alheios, None, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!(r.ja_no_aparelho, 1);
    assert!(!c.celular.join("Massive Attack/Mezzanine/01 Angel.opus").exists());
    // o resto vem normalmente, e o que já estava fica intocado
    assert!(c.celular.join("Portishead/Dummy/01 Mysterons.opus").exists());
    assert!(
        c.celular
            .join("Antigo/MASSIVE ATTACK - Mezzanine [1998]/a.mp3")
            .exists()
    );
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn album_incompleto_no_aparelho_vem_inteiro() {
    let c = cena("incompleto").await;
    let alheios = HashMap::from([(manifesto::chave_aproximada("Massive Attack", "Mezzanine"), 1usize)]);
    let r = recepcao::sincronizar_reconhecendo(&c.ap, &c.celular, false, &alheios, None, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!(r.ja_no_aparelho, 0);
    assert!(c.celular.join("Massive Attack/Mezzanine/01 Angel.opus").exists());
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn copia_repetida_que_nos_pusemos_sai_para_as_versoes() {
    let c = cena("repetida").await;
    c.rodada().await; // a versão de antes da correção mandou o Mezzanine de novo
    let angel = c.celular.join("Massive Attack/Mezzanine/01 Angel.opus");
    assert!(angel.exists());
    let alheios = HashMap::from([(manifesto::chave_aproximada("Massive Attack", "Mezzanine"), 2usize)]);
    let r = recepcao::sincronizar_reconhecendo(&c.ap, &c.celular, false, &alheios, None, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!((r.ja_no_aparelho, r.duplicatas_tiradas), (1, 3));
    assert!(!angel.exists());
    assert!(
        !Indice::ler(&c.celular)
            .arquivos
            .keys()
            .any(|k| k.starts_with("Massive Attack/"))
    );
    // guardada nas versões, não apagada
    let versoes = c.celular.join(TRABALHO).join("versoes");
    assert!(std::fs::read_dir(&versoes).unwrap().next().is_some());
    c.fim().await;
}

#[test]
fn chave_aproximada_ignora_o_que_nao_identifica_o_disco() {
    let k = manifesto::chave_aproximada;
    assert_eq!(
        k("The Beatles", "Abbey Road (Remastered 2009)"),
        k("Beatles", "Abbey Road")
    );
    assert_eq!(k("AC/DC", "Back in Black"), k("ACDC", "Back In Black [Deluxe]"));
    assert_eq!(k("Raul Seixas", "Gitâ"), k("raul seixas", "Gita"));
    assert_ne!(k("Radiohead", "OK Computer"), k("Radiohead", "Kid A"));
    assert_eq!(k("Qualquer", ""), "");
}

/// A escolha mudou no meio do recebimento: a rodada para, nada sai do aparelho, e a seguinte não baixa de novo
/// o que já chegou.
#[tokio::test(flavor = "multi_thread")]
async fn escolha_mudada_no_meio_para_e_continua_sem_repetir() {
    let c = cena("interrompe").await;
    c.rodada().await;
    for i in 0..12 {
        escrever(
            &c.hub.prontos.join(format!("Novo/Disco {i:02}/01 x.opus")),
            &audio(i + 10, 400_000),
        );
    }
    let raiz = c.celular.clone();
    let r = recepcao::sincronizar(&c.ap, &c.celular, false, &mut |p: &Progresso| {
        if p.albuns_feitos == 3 {
            recepcao::interromper(&raiz);
        }
    })
    .await
    .unwrap();
    assert!(r.interrompida, "{r:?}");
    assert!(r.baixados >= 3 && r.removidos == 0);
    // a escolha nova deixa só dois dos discos novos, o primeiro já recebido
    *c.hub.so.lock().unwrap() = vec!["Novo/Disco 00/01 x.opus".into(), "Novo/Disco 11/01 x.opus".into()];
    let r2 = recepcao::sincronizar(&c.ap, &c.celular, false, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert!(!r2.interrompida);
    assert!(r2.baixados <= 1, "o que já chegou não vem de novo: {r2:?}");
    assert!(c.celular.join("Novo/Disco 00/01 x.opus").is_file());
    assert!(mesmo(
        &c.celular.join("Novo/Disco 11/01 x.opus"),
        &c.hub.prontos.join("Novo/Disco 11/01 x.opus")
    ));
    assert!(!c.celular.join("Novo/Disco 01").exists());
    // sem sobras de partes
    let partes = std::fs::read_dir(c.celular.join(TRABALHO).join("parcial"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(partes, 0);
    // um pedido de parar sem rodada não atrapalha a próxima
    recepcao::interromper(&c.celular);
    assert!(!c.rodada().await.interrompida);
    c.fim().await;
}

/// Do disco de duas músicas, só uma foi escolhida: quem tem o disco todo por outro caminho não recebe de novo;
/// quem tem só uma faixa dele recebe.
#[tokio::test(flavor = "multi_thread")]
async fn album_parcial_so_e_dispensado_por_quem_tem_o_disco_todo() {
    let c = cena("parcial").await;
    *c.hub.so.lock().unwrap() = vec!["Massive Attack/Mezzanine/02 Risingson.opus".into()];
    let chave = manifesto::chave_aproximada("Massive Attack", "Mezzanine");
    let alheios = |n: usize| HashMap::from([(chave.clone(), n)]);
    let r = recepcao::sincronizar_reconhecendo(&c.ap, &c.celular, false, &alheios(2), None, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!((r.ja_no_aparelho, r.albuns_novos), (1, 0));
    let r = recepcao::sincronizar_reconhecendo(&c.ap, &c.celular, false, &alheios(1), None, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!((r.ja_no_aparelho, r.albuns_novos), (0, 1));
    assert!(c.celular.join("Massive Attack/Mezzanine/02 Risingson.opus").is_file());
    assert!(!c.celular.join("Massive Attack/Mezzanine/01 Angel.opus").exists());
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn so_sai_o_que_o_pc_confirma_ter() {
    let c = cena("confere").await;
    c.rodada().await;
    let so_portishead = vec!["Portishead/Dummy/01 Mysterons.opus".to_owned()];
    let angel = c.celular.join("Massive Attack/Mezzanine/01 Angel.opus");
    let risingson = c.celular.join("Massive Attack/Mezzanine/02 Risingson.opus");

    // sem resposta do PC na hora de conferir: nada sai
    *c.hub.so.lock().unwrap() = so_portishead.clone();
    *c.hub.confere.lock().unwrap() = Confere::Cai;
    let e = recepcao::sincronizar(&c.ap, &c.celular, false, &mut |_: &Progresso| {}).await;
    assert!(e.is_err());
    assert!(angel.is_file() && risingson.is_file());

    // uma foi mudada no celular: fica, e não é mais nossa; a outra o PC tem igual: sai
    *c.hub.confere.lock().unwrap() = Confere::Disco;
    escrever(&risingson, b"etiqueta nova");
    let r = recepcao::sincronizar(&c.ap, &c.celular, false, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert!(!angel.exists() && risingson.is_file());
    assert_eq!(r.mantidos, 1);
    assert!(r.bytes_removidos >= 700_000);
    assert!(!Indice::ler(&c.celular).arquivos.keys().any(|k| k.contains("Risingson")));
    // e na rodada seguinte continua lá
    recepcao::sincronizar(&c.ap, &c.celular, true, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert!(risingson.is_file());
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn queda_no_meio_de_liberar_espaco_nao_perde_nada() {
    let c = cena("queda").await;
    const N: usize = 100;
    let nome = |i: usize| format!("Grande/Disco/{i:03}.opus");
    for i in 0..N {
        escrever(&c.hub.prontos.join(nome(i)), &audio(i as u8, 5_000));
    }
    c.rodada().await;
    // o que é do dono fica na mesma pasta, e o PC nunca ouviu falar
    let do_dono = c.celular.join("Grande/Disco/meu.opus");
    escrever(&do_dono, b"meu");
    *c.hub.so.lock().unwrap() = vec!["Portishead/Dummy/01 Mysterons.opus".to_owned()];
    let sim = || recepcao::Remocao::DaEscolha {
        escolha: "x".into(),
        arquivos: 1000,
    };
    *c.hub.confere.lock().unwrap() = Confere::CaiNoMeio;
    let e = recepcao::sincronizar(&c.ap, &c.celular, sim(), &mut |_: &Progresso| {}).await;
    assert!(e.is_err());
    let aqui = |i: usize| c.celular.join(nome(i)).is_file();
    let ficaram = (0..N).filter(|&i| aqui(i)).count();
    assert!(ficaram > 0 && ficaram < N, "parou no meio: {ficaram}");
    // o índice conta a verdade: o que ainda está aqui continua nele, e o que saiu está igual no PC
    let indice = Indice::ler(&c.celular);
    for i in 0..N {
        assert_eq!(aqui(i), indice.arquivos.contains_key(&nome(i)), "{i}");
        assert!(aqui(i) || c.hub.prontos.join(nome(i)).is_file(), "{i} sumiu dos dois");
    }
    // a rede volta: termina o que faltava, e o do dono continua
    *c.hub.confere.lock().unwrap() = Confere::Disco;
    recepcao::sincronizar(&c.ap, &c.celular, sim(), &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!((0..N).filter(|&i| aqui(i)).count(), 0);
    assert!(do_dono.is_file());
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pc_antigo_que_nao_confere_continua_como_era() {
    let c = cena("antigo").await;
    c.rodada().await;
    *c.hub.confere.lock().unwrap() = Confere::Antigo;
    *c.hub.so.lock().unwrap() = vec!["Portishead/Dummy/01 Mysterons.opus".to_owned()];
    let r = c.rodada().await;
    assert_eq!((r.removidos, r.mantidos), (3, 0));
    c.fim().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn muitos_que_o_pc_nao_tem_so_saem_com_o_segundo_sim() {
    let c = cena("sumiu").await;
    for i in 0..=MAX_REMOVER {
        escrever(&c.hub.prontos.join(format!("Velho/Disco/{i}.opus")), &[i as u8; 64]);
    }
    c.rodada().await;
    let ultimo = c.celular.join(format!("Velho/Disco/{MAX_REMOVER}.opus"));
    std::fs::remove_dir_all(c.hub.prontos.join("Velho")).unwrap();
    // confirmado na prévia da escolha, mas o PC não tem mais: fica tudo
    let sim = recepcao::Remocao::DaEscolha {
        escolha: "x".into(),
        arquivos: 1000,
    };
    let r = recepcao::sincronizar(&c.ap, &c.celular, sim, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!((r.removidos, r.mantidos), (0, MAX_REMOVER + 1), "{r:?}");
    assert!(ultimo.is_file());
    // a pessoa manda tirar mesmo assim: vai para as versões, não some
    let r = recepcao::sincronizar(&c.ap, &c.celular, true, &mut |_: &Progresso| {})
        .await
        .unwrap();
    assert_eq!((r.removidos, r.bytes_removidos), (MAX_REMOVER + 1, 0), "{r:?}");
    assert!(!ultimo.exists());
    let dia = std::fs::read_dir(c.celular.join(TRABALHO).join("versoes"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert!(dia.path().join(format!("Velho/Disco/{MAX_REMOVER}.opus")).is_file());
    c.fim().await;
}
