//! O navegador é sempre de mentira: um script que o plugin (outro script) deixa aberto.

use std::io::{Cursor, Write};
use std::sync::Arc;

use super::*;
use crate::plugins::rodar::{Aviso, Trabalho, rodar};
use crate::plugins::{Efeito, Plugin, Tipo};

const SCRIPT: &str = if cfg!(windows) { "p.cmd" } else { "p.sh" };
const LINK: &str = "https://rede.example/1";

fn casa(nome: &str) -> (PathBuf, Plugins) {
    let d = std::env::temp_dir().join(format!("navegador-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let p = Plugins::em(&d);
    (d, p)
}

fn ficha_nav(programa: &str) -> FichaNavegador {
    FichaNavegador {
        id: "leve".into(),
        nome: "Leve".into(),
        versao: "0.1".into(),
        executavel: [(plataforma().to_owned(), programa.to_owned())].into(),
        args: vec!["--sem-janela".into(), "a b".into()],
        protocolo: "exemplo-1".into(),
        sha256: None,
        gerada: false,
        ..Default::default()
    }
}

fn zip_com(arquivos: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, b) in arquivos {
        w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn json(f: &FichaNavegador) -> String {
    serde_json::to_string(f).unwrap()
}

/// O navegador de mentira: conta que está vivo num arquivo, sem parar, e prende a saída de quem o abriu.
#[cfg(windows)]
const NAVEGADOR: &str = "@echo off\r\necho x> \"%~1\\preso.txt\"\r\n:de_novo\r\necho x>> \"%~2\"\r\nping -n 2 127.0.0.1 >nul\r\ngoto de_novo\r\n";
#[cfg(unix)]
const NAVEGADOR: &str = "#!/bin/sh\necho x > \"$1/preso.txt\"\nwhile :; do echo x >> \"$2\"; sleep 0.2; done\n";

fn com_navegador(d: &Path, c: &Plugins) {
    let z = zip_com(&[
        ("browser.json", json(&ficha_nav(&format!("bin/{SCRIPT}"))).as_bytes()),
        (&format!("bin/{SCRIPT}"), NAVEGADOR.as_bytes()),
    ]);
    std::fs::write(d.join("nav.zip"), z).unwrap();
    assert_eq!(c.instalar_navegador(&d.join("nav.zip")).unwrap().nome, "Leve");
}

fn plugin(c: &Plugins, id: &str, navegador: bool, script: &str) -> Plugin {
    let ficha = Ficha {
        sites: vec!["rede.example".into()],
        executavel: [(plataforma().to_owned(), SCRIPT.to_owned())].into(),
        args: vec!["{url}".into(), "{output}".into(), "{browser}".into()],
        navegador,
        ..Ficha::de_teste(id)
    };
    let pasta = c.instalados().join(id);
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("extension.json"), serde_json::to_string(&ficha).unwrap()).unwrap();
    std::fs::write(pasta.join(SCRIPT), script).unwrap();
    super::super::executavel(&pasta.join(SCRIPT));
    c.listar().into_iter().find(|p| p.ficha.id == id).unwrap()
}

fn vai(
    c: &Plugins,
    p: &Plugin,
    d: &Path,
    prazo: Duration,
    cancelar: &AtomicBool,
    contar: impl FnMut(&Aviso),
) -> Result<Vec<PathBuf>, ErroRodar> {
    let t = Trabalho {
        link: LINK,
        arquivo: Path::new(""),
        saida: &d.join("saida"),
        opcoes: &[],
        prazo,
    };
    rodar(c, p, &t, cancelar, contar)
}

const DIZ: &str = if cfg!(windows) {
    "@echo off\r\necho 1[%AUDIOPHILE_BROWSER%]\r\necho 2[%AUDIOPHILE_BROWSER_ARGS%]\r\necho 3[%AUDIOPHILE_BROWSER_PROTOCOL%]\r\necho 4[%AUDIOPHILE_BROWSER_VERSION%]\r\necho 5[%AUDIOPHILE_BROWSER_PROFILE%]\r\necho 6[%~3]\r\nif exist \"%AUDIOPHILE_BROWSER_PROFILE%\\\" echo perfil\r\n"
} else {
    "#!/bin/sh\necho \"1[$AUDIOPHILE_BROWSER]\"\necho \"2[$AUDIOPHILE_BROWSER_ARGS]\"\necho \"3[$AUDIOPHILE_BROWSER_PROTOCOL]\"\necho \"4[$AUDIOPHILE_BROWSER_VERSION]\"\necho \"5[$AUDIOPHILE_BROWSER_PROFILE]\"\necho \"6[$3]\"\nif [ -d \"$AUDIOPHILE_BROWSER_PROFILE\" ]; then echo perfil; fi\n"
};

fn linhas(c: &Plugins, p: &Plugin, d: &Path) -> Vec<String> {
    let mut v = Vec::new();
    vai(c, p, d, Duration::from_secs(30), &AtomicBool::new(false), |a| {
        if let Aviso::Registro(l) = a {
            v.push(l.clone());
        }
    })
    .unwrap();
    v
}

#[test]
fn so_quem_pede_recebe_o_navegador() {
    let (d, c) = casa("variaveis");
    com_navegador(&d, &c);
    let v = linhas(&c, &plugin(&c, "pede", true, DIZ), &d);
    let programa = c.pasta_do_navegador().join("bin").join(SCRIPT);
    assert_eq!(v[0], format!("1[{}]", programa.display()));
    assert_eq!(v[1], r#"2[["--sem-janela","a b"]]"#);
    assert_eq!((v[2].as_str(), v[3].as_str()), ("3[exemplo-1]", "4[0.1]"));
    assert_eq!(v[5], format!("6[{}]", c.pasta_do_navegador().display()));
    assert_eq!(v[6], "perfil");
    let perfil = PathBuf::from(v[4].trim_start_matches("5[").trim_end_matches(']'));
    assert!(perfil.is_absolute() && !perfil.exists(), "{perfil:?}");

    let v = linhas(&c, &plugin(&c, "nao", false, DIZ), &d);
    for (n, l) in v[..5].iter().enumerate() {
        assert!(
            !l.contains(SCRIPT) && !l.contains("exemplo-1") && !l.contains("0.1]"),
            "{n}: {l}"
        );
    }
    assert_eq!(v[5], "6[{browser}]");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_ficha_do_plugin_sem_o_campo_nao_pede_navegador() {
    let j = serde_json::to_string(&Ficha {
        sites: vec!["rede.example".into()],
        ..Ficha::de_teste("a")
    })
    .unwrap();
    let sem = j.replace("\"browser\":false,", "");
    assert!(!sem.contains("browser") && !Ficha::ler(&sem).unwrap().navegador);
    assert!(
        Ficha::ler(&j.replace("\"browser\":false", "\"browser\":true"))
            .unwrap()
            .navegador
    );
}

#[test]
fn pacote_ruim_nao_entra_e_o_de_antes_fica() {
    let (d, c) = casa("ruim");
    com_navegador(&d, &c);
    let bom = ficha_nav("n.exe");
    let muda = |f: &dyn Fn(&mut FichaNavegador)| {
        let mut x = bom.clone();
        f(&mut x);
        json(&x)
    };
    let casos: Vec<(&str, Vec<u8>)> = vec![
        ("não é zip", b"MZ nada".to_vec()),
        ("sem ficha nem programa", zip_com(&[("leia.txt", b"x")])),
        ("sem programa", zip_com(&[("browser.json", json(&bom).as_bytes())])),
    ]
    .into_iter()
    .chain(
        [
            ("id", muda(&|f| f.id = "../x".into())),
            ("versão", muda(&|f| f.versao = " ".into())),
            ("protocolo", muda(&|f| f.protocolo = String::new())),
            (
                "sai da pasta",
                muda(&|f| f.executavel = [(plataforma().into(), "../n.exe".into())].into()),
            ),
            (
                "plataforma",
                muda(&|f| f.executavel = [("outro-pc".into(), "n.exe".into())].into()),
            ),
            (
                "soma",
                muda(&|f| f.sha256 = Some([(plataforma().into(), "00".into())].into())),
            ),
        ]
        .map(|(n, j)| (n, zip_com(&[("browser.json", j.as_bytes()), ("n.exe", b"x")]))),
    )
    .chain([(
        "arquivo que sai",
        zip_com(&[
            ("browser.json", json(&bom).as_bytes()),
            ("n.exe", b"x"),
            ("../fora.txt", b"x"),
        ]),
    )])
    .collect();
    for (nome, z) in casos {
        std::fs::write(d.join("x.zip"), z).unwrap();
        assert!(c.espiar_navegador(&d.join("x.zip")).is_err(), "{nome}");
        assert!(c.instalar_navegador(&d.join("x.zip")).is_err(), "{nome}");
        assert!(
            matches!(c.navegador(), Situacao::Pronto(n) if n.ficha.versao == "0.1"),
            "{nome}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn entra_por_pasta_some_e_sai() {
    let (d, c) = casa("pasta");
    assert_eq!(c.navegador(), Situacao::Nenhum);
    let p = d.join("pacote");
    std::fs::create_dir_all(p.join("bin")).unwrap();
    std::fs::write(p.join("browser.json"), json(&ficha_nav("bin/n.exe"))).unwrap();
    std::fs::write(p.join("bin/n.exe"), "x").unwrap();
    c.instalar_navegador(&p).unwrap();
    c.instalar_navegador(&p.join("browser.json")).unwrap();
    assert!(matches!(c.navegador(), Situacao::Pronto(_)));
    std::fs::remove_file(c.pasta_do_navegador().join("bin/n.exe")).unwrap();
    assert_eq!(c.navegador(), Situacao::Ausente("Leve".into()));
    c.remover_navegador().unwrap();
    assert_eq!(c.navegador(), Situacao::Nenhum);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn sem_navegador_o_plugin_nao_abre_e_o_pedido_segue() {
    let (d, c) = casa("sem");
    let marca = d.join("abriu.txt");
    let script = if cfg!(windows) {
        format!("@echo x> \"{}\"\r\n", marca.display())
    } else {
        format!("#!/bin/sh\necho x > '{}'\n", marca.display())
    };
    let p = plugin(&c, "a", true, &script);
    let e = vai(&c, &p, &d, Duration::from_secs(20), &AtomicBool::new(false), |_| {}).unwrap_err();
    assert_eq!(e, ErroRodar::SemNavegador("a".into()));
    assert!(!marca.exists());
    assert_eq!(c.para_link(Tipo::Baixar, LINK).unwrap_err(), e);
    // a regra do link fala antes da falta do navegador
    crate::plugins::regras::recusar_loja_de_teste(&c);
    assert!(matches!(
        c.para_link(Tipo::Baixar, "https://loja.example/1"),
        Err(ErroRodar::Recusado(_))
    ));
    // outro plugin do mesmo site assume
    plugin(&c, "b", false, &script);
    assert_eq!(c.para_link(Tipo::Baixar, LINK).unwrap().ficha.id, "b");
    com_navegador(&d, &c);
    assert_eq!(c.para_link(Tipo::Baixar, LINK).unwrap().ficha.id, "a");
    let _ = std::fs::remove_dir_all(&d);
}

/// Abre o navegador em segundo plano e só segue quando ele está mesmo de pé.
fn abre_e(vivo: &Path, depois: &str) -> String {
    if cfg!(windows) {
        format!(
            "@echo off\r\nstart \"\" /b cmd /c call \"%AUDIOPHILE_BROWSER%\" \"%AUDIOPHILE_BROWSER_PROFILE%\" \"{0}\"\r\n:espera\r\nif not exist \"{0}\" goto espera\r\necho aberto\r\n{depois}",
            vivo.display()
        )
    } else {
        format!(
            "#!/bin/sh\n\"$AUDIOPHILE_BROWSER\" \"$AUDIOPHILE_BROWSER_PROFILE\" '{0}' &\nwhile [ ! -e '{0}' ]; do sleep 0.05; done\necho aberto\n{depois}",
            vivo.display()
        )
    }
}

const FICA: &str = if cfg!(windows) {
    "ping -n 60 127.0.0.1 >nul\r\n"
} else {
    "sleep 60\n"
};

fn morreu(vivo: &Path) {
    let n = || std::fs::metadata(vivo).unwrap().len();
    let antes = n();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(antes, n(), "o navegador ainda está aberto");
}

fn perfis(c: &Plugins) -> usize {
    std::fs::read_dir(c.raiz.join("tmp/navegador")).map_or(0, Iterator::count)
}

#[test]
fn o_navegador_fecha_no_sucesso_na_falha_no_prazo_e_no_cancelamento() {
    let (d, c) = casa("fecha");
    com_navegador(&d, &c);
    let longe = Duration::from_secs(60);
    for (id, depois, prazo) in [
        ("sucesso", "", longe),
        ("falha", if cfg!(windows) { "exit /b 3\r\n" } else { "exit 3\n" }, longe),
        ("prazo", FICA, Duration::from_secs(3)),
        ("cancela", FICA, longe),
    ] {
        let vivo = d.join(format!("{id}.txt"));
        let p = plugin(&c, id, true, &abre_e(&vivo, depois));
        let cancelar = AtomicBool::new(false);
        let t = Instant::now();
        let r = vai(&c, &p, &d, prazo, &cancelar, |a| {
            if id == "cancela" && *a == Aviso::Registro("aberto".into()) {
                cancelar.store(true, Ordering::Relaxed);
            }
        });
        // o navegador segura a saída do plugin; nem assim o app fica esperando
        assert!(t.elapsed() < Duration::from_secs(30), "{id}: {:?}", t.elapsed());
        match id {
            "sucesso" => assert!(r.is_ok(), "{r:?}"),
            "falha" => assert!(matches!(r, Err(ErroRodar::Falhou(_))), "{r:?}"),
            "prazo" => assert_eq!(r, Err(ErroRodar::Demorou)),
            _ => assert_eq!(r, Err(ErroRodar::Cancelado)),
        }
        assert_eq!(perfis(&c), 0, "{id}");
        morreu(&vivo);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn um_navegador_por_vez_e_quem_espera_pode_desistir() {
    let (d, c) = casa("vez");
    com_navegador(&d, &c);
    let p = plugin(&c, "a", true, &abre_e(&d.join("vivo.txt"), FICA));
    let f = p.ficha.clone();
    let parar = Arc::new(AtomicBool::new(false));
    let primeiro = {
        let (c, d, parar) = (c.clone(), d.clone(), parar.clone());
        std::thread::spawn(move || vai(&c, &p, &d, Duration::from_secs(60), &parar, |_| {}))
    };
    let t = Instant::now();
    while !d.join("vivo.txt").exists() {
        assert!(t.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(20));
    }
    let nao = AtomicBool::new(false);
    assert!(matches!(
        c.emprestar(&f, Duration::from_millis(300), &nao),
        Err(ErroRodar::Falhou(_))
    ));
    assert!(matches!(
        c.emprestar(&f, Duration::from_secs(60), &AtomicBool::new(true)),
        Err(ErroRodar::Cancelado)
    ));
    assert!(c.remover_navegador().is_err() && c.instalar_navegador(&d.join("nav.zip")).is_err());
    parar.store(true, Ordering::Relaxed);
    let segundo = c.emprestar(&f, Duration::from_secs(30), &nao).unwrap().unwrap();
    assert_eq!(primeiro.join().unwrap(), Err(ErroRodar::Cancelado));
    assert_eq!(perfis(&c), 1);
    drop(segundo);
    assert_eq!(perfis(&c), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn o_bloqueio_vale_para_o_navegador_e_para_o_plugin_ja_instalados() {
    let (d, c) = casa("bloqueio");
    com_navegador(&d, &c);
    let mut p = plugin(&c, "a", true, DIZ).ficha;
    p.ambiente = [("NAVEGADOR_RUIM_HOME".to_owned(), "{browser}".to_owned())].into();
    std::fs::write(
        c.instalados().join("a/extension.json"),
        serde_json::to_string(&p).unwrap(),
    )
    .unwrap();
    assert_eq!(c.listar()[0].decisao.efeito, Efeito::Permitir);

    // o exemplo que o app escreve é válido e não bloqueia nada
    let exemplo = c.criar_bloqueio().unwrap();
    assert!(c.bloqueios().erro.is_none());
    assert!(matches!(c.navegador(), Situacao::Pronto(_)));

    let outro = exemplo.with_file_name("meus.toml");
    let por = |t: &str| std::fs::write(&outro, t).unwrap();
    por("[[bloqueio]]\nnome='Navegador Ruim'\nmotivo='não quero'\n");
    let l = c.listar();
    assert_eq!(l[0].decisao.efeito, Efeito::Recusar);
    assert!(l[0].decisao.frase().contains("não quero"));
    assert!(c.ativos(Tipo::Baixar).is_empty());
    assert!(matches!(c.navegador(), Situacao::Pronto(_)));

    por("[[bloqueio]]\nnome='L'\ncontem=['le-ve']\n");
    assert!(matches!(c.navegador(), Situacao::Bloqueado(n, _) if n == "Leve"));
    assert!(matches!(
        c.instalar_navegador(&d.join("nav.zip")),
        Err(ErroPlugin::Recusado { .. })
    ));

    // com erro no arquivo, nada que use navegador passa
    for ruim in ["[[bloqueio]", "[[bloqueio]]\nnome='ab'\n"] {
        por(ruim);
        assert!(c.bloqueios().erro.is_some());
        assert!(matches!(c.navegador(), Situacao::Bloqueado(..)));
        assert_eq!(c.listar()[0].decisao.efeito, Efeito::Recusar);
    }
    let _ = std::fs::remove_dir_all(&d);
}

// ---- ficha gerada pelo app ----

/// Um programa com o nome dado: `.exe` no Windows; no Unix, um arquivo que pode rodar.
fn prog(n: &str) -> String {
    if cfg!(windows) {
        format!("{n}.exe")
    } else {
        n.to_owned()
    }
}

fn biblioteca(n: &str) -> String {
    if cfg!(windows) {
        format!("{n}.dll")
    } else {
        format!("{n}.so")
    }
}

/// Zip sem ficha: os `programas` saem marcados como executáveis.
fn zip_sem_ficha(arquivos: &[(String, &[u8])], programas: &[String]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, b) in arquivos {
        let o = zip::write::SimpleFileOptions::default();
        let o = if programas.contains(n) {
            o.unix_permissions(0o755)
        } else {
            o.unix_permissions(0o644)
        };
        w.start_file(n.as_str(), o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn sem_ficha_com_um_programa_o_app_monta_e_grava_a_ficha() {
    let (d, c) = casa("gerada-um");
    let programa = format!("bin/{}", prog("leve"));
    let z = zip_sem_ficha(
        &[(programa.clone(), b"corpo"), ("bin/dados.txt".into(), b"x")],
        std::slice::from_ref(&programa),
    );
    let arquivo = d.join("Pacote Leve 2.zip");
    std::fs::write(&arquivo, z).unwrap();
    let espiada = c.espiar_navegador(&arquivo).unwrap();
    assert!(espiada.gerada);
    let f = c.instalar_navegador(&arquivo).unwrap();
    assert_eq!(f, espiada);
    assert_eq!((f.id.as_str(), f.nome.as_str()), ("pacote-leve-2", "Pacote Leve 2"));
    assert_eq!(f.programa(), Some(programa.as_str()));
    assert!(f.args.is_empty());
    assert_eq!(f.protocolo, "desconhecido");
    assert_eq!(f.versao, i18n::tr!("desconhecida"));
    let soma = f.sha256.as_ref().unwrap().get(plataforma()).unwrap();
    assert_eq!(soma.len(), 64);
    // a ficha fica gravada na pasta instalada e é a que vale nas próximas vezes
    let gravada = std::fs::read_to_string(c.ficha_do_navegador()).unwrap();
    assert!(gravada.contains("\"generated\": true"));
    assert!(matches!(c.navegador(), Situacao::Pronto(n) if n.ficha == f));

    // uma pasta sem ficha também serve; o id sai do nome dela
    let p = d.join("Minha.Pasta Nova");
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join(prog("x")), "y").unwrap();
    super::super::executavel(&p.join(prog("x")));
    let f = c.instalar_navegador(&p).unwrap();
    assert_eq!(
        (f.id.as_str(), f.nome.as_str()),
        ("minha-pasta-nova", "Minha.Pasta Nova")
    );
    assert!(!p.join("browser.json").exists(), "a pasta de origem não é tocada");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn sem_ficha_com_varios_programas_escolhe_por_regra_e_deixa_trocar() {
    let (d, c) = casa("gerada-varios");
    let (ajuda, principal, fundo) = (
        prog("ajuda"),
        format!("sub/{}", prog("principal")),
        format!("sub/zz/{}", prog("a")),
    );
    let programas = [ajuda.clone(), principal.clone(), fundo.clone()];
    let z = zip_sem_ficha(
        &[
            (ajuda.clone(), b"1"),
            (principal.clone(), b"2"),
            (format!("sub/{}", biblioteca("principal")), b"3"),
            ("sub/9.8.7/recursos.txt".into(), b"4"),
            (fundo.clone(), b"5"),
        ],
        &programas,
    );
    std::fs::write(d.join("varios.zip"), z).unwrap();
    let f = c.instalar_navegador(&d.join("varios.zip")).unwrap();
    assert_eq!(
        f.programa(),
        Some(principal.as_str()),
        "o que tem a biblioteca irmã vem antes"
    );
    assert_eq!(f.versao, "9.8.7", "os números da pasta ao lado");
    assert_eq!(
        c.programas_do_navegador(),
        vec![principal.clone(), ajuda.clone(), fundo.clone()]
    );

    let trocada = c.trocar_programa_do_navegador(&ajuda).unwrap();
    assert_eq!(
        (trocada.programa(), trocada.id.as_str()),
        (Some(ajuda.as_str()), "varios")
    );
    assert!(trocada.args.is_empty());
    assert!(matches!(c.navegador(), Situacao::Pronto(n) if n.ficha == trocada));
    assert!(c.trocar_programa_do_navegador("nada/que-exista").is_err());
    assert!(c.trocar_programa_do_navegador("../fora").is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn navegador_passa_de_256_arquivos_mas_nao_do_limite_dele() {
    let (d, c) = casa("gerada-limite");
    let programa = prog("grande");
    let mut arquivos: Vec<(String, &[u8])> = (0..300).map(|i| (format!("r/{i}.txt"), &b"x"[..])).collect();
    arquivos.push((programa.clone(), b"p"));
    std::fs::write(
        d.join("grande.zip"),
        zip_sem_ficha(&arquivos, std::slice::from_ref(&programa)),
    )
    .unwrap();
    assert!(c.instalar_navegador(&d.join("grande.zip")).unwrap().gerada);

    let demais: Vec<(String, &[u8])> = (0..8193).map(|i| (format!("{i}"), &b""[..])).collect();
    std::fs::write(d.join("demais.zip"), zip_sem_ficha(&demais, &[])).unwrap();
    let e = c.instalar_navegador(&d.join("demais.zip")).unwrap_err().to_string();
    assert!(e.contains(i18n::tr!("o pacote tem arquivos demais")), "{e}");
    // o de antes fica
    assert!(matches!(c.navegador(), Situacao::Pronto(n) if n.ficha.id == "grande"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_ficha_que_vem_no_pacote_manda_e_nao_e_tocada() {
    let (d, c) = casa("gerada-presente");
    com_navegador(&d, &c);
    let antes = std::fs::read_to_string(c.ficha_do_navegador()).unwrap();
    let Situacao::Pronto(n) = c.navegador() else { panic!() };
    assert!(!n.ficha.gerada);
    assert_eq!(n.ficha.args, ["--sem-janela", "a b"]);
    assert!(c.trocar_programa_do_navegador(&format!("bin/{SCRIPT}")).is_err());
    assert_eq!(std::fs::read_to_string(c.ficha_do_navegador()).unwrap(), antes);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn o_bloqueio_vale_para_a_ficha_gerada() {
    let (d, c) = casa("gerada-bloqueio");
    let programa = prog("leve");
    std::fs::write(
        d.join("Pacote Leve.zip"),
        zip_sem_ficha(&[(programa.clone(), b"x")], std::slice::from_ref(&programa)),
    )
    .unwrap();
    let arquivo = c.criar_bloqueio().unwrap().with_file_name("meus.toml");
    std::fs::write(&arquivo, "[[bloqueio]]\nnome='P'\ncontem=['pacote-leve']\n").unwrap();
    assert!(matches!(
        c.instalar_navegador(&d.join("Pacote Leve.zip")),
        Err(ErroPlugin::Recusado { .. })
    ));
    assert_eq!(c.navegador(), Situacao::Nenhum);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_versao_sai_do_bloco_de_versao_do_exe() {
    let d = std::env::temp_dir().join(format!("navegador-versao-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut b = b"MZ".to_vec();
    b.resize((1 << 20) - 5, 0); // a marca fica cortada entre dois pedaços da leitura
    b.extend([0xBD, 0x04, 0xEF, 0xFE, 0x00, 0x00, 0x01, 0x00]);
    b.extend((3u32 << 16 | 14).to_le_bytes());
    b.extend((15u32 << 16 | 92).to_le_bytes());
    b.extend([0; 64]);
    std::fs::write(d.join("v.exe"), &b).unwrap();
    assert_eq!(
        gerada::versao_do_arquivo(&d.join("v.exe")).as_deref(),
        Some("3.14.15.92")
    );
    std::fs::write(d.join("w.exe"), b"nada").unwrap();
    assert_eq!(gerada::versao_do_arquivo(&d.join("w.exe")), None);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn o_id_gerado_segue_o_contrato() {
    for (nome, id) in [
        ("Pacote Leve 2", "pacote-leve-2"),
        ("  --Ação!!  ", "a-o"),
        ("", "navegador"),
        ("___", "___"),
    ] {
        assert_eq!(gerada::id_de(nome), id);
        assert!(super::super::ficha::id_valido(&gerada::id_de(nome)));
    }
    assert_eq!(gerada::id_de(&"x".repeat(100)).len(), 64);
}

// ---- plugins feitos para outro app (.fext): home_env e home_layout ----

const VAR: &str = "NAVEGADOR_EXEMPLO_HOME";

/// O plugin de outro app: procura `motor-*/<programa>` na pasta da variável e diz o que achou.
const PROCURA: &str = if cfg!(windows) {
    "@echo off\r\nif not defined NAVEGADOR_EXEMPLO_HOME (echo nada& exit /b 0)\r\necho home[%NAVEGADOR_EXEMPLO_HOME%]\r\necho browser[%~3]\r\nfor /d %%d in (\"%NAVEGADOR_EXEMPLO_HOME%\\motor-*\") do if exist \"%%d\\p.cmd\" echo achou[%%d\\p.cmd]\r\n"
} else {
    "#!/bin/sh\nif [ -z \"${NAVEGADOR_EXEMPLO_HOME+x}\" ]; then echo nada; exit 0; fi\necho \"home[$NAVEGADOR_EXEMPLO_HOME]\"\necho \"browser[$3]\"\nfor d in \"$NAVEGADOR_EXEMPLO_HOME\"/motor-*; do if [ -f \"$d/p.sh\" ]; then echo \"achou[$d/p.sh]\"; fi; done\n"
};

/// Instala um `.fext` de verdade (cifrado como o formato manda).
fn plugin_fext(c: &Plugins, d: &Path, id: &str, navegador: bool, script: &str) -> Plugin {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    let ficha = Ficha {
        sites: vec!["rede.example".into()],
        executavel: [(plataforma().to_owned(), SCRIPT.to_owned())].into(),
        args: vec!["{url}".into(), "{output}".into(), "{browser}".into()],
        navegador,
        ..Ficha::de_teste(id)
    };
    let z = zip_com(&[
        ("extension.json", serde_json::to_string(&ficha).unwrap().as_bytes()),
        (SCRIPT, script.as_bytes()),
    ]);
    let cifrado = aes_gcm::Aes256Gcm::new(super::super::CHAVE.into())
        .encrypt(
            &[3u8; 12].into(),
            Payload {
                msg: &z,
                aad: super::super::CABECALHO,
            },
        )
        .unwrap();
    let mut fext = super::super::CABECALHO.to_vec();
    fext.extend([3u8; 12]);
    fext.extend(cifrado);
    let arquivo = d.join(format!("{id}.fext"));
    std::fs::write(&arquivo, fext).unwrap();
    c.instalar(&arquivo, false).unwrap();
    c.listar().into_iter().find(|p| p.ficha.id == id).unwrap()
}

fn entre<'a>(v: &'a [String], marca: &str) -> Option<&'a str> {
    v.iter().find_map(|l| l.strip_prefix(marca)?.strip_suffix(']'))
}

#[test]
fn um_plugin_fext_so_acha_o_navegador_com_a_ficha_preenchida() {
    let (d, c) = casa("fext");
    com_navegador(&d, &c);
    let pede = plugin_fext(&c, &d, "outro-app", true, PROCURA);
    let programa = c.pasta_do_navegador().join("bin").join(SCRIPT);

    // sem os campos, a variável nem existe
    assert_eq!(linhas(&c, &pede, &d), ["nada"]);

    // só home_env: a pasta do pacote, sem o layout que o plugin procura
    c.gravar_compat_do_navegador(VAR, "").unwrap();
    let v = linhas(&c, &pede, &d);
    assert_eq!(entre(&v, "home["), Some(c.pasta_do_navegador().to_str().unwrap()));
    assert_eq!(entre(&v, "achou["), None, "{v:?}");

    // os dois: a ponte, com motor-<versão> apontando para a pasta do programa
    let f = c.gravar_compat_do_navegador(VAR, "motor-{version}").unwrap();
    assert_eq!(f.subpasta().unwrap().as_deref(), Some("motor-0.1"));
    let v = linhas(&c, &pede, &d);
    let home = PathBuf::from(entre(&v, "home[").unwrap());
    assert!(
        home.starts_with(std::path::absolute(c.raiz.join("tmp/navegador")).unwrap()),
        "{home:?}"
    );
    assert_eq!(entre(&v, "browser["), home.to_str(), "{{browser}} é a ponte");
    let achou = PathBuf::from(entre(&v, "achou[").expect("o plugin achou o programa"));
    assert_eq!(achou, home.join("motor-0.1").join(SCRIPT));
    // a ponte sumiu no fim, e o navegador continua inteiro
    assert!(!home.exists() && !achou.exists(), "{home:?}");
    assert!(programa.is_file());
    assert_eq!(perfis(&c), 0);

    // quem não pede navegador não vê a variável, nem com a ficha preenchida
    let nao = plugin_fext(&c, &d, "sem-navegador", false, PROCURA);
    assert_eq!(linhas(&c, &nao, &d), ["nada"]);

    // a ficha do plugin que declara a variável manda nela
    let mut p = pede.ficha.clone();
    p.ambiente = [(VAR.to_owned(), "{data}".to_owned())].into();
    std::fs::write(
        c.instalados().join("outro-app/extension.json"),
        serde_json::to_string(&p).unwrap(),
    )
    .unwrap();
    let pede = c.listar().into_iter().find(|x| x.ficha.id == "outro-app").unwrap();
    let v = linhas(&c, &pede, &d);
    assert_eq!(entre(&v, "home["), Some(c.dados_de("outro-app").to_str().unwrap()));

    // limpar os campos volta ao que era, e o resto da ficha fica igual
    let antes = FichaNavegador::ler(&std::fs::read_to_string(c.ficha_do_navegador()).unwrap()).unwrap();
    let depois = c.gravar_compat_do_navegador("", "").unwrap();
    assert_eq!(
        depois,
        FichaNavegador {
            home_env: String::new(),
            home_layout: String::new(),
            ..antes
        }
    );
    assert!(
        !std::fs::read_to_string(c.ficha_do_navegador())
            .unwrap()
            .contains("home_")
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn valores_ruins_na_ficha_do_navegador_sao_recusados() {
    let (d, c) = casa("compat-ruim");
    com_navegador(&d, &c);
    let antes = std::fs::read_to_string(c.ficha_do_navegador()).unwrap();
    let ruins_env = [
        "navegador_home",
        "COM-HIFEN",
        "COM ESPACO",
        "AÇÃO_HOME",
        "AUDIOPHILE_BROWSER",
        "AUDIOPHILE_X",
        "FLACORA_X",
        "PATH",
        "LD_PRELOAD",
        "TEMP",
        "X=Y",
    ];
    for k in ruins_env {
        assert!(conferir_home_env(k).is_err(), "{k}");
        assert!(c.gravar_compat_do_navegador(k, "").is_err(), "{k}");
    }
    let ruins_layout = [
        "..",
        ".",
        "../motor",
        "motor/../x",
        "a/b",
        "a\\b",
        "/motor",
        "c:motor",
        "motor-{outro}",
        "motor.",
        "a\tb",
    ];
    for l in ruins_layout {
        assert!(subpasta_home(l, "0.1").is_err(), "{l}");
        assert!(c.gravar_compat_do_navegador(VAR, l).is_err(), "{l}");
    }
    // nada disso mexeu no arquivo
    assert_eq!(std::fs::read_to_string(c.ficha_do_navegador()).unwrap(), antes);
    // uma versão com barra também não sai do nível
    assert!(subpasta_home("motor-{version}", "1/2").is_err());
    assert!(subpasta_home("motor-{version}", "..").is_err());
    // e um pacote com a ficha ruim nem entra
    let ruim = FichaNavegador {
        home_layout: "../x".into(),
        ..ficha_nav(&format!("bin/{SCRIPT}"))
    };
    let z = zip_com(&[
        ("browser.json", json(&ruim).as_bytes()),
        (&format!("bin/{SCRIPT}"), NAVEGADOR.as_bytes()),
    ]);
    std::fs::write(d.join("ruim.zip"), z).unwrap();
    assert!(c.instalar_navegador(&d.join("ruim.zip")).is_err());
    // os bons passam
    assert_eq!(
        subpasta_home("motor-{version}", "1.2.3").unwrap().as_deref(),
        Some("motor-1.2.3")
    );
    assert_eq!(subpasta_home("", "1").unwrap(), None);
    assert!(conferir_home_env("NAVEGADOR_EXEMPLO_HOME").is_ok() && conferir_home_env("").is_ok());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_ponte_some_e_o_navegador_original_fica_intacto() {
    let (d, _c) = casa("ponte");
    let alvo = d.join("pacote/bin");
    std::fs::create_dir_all(&alvo).unwrap();
    std::fs::write(alvo.join("programa"), b"x").unwrap();
    let raiz = d.join("tmp");
    let ponte = Ponte::montar(&raiz, "motor-1.0", &alvo).unwrap();
    let (link, pasta) = (ponte.link.clone(), ponte.pasta.0.clone());
    // pela ponte se chega ao programa, sem cópia
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read(link.join("programa")).unwrap(), b"x");
    std::fs::write(link.join("gravado-pela-ponte"), b"y").unwrap();
    drop(ponte);
    assert!(!link.exists() && !pasta.exists());
    assert_eq!(std::fs::read(alvo.join("programa")).unwrap(), b"x");
    assert!(alvo.join("gravado-pela-ponte").is_file());

    // uma ponte que sobrou (o app caiu) sai com a varredura comum sem levar o que está do outro lado
    let sobra = Ponte::montar(&raiz, "motor-1.0", &alvo).unwrap();
    let pasta = sobra.pasta.0.clone();
    std::mem::forget(sobra);
    std::fs::remove_dir_all(&pasta).unwrap();
    assert!(!pasta.exists());
    assert_eq!(std::fs::read(alvo.join("programa")).unwrap(), b"x");

    // soltar só apaga link: uma pasta de verdade fica
    let comum = d.join("comum");
    std::fs::create_dir_all(&comum).unwrap();
    soltar(&comum);
    assert!(comum.is_dir());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn o_bloqueio_vale_para_home_env() {
    let (d, c) = casa("bloqueio-home");
    com_navegador(&d, &c);
    c.gravar_compat_do_navegador(VAR, "motor-{version}").unwrap();
    assert!(matches!(c.navegador(), Situacao::Pronto(_)));
    let pasta = c.criar_bloqueio().unwrap().with_file_name("meus.toml");
    std::fs::write(
        &pasta,
        "[[bloqueio]]\nnome='Exemplo'\ncontem=['exemplohome']\nmotivo='não'\n",
    )
    .unwrap();
    assert!(matches!(c.navegador(), Situacao::Bloqueado(n, _) if n == "Leve"));
    let p = plugin_fext(&c, &d, "outro-app", true, PROCURA);
    assert!(matches!(
        vai(&c, &p, &d, Duration::from_secs(5), &AtomicBool::new(false), |_| {}),
        Err(ErroRodar::SemNavegador(_))
    ));
    assert!(matches!(
        c.gravar_compat_do_navegador("OUTRO_EXEMPLO_HOME_X", ""),
        Err(ErroPlugin::Recusado { .. })
    ));
    // o mesmo para o nome da subpasta
    std::fs::write(&pasta, "[[bloqueio]]\nnome='Motor'\ncontem=['motor01']\n").unwrap();
    assert!(matches!(c.navegador(), Situacao::Bloqueado(..)));
    let _ = std::fs::remove_dir_all(&d);
}

/// Com um pacote de navegador de verdade: `AUDIOPHILE_TESTE_NAVEGADOR` (o pacote, só lido: o app copia) e
/// `AUDIOPHILE_TESTE_PERFIL` (um perfil de teste, docs/TESTES.md). `cargo test -p engine -- --ignored pacote_de_verdade`.
#[test]
#[ignore = "precisa de um pacote de navegador de verdade"]
fn com_um_pacote_de_verdade_a_ponte_aponta_para_a_pasta_do_programa() {
    let (Some(pacote), Some(perfil)) = (
        std::env::var_os("AUDIOPHILE_TESTE_NAVEGADOR").map(PathBuf::from),
        std::env::var_os("AUDIOPHILE_TESTE_PERFIL").map(PathBuf::from),
    ) else {
        eprintln!("sem AUDIOPHILE_TESTE_NAVEGADOR e AUDIOPHILE_TESTE_PERFIL: nada a fazer");
        return;
    };
    let contar = |d: &Path| walk(d).len();
    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                v.extend(walk(&p));
            } else {
                v.push(p);
            }
        }
        v
    }
    let antes = contar(&pacote);
    let c = Plugins::em(&perfil);
    let f = c.instalar_navegador(&pacote).unwrap();
    let programa = PathBuf::from(f.programa().unwrap());
    // a pasta que guarda o programa vira o layout, com a versão no lugar dos números
    let nome = programa
        .parent()
        .and_then(Path::file_name)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let layout = nome
        .strip_suffix(&f.versao)
        .map_or(nome.clone(), |prefixo| format!("{prefixo}{{version}}"));
    let f = c.gravar_compat_do_navegador(VAR, &layout).unwrap();
    assert_eq!(f.subpasta().unwrap().as_deref(), Some(nome.as_str()));
    let Situacao::Pronto(nav) = c.navegador() else {
        panic!("o navegador não ficou pronto: {:?}", c.navegador());
    };
    let pede = Ficha {
        navegador: true,
        ..Ficha::de_teste("real")
    };
    let e = c
        .emprestar(&pede, Duration::from_secs(30), &AtomicBool::new(false))
        .unwrap()
        .unwrap();
    let ponte = e.pasta().to_owned();
    let sub = ponte.join(&nome);
    let alvo = nav.programa.parent().unwrap();
    assert!(std::fs::symlink_metadata(&sub).unwrap().file_type().is_symlink());
    assert_eq!(sub.canonicalize().unwrap(), alvo.canonicalize().unwrap());
    let pelo_link = sub.join(nav.programa.file_name().unwrap());
    assert!(pelo_link.is_file(), "{pelo_link:?}");
    eprintln!(
        "layout {layout} → {}\nponte {}\nalvo {}",
        nome,
        ponte.display(),
        alvo.display()
    );
    drop(e);
    assert!(!ponte.exists(), "a ponte ficou: {ponte:?}");
    assert!(nav.programa.is_file());
    assert_eq!(contar(&pacote), antes, "o pacote original mudou");
    c.remover_navegador().unwrap();
}

/// Chama um programa do PATH, procura as pastas e lista tudo o que recebeu.
const HERDOU: &str = if cfg!(windows) {
    "@echo off\r\nwhoami >nul && echo tem-path\r\nif exist \"%TEMP%\\\" echo tem-temp\r\nif exist \"%USERPROFILE%\\\" echo tem-casa\r\nset\r\n"
} else {
    "#!/bin/sh\nwhoami >/dev/null && echo tem-path\n[ -d \"${TMPDIR:-/tmp}\" ] && echo tem-temp\n[ -d \"$HOME\" ] && echo tem-casa\nenv\n"
};

#[test]
fn nenhum_dos_dois_formatos_herda_o_ambiente_do_app() {
    use crate::plugins::ambiente::herdado;
    assert!(
        herdado(std::env::vars_os()).count() < std::env::vars_os().count(),
        "sem nada a barrar, o teste não prova nada"
    );
    let (d, c) = casa("ambiente");
    com_navegador(&d, &c);
    for p in [
        plugin(&c, "proprio", true, HERDOU),
        plugin_fext(&c, &d, "fext", true, HERDOU),
    ] {
        let v = linhas(&c, &p, &d);
        for t in [
            "tem-path",
            "tem-temp",
            "tem-casa",
            "AUDIOPHILE_EVENTS=1",
            "FLACORA_EVENTS=1",
        ] {
            assert!(v.iter().any(|l| l == t), "{}: falta {t}", p.ficha.id);
        }
        let nomes = v.iter().filter_map(|l| l.split_once('=')).map(|(k, _)| k);
        let demais: Vec<&str> = nomes
            .filter(|k| !["AUDIOPHILE_", "FLACORA_"].iter().any(|p| k.starts_with(p)))
            // o próprio interpretador do script acrescenta estas
            .filter(|k| !["PROMPT", "PWD", "OLDPWD", "SHLVL", "_"].contains(k))
            .filter(|k| herdado([((*k).into(), "".into())].into_iter()).count() == 0)
            .collect();
        assert!(demais.is_empty(), "{}: {demais:?}", p.ficha.id);
    }
    let _ = std::fs::remove_dir_all(&d);
}
