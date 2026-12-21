//! Os campos da ficha que vieram do formato `.fext`: recusas, status, retomar, qualidade, requisitos e troca de id.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::ficha::{Qualidade, RespostaStatus, impressao, plataforma};
use super::rodar::{Aviso, ErroRodar, ler_linha};
use super::servico::Saude;
use super::{Ficha, Plugins, Tipo};

const SCRIPT: &str = if cfg!(windows) { "p.cmd" } else { "p.sh" };

fn casa(nome: &str) -> (PathBuf, Plugins) {
    let d = std::env::temp_dir().join(format!("paridade-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("recebidos")).unwrap();
    let p = Plugins::em(&d);
    (d, p)
}

fn ficha(id: &str) -> Ficha {
    Ficha {
        sites: vec!["rede.example".into()],
        servicos: vec!["Rede".into()],
        executavel: [(plataforma().to_owned(), SCRIPT.to_owned())].into(),
        args: vec!["{url}".into(), "{output}".into()],
        ..Ficha::de_teste(id)
    }
}

fn instalar(c: &Plugins, f: &Ficha, script: &str) {
    let d = c.instalados().join(&f.id);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("extension.json"), serde_json::to_string(f).unwrap()).unwrap();
    std::fs::write(d.join(SCRIPT), script).unwrap();
    super::executavel(&d.join(SCRIPT));
}

fn json(f: &Ficha) -> String {
    serde_json::to_string(f).unwrap()
}

#[test]
fn a_ficha_recusa_variaveis_perigosas_sites_e_campos_incoerentes() {
    let boa = ficha("a");
    assert!(Ficha::ler(&json(&boa)).is_ok());
    let ruins: Vec<(&str, Ficha)> = vec![
        (
            "PATH",
            Ficha {
                ambiente: [("Path".into(), "x".into())].into(),
                ..boa.clone()
            },
        ),
        (
            "LD_PRELOAD",
            Ficha {
                ambiente: [("LD_PRELOAD".into(), "x".into())].into(),
                ..boa.clone()
            },
        ),
        (
            "proxy",
            Ficha {
                ambiente: [("https_proxy".into(), "x".into())].into(),
                ..boa.clone()
            },
        ),
        (
            "do app",
            Ficha {
                ambiente: [("AUDIOPHILE_BROWSER".into(), "x".into())].into(),
                ..boa.clone()
            },
        ),
        (
            "site",
            Ficha {
                sites: vec!["rede..example".into()],
                ..boa.clone()
            },
        ),
        (
            "site sem ponto",
            Ficha {
                sites: vec!["localhost".into()],
                ..boa.clone()
            },
        ),
        (
            "status http",
            Ficha {
                endereco_status: Some("http://rede.example/s".into()),
                ..boa.clone()
            },
        ),
        (
            "status com senha",
            Ficha {
                endereco_status: Some("https://a:b@rede.example/".into()),
                ..boa.clone()
            },
        ),
        (
            "retomar",
            Ficha {
                retomar: vec!["--de={checkpoint}".into()],
                ..boa.clone()
            },
        ),
        (
            "requires",
            Ficha {
                requer: vec!["../x".into()],
                ..boa.clone()
            },
        ),
        (
            "etiquetas",
            Ficha {
                grava_tags: true,
                ..boa.clone()
            },
        ),
        (
            "catálogo",
            Ficha {
                catalogo: true,
                ..boa.clone()
            },
        ),
        (
            "impressão",
            Ficha {
                ids_antigos: vec!["xyz".into()],
                ..boa.clone()
            },
        ),
    ];
    for (nome, f) in ruins {
        assert!(Ficha::ler(&json(&f)).is_err(), "{nome}");
    }
    let mut repetida = boa.clone();
    let o = super::ficha::Opcao {
        chave: "q".into(),
        rotulo: String::new(),
        padrao: String::new(),
        escolhas: vec![super::ficha::Escolha {
            valor: "1".into(),
            rotulo: String::new(),
            qualidade: None,
            aceita_menor: false,
        }],
        args: vec![],
    };
    repetida.opcoes = vec![o.clone(), o];
    assert!(Ficha::ler(&json(&repetida)).is_err());
    // um plugin só de catálogo não recebe arquivos
    let so = Ficha {
        tipo: Tipo::Dados,
        catalogo: true,
        so_catalogo: true,
        args: vec!["--catalogo".into()],
        ..boa
    };
    assert!(Ficha::ler(&json(&so)).is_ok());
}

#[test]
fn os_eventos_novos_e_as_linhas_com_retorno_de_carro() {
    assert_eq!(
        ler_linha(r#"@audiophile {"event":"transfer","bytes":50,"total":200}"#),
        Aviso::Progresso(0.25)
    );
    assert_eq!(
        ler_linha(r#"@flacora {"event":"services","services":[" Rede ",""]}"#),
        Aviso::Servicos(vec!["Rede".into()])
    );
    assert_eq!(
        ler_linha(r#"@audiophile {"event":"checkpoint","token":"t1"}"#),
        Aviso::Ponto("t1".into())
    );
    let longo = format!(r#"@audiophile {{"event":"checkpoint","token":"{}"}}"#, "x".repeat(4097));
    assert!(matches!(ler_linha(&longo), Aviso::Registro(_)));
    let mut r = std::io::Cursor::new(b"10%\r20%\r\nfim".to_vec());
    let mut v = Vec::new();
    let mut b = Vec::new();
    while super::rodar::ler_ate_fim_de_linha(&mut r, &mut b).unwrap() > 0 {
        v.push(String::from_utf8(std::mem::take(&mut b)).unwrap());
    }
    assert_eq!(v, ["10%", "20%", "", "fim"]);
}

#[test]
fn a_qualidade_pedida_segue_escolha_e_servico() {
    let mut f = ficha("q");
    f.qualidade = Some(Qualidade::Cd);
    let escolha = |v: &str, q, menor| super::ficha::Escolha {
        valor: v.into(),
        rotulo: String::new(),
        qualidade: q,
        aceita_menor: menor,
    };
    f.opcoes = vec![super::ficha::Opcao {
        chave: "q".into(),
        rotulo: String::new(),
        padrao: "cd".into(),
        escolhas: vec![escolha("cd", None, false), escolha("hi", Some(Qualidade::Hires), true)],
        args: vec![],
    }];
    assert_eq!(f.qualidade_pedida(&[], None), (Some(Qualidade::Cd), false));
    let hi = [("q".to_owned(), "hi".to_owned())];
    assert_eq!(f.qualidade_pedida(&hi, None), (Some(Qualidade::Hires), true));
    f.qualidade_por_servico = [("rede".to_owned(), Qualidade::Best)].into();
    assert_eq!(f.qualidade_pedida(&hi, Some("Rede")).0, Some(Qualidade::Best));
}

/// Na primeira vez para no meio com um marcador; na segunda, recebe o marcador e a mesma pasta, e termina.
#[cfg(windows)]
const RETOMA: &str = "@echo off\r\nif \"%~3\"==\"\" (echo parte> \"%~2\\parte.txt\"& echo @audiophile {\"event\":\"checkpoint\",\"token\":\"t1\"}& exit /b 1)\r\nif not exist \"%~2\\parte.txt\" exit /b 2\r\necho %~4> \"%~2\\a.flac\"\r\necho Saved a.flac (1 MB)\r\n";
#[cfg(unix)]
const RETOMA: &str = "#!/bin/sh\nif [ -z \"$3\" ]; then echo parte > \"$2/parte.txt\"; echo '@audiophile {\"event\":\"checkpoint\",\"token\":\"t1\"}'; exit 1; fi\n[ -f \"$2/parte.txt\" ] || exit 2\necho \"$4\" > \"$2/a.flac\"\necho 'Saved a.flac (1 MB)'\n";

#[test]
fn um_download_que_parou_continua_da_mesma_pasta() {
    let (d, c) = casa("retomar");
    let mut f = ficha("r");
    f.retomar = vec!["--continuar".into(), "{checkpoint}".into()];
    instalar(&c, &f, RETOMA);
    let p = c.listar().remove(0);
    let nao = AtomicBool::new(false);
    let rec = d.join("recebidos");
    let link = "https://rede.example/1";
    assert!(c.baixar(&p, link, &rec, "x", &nao, |_| {}).is_err());
    // outro link não aproveita o que parou
    let outro = c.baixar(&p, "https://rede.example/2", &rec, "y", &nao, |_| {});
    assert!(outro.is_err());
    let pasta = c.baixar(&p, link, &rec, "x", &nao, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(pasta.join("a.flac")).unwrap().trim(), "t1");
    assert!(!pasta.join(".audiophile-retomar.json").exists());
    // a tentativa do outro link também deixou o marcador dela, e só ela pode usá-lo
    assert_eq!(std::fs::read_dir(rec.join(".plugins")).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn quem_exige_um_programa_ausente_nao_abre_e_passa_a_vez() {
    let (d, c) = casa("requer");
    let f = Ficha {
        requer: vec!["programa-que-nao-existe-123".into()],
        ..ficha("a")
    };
    instalar(&c, &f, "");
    let e = c.para_link(Tipo::Baixar, "https://rede.example/1").unwrap_err();
    assert!(matches!(&e, ErroRodar::FaltaPrograma { programa, .. } if programa == "programa-que-nao-existe-123"));
    instalar(&c, &ficha("b"), "");
    assert_eq!(
        c.para_link(Tipo::Baixar, "https://rede.example/1").unwrap().ficha.id,
        "b"
    );
    let presente = if cfg!(windows) { "cmd" } else { "sh" };
    assert!(super::servico::no_path(presente).is_some());
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(windows)]
const STATUS: &str = "@echo @audiophile {\"event\":\"services\",\"services\":[\"Rede\",\"Loja\"]}\r\n";
#[cfg(unix)]
const STATUS: &str = "#!/bin/sh\necho '@audiophile {\"event\":\"services\",\"services\":[\"Rede\",\"Loja\"]}'\n";

#[test]
fn o_status_diz_o_que_funciona_menos_o_que_as_regras_recusam() {
    let (d, c) = casa("status");
    super::regras::recusar_loja_de_teste(&c);
    instalar(
        &c,
        &Ficha {
            status: vec!["--status".into()],
            ..ficha("s")
        },
        STATUS,
    );
    let p = c.listar().remove(0);
    assert_eq!(
        c.conferir(&p, &AtomicBool::new(false)),
        Some(Saude::Servicos(vec!["Rede".into()]))
    );
    instalar(&c, &ficha("n"), STATUS);
    let n = c.listar().into_iter().find(|p| p.ficha.id == "n").unwrap();
    assert_eq!(c.conferir(&n, &AtomicBool::new(false)), None);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn o_status_por_endereco_le_o_campo_pedido() {
    // a ficha só aceita https; aqui o servidor de teste é local
    let base = super::site::testes::servir(vec![
        ("/cheio", "application/json", br#"{"ok":[1]}"#.to_vec()),
        ("/vazio", "application/json", br#"{"ok":[]}"#.to_vec()),
    ]);
    let campo = RespostaStatus::NonemptyArray { field: "ok".into() };
    let ver = |c: &str, r| super::servico::pelo_endereco(&format!("{base}/{c}"), r);
    assert_eq!(ver("cheio", Some(&campo)), Saude::Funciona);
    assert!(matches!(ver("vazio", Some(&campo)), Saude::Fora(_)));
    assert_eq!(ver("vazio", None), Saude::Funciona);
    assert!(matches!(ver("nada", None), Saude::Fora(_)));
}

#[test]
fn o_pacote_novo_herda_o_lugar_e_as_escolhas_do_id_antigo() {
    let (d, c) = casa("herdar");
    instalar(&c, &ficha("velho"), "");
    c.ligar("velho", false).unwrap();
    c.escolher("velho", "q", "hi").unwrap();
    std::fs::create_dir_all(c.dados_de("velho")).unwrap();
    let nova = Ficha {
        ids_antigos: vec![impressao("Velho")],
        ..ficha("novo")
    };
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in [("extension.json", json(&nova).into_bytes()), (SCRIPT, Vec::new())] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut z, &b).unwrap();
    }
    std::fs::write(d.join("n.zip"), z.finish().unwrap().into_inner()).unwrap();
    c.instalar(&d.join("n.zip"), true).unwrap();
    let l = c.listar();
    assert_eq!(l.iter().map(|p| p.ficha.id.as_str()).collect::<Vec<_>>(), ["novo"]);
    let e = c.estado();
    assert!(e.desligados.contains("novo") && e.opcoes["novo"]["q"] == "hi");
    assert!(c.dados_de("novo").exists() && !Path::new(&c.dados_de("velho")).exists());
    let _ = std::fs::remove_dir_all(&d);
}
