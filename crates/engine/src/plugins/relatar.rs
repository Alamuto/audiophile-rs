//! O que um relato conta dos plugins e do navegador deles: só o que o app já sabe, sem abrir nada nem usar a rede.
//!
//! O texto de um erro vem de um programa de terceiros e pode trazer links, nomes, contas ou caminhos: dele só saem
//! os sinais conhecidos ("HTTP 403", "prazo", "conexão"…), nunca as palavras.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use super::rodar::ErroRodar;
use super::{Efeito, Ficha, Plugins, Situacao};
use core_model::trava::Trava as _;

/// Mais plugins que isto viram uma contagem.
const MAX: usize = 30;

#[derive(Debug, Clone, Default)]
pub(super) struct Ultima {
    pub(super) erro: Option<String>,
    /// Funcionou depois do último erro.
    pub(super) funcionou: bool,
}

/// A última execução de cada plugin desde que o app abriu, por pasta de plugins e id. Sem id: a última com o navegador.
static ULTIMAS: Mutex<BTreeMap<(PathBuf, Option<String>), Ultima>> = Mutex::new(BTreeMap::new());

/// Sinais que ajudam a entender um erro sem contar nada de quem usa. As palavras, em minúsculas.
const SINAIS: &[(&str, &[&str])] = &[
    ("prazo", &["timeout", "timed out", "deadline", "demorou"]),
    (
        "conexão",
        &["connection", "network", "dns", "unreachable", "conexão", "no such host"],
    ),
    ("certificado", &["certificate", "tls", "ssl"]),
    (
        "pede login",
        &[
            "login",
            "log in",
            "sign in",
            "unauthorized",
            "cookies",
            "session expired",
        ],
    ),
    ("acesso negado", &["forbidden", "access denied", "blocked"]),
    ("verificação de robô", &["captcha", "challenge", "are you human"]),
    ("limite de pedidos", &["too many requests", "rate limit", "quota"]),
    ("não achou", &["not found", "no results", "unavailable", "não achou"]),
    ("resposta inesperada", &["json", "parse", "unexpected", "decode"]),
    (
        "disco ou permissão",
        &["permission denied", "no space", "disk full", "read-only"],
    ),
    ("navegador", &["browser", "navegador"]),
];

/// O erro em poucas palavras nossas.
fn resumir(e: &ErroRodar) -> String {
    match e {
        ErroRodar::Recusado(_) => "recusado pelas regras".into(),
        ErroRodar::OutroSite => "o link não é dele".into(),
        ErroRodar::Cancelado => "cancelado".into(),
        ErroRodar::Demorou => "demorou demais".into(),
        ErroRodar::SemNavegador(_) => "falta o navegador dos plugins".into(),
        ErroRodar::FaltaPrograma { .. } => "falta um programa que ele exige".into(),
        ErroRodar::Falhou(t) => {
            let t = t.to_lowercase();
            let mut v: Vec<String> = codigo_http(&t).map(|n| format!("HTTP {n}")).into_iter().collect();
            v.extend(
                SINAIS
                    .iter()
                    .filter(|(_, p)| p.iter().any(|p| t.contains(p)))
                    .map(|(s, _)| (*s).to_owned()),
            );
            if v.is_empty() {
                "falhou, sem sinal conhecido".into()
            } else {
                format!("falhou ({})", v.join(", "))
            }
        }
    }
}

/// Um 4xx ou 5xx logo depois de "http", "status", "code" ou "error".
fn codigo_http(t: &str) -> Option<u16> {
    let v: Vec<&str> = t
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    v.windows(2).find_map(|p| {
        let n: u16 = p[1].parse().ok().filter(|n| (400..600).contains(n))?;
        ["http", "status", "code", "error"].contains(&p[0]).then_some(n)
    })
}

/// Só o número, sem o nome do programa que às vezes vem junto.
fn so_versao(v: &str) -> String {
    let v: String = v
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .take(20)
        .collect();
    let v = v.trim_end_matches('.');
    if v.is_empty() {
        "sem versão".into()
    } else {
        v.to_owned()
    }
}

impl Plugins {
    /// Guarda como a execução acabou. Cancelar e o link de outro site não dizem nada do plugin.
    pub(super) fn lembrar_execucao(&self, f: &Ficha, erro: Option<&ErroRodar>) {
        if matches!(erro, Some(ErroRodar::Cancelado | ErroRodar::OutroSite)) {
            return;
        }
        let mut u = ULTIMAS.trava();
        for quem in [Some(f.id.clone())].into_iter().chain(f.navegador.then_some(None)) {
            let x = u.entry((self.raiz.clone(), quem)).or_default();
            x.funcionou = erro.is_none();
            if let Some(e) = erro {
                x.erro = Some(resumir(e));
            }
        }
    }

    pub(super) fn ultima(&self, id: Option<&str>) -> Option<Ultima> {
        let u = ULTIMAS.trava();
        u.get(&(self.raiz.clone(), id.map(str::to_owned))).cloned()
    }

    /// (assunto, texto) para o relato e o pacote de diagnóstico.
    pub fn para_relato(&self) -> [(&'static str, String); 2] {
        let desligados = self.estado().desligados;
        let todos = self.listar();
        let mut linhas: Vec<String> = todos
            .iter()
            .take(MAX)
            .map(|p| {
                let nome: String = p.ficha.nome.chars().filter(|c| !c.is_control()).take(60).collect();
                let estado = if p.decisao.efeito == Efeito::Recusar {
                    "recusado pelas regras"
                } else if desligados.contains(&p.ficha.id) {
                    "desligado"
                } else {
                    "ligado"
                };
                let erro = match self.ultima(Some(&p.ficha.id)) {
                    None => "não usado desde que o app abriu".into(),
                    Some(Ultima { erro: None, .. }) => "sem erro".into(),
                    Some(Ultima {
                        erro: Some(e),
                        funcionou,
                    }) => format!("último erro: {e}{}", if funcionou { "; depois funcionou" } else { "" }),
                };
                format!("{nome} {}, {estado}, {erro}", so_versao(&p.ficha.versao))
            })
            .collect();
        if todos.len() > MAX {
            linhas.push(format!("e mais {}", todos.len() - MAX));
        }
        let plugins = if linhas.is_empty() {
            "nenhum".into()
        } else {
            linhas.join("; ")
        };
        [
            ("plugins", plugins),
            ("navegador dos plugins", self.navegador_para_relato()),
        ]
    }

    fn navegador_para_relato(&self) -> String {
        let versao = match self.navegador() {
            Situacao::Nenhum => return "não configurado".into(),
            Situacao::Ausente(_) => return "configurado, não abre: o arquivo sumiu".into(),
            Situacao::Bloqueado(..) => return "configurado, não abre: bloqueado".into(),
            Situacao::Pronto(n) => so_versao(&n.ficha.versao),
        };
        let uso = match self.ultima(None) {
            None => "ainda não usado desde que o app abriu".into(),
            Some(u) if u.funcionou => "funcionou no último uso".into(),
            Some(u) => format!("o último uso falhou: {}", u.erro.unwrap_or_default()),
        };
        format!("configurado, versão {versao}, {uso}")
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const RUIDO: &str = "Error: HTTP 403 Forbidden em https://conta.example/u/beltrana?token=s3gr3d0 \
        ao tocar \"Águas de Março\", C:\\Users\\Beltrana\\x.log, 203.0.113.7, NavegadorDeVerdade/120";

    fn casa(nome: &str) -> (PathBuf, Plugins) {
        let d = std::env::temp_dir().join(format!("relatar-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let casa = Plugins::em(&d);
        for (id, versao) in [("um", "1.4.2"), ("dois", "NavegadorDeVerdade 7")] {
            let p = casa.instalados().join(id);
            std::fs::create_dir_all(&p).unwrap();
            let f = Ficha {
                nome: format!("Plugin {id}"),
                versao: versao.into(),
                navegador: id == "um",
                sites: vec!["exemplo.example".into()],
                ..Ficha::de_teste(id)
            };
            std::fs::write(p.join("extension.json"), serde_json::to_string(&f).unwrap()).unwrap();
        }
        casa.ligar("dois", false).unwrap();
        casa.escolher("um", "conta", "valor-escolhido").unwrap();
        (d, casa)
    }

    #[test]
    fn do_erro_so_saem_os_sinais() {
        assert_eq!(
            resumir(&ErroRodar::Falhou(RUIDO.into())),
            "falhou (HTTP 403, acesso negado, navegador)"
        );
        assert_eq!(
            resumir(&ErroRodar::Falhou("track 404 of Fulano".into())),
            "falhou, sem sinal conhecido"
        );
        assert_eq!(
            resumir(&ErroRodar::FaltaPrograma {
                plugin: "p".into(),
                programa: "NavegadorDeVerdade".into()
            }),
            "falta um programa que ele exige"
        );
    }

    #[test]
    fn diz_o_estado_de_cada_plugin_e_do_navegador_sem_vazar_nada() {
        let (d, casa) = casa("estado");
        let [(_, antes), (_, nav)] = casa.para_relato();
        assert_eq!(nav, "não configurado");
        assert!(
            antes.contains("Plugin um 1.4.2, ligado, não usado") && antes.contains("Plugin dois 7, desligado"),
            "{antes}"
        );

        let um = casa.listar().into_iter().find(|p| p.ficha.id == "um").unwrap().ficha;
        casa.lembrar_execucao(&um, Some(&ErroRodar::Falhou(RUIDO.into())));
        casa.lembrar_execucao(&um, Some(&ErroRodar::Cancelado));
        // escolhido, e o programa sumiu
        let n = d.join("plugins/navegador");
        std::fs::create_dir_all(&n).unwrap();
        std::fs::write(
            n.join("browser.json"),
            r#"{"id":"n","name":"NavegadorDeVerdade","version":"NavegadorDeVerdade 120.0.1","executable":{},"protocol":"x"}"#,
        )
        .unwrap();
        let [(_, plugins), (_, nav)] = casa.para_relato();
        assert!(plugins.contains("último erro: falhou (HTTP 403"), "{plugins}");
        assert!(nav.starts_with("configurado, não abre"), "{nav}");
        let tudo = format!("{plugins}\n{nav}").to_lowercase();
        for x in [
            "beltrana",
            "s3gr3d0",
            "example",
            "março",
            "users",
            "203.0",
            "navegadordeverdade",
            "valor-escolhido",
        ] {
            assert!(!tudo.contains(x), "vazou {x}: {tudo}");
        }
        casa.lembrar_execucao(&um, None);
        assert!(casa.para_relato()[0].1.contains("; depois funcionou"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// O caminho inteiro: o que a pessoa lê antes de mandar traz os plugins, e nada pessoal.
    #[test]
    fn a_previa_do_relato_mostra_os_plugins() {
        use feedback::relato::{Rascunho, Tipo};
        let d = std::env::temp_dir().join(format!("relatar-previa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::Motor::abrir(crate::Locais::em(&d)).unwrap();
        m.mudar_config(|c| c.soulseek.usuario = "vinil_e_cafe".into()).unwrap();
        let p = m.plugins().instalados().join("um");
        std::fs::create_dir_all(&p).unwrap();
        let f = Ficha {
            nome: "Plugin de vinil_e_cafe".into(),
            sites: vec!["exemplo.example".into()],
            ..Ficha::de_teste("um")
        };
        std::fs::write(p.join("extension.json"), serde_json::to_string(&f).unwrap()).unwrap();
        m.plugins().lembrar_execucao(&f, Some(&ErroRodar::Falhou(RUIDO.into())));
        let rascunho = |com_dados| Rascunho {
            tipo: Tipo::Problema,
            gravidade: None,
            nota: None,
            contato: String::new(),
            campos: vec![("o que houve".into(), "não baixou".into())],
            com_dados,
            com_musicas: false,
            registro: Some(String::new()),
            retrato: Vec::new(),
            detalhe: Vec::new(),
            legenda: Vec::new(),
            sistema: String::new(),
        };
        let t = m.montar_relato(rascunho(true)).unwrap().previa();
        assert!(
            t.contains("plugins: Plugin de <nome-1> 1.0.0, ligado, último erro: falhou (HTTP 403")
                && t.contains("navegador dos plugins: não configurado"),
            "{t}"
        );
        for x in ["vinil_e_cafe", "eltrana", "s3gr3d0", "203.0.113", "DeVerdade"] {
            assert!(!t.contains(x), "vazou {x}:\n{t}");
        }
        // com os dados anônimos desligados, só o que a pessoa escreveu
        let t = m.montar_relato(rascunho(false)).unwrap().previa();
        assert!(!t.contains("plugins"), "{t}");
        drop(m);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_versao_sai_sem_o_nome() {
        assert_eq!(so_versao("v1.2.3-beta"), "1.2.3");
        assert_eq!(so_versao("NavegadorDeVerdade 120.0."), "120.0");
        assert_eq!(so_versao("nightly"), "sem versão");
    }
}
