//! Perfis (porte do `profiles.py`): um nome para "converter esta pasta para estes destinos".
//!
//! Um perfil tem um ou mais destinos (por exemplo "Carro" = MP3 no pendrive E:, "Celular" = Opus no
//! cartão F:). Cada destino é guardado como os argumentos da linha de comando que o reproduzem
//! (`["D:/Músicas", "E:/Carro", "--to", "mp3", "--update", "--prune"]`), no mesmo arquivo do Audiophile em
//! Python (`~/.audio_converter_profiles.json`): os perfis antigos continuam valendo. Destino numa unidade
//! desconectada (pendrive, cartão) é pulado com um aviso, não é erro.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destino {
    pub args: Vec<String>,
    pub nome: String,
}

impl Destino {
    pub fn origem(&self) -> &Path {
        Path::new(&self.args[0])
    }

    pub fn saida(&self) -> &Path {
        Path::new(&self.args[1])
    }

    /// "Sincronizar" = atualizar e apagar órfãos.
    pub fn sincroniza(&self) -> bool {
        self.args.iter().any(|a| a == "--update") && self.args.iter().any(|a| a == "--prune")
    }

    pub fn rotulo(&self) -> String {
        let n = self.args.len();
        let fmt = self.args[..n.saturating_sub(1)]
            .iter()
            .position(|a| a == "--to")
            .map_or("?", |i| &self.args[i + 1]);
        let nome = if self.nome.is_empty() {
            self.saida()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.nome.clone()
        };
        let sinc = if self.sincroniza() { ", sincronizar" } else { "" };
        format!("{nome} ({fmt}{sinc}) -> {}", self.saida().display())
    }
}

/// `AUDIO_CONVERTER_PROFILES`, senão `~/.audio_converter_profiles.json`.
pub fn caminho_padrao() -> PathBuf {
    if let Some(p) = std::env::var_os("AUDIO_CONVERTER_PROFILES").filter(|p| !p.is_empty()) {
        return p.into();
    }
    let casa = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    casa.join(".audio_converter_profiles.json")
}

pub type Perfis = BTreeMap<String, Vec<Destino>>;

/// Os perfis (vazio se o arquivo não existe ou não se lê). Ordem alfabética (o Python mantinha a de
/// criação).
pub fn carregar(caminho: &Path) -> Perfis {
    std::fs::read(caminho)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| de_json(&v))
        .unwrap_or_default()
}

/// Para mudar e gravar: o arquivo que existe e não abre é erro, para não apagar os perfis da pessoa.
fn carregar_para_mudar(caminho: &Path) -> std::io::Result<Perfis> {
    core_library::guardado::ler_para_mudar::<Value>(caminho).map(|v| de_json(&v))
}

fn de_json(v: &Value) -> Perfis {
    let texto = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    };
    let mut perfis = Perfis::new();
    for (nome, dests) in v.get("profiles").and_then(Value::as_object).into_iter().flatten() {
        let itens: Vec<Destino> = dests
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| {
                let args: Vec<String> = d.get("args")?.as_array()?.iter().map(texto).collect();
                (args.len() >= 2).then(|| Destino {
                    args,
                    nome: d.get("name").map(texto).unwrap_or_default(),
                })
            })
            .collect();
        if !itens.is_empty() {
            perfis.insert(nome.clone(), itens);
        }
    }
    perfis
}

fn gravar(perfis: &Perfis, caminho: &Path) -> std::io::Result<()> {
    let p: serde_json::Map<String, Value> = perfis
        .iter()
        .map(|(n, ds)| {
            (
                n.clone(),
                ds.iter().map(|d| json!({"name": d.nome, "args": d.args})).collect(),
            )
        })
        .collect();
    let dados = json!({"version": 1, "profiles": p});
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai)?;
    }
    let tmp = caminho.with_file_name(format!(
        "{}.tmp",
        caminho.file_name().unwrap_or_default().to_string_lossy()
    ));
    std::fs::write(&tmp, serde_json::to_string_pretty(&dados).unwrap_or_default())?;
    std::fs::rename(&tmp, caminho)
}

fn mesma_saida(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\");
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    n(a) == n(b)
}

/// Acrescenta `d` ao perfil (criando-o). Um destino com a mesma pasta de saída é substituído. Devolve
/// quantos destinos o perfil passou a ter.
pub fn salvar_destino(perfil: &str, d: Destino, caminho: &Path) -> std::io::Result<usize> {
    let mut perfis = carregar_para_mudar(caminho)?;
    let mut ds: Vec<Destino> = perfis
        .remove(perfil)
        .unwrap_or_default()
        .into_iter()
        .filter(|x| !mesma_saida(x.saida(), d.saida()))
        .collect();
    ds.push(d);
    let n = ds.len();
    perfis.insert(perfil.into(), ds);
    gravar(&perfis, caminho)?;
    Ok(n)
}

pub fn apagar(perfil: &str, caminho: &Path) -> std::io::Result<bool> {
    let mut perfis = carregar_para_mudar(caminho)?;
    if perfis.remove(perfil).is_none() {
        return Ok(false);
    }
    gravar(&perfis, caminho)?;
    Ok(true)
}

/// A unidade (ou compartilhamento) da pasta está conectada? A pasta em si pode ainda não existir.
pub fn unidade_presente(pasta: &Path) -> bool {
    let raiz: PathBuf = pasta
        .components()
        .take_while(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
        .collect();
    raiz.as_os_str().is_empty() || raiz.exists()
}

/// Os argumentos sem `--profile`/`--save-profile`/`--list-profiles` e seus valores (o resto, como
/// `--dry-run`, vale para todos os destinos do perfil).
pub fn sem_args_de_perfil(argv: &[String]) -> Vec<String> {
    let mut fora = Vec::new();
    let mut pular = false;
    for a in argv {
        if std::mem::take(&mut pular) {
            continue;
        }
        if a == "--profile" || a == "--save-profile" {
            pular = true;
            continue;
        }
        if a.starts_with("--profile=") || a.starts_with("--save-profile=") || a == "--list-profiles" {
            continue;
        }
        fora.push(a.clone());
    }
    fora
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    fn d(args: &[&str]) -> Destino {
        Destino {
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            nome: String::new(),
        }
    }

    #[test]
    fn arquivo_que_nao_se_le_nao_e_trocado_por_um_so_com_o_perfil_novo() {
        let t = Tmp::new("perfis-ilegivel");
        let c = t.0.join("p.json");
        std::fs::write(&c, r#"{"version": 1, "profiles": {"Carro": [{"name""#).unwrap();
        salvar_destino("Novo", d(&["a", "b"]), &c).unwrap();
        let guardado = std::fs::read_to_string(t.0.join("p.json.ruim")).unwrap();
        assert!(guardado.contains("Carro"));
        std::fs::remove_file(&c).unwrap();
        std::fs::create_dir(&c).unwrap();
        assert!(apagar("Novo", &c).is_err());
    }

    #[test]
    #[cfg(windows)] // caminhos do Windows (barra invertida, letra de unidade)
    fn salvar_substitui_a_mesma_saida_e_le_o_formato_do_python() {
        let t = Tmp::new("perfis");
        let c = t.0.join("p.json");
        assert!(carregar(&c).is_empty());
        assert_eq!(
            salvar_destino("Carro", d(&["D:/M", "E:/Carro", "--to", "mp3"]), &c).unwrap(),
            1
        );
        assert_eq!(
            salvar_destino("Carro", d(&["D:/M", "F:/Cel", "--to", "opus"]), &c).unwrap(),
            2
        );
        let n = salvar_destino(
            "Carro",
            d(&["D:/M", "e:\\carro", "--to", "mp3", "--update", "--prune"]),
            &c,
        )
        .unwrap();
        assert_eq!(n, 2, "mesma saída (sem diferenciar maiúsculas nem barra) substitui");
        let p = carregar(&c);
        assert_eq!(p["Carro"][1].rotulo(), "carro (mp3, sincronizar) -> e:\\carro");
        assert!(apagar("Carro", &c).unwrap() && !apagar("Carro", &c).unwrap());
        // como o Python grava
        std::fs::write(&c, r#"{"version": 1, "profiles": {"X": [{"name": "Pen", "args": ["a", "b", "--to", "flac"]}, {"args": ["só"]}], "Vazio": []}}"#).unwrap();
        let p = carregar(&c);
        assert_eq!(p.len(), 1);
        assert_eq!(
            p["X"],
            vec![Destino {
                args: vec!["a".into(), "b".into(), "--to".into(), "flac".into()],
                nome: "Pen".into()
            }]
        );
        assert_eq!(p["X"][0].rotulo(), "Pen (flac) -> b");
    }

    #[test]
    fn args_e_unidade() {
        let a: Vec<String> = [
            "a",
            "--profile",
            "Carro",
            "--dry-run",
            "--save-profile=X",
            "--list-profiles",
            "b",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(sem_args_de_perfil(&a), vec!["a", "--dry-run", "b"]);
        assert!(unidade_presente(Path::new("relativa/pasta")));
        #[cfg(windows)]
        {
            assert!(unidade_presente(Path::new(r"C:\nao\existe\ainda")));
            assert!(!unidade_presente(Path::new(r"\\?\Q:\x")) || Path::new(r"Q:\").exists());
        }
    }
}
