use super::*;
use core_library::tags::ler_sem_capa;
use core_pipeline::conversao::formatos;

struct Amb {
    m: Motor,
    raiz: PathBuf,
}

impl Drop for Amb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.raiz);
    }
}

/// Um WAV de 16 bits com as etiquetas pedidas, num bloco `LIST INFO`.
fn wav(p: &Path, segundos: f64, titulo: &str, artista: &str, album: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let taxa = 8_000u32;
    let n = (f64::from(taxa) * segundos) as u32;
    let mut info = b"INFO".to_vec();
    for (k, v) in [(b"INAM", titulo), (b"IART", artista), (b"IPRD", album)] {
        if v.is_empty() {
            continue;
        }
        let mut v = v.as_bytes().to_vec();
        v.push(0);
        info.extend_from_slice(k);
        info.extend_from_slice(&(v.len() as u32).to_le_bytes());
        if v.len() % 2 == 1 {
            v.push(0);
        }
        info.extend(v);
    }
    let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&taxa.to_le_bytes());
    b.extend_from_slice(&(taxa * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(n * 2).to_le_bytes());
    for i in 0..n {
        let v = ((f64::from(i) * 0.3).sin() * 9_000.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    if info.len() > 4 {
        b.extend_from_slice(b"LIST");
        b.extend_from_slice(&(info.len() as u32).to_le_bytes());
        b.extend(info);
    }
    let total = (b.len() as u32 - 8).to_le_bytes();
    b[4..8].copy_from_slice(&total);
    std::fs::write(p, b).unwrap();
}

impl Amb {
    /// Coleção com o álbum "Disco" (3 faixas) e uma saída em FLAC (o codificador interno; o CI não tem ffmpeg).
    fn novo(nome: &str) -> Amb {
        let raiz = std::env::temp_dir().join(format!("saidas-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("saida")).unwrap();
        let a = Amb {
            m: Motor::abrir(crate::Locais::em(&raiz.join("dados"))).unwrap(),
            raiz,
        };
        for (i, t) in ["Um", "Dois", "Tres"].iter().enumerate() {
            a.faixa(&format!("Disco/0{}.wav", i + 1), t, 1.0 + i as f64 * 0.2);
        }
        a.m.mudar_config(|c| {
            c.esteira.colecao = a.raiz.join("colecao");
            c.esteira.saidas_extras = vec![SaidaExtraCfg {
                pasta: a.raiz.join("saida"),
                formato: "flac".into(),
                ..Default::default()
            }];
        })
        .unwrap();
        a
    }

    fn faixa(&self, rel: &str, titulo: &str, segundos: f64) {
        wav(
            &self.raiz.join("colecao").join(rel),
            segundos,
            titulo,
            "Fulano",
            "Disco",
        );
    }

    fn chave(&self, i: usize) -> String {
        motor_saidas::chave(&self.m.config().esteira.saidas_extras[i].pasta)
    }

    fn plano(&self) -> Plano {
        self.m
            .saida_conferir(&self.chave(0), &AtomicBool::new(false), &|_, _| {})
            .unwrap()
    }

    fn rodar(&self, i: usize, tipo: Tipo, livre: &dyn Fn(&Path) -> Option<u64>) -> Fim {
        let s = self.m.config().esteira.saidas_extras[i].clone();
        let k = self.chave(i);
        if tipo != Tipo::EmDia {
            self.m.saida_comecar(&k, tipo);
        }
        let jeito = Jeito {
            leve: tipo == Tipo::EmDia,
            livre,
            ceder: &|| false,
        };
        let f = self.m.saida_trabalhar(&s, tipo, &jeito);
        self.m.saida_acabou(&s, &k, tipo, &f);
        f
    }

    fn guardado(&self, i: usize) -> Guardado {
        self.m
            .saidas_ler(|m| m.get(&self.chave(i)).cloned())
            .unwrap_or_default()
    }

    fn saida(&self, rel: &str) -> PathBuf {
        self.raiz.join("saida").join(rel)
    }
}

fn a_vontade(_: &Path) -> Option<u64> {
    Some(u64::MAX / 4)
}

/// Deixa a data do arquivo 10 minutos atrás (a cópia que já assentou).
fn envelhecer(p: &Path) {
    let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(600)).unwrap();
}

fn foto(raiz: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    core_pipeline::conversao::plano::arquivos(raiz, formatos::EXTENSOES_ORIGEM, true, None)
        .into_iter()
        .map(|p| {
            let b = std::fs::read(&p).unwrap();
            (p, b)
        })
        .collect()
}

#[test]
fn o_album_de_antes_da_saida_e_convertido() {
    let a = Amb::novo("antes");
    let p = a.plano();
    assert_eq!(
        p.contagem(),
        Contagem {
            total: 3,
            faltam: 3,
            ..Default::default()
        }
    );
    assert!(p.bytes() > 0 && p.livre.is_some() == cfg!(windows));
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(3));
    let g = a.guardado(0);
    assert_eq!((g.trabalho, g.ultima_n, g.erro), (None, 3, None));
    assert_eq!(g.contagem.unwrap().tem, 3);
    assert_eq!(ler_sem_capa(&a.saida("Disco/01.flac")).titulo, "Um");
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(0), "nada de novo");
}

#[test]
fn as_soltas_da_pessoa_sao_reconhecidas_e_ficam_iguais() {
    let a = Amb::novo("soltas");
    // a mesma música com outro nome na raiz; ao vivo; duração 10 s maior; sem etiqueta, pelo nome
    wav(
        &a.saida("musica qualquer.wav"),
        1.1,
        "Um (Remastered)",
        "Fulano",
        "Coletanea",
    );
    wav(&a.saida("ao vivo.wav"), 1.2, "Dois (Ao Vivo)", "Fulano", "Disco");
    wav(&a.saida("maior.wav"), 11.0, "Tres", "Fulano", "Outro");
    a.faixa("Disco/04.wav", "Quatro", 2.0);
    wav(&a.saida("Fulano - Quatro.wav"), 2.0, "", "", "");
    let antes = foto(&a.raiz.join("saida"));
    let p = a.plano();
    let c = p.contagem();
    assert_eq!((c.total, c.tem, c.faltam, c.duvidas), (4, 2, 1, 1), "{:?}", p.itens);
    assert_eq!(p.reconhecidas, 2);
    let duvida = p.itens.iter().find(|i| i.em_duvida()).unwrap();
    assert_eq!(
        (duvida.titulo.as_str(), &duvida.parecidas[..]),
        ("Tres", &["maior.wav".to_owned()][..])
    );
    assert_eq!(
        a.rodar(0, Tipo::Faltam, &a_vontade),
        Fim::Pronto(1),
        "a dúvida espera a pessoa"
    );
    assert!(a.saida("Disco/02.flac").is_file() && !a.saida("Disco/03.flac").exists());
    // a pessoa decide
    a.m.saida_decidir(&a.chave(0), std::slice::from_ref(&duvida.rel), Some(false));
    assert_eq!(a.plano().contagem().duvidas, 0);
    a.m.saida_decidir(&a.chave(0), std::slice::from_ref(&duvida.rel), Some(true));
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(1));
    let depois = foto(&a.raiz.join("saida"));
    for (p, b) in &antes {
        assert_eq!(depois.get(p), Some(b), "{}", p.display());
    }
}

#[test]
fn nunca_por_cima_de_um_arquivo_alheio() {
    let a = Amb::novo("alheio");
    std::fs::create_dir_all(a.saida("Disco")).unwrap();
    std::fs::write(a.saida("Disco/02.flac"), b"da pessoa").unwrap();
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(2));
    a.m.mudar_config(|c| c.esteira.saidas_extras[0].formato = "opus".into())
        .unwrap();
    std::fs::write(a.saida("Disco/01.opus"), b"tambem").unwrap();
    let c = a.plano().contagem();
    assert_eq!((c.refazer, c.tem), (2, 3));
    assert_eq!(a.rodar(0, Tipo::Refazer, &a_vontade), Fim::Pronto(1));
    assert!(a.guardado(0).erro.is_some(), "a que não tinha lugar aparece");
    assert_eq!(std::fs::read(a.saida("Disco/02.flac")).unwrap(), b"da pessoa");
    assert_eq!(std::fs::read(a.saida("Disco/01.opus")).unwrap(), b"tambem");
    assert!(a.saida("Disco/01.flac").is_file());
    assert!(a.saida("Disco/03.opus").is_file() && !a.saida("Disco/03.flac").exists());
}

#[test]
fn mudar_a_capa_ou_a_qualidade_oferece_refazer() {
    let a = Amb::novo("qualidade");
    a.m.mudar_config(|c| c.esteira.saidas_extras[0].formato = "opus".into())
        .unwrap();
    a.rodar(0, Tipo::Faltam, &a_vontade);
    assert_eq!(a.plano().refazer.len(), 0);
    a.m.mudar_config(|c| c.esteira.saidas_extras[0].qualidade = "96k".into())
        .unwrap();
    // uma foi mexida fora do app
    std::fs::write(a.saida("Disco/03.opus"), b"mexida").unwrap();
    let p = a.plano();
    assert_eq!((p.refazer.len(), p.mexidas), (2, 1));
    assert_eq!(a.rodar(0, Tipo::Refazer, &a_vontade), Fim::Pronto(2));
    assert_eq!(std::fs::read(a.saida("Disco/03.opus")).unwrap(), b"mexida");
    assert_eq!(a.plano().refazer.len(), 0);
    a.m.mudar_config(|c| c.esteira.saidas_extras[0].capa_max = 600).unwrap();
    assert_eq!(a.plano().refazer.len(), 2);
}

#[test]
fn disco_cheio_pausa_e_retoma() {
    let a = Amb::novo("cheio");
    let r = a.rodar(0, Tipo::Faltam, &|_| Some(50 * 1024 * 1024));
    assert!(matches!(r, Fim::Erro(_)));
    let g = a.guardado(0);
    assert!(g.trabalho.is_some_and(|t| t.pausado) && g.erro.is_some());
    assert!(foto(&a.raiz.join("saida")).is_empty());
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(3));
    assert_eq!(a.guardado(0).erro, None);
}

#[test]
fn interrompe_no_meio_e_retoma_depois_de_reabrir() {
    let mut a = Amb::novo("retomar");
    for i in 0..40 {
        a.faixa(&format!("B{i:02}/01.wav"), &format!("Faixa {i}"), 0.3);
    }
    let k = a.chave(0);
    // pausa no segundo bloco
    let vezes = std::cell::Cell::new(0);
    let m = a.m.clone();
    let r = a.rodar(0, Tipo::Faltam, &|_| {
        vezes.set(vezes.get() + 1);
        if vezes.get() == 2 {
            m.saida_pausar(&k);
        }
        Some(u64::MAX / 4)
    });
    assert_eq!(r, Fim::Parado);
    let feitas = foto(&a.raiz.join("saida")).len();
    assert!((BLOCO..43).contains(&feitas), "{feitas}");
    drop(m);
    // "faltou luz": um resto pela metade, e o app abre de novo com o trabalho pendente
    std::fs::create_dir_all(a.saida("Disco")).unwrap();
    std::fs::write(a.saida("Disco/03.part.flac"), b"metade").unwrap();
    a.m = Motor::abrir(crate::Locais::em(&a.raiz.join("dados"))).unwrap();
    assert!(
        a.guardado(0)
            .trabalho
            .is_some_and(|t| t.pausado && t.tipo == Tipo::Faltam)
    );
    assert_eq!(pendente(&a.m).map(|x| x.2), None, "pausado espera a pessoa");
    a.m.saida_retomar(&k);
    assert_eq!(pendente(&a.m).map(|x| x.2), Some(Tipo::Faltam));
    let c = a.plano().contagem();
    assert_eq!(
        (c.tem, c.faltam),
        (feitas, 43 - feitas),
        "o resto pela metade não conta"
    );
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(43 - feitas));
    assert_eq!(foto(&a.raiz.join("saida")).len(), 43);
}

#[test]
fn duas_saidas_nao_se_misturam() {
    let a = Amb::novo("duas");
    a.m.mudar_config(|c| {
        c.esteira.saidas_extras.push(SaidaExtraCfg {
            pasta: a.raiz.join("outra"),
            formato: "opus".into(),
            ..Default::default()
        });
    })
    .unwrap();
    a.m.saida_comecar(&a.chave(0), Tipo::Faltam);
    a.m.saida_comecar(&a.chave(1), Tipo::Faltam);
    assert!(a.m.saidas_situacao().iter().all(|s| s.na_fila));
    assert_eq!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Pronto(3));
    assert_eq!(pendente(&a.m).map(|x| x.1), Some(a.chave(1)), "a outra espera a vez");
    assert_eq!(a.rodar(1, Tipo::Faltam, &a_vontade), Fim::Pronto(3));
    assert!(a.raiz.join("outra/Disco/01.opus").is_file() && a.saida("Disco/01.flac").is_file());
}

#[test]
fn em_dia_leva_so_o_que_entrou_depois() {
    let a = Amb::novo("emdia");
    a.m.saida_manter_em_dia(0, true).unwrap();
    assert_eq!(
        a.rodar(0, Tipo::EmDia, &a_vontade),
        Fim::Pronto(0),
        "só anota o que já faltava"
    );
    a.faixa("Novo/01.wav", "Nova", 1.0);
    a.faixa("Novo/02.wav", "Chegando", 1.0);
    envelhecer(&a.raiz.join("colecao/Novo/01.wav"));
    assert_eq!(a.rodar(0, Tipo::EmDia, &a_vontade), Fim::Pronto(1));
    assert!(a.saida("Novo/01.flac").is_file() && !a.saida("Novo/02.flac").exists());
    assert!(!a.saida("Disco/01.flac").exists());
    // apagada pela pessoa: não volta sozinha, mas conta como falta
    std::fs::remove_file(a.saida("Novo/01.flac")).unwrap();
    assert_eq!(a.rodar(0, Tipo::EmDia, &a_vontade), Fim::Pronto(0));
    assert_eq!(a.plano().contagem().faltam, 5);
    // a música que mudou de pasta na coleção continua reconhecida
    a.rodar(0, Tipo::Faltam, &a_vontade);
    std::fs::rename(a.raiz.join("colecao/Novo"), a.raiz.join("colecao/Novo (2020)")).unwrap();
    assert_eq!(a.plano().contagem().tem, 5);
    a.m.saida_manter_em_dia(0, false).unwrap();
    assert_eq!(a.guardado(0).de_antes, None);
}

#[test]
fn a_pasta_errada_avisa() {
    let a = Amb::novo("pasta");
    let c = a.m.config();
    let p = |x: &str, q| problema(&c, &a.raiz.join(x), q);
    assert_eq!(p("colecao/dentro", None), Some(Problema::Colecao));
    assert_eq!(problema(&c, &a.raiz, None), Some(Problema::Colecao));
    assert_eq!(p("saida/mp3", None), Some(Problema::OutraSaida));
    assert_eq!(p("saida", Some(0)), None);
    assert_eq!(p("livre", None), None);
    a.m.mudar_config(|c| c.esteira.saidas_extras[0].pasta = a.raiz.join("colecao/x"))
        .unwrap();
    assert_eq!(a.m.saidas_situacao()[0].problema, Some(Problema::Colecao));
    assert!(
        a.m.saida_conferir(&a.chave(0), &AtomicBool::new(false), &|_, _| {})
            .is_err()
    );
}

#[test]
fn a_pasta_que_sumiu_nao_e_criada_de_novo() {
    let a = Amb::novo("sumiu");
    a.rodar(0, Tipo::Faltam, &a_vontade);
    std::fs::rename(a.raiz.join("saida"), a.raiz.join("longe")).unwrap();
    assert!(matches!(a.rodar(0, Tipo::Faltam, &a_vontade), Fim::Erro(_)));
    assert!(!a.raiz.join("saida").exists());
}

/// `cargo test -p engine --release saidas::testes::medir -- --ignored --nocapture`
#[test]
#[ignore = "medição"]
fn medir() {
    let a = Amb::novo("medir");
    let n: usize = std::env::var("SAIDAS_N")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(5000);
    for i in 0..n {
        a.faixa(
            &format!("Artista {:03}/Album {}/{:02}.wav", i / 50, i / 10 % 5, i % 10),
            &format!("Musica {i}"),
            0.05,
        );
        if i % 4 == 0 {
            wav(
                &a.saida(&format!("solta {i}.wav")),
                0.05,
                &format!("Musica {i}"),
                "Fulano",
                "X",
            );
        }
    }
    let t = Instant::now();
    let c = a.plano().contagem();
    let primeira = t.elapsed();
    let t = Instant::now();
    a.plano();
    println!(
        "{n} faixas, {} soltas: primeira {primeira:?}, de novo {:?}; {c:?}",
        n / 4,
        t.elapsed()
    );
}
