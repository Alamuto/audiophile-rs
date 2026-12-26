//! O canal de ponta a ponta: PC e aparelho no mesmo processo, só por IP local (sem internet).
//! Os casos são os do `test_hub_pairing.py`, `test_hub_api.py` (acesso) e `test_mailbox.py`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use core_model::Permission;
use serde_json::{Value, json};
use sync::aparelho::{Cliente, Fila};
use sync::aparelhos::{Aparelho, EstadoAparelho};
use sync::pareamento::Convite;
use sync::ponto::Rede;
use sync::protocolo::{Chamada, ErroRemoto, Operacao, codigos};
use sync::servidor::{Aviso, ConfigServidor, Hub, RITMO_POR_MINUTO, Servidor};

#[derive(Default)]
struct HubFalso {
    chamadas: AtomicUsize,
    avisos: Mutex<Vec<Aviso>>,
    /// Faz `pedir` falhar como "Soulseek fora" (vale repetir).
    soulseek_fora: std::sync::atomic::AtomicBool,
}

impl Hub for HubFalso {
    fn atender(&self, aparelho: &Aparelho, op: Operacao) -> Result<Value, ErroRemoto> {
        self.chamadas.fetch_add(1, Ordering::SeqCst);
        match op {
            Operacao::Estado => Ok(json!({"ok": true, "quem": aparelho.nome})),
            Operacao::Pedir { consulta, .. } => {
                if self.soulseek_fora.load(Ordering::SeqCst) {
                    return Err(ErroRemoto::novo(codigos::SOULSEEK, "Soulseek desconectado").repetivel(Some(30)));
                }
                Ok(json!({"id": format!("p{}", self.chamadas.load(Ordering::SeqCst)), "consulta": consulta}))
            }
            Operacao::Cancelar { id } if id == "nao-existe" => Err(ErroRemoto::novo(codigos::NAO_ACHADO, "pedido")),
            _ => Ok(json!({"feito": op.nome()})),
        }
    }

    fn aviso(&self, a: Aviso) {
        self.avisos.lock().unwrap().push(a);
    }
}

struct Cena {
    dir: PathBuf,
    hub: Arc<HubFalso>,
    pc: Servidor,
}

async fn cena(nome: &str) -> Cena {
    let dir = std::env::temp_dir().join(format!("canal-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let hub = Arc::new(HubFalso::default());
    let pc = Servidor::iniciar(
        ConfigServidor {
            chave: dir.join("pc.chave"),
            pareamento: dir.join("pareamento.json"),
            banco: dir.join("biblioteca.db"),
            nome: "PC de teste".into(),
            rede: Rede::Loopback,
        },
        hub.clone(),
    )
    .await
    .unwrap();
    Cena { dir, hub, pc }
}

impl Cena {
    async fn aparelho(&self, nome: &str) -> Cliente {
        let chave = sync::ponto::chave(&self.dir.join(format!("{nome}.chave"))).unwrap();
        Cliente::abrir(
            chave,
            Rede::Loopback,
            self.pc.endereco(),
            Some(&self.dir.join(format!("{nome}.fila.json"))),
        )
        .await
        .unwrap()
    }

    async fn pareado(&self, nome: &str) -> Cliente {
        let c = self.aparelho(nome).await;
        c.parear(&self.pc.convite(), nome, "celular").await.unwrap();
        assert!(self.pc.permitir(&c.id()));
        c
    }

    async fn fim(self) {
        self.pc.fechar().await;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn codigo(r: Result<Value, ErroRemoto>) -> String {
    r.err().map(|e| e.codigo).unwrap_or_else(|| "ok".into())
}

#[tokio::test]
async fn pareamento_pendente_permitir_e_eu() {
    let c = cena("parear").await;
    let ap = c.aparelho("pixel").await;
    // chave desconhecida: só saúde e parear
    let s = ap.chamar(Operacao::Saude).await.unwrap();
    assert_eq!(s["nome_pc"], "PC de teste");
    assert_eq!(codigo(ap.chamar(Operacao::Estado).await), codigos::DESCONHECIDO);
    assert_eq!(codigo(ap.chamar(Operacao::Eu).await), codigos::DESCONHECIDO);
    // código errado
    let mut errado = c.pc.convite();
    errado.codigo = if errado.codigo == "000000" {
        "111111".into()
    } else {
        "000000".into()
    };
    assert_eq!(
        codigo(ap.parear(&errado, "Pixel", "celular").await),
        codigos::CODIGO_ERRADO
    );
    // certo: pendente e o PC é avisado
    let convite = c.pc.convite();
    let r = ap.parear(&convite, "  Pixel   9 ", "celular").await.unwrap();
    assert_eq!(r["estado"], "pendente");
    assert_eq!(r["nome_pc"], "PC de teste");
    assert!(matches!(&c.hub.avisos.lock().unwrap()[..], [Aviso::Pareou(a), ..] if a.nome == "Pixel 9"));
    // o código foi usado: outro aparelho com o mesmo código não entra
    let outro = c.aparelho("intruso").await;
    assert_eq!(
        codigo(outro.parear(&convite, "x", "celular").await),
        codigos::CODIGO_ERRADO
    );
    // pendente só pode "eu"
    assert_eq!(codigo(ap.chamar(Operacao::Estado).await), codigos::NAO_APROVADO);
    let eu = ap.chamar(Operacao::Eu).await.unwrap();
    assert_eq!(eu["estado"], "pendente");
    // a versão do protocolo vai no `eu`: com ela o celular sabe quem tem de atualizar
    assert_eq!(eu["api"], sync::protocolo::VERSAO);
    assert_eq!(sync::protocolo::quem_atualiza(eu["api"].as_u64()), None);
    // permitir vale na próxima chamada, sem reconectar
    assert!(c.pc.permitir(&ap.id()));
    assert_eq!(ap.chamar(Operacao::Estado).await.unwrap()["quem"], "Pixel 9");
    assert_eq!(
        ap.chamar(Operacao::Eu).await.unwrap()["permissoes"],
        json!(["pedir", "controlar", "receber", "ouvir"])
    );
    let lista = c.pc.aparelhos();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].estado, EstadoAparelho::Permitido);
    assert!(lista[0].visto.is_some());
    ap.fechar().await;
    outro.fechar().await;
    c.fim().await;
}

#[tokio::test]
async fn permissoes_so_pc_e_revogar() {
    let c = cena("revogar").await;
    let ap = c.pareado("pixel").await;
    assert_eq!(codigo(ap.chamar(Operacao::Manifesto { livre: None }).await), "ok");
    // tirar "receber"
    assert!(c.pc.mudar_permissoes(&ap.id(), &[Permission::Request]));
    assert_eq!(
        codigo(ap.chamar(Operacao::Manifesto { livre: None }).await),
        codigos::PROIBIDO
    );
    assert_eq!(codigo(ap.chamar(Operacao::Tocar).await), codigos::PROIBIDO);
    assert_eq!(codigo(ap.chamar(Operacao::Estado).await), "ok");
    // o que é só do PC nunca passa
    assert_eq!(codigo(ap.chamar(Operacao::Aparelhos).await), codigos::PROIBIDO);
    assert_eq!(codigo(ap.chamar(Operacao::ConfirmarRemocao).await), codigos::PROIBIDO);
    // revogar: a próxima chamada é recusada (E2E 13)
    assert!(c.pc.revogar(&ap.id()));
    assert_eq!(codigo(ap.chamar(Operacao::Estado).await), codigos::REVOGADO);
    assert_eq!(codigo(ap.chamar(Operacao::Eu).await), codigos::REVOGADO);
    // parear de novo volta a pendente
    let r = ap.parear(&c.pc.convite(), "Pixel", "celular").await.unwrap();
    assert_eq!(r["estado"], "pendente");
    assert_eq!(codigo(ap.chamar(Operacao::Estado).await), codigos::NAO_APROVADO);
    // permitido que pareia de novo continua permitido, com as permissões que tinha
    c.pc.permitir(&ap.id());
    c.pc.mudar_permissoes(&ap.id(), &[Permission::Request]);
    let r = ap.parear(&c.pc.convite(), "Pixel", "celular").await.unwrap();
    assert_eq!(r["estado"], "permitido");
    assert_eq!(ap.chamar(Operacao::Eu).await.unwrap()["permissoes"], json!(["pedir"]));
    // esquecer tira da lista
    assert!(c.pc.esquecer(&ap.id()));
    assert!(c.pc.aparelhos().is_empty());
    assert_eq!(codigo(ap.chamar(Operacao::Estado).await), codigos::DESCONHECIDO);
    ap.fechar().await;
    c.fim().await;
}

#[tokio::test]
async fn limite_de_ritmo_por_aparelho() {
    let c = cena("ritmo").await;
    let a = c.pareado("a").await;
    let b = c.pareado("b").await;
    for _ in 0..RITMO_POR_MINUTO {
        a.chamar(Operacao::Estado).await.unwrap();
    }
    let e = a.chamar(Operacao::Estado).await.unwrap_err();
    assert_eq!(e.codigo, codigos::RITMO);
    assert!(e.repetir && e.depois.is_some_and(|d| d >= 1));
    // o outro aparelho não sofre
    assert_eq!(codigo(b.chamar(Operacao::Estado).await), "ok");
    // a sincronização não conta
    assert_eq!(codigo(a.chamar(Operacao::Manifesto { livre: None }).await), "ok");
    a.fechar().await;
    b.fechar().await;
    c.fim().await;
}

#[tokio::test]
async fn fila_sem_rede_processa_uma_vez() {
    let c = cena("fila").await;
    let ap = c.pareado("pixel").await;
    let ch = Chamada {
        fila: Some("fila-000000000001".into()),
        rastro: None,
        feita: Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64,
        ),
        op: Operacao::Pedir {
            candidato: None,
            consulta: Some("Mezzanine".into()),
            tipo: Default::default(),
            auto: None,
            wishlist: false,
            permitir_perdas: false,
            no_celular: false,
            chave: None,
        },
    };
    let r1 = ap.chamar_inteira(&ch).await.unwrap();
    let r2 = ap.chamar_inteira(&ch).await.unwrap();
    assert_eq!(r1, r2, "a mesma resposta guardada");
    assert_eq!(c.hub.chamadas.load(Ordering::SeqCst), 1, "processado uma vez só");
    // erro definitivo também fica marcado
    let cancelar = Chamada {
        fila: Some("fila-000000000002".into()),
        rastro: None,
        feita: ch.feita,
        op: Operacao::Cancelar {
            id: "nao-existe".into(),
        },
    };
    assert_eq!(codigo(ap.chamar_inteira(&cancelar).await), codigos::NAO_ACHADO);
    assert_eq!(codigo(ap.chamar_inteira(&cancelar).await), codigos::NAO_ACHADO);
    assert_eq!(c.hub.chamadas.load(Ordering::SeqCst), 2);
    // erro que vale repetir não marca: chega de novo depois e é feito
    c.hub.soulseek_fora.store(true, Ordering::SeqCst);
    let p3 = Chamada {
        fila: Some("fila-000000000003".into()),
        rastro: None,
        ..ch.clone()
    };
    assert_eq!(codigo(ap.chamar_inteira(&p3).await), codigos::SOULSEEK);
    c.hub.soulseek_fora.store(false, Ordering::SeqCst);
    assert_eq!(codigo(ap.chamar_inteira(&p3).await), "ok");
    // vencido (mais de 14 dias), ID inválido, operação que não muda nada
    let velho = Chamada {
        fila: Some("fila-000000000004".into()),
        rastro: None,
        feita: Some(1),
        ..ch.clone()
    };
    assert_eq!(codigo(ap.chamar_inteira(&velho).await), codigos::VENCIDO);
    let curto = Chamada {
        fila: Some("x".into()),
        rastro: None,
        ..ch.clone()
    };
    assert_eq!(codigo(ap.chamar_inteira(&curto).await), codigos::PEDIDO_INVALIDO);
    let leitura = Chamada {
        fila: Some("fila-000000000005".into()),
        rastro: None,
        feita: ch.feita,
        op: Operacao::Estado,
    };
    assert_eq!(codigo(ap.chamar_inteira(&leitura).await), codigos::PEDIDO_INVALIDO);
    ap.fechar().await;
    c.fim().await;
}

#[tokio::test]
async fn fila_do_aparelho_sai_quando_o_canal_volta() {
    let c = cena("fila2").await;
    let arquivo = c.dir.join("pixel.fila.json");
    // o aparelho guardou dois pedidos sem rede (o app fechou e abriu de novo: está no arquivo)
    {
        let mut f = Fila::abrir(Some(&arquivo));
        assert!(f.por(Operacao::Estado).is_none(), "leitura não entra na fila");
        f.por(Operacao::Cancelar { id: "p9".into() }).unwrap();
        f.por(Operacao::ParaWishlist { id: "p8".into() }).unwrap();
    }
    let ap = c.pareado("pixel").await;
    assert_eq!(ap.fila().len(), 2);
    let entregues = ap.esvaziar_fila().await;
    assert_eq!(entregues.len(), 2);
    assert!(entregues.iter().all(|e| e.resultado.is_ok()));
    assert!(ap.fila().is_empty());
    assert!(
        Fila::abrir(Some(&arquivo)).itens().is_empty(),
        "o arquivo também esvaziou"
    );
    ap.fechar().await;
    c.fim().await;
}

/// O endereço local do PC em IPv4 é um só, o do soquete IPv4, e atende. A porta do soquete IPv6 saía como
/// `127.0.0.1` também, e quem discava só ela não achava o PC nunca.
#[tokio::test]
async fn endereco_local_do_pc_atende() {
    let c = cena("endereco").await;
    let pc = c.pc.endereco();
    let v4: Vec<_> = pc.ip_addrs().filter(|a| a.ip().is_loopback() && a.is_ipv4()).collect();
    assert_eq!(v4.len(), 1, "{pc:?}");
    let so_ele = sync::EndpointAddr::new(pc.id).with_ip_addr(*v4[0]);
    let ap = Cliente::abrir(sync::SecretKey::generate(), Rede::Loopback, so_ele, None)
        .await
        .unwrap();
    ap.parear(&c.pc.convite(), "celular", "celular").await.unwrap();
    ap.fechar().await;
    c.fim().await;
}

/// O PC some por várias tentativas (o ponto do aparelho é refeito no meio) e volta: conecta sozinho, com a
/// mesma identidade.
#[tokio::test]
async fn ponto_refeito_depois_de_falhas_continua_o_mesmo_aparelho() {
    let c = cena("refeito").await;
    c.pareado("celular").await.fechar().await;
    // de novo, com um endereço em que o PC não atende
    let certo = c.pc.endereco();
    let chave = sync::ponto::chave(&c.dir.join("celular.chave")).unwrap();
    let errado = sync::EndpointAddr::new(certo.id).with_ip_addr("127.0.0.1:9".parse().unwrap());
    let ap = Cliente::abrir(chave, Rede::Loopback, errado, None)
        .await
        .unwrap()
        .com_espera(std::time::Duration::from_millis(400));
    let id = ap.id();
    for _ in 0..4 {
        assert_eq!(codigo(ap.chamar(Operacao::Eu).await), codigos::INDISPONIVEL);
    }
    assert!(ap.pontos_refeitos() >= 1);
    ap.usar_enderecos(&[*certo.ip_addrs().find(|a| a.ip().is_loopback() && a.is_ipv4()).unwrap()])
        .await;
    // como o app, insiste: os 400 ms por tentativa podem não bastar numa máquina ocupada
    let prazo = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let v = loop {
        match ap.chamar(Operacao::Eu).await {
            Ok(v) => break v,
            Err(e) if std::time::Instant::now() >= prazo => panic!("não voltou em 20 s: {e:?}"),
            Err(_) => {}
        }
    };
    assert_eq!(v["estado"], "permitido");
    assert_eq!(ap.id(), id);
    ap.fechar().await;
    c.fim().await;
}

/// Celular real na 2.1.0, no 4G (relato 9, 22/12): uma tentativa que passava do prazo de "refazer o ponto" (10× a
/// espera) entrava num laço que refazia o ponto a cada ~50 ms, para sempre. Nenhum ponto vivia o bastante para
/// achar o PC, o prazo da tentativa recomeçava a cada volta e a chamada nunca voltava ("Conectando" sem fim).
/// Avisos de rede seguidos (o 4G oscilando) mantêm a tentativa viva até lá.
#[tokio::test]
async fn tentativa_longa_nao_refaz_o_ponto_sem_parar() {
    use std::time::{Duration, Instant};
    let pc = sync::SecretKey::generate().public();
    let longe = sync::EndpointAddr::new(pc).with_ip_addr("127.0.0.1:9".parse().unwrap());
    let ap = Arc::new(
        Cliente::abrir(sync::SecretKey::generate(), Rede::Loopback, longe, None)
            .await
            .unwrap()
            .com_espera(Duration::from_millis(400)),
    );
    // o 4G oscilando: um aviso de rede a cada 150 ms por 6 s (passa dos 10 × 400 ms)
    let avisos = {
        let ap = ap.clone();
        tokio::spawn(async move {
            let fim = Instant::now() + Duration::from_secs(6);
            while Instant::now() < fim {
                ap.rede_mudou().await;
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
    };
    let chamada = {
        let ap = ap.clone();
        tokio::spawn(async move { ap.chamar(Operacao::Eu).await })
    };
    avisos.await.unwrap();
    // a rede sossegou: a tentativa tem de acabar logo (antes: nunca acabava)
    let r = tokio::time::timeout(Duration::from_secs(5), chamada).await;
    let refeitos = ap.pontos_refeitos();
    let r = r.expect("a chamada ficou presa no laço de refazer o ponto").unwrap();
    assert_eq!(codigo(r), codigos::INDISPONIVEL);
    assert!(refeitos < 20, "o ponto foi refeito {refeitos} vezes");
}

#[tokio::test]
async fn fila_guarda_quando_o_pc_nao_responde() {
    let dir = std::env::temp_dir().join(format!("canal-semrede-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // um PC que não existe (porta fechada)
    let pc = sync::SecretKey::generate().public();
    let endereco = sync::EndpointAddr::new(pc).with_ip_addr("127.0.0.1:9".parse().unwrap());
    let ap = Cliente::abrir(
        sync::SecretKey::generate(),
        Rede::Loopback,
        endereco,
        Some(&dir.join("fila.json")),
    )
    .await
    .unwrap()
    .com_espera(std::time::Duration::from_secs(2));
    let r = ap
        .chamar_ou_enfileirar(Operacao::Cancelar { id: "p1".into() })
        .await
        .unwrap();
    assert!(r.is_err(), "ficou na fila");
    let e = ap.chamar_ou_enfileirar(Operacao::Estado).await.unwrap_err();
    assert_eq!(e.codigo, codigos::INDISPONIVEL);
    assert_eq!(ap.fila().len(), 1);
    ap.fechar().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn eventos_com_retomada() {
    let c = cena("eventos").await;
    let ap = c.pareado("pixel").await;
    let s1 =
        c.pc.publicar(&json!({"tipo": "pedido", "id": "p1", "estado": "baixando"}));
    let s2 =
        c.pc.publicar(&json!({"tipo": "pedido", "id": "p1", "estado": "verificando"}));
    // retoma depois de s1: recebe só s2, e depois um novo publicado com o fluxo aberto
    let pc = &c.pc;
    let mut vistos = Vec::new();
    let publicador = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        pc.publicar(&json!({"tipo": "pedido", "id": "p1", "estado": "pronto"}))
    };
    let (ultimo, s3) = tokio::join!(
        ap.eventos(
            s1,
            |ini| assert!(!ini.recarregar),
            |e| {
                vistos.push((e.seq, e.dados["estado"].as_str().unwrap_or("").to_string()));
                vistos.len() < 2
            }
        ),
        publicador
    );
    assert_eq!(vistos, vec![(s2, "verificando".into()), (s3, "pronto".into())]);
    assert_eq!(ultimo.unwrap(), s3);
    // o PC lembra até onde o aparelho leu
    let a = c.pc.aparelhos().into_iter().next().unwrap();
    assert!(a.cursor >= s2);
    // sem permissão de pedir: recusado
    c.pc.mudar_permissoes(&ap.id(), &[Permission::Receive]);
    let e = ap.eventos(0, |_| {}, |_| true).await.unwrap_err();
    assert_eq!(e.codigo, codigos::PROIBIDO);
    ap.fechar().await;
    c.fim().await;
}

#[tokio::test]
async fn convite_do_qr_tem_a_chave_do_pc() {
    let c = cena("qr").await;
    let conv = c.pc.convite();
    assert_eq!(conv.pc, c.pc.id());
    assert_eq!(Convite::ler(&conv.link()), Some(conv.clone()));
    // a chave do convite é a mesma que o aparelho usa para achar o PC
    assert_eq!(sync::aparelho::ler_chave(&conv.pc).unwrap(), c.pc.endereco().id);
    c.pc.trocar_codigo();
    let novo = c.pc.convite();
    if novo.codigo != conv.codigo {
        let ap = c.aparelho("x").await;
        assert_eq!(codigo(ap.parear(&conv, "x", "celular").await), codigos::CODIGO_ERRADO);
        ap.fechar().await;
    }
    c.fim().await;
}

/// O aparelho com estado na pasta (R5.6): pareia pelo link, guarda o PC, reabre sozinho, retoma os
/// eventos do cursor guardado e esquece o PC.
#[tokio::test]
async fn celular_guarda_o_pc_e_retoma_os_eventos() {
    use sync::celular::Celular;
    let c = cena("celular").await;
    let dir = c.dir.join("celular");
    let enderecos: Vec<std::net::SocketAddr> = c.pc.endereco().ip_addrs().copied().collect();
    assert!(Celular::pareado(&dir).is_none());
    // link estragado
    let e = Celular::parear(
        &dir,
        Rede::Loopback,
        "audiophile:parear?x=1",
        "Pixel",
        "celular",
        enderecos.clone(),
    )
    .await
    .unwrap_err();
    assert_eq!(e.codigo, codigos::PEDIDO_INVALIDO);
    let (cel, r) = Celular::parear(
        &dir,
        Rede::Loopback,
        &c.pc.convite().link(),
        "Pixel",
        "celular",
        enderecos,
    )
    .await
    .unwrap();
    assert_eq!(r["estado"], "pendente");
    let id = Celular::id(&dir).unwrap();
    assert_eq!(cel.cliente().id(), id);
    assert_eq!(cel.pc().nome, "PC de teste");
    cel.fechar().await;
    // reabre do que ficou na pasta, com a mesma identidade
    assert!(c.pc.permitir(&id));
    let cel = Celular::abrir(&dir, Rede::Loopback).await.unwrap();
    assert_eq!(cel.chamar(Operacao::Estado).await.unwrap()["quem"], "Pixel");
    // o "eu" traz os endereços diretos do PC; o celular guarda (a porta muda a cada vez que o PC abre)
    let eu = cel.chamar(Operacao::Eu).await.unwrap();
    // o IPv4 e o IPv6 podem ter portas diferentes
    let portas: Vec<u16> = c.pc.endereco().ip_addrs().map(|a| a.port()).collect();
    let mandados: Vec<std::net::SocketAddr> = eu["enderecos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap().parse().unwrap())
        .collect();
    // o PC dos testes só escuta no loopback (docs/TESTES.md): é o que vai; que o app nunca manda o loopback é
    // o teste `o_eu_manda_a_rede_local_e_nunca_o_loopback` do servidor
    assert!(
        !mandados.is_empty()
            && mandados
                .iter()
                .all(|a| portas.contains(&a.port()) && a.ip().is_loopback())
    );
    assert_eq!(Celular::pareado(&dir).unwrap().enderecos, mandados);
    // e a conexão segue (os endereços novos não derrubam nada)
    assert_eq!(cel.chamar(Operacao::Estado).await.unwrap()["quem"], "Pixel");
    // sem cursor ainda: só os novos (publicado com o fluxo aberto)
    let pc = &c.pc;
    let publicador = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        pc.publicar(&json!({"tipo": "pedido", "id": "p1", "estado": "baixando"}))
    };
    let mut vistos = Vec::new();
    let (ultimo, s1) = tokio::join!(
        cel.eventos(
            |_| {},
            |e| {
                vistos.push(e.seq);
                false
            }
        ),
        publicador
    );
    let ultimo = ultimo.unwrap();
    assert_eq!(vistos, vec![s1]);
    assert_eq!(ultimo, s1);
    assert_eq!(Celular::pareado(&dir).unwrap().cursor, s1);
    cel.fechar().await;
    // na volta, só o que veio depois
    let s2 =
        c.pc.publicar(&json!({"tipo": "pedido", "id": "p1", "estado": "pronto"}));
    let cel = Celular::abrir(&dir, Rede::Loopback).await.unwrap();
    let mut vistos = Vec::new();
    cel.eventos(
        |_| {},
        |e| {
            vistos.push(e.seq);
            false
        },
    )
    .await
    .unwrap();
    assert_eq!(vistos, vec![s2]);
    cel.fechar().await;
    assert!(Celular::esquecer(&dir));
    assert_eq!(
        Celular::abrir(&dir, Rede::Loopback).await.unwrap_err().codigo,
        codigos::DESCONHECIDO
    );
    c.fim().await;
}

/// Um par qualquer, sem o cliente do aparelho no meio.
async fn bruto() -> iroh::Endpoint {
    sync::ponto::abrir(
        sync::SecretKey::generate(),
        Rede::Loopback,
        vec![sync::protocolo::ALPN.to_vec()],
    )
    .await
    .unwrap()
}

async fn saude(conn: &iroh::endpoint::Connection) -> bool {
    let Ok((mut s, mut r)) = conn.open_bi().await else {
        return false;
    };
    sync::quadro::escrever(&mut s, &Chamada::agora(Operacao::Saude))
        .await
        .is_ok()
        && matches!(
            sync::quadro::ler::<sync::protocolo::Resposta>(&mut r).await,
            Ok(Some(sync::protocolo::Resposta::Ok { .. }))
        )
}

/// S3: quem não foi permitido não faz o PC reservar memória com um cabeçalho só; o permitido manda quadros grandes.
#[tokio::test]
async fn quadro_grande_so_de_quem_foi_permitido() {
    let c = cena("quadro-grande").await;
    let ep = bruto().await;
    let conn = ep.connect(c.pc.endereco(), sync::protocolo::ALPN).await.unwrap();
    let (mut s, mut r) = conn.open_bi().await.unwrap();
    // 4 MiB declarados e nenhum byte do corpo: a recusa vem na hora, sem esperar por ele
    s.write_all(&(4u32 << 20).to_le_bytes()).await.unwrap();
    let resposta = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        sync::quadro::ler::<sync::protocolo::Resposta>(&mut r),
    )
    .await
    .expect("recusado sem esperar o corpo");
    assert!(matches!(
        resposta,
        Ok(Some(sync::protocolo::Resposta::Erro(e))) if e.codigo == codigos::PEDIDO_INVALIDO
    ));
    assert!(saude(&conn).await, "a conexão continua servindo");

    let ap = c.pareado("pixel").await;
    let consulta = "é".repeat(100_000);
    let r = ap
        .chamar(serde_json::from_value(json!({"op": "pedir", "consulta": consulta})).unwrap())
        .await
        .unwrap();
    assert_eq!(r["consulta"].as_str(), Some(consulta.as_str()));
    ep.close().await;
    c.fim().await;
}

/// S3: teto de fluxos por conexão e de conexões para quem não foi permitido.
#[tokio::test]
async fn desconhecidos_nao_tomam_o_pc() {
    let c = cena("tetos").await;
    let ep = bruto().await;
    let conn = ep.connect(c.pc.endereco(), sync::protocolo::ALPN).await.unwrap();
    let mut presos = Vec::new();
    for _ in 0..20 {
        let (mut s, r) = conn.open_bi().await.unwrap();
        // cabeçalho pela metade: o fluxo fica aberto esperando
        s.write_all(&[1]).await.unwrap();
        presos.push((s, r));
    }
    let mut recusados = 0;
    for (_, r) in &mut presos {
        let mut b = [0u8; 1];
        if let Ok(x) = tokio::time::timeout(std::time::Duration::from_millis(200), r.read(&mut b)).await {
            assert!(x.is_err(), "recusado com reset");
            recusados += 1;
        }
    }
    assert_eq!(recusados, 12, "20 fluxos, com teto de 8");
    drop(presos);

    // o aparelho permitido não perde a conexão para a enxurrada
    let ap = c.pareado("pixel").await;
    let mut v = vec![conn];
    for _ in 0..70 {
        let n = ep.connect(c.pc.endereco(), sync::protocolo::ALPN).await.unwrap();
        assert!(saude(&n).await, "a mais nova sempre entra");
        v.push(n);
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let vivas = v.iter().filter(|c| c.close_reason().is_none()).count();
    assert!((63..=64).contains(&vivas), "{vivas} vivas");
    assert!(v[0].close_reason().is_some(), "saiu a mais antiga");
    assert!(ap.chamar(Operacao::Estado).await.is_ok());
    ep.close().await;
    c.fim().await;
}
