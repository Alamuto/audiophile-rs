//! Pacotes de tema (plano, seção 4.1, nível 1): uma pasta `temas/<nome>/` ao lado da configuração que
//! troca tokens, ícones e fontes sem recompilar.
//!
//! ```text
//! temas/meu-tema/
//!   tokens.toml        só as chaves que mudam (mesmo formato de design/tokens.toml)
//!   icones/<nome>.svg  substitui o ícone de mesmo nome
//!   fontes/*.ttf|otf   fontes do pacote; `type.family` no tokens.toml diz qual família usar
//!   layout.toml        posição, ordem e presença das peças (R7.13, `crate::layout`)
//! ```
//!
//! Um pacote quebrado nunca impede o app de abrir: o que não carrega volta ao padrão, com um aviso.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::SystemTime;

static DIR: RwLock<Option<PathBuf>> = RwLock::new(None);
static AVISOS: OnceLock<std::sync::Mutex<Vec<String>>> = OnceLock::new();
/// Sobe a cada troca de pacote: entra no caminho dos ícones para o GPUI não reaproveitar o SVG velho.
static GERACAO: AtomicU32 = AtomicU32::new(0);

/// Escolhe o pacote (ao abrir ou ao trocar em Configurações). `None` ou pasta que não existe: o tema
/// padrão. Depois de trocar, `tokens::recarregar` relê as cores e a tipografia.
pub fn definir(dir: Option<PathBuf>) {
    let dir = dir.filter(|d| {
        let ok = d.is_dir();
        if !ok {
            avisar(trf!(
                "O pacote de tema {a0} não foi encontrado; usando o padrão.",
                a0 = d.display()
            ));
        }
        ok
    });
    if let Ok(mut g) = DIR.write() {
        *g = dir;
    }
    GERACAO.fetch_add(1, Ordering::Relaxed);
}

pub fn dir() -> Option<PathBuf> {
    DIR.read().ok().and_then(|d| d.clone())
}

pub fn geracao() -> u32 {
    GERACAO.load(Ordering::Relaxed)
}

/// Marca os ícones como mudados (o pacote foi editado com o app aberto).
pub fn tocar_icones() {
    GERACAO.fetch_add(1, Ordering::Relaxed);
}

/// Um pacote instalado, para a lista de Configurações.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// O nome da pasta (é o que a configuração guarda).
    pub pasta: String,
    /// `[meta] nome` do tokens.toml, ou a pasta.
    pub nome: String,
    pub descricao: String,
    /// Fundo, superfície, texto e acento dos temas escuro e claro, para a amostra.
    pub amostra: Option<[[crate::cor::Cor; 4]; 2]>,
    pub icones: usize,
    pub fontes: usize,
    /// O pacote não carrega (o motivo).
    pub erro: Option<String>,
}

/// Os temas que vêm com o app: (pasta, tokens.toml). Só viram uma pasta em `temas/` quando escolhidos, e daí em
/// diante a pessoa pode mudá-los como qualquer outro.
const PRONTOS: [(&str, &str); 6] = [
    ("mata", include_str!("../assets/temas/mata.toml")),
    ("manteiga", include_str!("../assets/temas/manteiga.toml")),
    ("cacau", include_str!("../assets/temas/cacau.toml")),
    ("vinho", include_str!("../assets/temas/vinho.toml")),
    ("oceano", include_str!("../assets/temas/oceano.toml")),
    ("violeta", include_str!("../assets/temas/violeta.toml")),
];

/// Os nomes e descrições dos prontos, para o catálogo (o arquivo guarda a mesma frase).
const _TEXTOS: [&str; 12] = [
    tr_chave!("Mata"),
    tr_chave!("Verde de folha e luz filtrada"),
    tr_chave!("Manteiga"),
    tr_chave!("Amarelo claro, quente e macio"),
    tr_chave!("Cacau"),
    tr_chave!("Marrom de chocolate e caramelo"),
    tr_chave!("Vinho"),
    tr_chave!("Tinto escuro com rosa antigo"),
    tr_chave!("Oceano"),
    tr_chave!("Azul fundo com espuma"),
    tr_chave!("Violeta"),
    tr_chave!("Roxo de fim de tarde"),
];

/// Os prontos e os instalados. Um pronto que já virou pasta aparece como está nela.
pub fn todos(temas: &Path) -> Vec<Info> {
    let instalados = listar(temas);
    let mut v: Vec<Info> = PRONTOS
        .iter()
        .map(|(id, texto)| {
            let mut i = instalados.iter().find(|i| i.pasta == *id).cloned().unwrap_or(Info {
                pasta: (*id).into(),
                nome: (*id).into(),
                descricao: String::new(),
                amostra: None,
                icones: 0,
                fontes: 0,
                erro: None,
            });
            if i.amostra.is_none() && i.erro.is_none() {
                ler_tokens(&mut i, texto);
            }
            i.nome = i18n::traduzir(&i.nome).to_string();
            i.descricao = i18n::traduzir(&i.descricao).to_string();
            i
        })
        .collect();
    v.extend(
        instalados
            .into_iter()
            .filter(|i| PRONTOS.iter().all(|(id, _)| *id != i.pasta)),
    );
    v
}

/// Põe em `temas/` um tema pronto que ainda não está lá.
pub fn preparar(temas: &Path, pasta: &str) -> std::io::Result<()> {
    let d = temas.join(pasta);
    match PRONTOS.iter().find(|(id, _)| *id == pasta) {
        Some((_, texto)) if !d.exists() => {
            std::fs::create_dir_all(&d)?;
            std::fs::write(d.join("tokens.toml"), texto)
        }
        _ => Ok(()),
    }
}

/// Os pacotes em `temas/`, em ordem de nome.
pub fn listar(temas: &Path) -> Vec<Info> {
    let Ok(ler) = std::fs::read_dir(temas) else {
        return Vec::new();
    };
    let mut v: Vec<Info> = ler
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| info(&e.path()))
        .collect();
    v.sort_by_key(|i| i.nome.to_lowercase());
    v
}

fn contar(d: &Path, exts: &[&str]) -> usize {
    std::fs::read_dir(d).map_or(0, |l| {
        l.flatten()
            .filter(|e| {
                e.path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| exts.contains(&x.to_ascii_lowercase().as_str()))
            })
            .count()
    })
}

pub fn info(d: &Path) -> Info {
    let pasta = d
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut i = Info {
        nome: pasta.clone(),
        pasta,
        descricao: String::new(),
        amostra: None,
        icones: contar(&d.join("icones"), &["svg"]),
        fontes: contar(&d.join("fontes"), &["ttf", "otf"]),
        erro: None,
    };
    let Ok(texto) = std::fs::read_to_string(d.join("tokens.toml")) else {
        // R7.13: um pacote só de layout também vale
        if let Ok(l) = std::fs::read_to_string(d.join("layout.toml")) {
            if let Some(a) = crate::layout::ler(&l).1.into_iter().next() {
                i.erro = Some(a);
            }
            if i.descricao.is_empty() {
                i.descricao = tr!("Só layout").into();
            }
        } else if i.icones == 0 && i.fontes == 0 {
            i.erro = Some(tr!("Pasta vazia: falta o tokens.toml ou o layout.toml").into());
        }
        return i;
    };
    ler_tokens(&mut i, &texto);
    if i.erro.is_none()
        && let Ok(l) = std::fs::read_to_string(d.join("layout.toml"))
    {
        i.erro = crate::layout::ler(&l).1.into_iter().next();
    }
    i
}

/// Nome, descrição e amostra de um tokens.toml.
fn ler_tokens(i: &mut Info, texto: &str) {
    if let Ok(t) = toml::from_str::<toml::Table>(texto)
        && let Some(m) = t.get("meta").and_then(|m| m.as_table())
    {
        if let Some(n) = m.get("nome").and_then(|v| v.as_str()) {
            i.nome = n.to_owned();
        }
        if let Some(n) = m.get("descricao").and_then(|v| v.as_str()) {
            i.descricao = n.to_owned();
        }
    }
    match crate::tokens::com_pacote(texto) {
        Ok(t) => i.amostra = Some(amostra_de(&t)),
        Err(e) => i.erro = Some(erro_legivel(&e)),
    }
}

pub fn amostra_de(t: &crate::tokens::Tokens) -> [[crate::cor::Cor; 4]; 2] {
    [
        [t.escuro.bg, t.escuro.surface_raised, t.escuro.text, t.acento_padrao],
        [t.claro.bg, t.claro.surface_raised, t.claro.text, t.acento_padrao],
    ]
}

/// O erro dos tokens em palavras de gente (a mensagem do TOML é longa e técnica).
fn erro_legivel(e: &crate::tokens::ErroTokens) -> String {
    use crate::tokens::ErroTokens as E;
    match e {
        E::Toml(t) => {
            let linha = t.span().map(|s| s.start);
            match linha {
                Some(_) => trf!("Erro de escrita no tokens.toml: {a0}", a0 = t.message()),
                None => tr!("Erro de escrita no tokens.toml").into(),
            }
        }
        E::Contraste(nome) => trf!("Texto sem contraste no tema {nome}", nome = nome),
        E::Campo(c) => trf!("Valor errado em {c}", c = c),
    }
}

/// A "impressão digital" do pacote: o arquivo mais novo e quantos são. Mudou, o app relê.
pub fn assinatura() -> Option<(SystemTime, usize)> {
    let d = dir()?;
    let mut mais_novo = SystemTime::UNIX_EPOCH;
    let mut n = 0;
    for sub in [d.clone(), d.join("icones"), d.join("fontes")] {
        let Ok(l) = std::fs::read_dir(&sub) else { continue };
        for e in l.flatten() {
            if let Ok(m) = e.metadata()
                && m.is_file()
            {
                n += 1;
                mais_novo = mais_novo.max(m.modified().unwrap_or(SystemTime::UNIX_EPOCH));
            }
        }
    }
    Some((mais_novo, n))
}

/// Um pacote de exemplo comentado, para começar. Devolve a pasta criada.
pub fn criar_exemplo(temas: &Path) -> std::io::Result<PathBuf> {
    let mut n = 1;
    let d = loop {
        let nome = if n == 1 {
            "meu-tema".to_owned()
        } else {
            format!("meu-tema-{n}")
        };
        let d = temas.join(nome);
        if !d.exists() {
            break d;
        }
        n += 1;
    };
    std::fs::create_dir_all(d.join("icones"))?;
    std::fs::create_dir_all(d.join("fontes"))?;
    std::fs::write(d.join("tokens.toml"), EXEMPLO)?;
    std::fs::write(d.join("layout.toml"), crate::layout::EXEMPLO)?;
    Ok(d)
}

const EXEMPLO: &str = r##"# Pacote de tema do Audiophile. Só as chaves que mudam: o resto vem do tema padrão.
# Salve e o app aplica na hora (com o pacote escolhido em Configurações → Aparência).
#
#   icones/<nome>.svg   troca o ícone de mesmo nome (os nomes são os do Lucide)
#   fontes/*.ttf|otf    fontes do pacote; diga a família em [type] family
#
# O texto precisa de contraste 4,5:1 sobre os fundos, senão o pacote é recusado.

[meta]
nome      = "Meu tema"
descricao = "Um ponto de partida: fundo azulado e acento âmbar"

[accent]
default = "#F2A33C"

[theme.dark]
bg             = "#0F1420"
surface        = "#151B2A"
surface-raised = "#1C2335"

# [type]
# family = "Nome da fonte que está em fontes/"
"##;

/// Um arquivo do pacote, se existe.
pub fn arquivo(relativo: &str) -> Option<PathBuf> {
    let p = dir()?.join(relativo);
    p.is_file().then_some(p)
}

pub fn avisar(texto: String) {
    if let Ok(mut v) = AVISOS.get_or_init(Default::default).lock() {
        v.push(texto);
    }
}

/// Os avisos acumulados (lidos uma vez, ao abrir a janela).
pub fn avisos() -> Vec<String> {
    AVISOS
        .get_or_init(Default::default)
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

/// Mistura `sobre` em `base`, tabela por tabela: o pacote só precisa das chaves que muda.
pub fn mesclar(base: &mut toml::Table, sobre: toml::Table) {
    for (k, v) in sobre {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(s)) => mesclar(b, s),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// Os bytes das fontes do pacote (`fontes/*.ttf`, `*.otf`).
pub fn fontes() -> Vec<Vec<u8>> {
    let Some(d) = dir().map(|d| d.join("fontes")) else {
        return Vec::new();
    };
    let Ok(ler) = std::fs::read_dir(&d) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = ler
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf"))
        })
        .collect();
    v.sort();
    v.into_iter().filter_map(|p| std::fs::read(p).ok()).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_temp(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("audiophile-pacote-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn os_temas_prontos_carregam_e_so_viram_pasta_quando_escolhidos() {
        let d = pasta_temp("prontos");
        let v = todos(&d);
        assert_eq!(v.len(), PRONTOS.len());
        for i in &v {
            assert_eq!(i.erro, None, "{}", i.pasta);
            assert!(i.amostra.is_some() && !i.descricao.is_empty());
        }
        preparar(&d, "mata").unwrap();
        preparar(&d, "não existe").unwrap();
        assert_eq!(listar(&d).len(), 1);
        assert_eq!(todos(&d).len(), PRONTOS.len());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn o_exemplo_carrega_e_tem_nome() {
        let temas = pasta_temp("exemplo");
        let d = criar_exemplo(&temas).unwrap();
        let d2 = criar_exemplo(&temas).unwrap();
        assert_ne!(d, d2, "o segundo exemplo não sobrescreve o primeiro");
        let i = info(&d);
        assert_eq!(i.erro, None);
        assert_eq!(i.nome, "Meu tema");
        assert!(i.amostra.is_some());
        let l = listar(&temas);
        assert_eq!(l.len(), 2);
        let _ = std::fs::remove_dir_all(&temas);
    }

    #[test]
    fn pacote_sem_contraste_e_recusado_com_mensagem_legivel() {
        let temas = pasta_temp("contraste");
        let d = temas.join("ruim");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("tokens.toml"),
            "[theme.dark]
text = \"#222222\"
",
        )
        .unwrap();
        let i = info(&d);
        let e = i.erro.expect("deveria falhar");
        assert!(e.contains("contraste"), "{e}");
        assert!(!e.contains('`'), "sem jargão: {e}");
        let _ = std::fs::remove_dir_all(&temas);
    }

    #[test]
    fn mesclar_troca_so_o_que_o_pacote_traz() {
        let mut base: toml::Table = toml::from_str("[a]\nx = 1\ny = 2\n[b]\nz = 3\n").unwrap();
        let sobre: toml::Table = toml::from_str("[a]\ny = 20\nw = 4\n").unwrap();
        mesclar(&mut base, sobre);
        assert_eq!(
            base,
            toml::from_str::<toml::Table>("[a]\nx = 1\ny = 20\nw = 4\n[b]\nz = 3\n").unwrap()
        );
    }
}
