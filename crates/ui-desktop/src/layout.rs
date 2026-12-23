//! Pacotes de layout (plano, seção 4.1, nível 2; R7.13): um `layout.toml` na pasta do pacote muda a
//! posição, a ordem, o tamanho e a presença das peças da casca, da barra de reprodução e do Tocando agora,
//! sem recompilar. Cada peça tem um nome estável; o app valida o arquivo e, no que estiver errado, volta
//! ao padrão com um aviso dizendo o quê (nunca deixa de abrir).
//!
//! ```toml
//! [casca]
//! lateral = "esquerda"        # "esquerda", "direita" ou "oculta"
//! largura_lateral = 272       # 200 a 480 px
//! barra = "baixo"             # a barra de reprodução: "baixo" ou "topo"
//!
//! [barra]
//! zonas = ["controles", "faixa", "acoes"]        # ordem; zona fora da lista some
//! controles = ["aleatorio", "anterior", "tocar", "parar", "proxima", "repetir"]
//! acoes = ["selo", "amei", "playlist", "radio", "letra", "fila", "dispositivos", "volume", "mais", "expandir"]
//!
//! [tocando]
//! painel = "direita"          # a letra e a fila: "direita", "esquerda" ou "oculta"
//! ```

use std::sync::{Arc, RwLock};

use core_model::trava::TravaDeLeitura as _;

/// De que lado fica uma peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lado {
    Esquerda,
    Direita,
    Oculta,
}

impl Lado {
    fn de(s: &str) -> Option<Lado> {
        match s {
            "esquerda" => Some(Lado::Esquerda),
            "direita" => Some(Lado::Direita),
            "oculta" | "oculto" => Some(Lado::Oculta),
            _ => None,
        }
    }
}

pub const ZONAS: [&str; 3] = ["controles", "faixa", "acoes"];
pub const CONTROLES: [&str; 6] = ["aleatorio", "anterior", "tocar", "parar", "proxima", "repetir"];
pub const ACOES: [&str; 10] = [
    "selo",
    "amei",
    "playlist",
    "radio",
    "letra",
    "fila",
    "dispositivos",
    "volume",
    "mais",
    "expandir",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub lateral: Lado,
    pub largura_lateral: f32,
    pub barra_em_cima: bool,
    pub zonas: Vec<&'static str>,
    pub controles: Vec<&'static str>,
    pub acoes: Vec<&'static str>,
    pub painel_tocando: Lado,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            lateral: Lado::Esquerda,
            largura_lateral: 272.0,
            barra_em_cima: false,
            zonas: ZONAS.to_vec(),
            controles: CONTROLES.to_vec(),
            acoes: ACOES.to_vec(),
            painel_tocando: Lado::Direita,
        }
    }
}

static ATUAL: RwLock<Option<Arc<Layout>>> = RwLock::new(None);

/// O layout em uso (o padrão sem pacote ou sem `layout.toml`).
pub fn atual() -> Arc<Layout> {
    ATUAL.ler().clone().unwrap_or_else(|| Arc::new(Layout::default()))
}

/// Relê o `layout.toml` do pacote escolhido. Devolve os avisos do que não valeu.
pub fn recarregar() -> Vec<String> {
    let (l, avisos) = match crate::pacote::arquivo("layout.toml") {
        None => (Layout::default(), Vec::new()),
        Some(p) => match std::fs::read_to_string(&p) {
            Ok(t) => ler(&t),
            Err(e) => (
                Layout::default(),
                vec![trf!("Não deu para ler o layout.toml: {e}", e = e)],
            ),
        },
    };
    *ATUAL.mudar() = Some(Arc::new(l));
    avisos
}

/// Lê um `layout.toml`: o que estiver certo vale, o resto fica no padrão e vira aviso.
pub fn ler(texto: &str) -> (Layout, Vec<String>) {
    let mut l = Layout::default();
    let mut avisos = Vec::new();
    let t: toml::Table = match toml::from_str(texto) {
        Ok(t) => t,
        Err(e) => {
            let linha = e
                .span()
                .map(|s| texto[..s.start.min(texto.len())].lines().count().max(1));
            avisos.push(match linha {
                Some(n) => trf!("O layout.toml tem um erro na linha {n}; usando o layout padrão.", n = n),
                None => tr!("O layout.toml tem um erro; usando o layout padrão.").to_owned(),
            });
            return (l, avisos);
        }
    };
    for (secao, v) in &t {
        let Some(tab) = v.as_table() else {
            avisos.push(trf!("No layout.toml, {s} deveria ser uma seção [{s}].", s = secao));
            continue;
        };
        for (chave, valor) in tab {
            let nome = format!("{secao}.{chave}");
            let ok = match (secao.as_str(), chave.as_str()) {
                ("casca", "lateral") => texto_de(valor).and_then(Lado::de).map(|x| l.lateral = x).is_some(),
                ("casca", "largura_lateral") => valor
                    .as_integer()
                    .map(|x| x as f64)
                    .or_else(|| valor.as_float())
                    .filter(|x| (200.0..=480.0).contains(x))
                    .map(|x| l.largura_lateral = x as f32)
                    .is_some(),
                ("casca", "barra") => match texto_de(valor) {
                    Some("baixo") => {
                        l.barra_em_cima = false;
                        true
                    }
                    Some("topo") => {
                        l.barra_em_cima = true;
                        true
                    }
                    _ => false,
                },
                ("barra", "zonas") => lista(valor, &ZONAS, &nome, &mut avisos).map(|x| l.zonas = x).is_some(),
                ("barra", "controles") => lista(valor, &CONTROLES, &nome, &mut avisos)
                    .map(|x| l.controles = x)
                    .is_some(),
                ("barra", "acoes") => lista(valor, &ACOES, &nome, &mut avisos).map(|x| l.acoes = x).is_some(),
                ("tocando", "painel") => texto_de(valor)
                    .and_then(Lado::de)
                    .map(|x| l.painel_tocando = x)
                    .is_some(),
                ("meta", _) => true,
                _ => {
                    avisos.push(trf!("No layout.toml, {n} não existe; foi ignorado.", n = nome));
                    continue;
                }
            };
            if !ok {
                avisos.push(trf!(
                    "No layout.toml, o valor de {n} não serve; ficou o padrão.",
                    n = nome
                ));
            }
        }
    }
    (l, avisos)
}

fn texto_de(v: &toml::Value) -> Option<&str> {
    v.as_str()
}

/// Uma lista de peças: só as conhecidas, sem repetir, na ordem dada.
fn lista(
    v: &toml::Value,
    conhecidas: &[&'static str],
    nome: &str,
    avisos: &mut Vec<String>,
) -> Option<Vec<&'static str>> {
    let arr = v.as_array()?;
    let mut out: Vec<&'static str> = Vec::new();
    for item in arr {
        let s = item.as_str()?;
        match conhecidas.iter().find(|k| **k == s) {
            Some(k) if !out.contains(k) => out.push(k),
            Some(_) => {}
            None => avisos.push(trf!(
                "No layout.toml, {n} tem a peça “{p}”, que não existe (as que existem: {k}).",
                n = nome,
                p = s,
                k = conhecidas.join(", ")
            )),
        }
    }
    Some(out)
}

/// O `layout.toml` comentado que vai no pacote de exemplo.
pub const EXEMPLO: &str = r##"# Layout do Audiophile (pacote de layout). Só o que muda: o resto fica no padrão.
# Salve e o app aplica na hora. Peças fora das listas somem; a ordem da lista é a ordem na tela.

[casca]
# lateral = "esquerda"         # "esquerda", "direita" ou "oculta"
# largura_lateral = 272        # 200 a 480
# barra = "baixo"              # a barra de reprodução: "baixo" ou "topo"

[barra]
# zonas = ["controles", "faixa", "acoes"]
# controles = ["aleatorio", "anterior", "tocar", "parar", "proxima", "repetir"]
# acoes = ["selo", "amei", "playlist", "radio", "letra", "fila", "dispositivos", "volume", "mais", "expandir"]

[tocando]
# painel = "direita"           # a letra e a fila: "direita", "esquerda" ou "oculta"
"##;

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn padrao_sem_arquivo() {
        let (l, a) = ler("");
        assert_eq!(l, Layout::default());
        assert!(a.is_empty());
    }

    #[test]
    fn le_o_que_serve_e_avisa_o_resto() {
        let (l, a) = ler(r#"
[casca]
lateral = "direita"
largura_lateral = 900
barra = "topo"
[barra]
zonas = ["faixa", "controles"]
acoes = ["fila", "volume", "foguete", "fila"]
[tocando]
painel = "oculta"
cor = "azul"
"#);
        assert_eq!(l.lateral, Lado::Direita);
        assert_eq!(l.largura_lateral, 272.0);
        assert!(l.barra_em_cima);
        assert_eq!(l.zonas, vec!["faixa", "controles"]);
        assert_eq!(l.acoes, vec!["fila", "volume"]);
        assert_eq!(l.painel_tocando, Lado::Oculta);
        assert_eq!(a.len(), 3, "{a:?}");
    }

    #[test]
    fn arquivo_quebrado_volta_ao_padrao() {
        let (l, a) = ler("[casca\nlateral = ");
        assert_eq!(l, Layout::default());
        assert_eq!(a.len(), 1);
    }

    #[test]
    fn exemplo_e_valido() {
        let (l, a) = ler(EXEMPLO);
        assert_eq!(l, Layout::default());
        assert!(a.is_empty(), "{a:?}");
    }

    /// Um pânico com o layout na mão: a janela continua desenhando e o próximo recarregar vale.
    #[test]
    fn panico_com_o_layout_na_mao_nao_derruba_a_janela() {
        let r = std::thread::spawn(|| {
            let _g = ATUAL.write().unwrap();
            panic!("com o layout na mão");
        });
        assert!(r.join().is_err());
        assert_eq!(*atual(), Layout::default());
        let r = std::thread::spawn(|| {
            let _g = ATUAL.write().unwrap();
            panic!("com o layout na mão");
        });
        assert!(r.join().is_err());
        *ATUAL.mudar() = Some(Arc::new(Layout::default()));
        assert!(!ATUAL.is_poisoned());
    }
}
