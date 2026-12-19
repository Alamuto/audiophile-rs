//! Do .zip montado à mão até as playlists, a conferência e a fila, com um banco de teste.

use core_store::Faixa;
use core_store::spotify::APARELHO;

use super::ler::testes::{csv, csv_albuns, zipar};
use super::*;
use crate::Locais;

const DIA: i64 = 86_400;

struct Caso {
    motor: Motor,
    dir: PathBuf,
}

impl Drop for Caso {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Caso {
    fn novo(nome: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("audiophile-spotify-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let motor = Motor::abrir(Locais::em(&dir)).unwrap();
        Caso { motor, dir }
    }

    /// Põe faixas na coleção: (nome, título, artista, álbum, ms).
    fn chegou(&self, v: &[(&str, &str, &str, &str, u64)]) -> &Self {
        let faixas: Vec<Faixa> = v
            .iter()
            .map(|(nome, t, a, al, ms)| Faixa {
                caminho: self.c(nome),
                nome_arquivo: (*nome).into(),
                titulo: (*t).into(),
                artistas: format!(";{a};"),
                artistas_album: format!(";{a};"),
                album: (*al).into(),
                chave_album: format!("{a}{al}"),
                duracao_ms: *ms,
                leitura_ok: true,
                ..Default::default()
            })
            .collect();
        self.motor
            .com_banco(|b| {
                let p = b.adicionar_pasta("D:\\m")?;
                b.gravar_faixas(p, &faixas)
            })
            .unwrap();
        self
    }

    fn c(&self, nome: &str) -> String {
        format!("D:\\m\\{nome}.flac")
    }

    fn zip(&self, arqs: &[(&str, String)]) -> PathBuf {
        let p = self.dir.join("spotify_playlists.zip");
        std::fs::write(&p, zipar(arqs)).unwrap();
        p
    }

    fn trazer(&self, arqs: &[(&str, String)]) -> (Previa, Resumo) {
        let p = self.motor.spotify_previa(&self.zip(arqs), |_, _| {}).unwrap();
        let r = self.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo).unwrap();
        (p, r)
    }

    /// nome → faixas (só o nome do arquivo)
    fn playlists(&self) -> Vec<(i64, String, Vec<String>)> {
        self.motor
            .com_banco(|b| {
                b.playlists()?
                    .into_iter()
                    .map(|p| Ok((p.id, p.nome, b.faixas_da_playlist(p.id)?)))
                    .collect()
            })
            .unwrap()
    }

    fn faixas(&self, nome: &str) -> Vec<String> {
        self.playlists()
            .into_iter()
            .find(|p| p.1 == nome)
            .map(|p| {
                p.2.iter()
                    .map(|c| c.trim_start_matches("D:\\m\\").trim_end_matches(".flac").to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn amadas(&self) -> Vec<String> {
        let v = self.motor.com_banco(|b| b.avaliacoes()).unwrap();
        v.into_iter().filter(|a| a.amada).map(|a| a.caminho).collect()
    }
}

const EU: &str = "spotify:user:eu";

fn exportacao() -> Vec<(&'static str, String)> {
    vec![
        (
            "liked.csv",
            csv(
                &[
                    ("1", "Um", "Elis", "Disco", 100_000, ""),
                    ("2", "Dois", "Elis", "Disco", 100_000, ""),
                    ("3", "Três", "Elis", "Disco", 100_000, ""),
                ],
                "",
            ),
        ),
        (
            "minha_lista.csv",
            csv(
                &[
                    ("1", "Um", "Elis", "Disco", 100_000, ""),
                    ("4", "Quatro", "Elis", "Disco", 100_000, ""),
                    ("5", "Cinco", "Elis", "Disco", 100_000, ""),
                    // a duração deixa dúvida
                    ("6", "Seis", "Elis", "Disco", 100_000, ""),
                ],
                EU,
            ),
        ),
        (
            "saved_albums.csv",
            csv_albuns(&[("a", "Outro disco", "Elis", 12), ("b", "Mais um", "Tom", 3)]),
        ),
    ]
}

fn colecao_inicial(c: &Caso) {
    c.chegou(&[
        ("um", "Um", "Elis", "Disco", 100_500),
        ("cinco", "Cinco", "Elis", "Disco", 100_000),
        ("seis", "Seis", "Elis", "Disco", 110_000),
        ("minha", "Outra coisa", "Tom", "X", 50_000),
    ]);
}

#[test]
fn previa_nao_muda_nada_e_conta_certo() {
    let c = Caso::novo("previa");
    colecao_inicial(&c);
    let p = c.motor.spotify_previa(&c.zip(&exportacao()), |_, _| {}).unwrap();
    assert!(c.playlists().is_empty() && c.amadas().is_empty());
    assert_eq!(c.motor.spotify_andamento().unwrap(), Andamento::default());
    let t = p.conta(&p.marcadas(), Baixar::Tudo);
    // 6 faixas diferentes e 2 álbuns; faltam 3 faixas e os álbuns (12 + 3 faixas)
    assert_eq!((t.itens, t.tem, t.conferir, t.falta, t.baixar), (8, 2, 1, 5, 18));
    assert_eq!(t.bytes, (3 * 100 + 15 * 240) * BYTES_POR_S);
    let so = p.conta(&p.marcadas(), Baixar::SoCurtidas);
    assert_eq!((so.falta, so.baixar), (5, 2));
    assert_eq!(p.conta(&p.marcadas(), Baixar::Nada).baixar, 0);
    let l = &p.linhas[1];
    assert_eq!((l.nome.as_str(), l.tem, l.conferir, l.falta), ("Minha lista", 2, 1, 1));
}

#[test]
fn aplica_completa_e_reimporta_sem_duplicar() {
    let c = Caso::novo("aplica");
    colecao_inicial(&c);
    let (_, r) = c.trazer(&exportacao());
    assert_eq!(r.entraram, 3);
    assert_eq!(c.amadas(), [c.c("um")]);
    assert_eq!(c.faixas("Minha lista"), ["um", "cinco"]);
    let id = c.playlists()[0].0;
    let faltam: Vec<_> = c
        .motor
        .spotify_faltam(id)
        .unwrap()
        .into_iter()
        .map(|i| i.titulo)
        .collect();
    assert_eq!(faltam, ["Quatro", "Seis"]);

    // a faixa que faltava chega e entra no lugar dela
    c.chegou(&[
        ("quatro", "Quatro", "Elis", "Disco", 100_000),
        ("dois", "Dois", "Elis", "Disco", 100_000),
    ]);
    assert_eq!(c.motor.spotify_completar().unwrap(), 2);
    assert_eq!(c.faixas("Minha lista"), ["um", "quatro", "cinco"]);
    assert_eq!(c.amadas().len(), 2);

    // a pessoa muda: renomeia, tira uma, põe outra e desama
    c.motor
        .com_banco(|b| {
            b.renomear_playlist(id, "Do meu jeito")?;
            b.definir_faixas_da_playlist(id, &[c.c("minha"), c.c("cinco"), c.c("quatro")])?;
            b.definir_amada(&[c.c("um")], false)
        })
        .unwrap();
    let (p, r) = c.trazer(&exportacao());
    assert_eq!(r.entraram, 0);
    assert_eq!(p.linhas[1].tem, 3);
    assert_eq!(c.playlists().len(), 1);
    assert_eq!(c.faixas("Do meu jeito"), ["minha", "cinco", "quatro"]);
    assert_eq!(c.amadas(), [c.c("dois")]);

    // uma nova no Spotify entra, sem mexer no resto
    let mut nova = exportacao();
    nova[1].1 = csv(
        &[
            ("5", "Cinco", "Elis", "Disco", 100_000, ""),
            ("2", "Dois", "Elis", "Disco", 100_000, ""),
        ],
        EU,
    );
    c.trazer(&nova);
    assert_eq!(c.faixas("Do meu jeito"), ["minha", "cinco", "dois", "quatro"]);

    // apagada no app: não volta sozinha, só se for marcada
    c.motor.com_banco(|b| b.apagar_playlist(id)).unwrap();
    let (p, _) = c.trazer(&nova);
    assert!(p.linhas[1].apagada && c.playlists().is_empty());
    let mut m = p.marcadas();
    m.insert("minha_lista".into());
    c.motor.spotify_aplicar(&p, &m, Baixar::Tudo).unwrap();
    assert_eq!(c.faixas("Minha lista"), ["cinco", "dois"]);
}

#[test]
fn conferencia_decide_uma_vez() {
    let c = Caso::novo("conferir");
    colecao_inicial(&c);
    c.trazer(&exportacao());
    let v = c.motor.spotify_a_conferir(10).unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].candidatos, [c.c("seis")]);
    // "não é": não volta a perguntar, nem importando de novo
    c.motor.spotify_decidir(v[0].id, None, true).unwrap();
    c.trazer(&exportacao());
    c.motor.spotify_completar().unwrap();
    assert!(c.motor.spotify_a_conferir(10).unwrap().is_empty());
    assert_eq!(c.faixas("Minha lista"), ["um", "cinco"]);
    // "é esta": entra
    c.motor.spotify_decidir(v[0].id, Some(&c.c("seis")), false).unwrap();
    assert_eq!(c.faixas("Minha lista"), ["um", "cinco", "seis"]);
}

#[test]
fn fila_por_ordem_com_limite_pausa_e_reabertura() {
    let c = Caso::novo("fila");
    colecao_inicial(&c);
    let muitas: Vec<(String, String)> = (0..20).map(|n| (format!("p{n}"), format!("Faixa {n}"))).collect();
    let linhas: Vec<_> = muitas
        .iter()
        .map(|(id, t)| (id.as_str(), t.as_str(), "Tom", "Y", 60_000, ""))
        .collect();
    let mut arqs = exportacao();
    arqs.push(("grande.csv", csv(&linhas, EU)));
    c.trazer(&arqs);

    let agora = hoje(agora_s()) + 3600;
    let pedidos = std::cell::RefCell::new(Vec::<Busca>::new());
    // o pedido de mentira existe no banco, como o da esteira
    let pedir = |motor: &Motor, estado: &str| {
        let (motor, estado) = (motor.clone(), estado.to_owned());
        let pedidos = &pedidos;
        move |b: &Busca| {
            pedidos.borrow_mut().push(b.clone());
            let (p, _) = motor
                .com_banco(|bd| {
                    bd.criar_pedido(&core_store::esteira::NovoPedido {
                        tipo: "faixas",
                        origem: &b.origem,
                        estado: &estado,
                        titulo: &b.consulta,
                        pasta_fonte: None,
                        arquivos: "",
                        consulta: Some(&b.consulta),
                        candidato: "",
                        chave_idem: b.chave_idem.as_deref(),
                        motivo: "",
                    })
                })
                .map_err(|e| e.to_string())?;
            Ok(p.id)
        }
    };
    let m = &c.motor;
    m.spotify_mudar_fila(Fila {
        pausada: true,
        limite: 10,
    })
    .unwrap();
    assert_eq!(m.spotify_lote(agora, pedir(m, "buscando")).unwrap(), 0);
    m.spotify_mudar_fila(Fila {
        pausada: false,
        limite: 10,
    })
    .unwrap();
    // no máximo seis andando; as curtidas primeiro
    assert_eq!(m.spotify_lote(agora, pedir(m, "buscando")).unwrap(), ANDANDO_MAX);
    assert_eq!(m.spotify_lote(agora, pedir(m, "buscando")).unwrap(), 0);
    let nomes: Vec<String> = pedidos.borrow().iter().map(|b| b.consulta.clone()).collect();
    assert_eq!(nomes[..3], ["Elis Dois", "Elis Três", "Elis Quatro"]);

    // o app fecha e abre: os ajustes e o que já foi pedido continuam
    let outro = Motor::abrir(Locais::em(&c.dir)).unwrap();
    assert_eq!(outro.spotify_fila().limite, 10);
    assert_eq!(outro.spotify_lote(agora, pedir(&outro, "buscando")).unwrap(), 0);
    let terminar = |estado: &str| {
        for p in outro.com_banco(|b| b.pedidos(&["buscando"], 100)).unwrap() {
            outro
                .com_banco(|b| {
                    b.mover_pedido(&p.id, estado, "", "", None, "erro", |_| true)
                        .map(|_| ())
                })
                .unwrap();
        }
    };
    terminar("sem_resultado");
    // sobram quatro do limite de hoje
    assert_eq!(outro.spotify_lote(agora, pedir(&outro, "buscando")).unwrap(), 4);
    terminar("sem_resultado");
    assert_eq!(outro.spotify_lote(agora, pedir(&outro, "buscando")).unwrap(), 0);
    // amanhã segue, até os álbuns, que vão para a lista de desejos
    for d in 1..6 {
        outro
            .spotify_lote(agora + d * DIA, pedir(&outro, "sem_resultado"))
            .unwrap();
        outro
            .spotify_lote(agora + d * DIA, pedir(&outro, "sem_resultado"))
            .unwrap();
    }
    let v = pedidos.borrow();
    assert_eq!(v.len(), 23 + 2, "cada item foi pedido uma vez só");
    let n = v.len();
    assert!(v[n - 2].wishlist && v[n - 2].tipo == Tipo::Album && !v[0].wishlist);
    assert_eq!(v[n - 2].consulta, "Elis Outro disco");
    drop(v);
    // o que não foi achado volta quando a pessoa pede
    assert_eq!(outro.spotify_tentar_de_novo().unwrap(), 25);
    assert_eq!(outro.spotify_andamento().unwrap().na_fila, 25);
}

#[test]
fn historico_entra_uma_vez_e_nao_vai_para_os_servicos() {
    let c = Caso::novo("historico");
    colecao_inicial(&c);
    let comum = r#"[{"endTime":"2024-01-02 03:04","artistName":"Elis","trackName":"Um","msPlayed":90000},
                    {"endTime":"2024-01-02 04:04","artistName":"Elis","trackName":"Dois","msPlayed":90000}]"#;
    let estendido = r#"[{"ts":"2024-01-02T03:04:31Z","ms_played":90000,"master_metadata_track_name":"Um",
                         "master_metadata_album_artist_name":"Elis","master_metadata_album_album_name":"Disco"},
                        {"ts":"2020-01-02T03:04:31Z","ms_played":90000,"master_metadata_track_name":"Um",
                         "master_metadata_album_artist_name":"Elis","master_metadata_album_album_name":"Disco"}]"#;
    let (p, r) = c.trazer(&[("a/StreamingHistory_music_0.json", comum.into())]);
    assert_eq!((p.fonte, p.ouvidas(), r.ouvidas), (Fonte::Oficial, 2, 2));
    assert_eq!(
        c.trazer(&[("a/StreamingHistory_music_0.json", comum.into())]).1.ouvidas,
        0
    );
    // o estendido repete uma e traz outra, mais antiga
    let (_, r) = c.trazer(&[("a/Streaming_History_Audio_2024.json", estendido.into())]);
    assert_eq!(r.ouvidas, 1);
    let h = c.motor.com_banco(|b| b.historico(10)).unwrap();
    assert_eq!(h.len(), 3);
    assert!(h.iter().all(|r| r.aparelho == APARELHO));
    let tocadas = |nome: &str| {
        let col = c.motor.colecao().unwrap();
        col.faixas
            .iter()
            .find(|f| f.caminho == c.c(nome))
            .map_or(0, |f| f.tocada_vezes)
    };
    assert_eq!(tocadas("um"), 2);
    for s in [
        core_store::servicos::Servico::Lastfm,
        core_store::servicos::Servico::ListenBrainz,
    ] {
        assert_eq!(c.motor.com_banco(|b| b.contar_pendentes(s)).unwrap(), 0);
    }
    // a música que faltava chega depois: as vezes antigas dela passam a contar
    c.trazer(&exportacao());
    c.chegou(&[("dois", "Dois", "Elis", "Disco", 100_000)]);
    c.motor.spotify_completar().unwrap();
    assert_eq!(tocadas("dois"), 1);
}

#[test]
fn vigia_so_reconhece_o_que_terminou_de_baixar() {
    let c = Caso::novo("vigia");
    let d = c.dir.join("dl");
    std::fs::create_dir_all(&d).unwrap();
    let antes = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let mut vistos = HashMap::new();
    std::fs::write(d.join("fotos.zip"), zipar(&[("a.txt", "x".into())])).unwrap();
    assert_eq!(procurar_em(&d, antes, &mut vistos), None);
    std::fs::write(d.join("x.zip"), zipar(&exportacao())).unwrap();
    // na primeira olhada ele pode estar crescendo; na segunda vale; depois não repete
    assert_eq!(procurar_em(&d, antes, &mut vistos), None);
    assert_eq!(procurar_em(&d, antes, &mut vistos), Some(d.join("x.zip")));
    assert_eq!(procurar_em(&d, antes, &mut vistos), None);
}
