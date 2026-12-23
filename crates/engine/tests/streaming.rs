//! O celular ouvindo a coleção de um motor de verdade (R11): catálogo com só a diferença, som do original, do pronto e
//! convertido na hora, histórico, "Amei" e a conferência antes de apagar.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine::{Locais, Motor};
use serde_json::Value;
use sync::aparelho::Cliente;
use sync::catalogo::{Cabecalho, FaixaPc, Pagina};
use sync::ponto::Rede;
use sync::protocolo::{Operacao, Ouvida, Qualidade, RecebidoArquivo, codigos};

fn ruido(segundos: usize) -> Vec<i32> {
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    (0..segundos * 44_100 * 2)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 52) as i32 - 2048
        })
        .collect()
}

fn tags(titulo: &str, n: usize) -> Vec<(String, String)> {
    [
        ("ARTIST", "Ágata"),
        ("ALBUMARTIST", "Ágata"),
        ("ALBUM", "Disco"),
        ("TITLE", titulo),
        ("DATE", "2001"),
        ("TRACKNUMBER", &n.to_string()),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect()
}

fn flac(p: &Path, titulo: &str, n: usize, segundos: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let mut w = core_pipeline::flac::EscritorFlac::novo(p, 44_100, 2, 16, &tags(titulo, n), &[]).unwrap();
    w.escrever(&ruido(segundos)).unwrap();
    w.terminar().unwrap();
}

fn opus(p: &Path, titulo: &str, n: usize, segundos: usize) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let t = tags(titulo, n);
    let mut w = core_pipeline::opus::EscritorOpus::novo(p, 44_100, 2, Default::default(), &t, &[]).unwrap();
    let a: Vec<f32> = ruido(segundos).iter().map(|x| *x as f32 / 32768.0).collect();
    w.escrever(&a).unwrap();
    w.terminar().unwrap();
}

struct Palco {
    dir: PathBuf,
    m: Motor,
    rt: tokio::runtime::Runtime,
    ap: Cliente,
}

/// Coleção com duas faixas: "Um" (tem pronto) e "Dois" (só o FLAC).
fn palco(nome: &str) -> Palco {
    let dir = std::env::temp_dir().join(format!("streaming-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (col, prontos) = (dir.join("col"), dir.join("prontos"));
    flac(&col.join("Ágata/Disco/01 Um.flac"), "Um", 1, 5);
    flac(&col.join("Ágata/Disco/02 Dois.flac"), "Dois", 2, 20);
    opus(&prontos.join("Ágata/Disco/01 Um.opus"), "Um", 1, 5);
    let m = Motor::abrir(Locais::em(&dir.join("dados"))).unwrap();
    m.mudar_config(|c| {
        c.rede.ligada = true;
        c.esteira.colecao = col.clone();
        c.esteira.prontos = prontos.clone();
        // os prontos também na biblioteca: a cópia não pode virar outra música
        c.biblioteca.pastas = vec![col.clone(), prontos.clone()];
    })
    .unwrap();
    m.indexar().unwrap();
    assert!(m.remoto_ligar_com(Rede::Loopback).unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r = m.remoto().unwrap();
    let ap = rt.block_on(async {
        let ap = Cliente::abrir(
            sync::SecretKey::generate(),
            Rede::Loopback,
            r.servidor().endereco(),
            None,
        )
        .await
        .unwrap();
        ap.parear(&r.servidor().convite(), "Pixel", "celular").await.unwrap();
        ap
    });
    assert!(r.servidor().permitir(&ap.id()));
    Palco { dir, m, rt, ap }
}

impl Palco {
    fn catalogo(&self, era: &str, versao: i64) -> (Cabecalho, Pagina) {
        let op = Operacao::Colecao {
            era: era.into(),
            versao,
            depois: String::new(),
            app: "2.0.0".into(),
        };
        let (c, b) = self.rt.block_on(self.ap.baixar_corpo(op, 1 << 24)).unwrap();
        (serde_json::from_value(c).unwrap(), sync::catalogo::abrir(&b).unwrap())
    }

    /// Ouve inteira: o cabeçalho, os bytes, quando chegou o primeiro e quando acabou.
    fn ouvir(&self, faixa: &str, q: Qualidade, desde: u64) -> (Value, Vec<u8>, Duration, Duration) {
        let op = Operacao::Ouvir {
            faixa: faixa.into(),
            qualidade: q,
            desde,
            rev: String::new(),
        };
        self.rt.block_on(async {
            let t0 = Instant::now();
            let (v, mut r) = self.ap.abrir_fluxo(op).await.unwrap();
            let (mut b, mut buf, mut primeiro) = (Vec::new(), vec![0u8; 65536], None);
            while let Some(n) = r.read(&mut buf).await.unwrap() {
                primeiro.get_or_insert_with(|| t0.elapsed());
                b.extend_from_slice(&buf[..n]);
            }
            (v, b, primeiro.unwrap(), t0.elapsed())
        })
    }

    fn chamar(&self, op: Operacao) -> Value {
        self.rt.block_on(self.ap.chamar(op)).unwrap()
    }

    fn fim(self) {
        self.m.remoto_desligar();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn achar<'a>(p: &'a Pagina, titulo: &str) -> &'a FaixaPc {
    p.faixas.iter().find(|f| f.titulo == titulo).unwrap()
}

#[test]
fn catalogo_do_celular_so_com_a_diferenca() {
    let p = palco("catalogo");
    let id = p.m.com_banco(|b| b.criar_playlist("Minhas", None, "")).unwrap();
    let um = p.dir.join("col/Ágata/Disco/01 Um.flac");
    let caminhos: Vec<String> =
        p.m.com_banco(|b| b.linhas_colecao())
            .unwrap()
            .into_iter()
            .map(|l| l.caminho)
            .filter(|c| c.ends_with("Um.flac"))
            .collect();
    p.m.com_banco(|b| b.definir_faixas_da_playlist(id, &caminhos)).unwrap();
    let (c, pag) = p.catalogo("", 0);
    assert!(c.tudo && !c.mais && c.total == 2, "{c:?}");
    assert_eq!(pag.faixas.len(), 2, "a cópia pronta não é outra música");
    let (f1, f2) = (achar(&pag, "Um"), achar(&pag, "Dois"));
    assert_eq!(f1.rel, "Ágata/Disco/01 Um.opus");
    assert!(f1.bytes_pronto > 0 && f1.original && f2.rel.is_empty());
    let l = pag.playlists.as_ref().unwrap();
    assert_eq!((l[0].nome.as_str(), &l[0].faixas), ("Minhas", &vec![f1.id.clone()]));
    assert_eq!(p.m.app_do_aparelho(&p.ap.id()).as_deref(), Some("2.0.0"));
    // nada mudou: página vazia
    let (c2, vazia) = p.catalogo(&c.era, c.versao);
    assert!(!c2.tudo && vazia.faixas.is_empty() && c2.versao == c.versao);
    // "Amei" no celular aparece no PC e volta no catálogo, só ela
    p.chamar(Operacao::Amar {
        faixas: vec![f2.id.clone()],
        amada: true,
    });
    let (c3, d) = p.catalogo(&c.era, c.versao);
    assert_eq!((d.faixas.len(), d.faixas[0].amada), (1, true));
    // o arquivo muda de pasta: a mesma faixa, com o mesmo ID; o outro some
    let novo = p.dir.join("col/Ágata/Outra pasta/02 Dois.flac");
    std::fs::create_dir_all(novo.parent().unwrap()).unwrap();
    std::fs::rename(p.dir.join("col/Ágata/Disco/02 Dois.flac"), &novo).unwrap();
    std::fs::remove_file(&um).unwrap();
    std::fs::remove_file(p.dir.join("prontos/Ágata/Disco/01 Um.opus")).unwrap();
    p.m.indexar().unwrap();
    p.m.catalogo_do_celular().unwrap();
    let (_, d) = p.catalogo(&c.era, c3.versao);
    assert!(d.faixas.iter().any(|f| f.id == f1.id && f.sumiu), "{:?}", d.faixas);
    assert!(
        d.faixas.iter().all(|f| f.id == f1.id || f.id == f2.id),
        "mudar de pasta não cria outra faixa"
    );
    assert!(matches!(p.m.fonte_de(&f2.id, Qualidade::Original), Ok(f) if f.tipo == "audio/flac"));
    // outro banco (era): tudo de novo
    assert!(p.catalogo("outra", 99).0.tudo);
    p.fim();
}

#[test]
fn som_do_original_do_pronto_e_convertido_na_hora() {
    let p = palco("som");
    let (_, pag) = p.catalogo("", 0);
    let (um, dois) = (achar(&pag, "Um").id.clone(), achar(&pag, "Dois").id.clone());
    let original = std::fs::read(p.dir.join("col/Ágata/Disco/02 Dois.flac")).unwrap();
    let (v, b, ..) = p.ouvir(&dois, Qualidade::Original, 0);
    assert!(b == original && v["tipo"] == "audio/flac" && v["qualidade"] == "original");
    let (v, b, ..) = p.ouvir(&um, Qualidade::Opus160, 0);
    let pronto = std::fs::read(p.dir.join("prontos/Ágata/Disco/01 Um.opus")).unwrap();
    assert!(b == pronto, "o pronto vai como está: {v}");
    // convertida: sem tamanho na primeira vez, com tamanho e os mesmos bytes na segunda
    let (v, b, primeiro, total) = p.ouvir(&dois, Qualidade::Opus96, 0);
    println!("20 s convertidos: primeiro byte {primeiro:?}, tudo {total:?} (compilação de testes)");
    assert!(v["tamanho"].is_null() && v["qualidade"] == "opus96", "{v}");
    assert!(b.starts_with(b"OggS") && b.len() > 100_000);
    let (v2, b2, ..) = p.ouvir(&dois, Qualidade::Opus96, 1000);
    assert_eq!((v2["tamanho"].as_u64(), &v2["rev"]), (Some(b.len() as u64), &v["rev"]));
    assert!(b2 == b[1000..]);
    let arq = p.dir.join("ouvida.opus");
    std::fs::write(&arq, &b).unwrap();
    let d = core_audio::decodificar::conferir(&arq, &Default::default()).unwrap();
    assert!(d.integro(), "{}", d.problema());
    // preparada antes de ser pedida
    p.chamar(Operacao::Preparar {
        tocando: um.clone(),
        de_fora: true,
        faixas: vec![dois.clone()],
        qualidade: Qualidade::Opus64,
        qualidade_tocando: Some(Qualidade::Opus96),
    });
    let o = p.m.ouvintes();
    assert_eq!((o.len(), o[0].titulo.as_str(), o[0].nome.as_str()), (1, "Um", "Pixel"));
    assert_eq!(
        o[0].qualidade,
        Some(Qualidade::Opus96),
        "a do que toca, não a das próximas"
    );
    let t0 = Instant::now();
    loop {
        let f = p.m.fonte_de(&dois, Qualidade::Opus64).unwrap();
        if f.tamanho.is_some() {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(50));
    }
    // parou
    p.chamar(Operacao::Preparar {
        tocando: String::new(),
        de_fora: false,
        faixas: vec![],
        qualidade: Qualidade::Opus64,
        qualidade_tocando: None,
    });
    assert!(p.m.ouvintes().is_empty());
    // só IDs do catálogo
    for ruim in [
        "../../dados/biblioteca.db",
        "0000000000000000",
        "C:\\Windows\\win.ini",
        "",
    ] {
        let op = Operacao::Ouvir {
            faixa: ruim.into(),
            qualidade: Qualidade::Original,
            desde: 0,
            rev: String::new(),
        };
        let e = p.rt.block_on(p.ap.abrir_fluxo(op)).err().unwrap();
        assert_eq!(e.codigo, codigos::NAO_ACHADO, "{ruim}");
    }
    p.fim();
}

#[test]
fn historico_uma_vez_e_conferencia_dos_arquivos() {
    let p = palco("historico");
    let (_, pag) = p.catalogo("", 0);
    let um = achar(&pag, "Um").id.clone();
    let vezes = vec![
        Ouvida {
            faixa: um.clone(),
            quando: 1_700_000_000,
            ms: 5000,
        },
        Ouvida {
            faixa: "ffffffffffffffff".into(),
            quando: 1_700_000_100,
            ms: 5000,
        },
    ];
    assert_eq!(p.chamar(Operacao::Ouvidas { vezes: vezes.clone() })["novas"], 1);
    assert_eq!(p.chamar(Operacao::Ouvidas { vezes })["novas"], 0);
    let h = p.m.com_banco(|b| b.historico(10)).unwrap();
    assert_eq!(
        (h.len(), h[0].aparelho.as_str(), h[0].titulo.as_str()),
        (1, "Pixel", "Um")
    );
    // o próprio aparelho não recebe de volta o que tocou nele
    let v = p.chamar(Operacao::HistoricoPc { desde: 0, limite: 10 });
    assert_eq!(v["plays"].as_array().unwrap().len(), 0);
    let rel = "Ágata/Disco/01 Um.opus";
    let hash = sync::manifesto::hash_arquivo(&p.dir.join("prontos").join(rel)).unwrap();
    let r = |c: &str, h: &str| RecebidoArquivo {
        caminho: c.into(),
        hash: h.into(),
    };
    let v = p.chamar(Operacao::Conferir {
        arquivos: vec![
            r(rel, &hash),
            r(rel, "outro"),
            r("nao/ha.opus", &hash),
            r("../col/Ágata/Disco/02 Dois.flac", ""),
            r(rel, ""),
        ],
    });
    assert_eq!(v["tem"], serde_json::json!([true, false, false, false, false]));
    p.fim();
}
