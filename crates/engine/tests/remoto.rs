//! O motor de verdade atendendo um aparelho pelo canal (só por IP local, sem internet).

use std::path::PathBuf;

use engine::{Locais, Motor};
use serde_json::json;
use sync::aparelho::Cliente;
use sync::ponto::Rede;
use sync::protocolo::{AcaoBiblioteca, Operacao, codigos};

fn base(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("motor-remoto-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn codigo<T>(r: Result<T, sync::protocolo::ErroRemoto>) -> String {
    r.err().map(|e| e.codigo).unwrap_or_else(|| "ok".into())
}

#[test]
fn motor_atende_o_aparelho() {
    let dir = base("atende");
    let m = Motor::abrir(Locais::em(&dir.join("dados"))).unwrap();
    // desligado por padrão
    assert!(!m.remoto_ligar_com(Rede::Local).unwrap());
    assert!(m.remoto().is_none());
    m.mudar_config(|c| {
        c.rede.ligada = true;
        c.rede.nome = "PC da sala".into();
    })
    .unwrap();
    assert!(m.remoto_ligar_com(Rede::Local).unwrap());
    let r = m.remoto().unwrap();
    let pc = r.servidor().endereco();
    let convite = r.servidor().convite();
    assert_eq!(convite.nome, "PC da sala");
    // a chave do PC fica guardada: religar mantém o endereço
    let id = r.servidor().id();
    drop(r);
    m.remoto_desligar();
    assert!(m.remoto_ligar_com(Rede::Local).unwrap());
    assert_eq!(m.remoto().unwrap().servidor().id(), id);
    let pc = sync::EndpointAddr::new(pc.id).with_addrs(m.remoto().unwrap().servidor().endereco().addrs);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let ap = Cliente::abrir(sync::SecretKey::generate(), Rede::Local, pc, Some(&dir.join("fila.json")))
            .await
            .unwrap();
        let conv = m.remoto().unwrap().servidor().convite();
        assert_eq!(ap.parear(&conv, "Pixel", "celular").await.unwrap()["estado"], "pendente");
        assert!(m.remoto().unwrap().servidor().permitir(&ap.id()));

        let e = ap.chamar(Operacao::Estado).await.unwrap();
        assert_eq!(e["running"], false);
        assert_eq!(e["soulseek"]["ok"], false);
        assert_eq!(e["library"]["files"], 0);

        let p = ap.chamar(Operacao::Pedidos { estados: vec![], limite: None, desde: None }).await.unwrap();
        assert_eq!(p["requests"], json!([]));
        assert_eq!(codigo(ap.chamar(Operacao::Pedido { id: "abc".into() }).await), codigos::NAO_ACHADO);
        // a esteira está desligada: ações voltam "indisponível" (vale repetir)
        let e = ap.chamar(Operacao::Cancelar { id: "abc".into() }).await.unwrap_err();
        assert!(e.codigo == codigos::INDISPONIVEL && e.repetir);
        // buscar sem Soulseek
        let e = ap
            .chamar(Operacao::Buscar { consulta: "x".into(), tipo: Default::default(), permitir_perdas: false })
            .await
            .unwrap_err();
        assert_eq!(e.codigo, codigos::SOULSEEK);
        // já tenho, sem coleção
        let j = ap
            .chamar(Operacao::JaTenho { artista: "a".into(), album: "b".into(), faixa: String::new() })
            .await
            .unwrap();
        assert_eq!(j["in_flacs"], false);
        // apagar sem coleção / sem confirmar
        let e = ap
            .chamar(Operacao::Biblioteca {
                acao: AcaoBiblioteca::Apagar,
                arquivos: vec!["A/B/01.opus".into()],
                artista: String::new(),
                album: String::new(),
                confirmar: false,
            })
            .await
            .unwrap_err();
        assert_eq!(e.codigo, codigos::INDISPONIVEL);
        // controle remoto sem janela
        assert_eq!(codigo(ap.chamar(Operacao::Tocar).await), codigos::INDISPONIVEL);
        m.definir_controle_remoto(true);
        let mut ev = m.assinar();
        assert_eq!(codigo(ap.chamar(Operacao::Pausar).await), "ok");
        let mut achou = false;
        while let Ok(x) = ev.try_recv() {
            if matches!(x, core_model::Event::RemoteCommand { command: core_model::Command::Pause, .. }) {
                achou = true;
            }
        }
        assert!(achou, "a interface recebe o comando");
        m.definir_tocando(json!({"playing": true, "title": "Teardrop"}));
        assert_eq!(ap.chamar(Operacao::Tocando).await.unwrap()["title"], "Teardrop");
        // estatísticas do aparelho vão para do-celular
        assert_eq!(
            codigo(ap.chamar(Operacao::EstatisticasAparelho { dados: json!({"v": 2}) }).await),
            codigos::PEDIDO_INVALIDO
        );
        ap.chamar(Operacao::EstatisticasAparelho { dados: json!({"v": 1, "plays": []}) }).await.unwrap();
        let arq = m.do_celular().unwrap().join("estatisticas.json");
        assert!(arq.is_file());
        // playlists do aparelho
        let r = ap
            .chamar(Operacao::PlaylistsAparelho {
                dados: json!({"playlists": [{"nome": "Estrada", "m3u8": "#EXTM3U\nA/B/01.opus\n"}]}),
            })
            .await
            .unwrap();
        assert_eq!(r["received"], 1);
        assert!(m.do_celular().unwrap().join("playlists").join("Estrada.m3u8").is_file());
        // o que é só do PC
        assert_eq!(codigo(ap.chamar(Operacao::Aparelhos).await), codigos::PROIBIDO);
        ap.fechar().await;
    });
    m.remoto_desligar();
    let _ = std::fs::remove_dir_all(&dir);
}

fn escrever_velho(p: &std::path::Path, b: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
    // mais velho que QUIETO_S: senão o álbum fica para a próxima rodada
    let f = std::fs::File::options().write(true).open(p).unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(600)).unwrap();
}

#[test]
fn pedido_pronto_vai_ao_celular() {
    use core_pipeline::estados::Estado;
    use core_pipeline::pedidos::{Mudar, Novo, Pedidos};
    use sync::recepcao::{self, Progresso};

    let dir = base("sincronia");
    let prontos = dir.join("prontos");
    let album = prontos.join("Massive Attack").join("Mezzanine");
    let faixas = [album.join("01 Angel.opus"), album.join("02 Risingson.opus")];
    escrever_velho(&faixas[0], &[1u8; 5000]);
    escrever_velho(&faixas[1], &[2u8; 3000]);
    escrever_velho(&prontos.join("Portishead/Dummy/01 Mysterons.opus"), b"dummy");
    let m = Motor::abrir(Locais::em(&dir.join("dados"))).unwrap();
    m.mudar_config(|c| {
        c.rede.ligada = true;
        c.esteira.prontos = prontos.clone();
        c.rede.ignorar = vec!["Portishead".into()];
    })
    .unwrap();
    // um pedido já convertido, sem aparelho que receba
    let id = {
        let mut ps = Pedidos::new(core_store::Banco::abrir(&m.locais().banco()).unwrap());
        let mut n = Novo::pasta("teste", "Mezzanine", &album);
        n.estado = Estado::Pronto;
        let p = ps.criar(&n).unwrap();
        ps.alterar(&p.id, &Mudar { saidas: Some(faixas.to_vec()), ..Default::default() }).unwrap();
        p.id
    };
    let estado = |m: &Motor| m.pedidos(10).unwrap().into_iter().find(|p| p.id == id).unwrap().estado;
    assert_eq!(m.sincronia_avaliar(), 0);
    assert_eq!(estado(&m), Estado::Pronto);

    assert!(m.remoto_ligar_com(Rede::Local).unwrap());
    let pc = m.remoto().unwrap().servidor().endereco();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let celular = dir.join("celular");
    rt.block_on(async {
        let ap = Cliente::abrir(sync::SecretKey::generate(), Rede::Local, pc, None).await.unwrap();
        let conv = m.remoto().unwrap().servidor().convite();
        ap.parear(&conv, "Pixel", "celular").await.unwrap();
        m.remoto().unwrap().servidor().permitir(&ap.id());
        // agora há quem receba: Sincronizando
        assert_eq!(m.sincronia_avaliar(), 1);
        assert_eq!(estado(&m), Estado::Sincronizando);
        let r = recepcao::sincronizar(&ap, &celular, false, &mut |_: &Progresso| {}).await.unwrap();
        assert_eq!(r.baixados, 2, "{r:?}");
        assert!(r.erros.is_empty(), "{:?}", r.erros);
        assert!(!celular.join("Portishead").exists(), "pasta ignorada não vai");
        assert_eq!(std::fs::read(celular.join("Massive Attack/Mezzanine/01 Angel.opus")).unwrap(), vec![1u8; 5000]);
        ap.fechar().await;
    });
    assert_eq!(estado(&m), Estado::NoCelular);
    m.remoto_desligar();
    let _ = std::fs::remove_dir_all(&dir);
}
