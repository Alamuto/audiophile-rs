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
    // "é esta": entra; desfeita, sai e volta a ser pergunta
    let d = c.motor.spotify_decidir(v[0].id, Some(&c.c("seis")), false).unwrap();
    assert_eq!(c.faixas("Minha lista"), ["um", "cinco", "seis"]);
    c.motor.spotify_desdecidir(&d).unwrap();
    assert_eq!(c.faixas("Minha lista"), ["um", "cinco"]);
    assert!(
        c.motor.spotify_a_conferir(10).unwrap().is_empty(),
        "volta ao que era: já respondida antes"
    );
}

#[test]
fn todas_as_duvidas_de_uma_vez_e_desfazer() {
    let c = Caso::novo("conferir-todas");
    colecao_inicial(&c);
    c.trazer(&exportacao());
    let amadas = |c: &Caso| {
        let mut v = c.motor.com_banco(|b| b.avaliacoes()).unwrap();
        v.retain(|a| a.amada);
        v.len()
    };
    let (antes, amei) = (c.faixas("Minha lista"), amadas(&c));
    let d = c.motor.spotify_decidir_todas(true).unwrap();
    assert_eq!(c.faixas("Minha lista"), ["um", "cinco", "seis"]);
    assert!(c.motor.spotify_a_conferir(10).unwrap().is_empty());
    c.motor.spotify_desdecidir(&d).unwrap();
    assert_eq!((c.faixas("Minha lista"), amadas(&c)), (antes, amei));
    assert_eq!(c.motor.spotify_a_conferir(10).unwrap().len(), 1);
    // nenhuma serve: vão para a fila
    let d = c.motor.spotify_decidir_todas(false).unwrap();
    assert!(c.motor.spotify_a_conferir(10).unwrap().is_empty());
    c.motor.spotify_desdecidir(&d).unwrap();
    assert_eq!(c.motor.spotify_a_conferir(10).unwrap().len(), 1);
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
    // as curtidas primeiro; as faixas do mesmo álbum vão numa busca só, e o limite do dia corta o grupo
    assert_eq!(m.spotify_lote(agora, pedir(m, "buscando")).unwrap(), 10);
    assert_eq!(m.spotify_lote(agora, pedir(m, "buscando")).unwrap(), 0);
    {
        let v = pedidos.borrow();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].consulta.as_str(), v[0].tipo), ("Elis Disco", Tipo::Album));
        assert_eq!(v[0].faltam, ["Dois", "Três", "Quatro"]);
        assert_eq!((v[1].consulta.as_str(), v[1].faltam.len()), ("Tom Y", 7));
    }

    // o app fecha e abre: os ajustes e o que já foi pedido continuam
    let outro = Motor::abrir(Locais::em(&c.dir)).unwrap();
    assert_eq!(outro.spotify_fila().limite, 10);
    assert_eq!(outro.spotify_lote(agora, pedir(&outro, "buscando")).unwrap(), 0);
    for p in outro.com_banco(|b| b.pedidos(&["buscando"], 100)).unwrap() {
        outro
            .com_banco(|b| {
                b.mover_pedido(&p.id, "sem_resultado", "", "", None, "erro", |_| true)
                    .map(|_| ())
            })
            .unwrap();
    }
    // o que não foi achado não volta sozinho no mesmo dia
    assert_eq!(outro.spotify_lote(agora, pedir(&outro, "buscando")).unwrap(), 0);
    // nos dias seguintes segue, até os álbuns, que vão para a lista de desejos
    for d in 1..6 {
        outro
            .spotify_lote(agora + d * DIA, pedir(&outro, "sem_resultado"))
            .unwrap();
        outro
            .spotify_lote(agora + d * DIA, pedir(&outro, "sem_resultado"))
            .unwrap();
    }
    let v = pedidos.borrow();
    assert_eq!(v.len(), 6, "25 itens em 6 buscas: {v:#?}");
    let n = v.len();
    assert!(v[n - 2].wishlist && v[n - 2].tipo == Tipo::Album && !v[0].wishlist);
    assert_eq!(v[n - 2].consulta, "Elis Outro disco");
    drop(v);
    // passada uma semana, o que não foi achado volta sozinho (uma vez por semana, até três vezes)
    let semana = agora + 8 * DIA;
    assert_eq!(outro.spotify_lote(semana, pedir(&outro, "sem_resultado")).unwrap(), 10);
    assert_eq!(
        outro.spotify_andamento().unwrap().na_fila,
        0,
        "os de depois do primeiro dia esperam a vez deles"
    );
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
    // quem exporta uma playlist só recebe um .csv; os de outros programas não contam
    std::fs::write(d.join("contas.csv"), "a,b,c,d,e,f,g,h,i,j,k,l\n").unwrap();
    std::fs::write(d.join("gastos.csv"), "nome,valor\nluz,10\n").unwrap();
    let (_, csv) = exportacao().into_iter().find(|(n, _)| n.ends_with(".csv")).unwrap();
    std::fs::write(d.join("festa.csv"), csv).unwrap();
    assert_eq!(procurar_em(&d, antes, &mut vistos), None);
    assert_eq!(procurar_em(&d, antes, &mut vistos), Some(d.join("festa.csv")));
    // um .zip estragado diz o mesmo que um arquivo desconhecido, na língua da pessoa
    std::fs::write(d.join("ruim.zip"), "PK lixo").unwrap();
    let e = ler::ler(&d.join("ruim.zip")).unwrap_err().to_string();
    assert_eq!(e, ler::ErroLeitura::Desconhecido.to_string());
}

/// Medida do ritmo (retorno de 20/12): 500 faixas de uma lista falsa, sem rede. 3 em 10 buscas não
/// acham nada e o resto baixa em 8 minutos. "Antes" refaz a regra da 1.1.0 (6 andando contando os
/// downloads, uma busca comum por faixa, até 60 por hora: foi esse tipo de rajada que fez o servidor
/// parar de responder às buscas de uma conta). "Depois" usa o lote de verdade, com o banco, e a vez
/// das automáticas: uma busca pela wishlist do servidor a cada 12 min (+5 s de folga), juntando
/// respostas por [`core_pipeline::esteira::JANELA_AUTO_S`]. `cargo test -p engine ritmo -- --nocapture`
/// mostra os números.
#[test]
fn ritmo_de_uma_lista_grande_antes_e_depois() {
    use core_pipeline::esteira::{JANELA_AUTO_S, JANELA_S, LimitesBusca};
    use std::collections::VecDeque;

    const BAIXAR_S: i64 = 8 * 60;
    #[derive(Clone, Copy, PartialEq)]
    enum E {
        Novo,
        Buscando(i64),
        Baixando(i64),
        Fim,
    }
    struct Sim {
        limites: LimitesBusca,
        janela: f64,
        pedidos: Vec<(E, String, usize)>,
        recentes: VecDeque<f64>,
        buscas: usize,
    }
    impl Sim {
        /// Um segundo da esteira; devolve as mudanças (id, estado novo) para o banco.
        fn passo(&mut self, t: i64) -> Vec<(String, &'static str)> {
            let mut mud = Vec::new();
            let ativas = self.pedidos.iter().filter(|p| matches!(p.0, E::Buscando(_))).count();
            let mut ativas = ativas;
            for p in self.pedidos.iter_mut() {
                match p.0 {
                    E::Novo => {
                        if self.limites.pode(t as f64, ativas, &self.recentes).is_ok() {
                            self.recentes.push_back(t as f64);
                            self.buscas += 1;
                            ativas += 1;
                            p.0 = E::Buscando(t);
                            mud.push((p.1.clone(), "buscando"));
                        }
                    }
                    E::Buscando(t0) if (t - t0) as f64 >= self.janela => {
                        ativas -= 1;
                        if self.buscas % 10 < 3 {
                            p.0 = E::Fim;
                            mud.push((p.1.clone(), "sem_resultado"));
                        } else {
                            p.0 = E::Baixando(t);
                            mud.push((p.1.clone(), "baixando"));
                        }
                    }
                    E::Baixando(t0) if t - t0 >= BAIXAR_S => {
                        p.0 = E::Fim;
                        mud.push((p.1.clone(), "pronto"));
                    }
                    _ => {}
                }
            }
            while self.recentes.front().is_some_and(|x| t as f64 - x > 3600.0) {
                self.recentes.pop_front();
            }
            mud
        }
        fn andando(&self) -> usize {
            self.pedidos.iter().filter(|p| p.0 != E::Fim).map(|p| p.2).sum()
        }
    }

    // 500 faixas: 100 sozinhas e 400 em 80 álbuns de 5
    let mut linhas: Vec<(String, String, String, String)> = Vec::new();
    for n in 0..100 {
        linhas.push((
            format!("s{n}"),
            format!("Solta {n}"),
            format!("Artista {n}"),
            format!("Single {n}"),
        ));
    }
    for a in 0..80 {
        for f in 0..5 {
            linhas.push((
                format!("a{a}f{f}"),
                format!("Faixa {f}"),
                format!("Banda {a}"),
                format!("Disco {a}"),
            ));
        }
    }
    let total = linhas.len();

    // antes: a regra da 1.1.0, à mão
    let mut s = Sim {
        limites: LimitesBusca::ANTES,
        janela: JANELA_S,
        pedidos: Vec::new(),
        recentes: VecDeque::new(),
        buscas: 0,
    };
    let (mut fila, mut t, mut acabou_antes) = (0usize, 0i64, 0i64);
    while t < 7 * DIA {
        if t % 15 == 0 {
            let vagas = 6usize.saturating_sub(s.andando());
            for _ in 0..vagas.min(total - fila) {
                s.pedidos.push((E::Novo, fila.to_string(), 1));
                fila += 1;
            }
        }
        s.passo(t);
        if fila == total && s.andando() == 0 {
            acabou_antes = t;
            break;
        }
        t += 1;
    }
    let buscas_antes = s.buscas;

    // depois: o lote de verdade
    let c = Caso::novo("ritmo");
    let refs: Vec<_> = linhas
        .iter()
        .map(|(id, ti, ar, al)| (id.as_str(), ti.as_str(), ar.as_str(), al.as_str(), 200_000, ""))
        .collect();
    c.trazer(&[("liked.csv", csv(&refs, ""))]);
    let m = &c.motor;
    m.spotify_mudar_fila(Fila {
        pausada: false,
        limite: 500,
    })
    .unwrap();
    assert_eq!(m.spotify_andamento().unwrap().na_fila, total);
    let inicio = hoje(agora_s()) + 60;
    let s = std::cell::RefCell::new(Sim {
        limites: LimitesBusca {
            intervalo_s: 725.0,
            juntas: usize::MAX,
            por_hora: usize::MAX,
        },
        janela: JANELA_AUTO_S,
        pedidos: Vec::new(),
        recentes: VecDeque::new(),
        buscas: 0,
    });
    let pedir = |b: &Busca| -> Result<String, String> {
        let (p, _) = m
            .com_banco(|bd| {
                bd.criar_pedido(&core_store::esteira::NovoPedido {
                    tipo: "faixas",
                    origem: &b.origem,
                    estado: "novo",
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
        s.borrow_mut()
            .pedidos
            .push((E::Novo, p.id.clone(), b.faltam.len().max(1)));
        Ok(p.id)
    };
    let (mut t, mut acabou_depois) = (0i64, 0i64);
    while t < 14 * DIA {
        if t % 15 == 0 {
            m.spotify_lote(inicio + t, pedir).unwrap();
        }
        let mud = s.borrow_mut().passo(t);
        for (id, estado) in mud {
            m.com_banco(|b| b.mover_pedido(&id, estado, "", "", None, "sim", |_| true).map(|_| ()))
                .unwrap();
        }
        if t % 15 == 0 && s.borrow().andando() == 0 && m.spotify_andamento().unwrap().na_fila == 0 {
            acabou_depois = t;
            break;
        }
        t += 1;
    }
    let buscas_depois = s.borrow().buscas;
    let h = |x: i64| x as f64 / 3600.0;
    println!(
        "RITMO {total} faixas | antes: {buscas_antes} buscas, {:.1} h | depois: {buscas_depois} buscas, {:.1} h",
        h(acabou_antes),
        h(acabou_depois)
    );
    assert!(acabou_antes > 0 && acabou_depois > 0);
    assert!(buscas_depois * 2 < buscas_antes, "o mesmo álbum numa busca só");
    // devagar de propósito: o tempo é o das buscas, uma por vez do servidor
    let previsto = crate::rede::tempo_das_buscas(buscas_depois, 720).as_secs() as i64;
    assert!(
        acabou_depois <= previsto + 3600,
        "{acabou_depois} s; previsto {previsto} s"
    );
}

// ------------------------------------------------------------------ YouTube

/// A página falsa gravada (`core-meta/testes`): cinco vídeos, com títulos sujos de jeitos diferentes.
fn pagina_youtube() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../core-meta/testes/youtube_pagina.html")
}

fn colecao_youtube(c: &Caso) {
    c.chegou(&[
        // o clipe tem 30 s a mais de introdução: é esta
        ("manha", "Manhã", "Banda Sol", "Disco", 205_000),
        ("noite", "Noite de Lua", "Lua", "Outro", 250_000),
    ]);
}

#[test]
fn youtube_casa_cria_a_playlist_e_reimporta_sem_duplicar() {
    let c = Caso::novo("youtube");
    colecao_youtube(&c);
    let p = c.motor.youtube_previa_arquivo(&pagina_youtube(), "PLsol").unwrap();
    assert_eq!(p.fonte, Fonte::YouTube);
    // nada muda antes de aplicar
    assert!(c.playlists().is_empty());
    let l = &p.linhas[0];
    assert_eq!(
        (l.nome.as_str(), l.tem, l.conferir, l.falta),
        ("Domingo de Sol", 2, 0, 1)
    );
    let titulos: Vec<(&str, &str)> = p
        .itens
        .iter()
        .map(|i| (i.artistas[0].as_str(), i.titulo.as_str()))
        .collect();
    assert_eq!(
        titulos,
        [
            ("Banda Sol", "Manhã"),
            ("Lua", "Noite de Lua"),
            ("Estrela", "Ao Vivo no Parque (Full Concert)")
        ]
    );
    c.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo).unwrap();
    assert_eq!(c.faixas("Domingo de Sol"), ["manha", "noite"]);
    let pastas = c.motor.com_banco(|b| b.pastas_playlist()).unwrap();
    assert_eq!(
        pastas.iter().map(|x| x.nome.as_str()).collect::<Vec<_>>(),
        [PASTA_YOUTUBE]
    );

    // trazer de novo, com a pessoa tendo renomeado: atualiza a mesma, sem outra playlist nem itens repetidos
    let id = c.playlists()[0].0;
    c.motor.com_banco(|b| b.renomear_playlist(id, "Meu domingo")).unwrap();
    let p = c.motor.youtube_previa_arquivo(&pagina_youtube(), "PLsol").unwrap();
    assert!(p.marcadas().contains(&youtube::chave_da_lista("PLsol")));
    c.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo).unwrap();
    assert_eq!(c.playlists().len(), 1);
    assert_eq!(c.faixas("Meu domingo"), ["manha", "noite"]);
    assert_eq!(c.motor.com_banco(|b| b.spotify_itens()).unwrap().len(), 3);
    // outra playlist (outro código) é outra lista
    let p = c.motor.youtube_previa_arquivo(&pagina_youtube(), "PLoutra").unwrap();
    c.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo).unwrap();
    assert_eq!(c.playlists().len(), 2);
    assert_eq!(c.motor.com_banco(|b| b.spotify_itens()).unwrap().len(), 3);
}

#[test]
fn youtube_o_incerto_vai_para_a_conferencia() {
    let c = Caso::novo("youtube-incerto");
    c.chegou(&[("tarde", "Tarde", "Banda Sol", "Disco", 200_000)]);
    let lista = |canal: &str, titulo: &str| core_meta::youtube::PlaylistYt {
        id: "PLx".into(),
        titulo: "X".into(),
        videos: vec![core_meta::youtube::VideoYt {
            id: "v1".into(),
            titulo: titulo.into(),
            canal: canal.into(),
            oficial: false,
            duracao_s: 200,
        }],
        ..Default::default()
    };
    // o canal não é o artista: mesmo com título e duração iguais, a pessoa confere
    let p = c
        .motor
        .youtube_previa_de(&lista("Canal de Letras", "Tarde (Lyrics)"), |_, _| {})
        .unwrap();
    assert_eq!(p.itens[0].situacao, SituacaoSpotify::Conferir);
    assert_eq!(p.itens[0].candidatos, [c.c("tarde")]);
    // com o artista no título, casa sozinho
    let p = c
        .motor
        .youtube_previa_de(&lista("Canal de Letras", "Banda Sol - Tarde (Lyrics)"), |_, _| {})
        .unwrap();
    assert_eq!(p.itens[0].situacao, SituacaoSpotify::Tem);
    // o YouTube Music dá a duração da faixa: 40 s a mais é outra gravação
    let mut l = lista("Banda Sol - Topic", "Tarde");
    l.videos[0].duracao_s = 240;
    let p = c.motor.youtube_previa_de(&l, |_, _| {}).unwrap();
    assert_eq!(p.itens[0].situacao, SituacaoSpotify::Falta);
}

#[test]
fn youtube_o_que_falta_vai_para_a_fila_de_sempre() {
    let c = Caso::novo("youtube-fila");
    colecao_youtube(&c);
    let p = c.motor.youtube_previa_arquivo(&pagina_youtube(), "PLsol").unwrap();
    c.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo).unwrap();
    let pedidos = std::cell::RefCell::new(Vec::<Busca>::new());
    let m = &c.motor;
    let n = m
        .spotify_lote(hoje(agora_s()) + 3600, |b: &Busca| {
            pedidos.borrow_mut().push(b.clone());
            let (p, _) = m
                .com_banco(|bd| {
                    bd.criar_pedido(&core_store::esteira::NovoPedido {
                        tipo: "faixas",
                        origem: &b.origem,
                        estado: "buscando",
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
        })
        .unwrap();
    assert_eq!(n, 1);
    let v = pedidos.borrow();
    assert_eq!(
        (v[0].consulta.as_str(), v[0].origem.as_str(), v[0].tipo),
        ("Estrela Ao Vivo no Parque Full Concert", "youtube", Tipo::Faixa)
    );
}
