//! Os tokens do design system v2, lidos de `design/tokens.toml` (a fonte única). O arquivo entra no
//! binário na compilação; um teste garante que ele continua legível e completo.

use std::collections::HashMap;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use crate::cor::{Cor, hex};

const FONTE: &str = include_str!("../../../design/tokens.toml");

/// Papéis de cor de um tema (design system, seção 2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Papeis {
    pub bg: Cor,
    pub surface: Cor,
    pub surface_raised: Cor,
    pub surface_overlay: Cor,
    pub outline: Cor,
    pub text: Cor,
    pub text_muted: Cor,
    pub text_faint: Cor,
    pub scrim: Cor,
}

impl Papeis {
    pub fn misturar(&self, outro: &Papeis, t: f32) -> Papeis {
        let m = |a: Cor, b: Cor| crate::cor::misturar(a, b, t);
        Papeis {
            bg: m(self.bg, outro.bg),
            surface: m(self.surface, outro.surface),
            surface_raised: m(self.surface_raised, outro.surface_raised),
            surface_overlay: m(self.surface_overlay, outro.surface_overlay),
            outline: m(self.outline, outro.outline),
            text: m(self.text, outro.text),
            text_muted: m(self.text_muted, outro.text_muted),
            text_faint: m(self.text_faint, outro.text_faint),
            scrim: m(self.scrim, outro.scrim),
        }
    }
}

/// Um degrau da escala tipográfica (tamanho, altura de linha, peso, tracking em em).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Degrau {
    pub tamanho: f32,
    pub linha: f32,
    pub peso: f32,
}

#[allow(dead_code, reason = "o arquivo de tokens inteiro é lido; telas futuras usam o resto")]
#[derive(Debug, Clone)]
pub struct Tipo {
    pub familia: String,
    pub display: Degrau,
    pub title1: Degrau,
    pub title2: Degrau,
    pub headline: Degrau,
    pub body: Degrau,
    pub callout: Degrau,
    pub caption: Degrau,
    pub micro: Degrau,
}

#[allow(dead_code, reason = "o arquivo de tokens inteiro é lido; telas futuras usam o resto")]
#[derive(Debug, Clone, Copy)]
pub struct Raio {
    pub small: f32,
    pub medium: f32,
    pub card: f32,
    pub large: f32,
    pub sheet: f32,
}

#[allow(dead_code, reason = "o arquivo de tokens inteiro é lido; telas futuras usam o resto")]
#[derive(Debug, Clone, Copy)]
pub struct Som {
    pub nivel_db: f32,
    pub abaixar_db: f32,
    pub intervalo_min_ms: u64,
}

#[allow(dead_code, reason = "o arquivo de tokens inteiro é lido; telas futuras usam o resto")]
#[derive(Debug, Clone)]
pub struct Tokens {
    pub escuro: Papeis,
    pub claro: Papeis,
    pub preto: Papeis,
    pub acento_padrao: Cor,
    pub contraste_texto: f32,
    pub contraste_ui: f32,
    pub croma_min: f32,
    pub tom_ok: Cor,
    pub tom_aviso: Cor,
    pub tom_erro: Cor,
    pub tipo: Tipo,
    pub raio: Raio,
    pub espaco: HashMap<String, f32>,
    /// nome → (resposta em s, amortecimento)
    pub molas: HashMap<String, (f32, f32)>,
    pub duracao_ms: HashMap<String, u32>,
    /// `[layout]`: larguras e alturas mínimas e máximas de peças que encolhem (rótulos, abas, menus);
    /// também `[stroke]`, com o prefixo "stroke-"
    pub layout: HashMap<String, f32>,
    pub som: Som,
    pub alvo_min: f32,
    pub alvo_toque: f32,
}

#[derive(Debug, thiserror::Error)]
pub enum ErroTokens {
    #[error("tokens.toml não é TOML válido: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("o texto do tema {0} não tem contraste 4,5:1 com o fundo")]
    Contraste(&'static str),
    #[error("tokens.toml: falta ou está errado `{0}`")]
    Campo(String),
}

fn tabela<'a>(t: &'a toml::Table, chave: &str) -> Result<&'a toml::Table, ErroTokens> {
    t.get(chave)
        .and_then(|v| v.as_table())
        .ok_or_else(|| ErroTokens::Campo(chave.into()))
}

fn texto<'a>(t: &'a toml::Table, chave: &str, ctx: &str) -> Result<&'a str, ErroTokens> {
    t.get(chave)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ErroTokens::Campo(format!("{ctx}.{chave}")))
}

fn numero(v: &toml::Value) -> Option<f32> {
    v.as_float()
        .map(|f| f as f32)
        .or_else(|| v.as_integer().map(|i| i as f32))
}

fn num(t: &toml::Table, chave: &str, ctx: &str) -> Result<f32, ErroTokens> {
    t.get(chave)
        .and_then(numero)
        .ok_or_else(|| ErroTokens::Campo(format!("{ctx}.{chave}")))
}

fn cor_de(t: &toml::Table, chave: &str, ctx: &str) -> Result<Cor, ErroTokens> {
    hex(texto(t, chave, ctx)?).ok_or_else(|| ErroTokens::Campo(format!("{ctx}.{chave}")))
}

fn papeis(raiz: &toml::Table, nome: &str) -> Result<Papeis, ErroTokens> {
    let t = tabela(tabela(raiz, "theme")?, nome)?;
    let ctx = format!("theme.{nome}");
    Ok(Papeis {
        bg: cor_de(t, "bg", &ctx)?,
        surface: cor_de(t, "surface", &ctx)?,
        surface_raised: cor_de(t, "surface-raised", &ctx)?,
        surface_overlay: cor_de(t, "surface-overlay", &ctx)?,
        outline: cor_de(t, "outline", &ctx)?,
        text: cor_de(t, "text", &ctx)?,
        text_muted: cor_de(t, "text-muted", &ctx)?,
        text_faint: cor_de(t, "text-faint", &ctx)?,
        scrim: cor_de(t, "scrim", &ctx)?,
    })
}

fn degrau(t: &toml::Table, nome: &str) -> Result<Degrau, ErroTokens> {
    let v = t
        .get(nome)
        .and_then(|v| v.as_array())
        .ok_or_else(|| ErroTokens::Campo(format!("type.{nome}")))?;
    let n: Vec<f32> = v.iter().filter_map(numero).collect();
    if n.len() < 3 {
        return Err(ErroTokens::Campo(format!("type.{nome}")));
    }
    Ok(Degrau {
        tamanho: n[0],
        linha: n[1],
        peso: n[2],
    })
}

#[allow(dead_code, reason = "telas futuras")]
impl Tokens {
    pub fn ler(fonte: &str) -> Result<Self, ErroTokens> {
        let raiz: toml::Table = toml::from_str(fonte)?;
        let acento = tabela(&raiz, "accent")?;
        let tom = tabela(&raiz, "tone")?;
        let tipo = tabela(&raiz, "type")?;
        let raio = tabela(&raiz, "radius")?;
        let som = tabela(&raiz, "sound")?;
        let mut molas = HashMap::new();
        for (k, v) in tabela(&raiz, "spring")? {
            let a: Vec<f32> = v.as_array().into_iter().flatten().filter_map(numero).collect();
            if a.len() != 2 {
                return Err(ErroTokens::Campo(format!("spring.{k}")));
            }
            molas.insert(k.clone(), (a[0], a[1]));
        }
        let duracao_ms = tabela(&raiz, "duration")?
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), numero(v)? as u32)))
            .collect();
        let espaco = tabela(&raiz, "space")?
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), numero(v)?)))
            .collect();
        // `[layout]` pelo nome; `[stroke]` como "stroke-<nome>" (o anel de foco, por exemplo)
        let mut layout: HashMap<String, f32> = raiz
            .get("layout")
            .and_then(|v| v.as_table())
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), numero(v)?)))
            .collect();
        layout.extend(
            raiz.get("stroke")
                .and_then(|v| v.as_table())
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| Some((format!("stroke-{k}"), numero(v)?))),
        );
        Ok(Self {
            escuro: papeis(&raiz, "dark")?,
            claro: papeis(&raiz, "light")?,
            preto: papeis(&raiz, "black")?,
            acento_padrao: cor_de(acento, "default", "accent")?,
            contraste_texto: num(acento, "min-contrast-text", "accent")?,
            contraste_ui: num(acento, "min-contrast-ui", "accent")?,
            croma_min: num(acento, "min-chroma", "accent")?,
            tom_ok: cor_de(tom, "ok", "tone")?,
            tom_aviso: cor_de(tom, "warn", "tone")?,
            tom_erro: cor_de(tom, "error", "tone")?,
            tipo: Tipo {
                familia: texto(tipo, "family", "type")?.to_owned(),
                display: degrau(tipo, "display")?,
                title1: degrau(tipo, "title1")?,
                title2: degrau(tipo, "title2")?,
                headline: degrau(tipo, "headline")?,
                body: degrau(tipo, "body")?,
                callout: degrau(tipo, "callout")?,
                caption: degrau(tipo, "caption")?,
                micro: degrau(tipo, "micro")?,
            },
            raio: Raio {
                small: num(raio, "small", "radius")?,
                medium: num(raio, "medium", "radius")?,
                card: num(raio, "card", "radius")?,
                large: num(raio, "large", "radius")?,
                sheet: num(raio, "sheet", "radius")?,
            },
            espaco,
            molas,
            duracao_ms,
            layout,
            som: Som {
                nivel_db: num(som, "level-db", "sound")?,
                abaixar_db: num(som, "duck-db", "sound")?,
                intervalo_min_ms: num(som, "min-gap-ms", "sound")? as u64,
            },
            alvo_min: num(tabela(&raiz, "target")?, "desktop-min", "target")?,
            alvo_toque: num(tabela(&raiz, "target")?, "touch-min", "target")?,
        })
    }

    pub fn mola(&self, nome: &str) -> (f32, f32) {
        self.molas.get(nome).copied().unwrap_or((0.4, 1.0))
    }

    pub fn ms(&self, nome: &str) -> u32 {
        self.duracao_ms.get(nome).copied().unwrap_or(200)
    }

    pub fn esp(&self, nome: &str) -> f32 {
        self.espaco.get(nome).copied().unwrap_or(8.0)
    }

    /// Uma medida de `[layout]` (px lógicos).
    pub fn medida(&self, nome: &str) -> f32 {
        self.layout.get(nome).copied().unwrap_or(0.0)
    }
}

/// Os tokens de fábrica (sem pacote nem escala), para a amostra do tema padrão.
pub fn padrao() -> Tokens {
    Tokens::ler(FONTE).expect("design/tokens.toml válido (há teste)")
}

/// Os tokens padrão com o `tokens.toml` de um pacote por cima.
pub fn com_pacote(sobre: &str) -> Result<Tokens, ErroTokens> {
    let mut base: toml::Table = toml::from_str(FONTE)?;
    crate::pacote::mesclar(&mut base, toml::from_str(sobre)?);
    let t = Tokens::ler(&toml::to_string(&base).map_err(|e| ErroTokens::Campo(e.to_string()))?)?;
    // o pacote pode mudar cores; o texto continua legível ou o pacote é recusado
    for (nome, p) in [("escuro", t.escuro), ("claro", t.claro), ("preto", t.preto)] {
        for fundo in [p.bg, p.surface, p.surface_raised, p.surface_overlay] {
            if crate::cor::contraste(p.text, fundo) < 4.5 {
                return Err(ErroTokens::Contraste(nome));
            }
        }
    }
    Ok(t)
}

/// Escala do texto escolhida em Configurações → Aparência (bits de um `f32`; 0 = 1,0).
static ESCALA: AtomicU32 = AtomicU32::new(0);
/// Os tokens em uso. Trocar de pacote ou de tamanho de texto troca o ponteiro; os antigos ficam
/// vazados de propósito (alguém pode estar segurando a referência `'static`), e são poucos KB por
/// troca, feita pela mão do usuário.
static ATUAL: AtomicPtr<Tokens> = AtomicPtr::new(std::ptr::null_mut());

impl Tipo {
    fn escalar(&mut self, k: f32) {
        for g in [
            &mut self.display,
            &mut self.title1,
            &mut self.title2,
            &mut self.headline,
            &mut self.body,
            &mut self.callout,
            &mut self.caption,
            &mut self.micro,
        ] {
            g.tamanho = (g.tamanho * k * 2.0).round() / 2.0;
            g.linha = (g.linha * k).round();
        }
    }
}

pub fn escala() -> f32 {
    match ESCALA.load(Ordering::Relaxed) {
        0 => 1.0,
        b => f32::from_bits(b),
    }
}

/// Os tokens padrão ou os do pacote escolhido, já na escala do texto. O aviso, se o pacote falhou.
fn carregar() -> (Tokens, Option<String>) {
    let padrao = || Tokens::ler(FONTE).expect("design/tokens.toml válido (há teste)");
    let (mut tk, aviso) = match crate::pacote::arquivo("tokens.toml") {
        None => (padrao(), None),
        Some(arq) => match std::fs::read_to_string(&arq)
            .map_err(|e| e.to_string())
            .and_then(|s| com_pacote(&s).map_err(|e| e.to_string()))
        {
            Ok(t) => (t, None),
            Err(e) => (
                padrao(),
                Some(trf!(
                    "O tokens.toml do pacote de tema não carregou ({e}); usando o padrão.",
                    e = e
                )),
            ),
        },
    };
    let k = escala();
    if (k - 1.0).abs() > 0.001 {
        tk.tipo.escalar(k);
    }
    (tk, aviso)
}

/// Os tokens do app: os padrão, ou os do pacote de tema escolhido.
pub fn t() -> &'static Tokens {
    let p = ATUAL.load(Ordering::Acquire);
    if !p.is_null() {
        // SAFETY: o ponteiro veio de `Box::into_raw` e nunca é liberado
        return unsafe { &*p };
    }
    let (tk, aviso) = carregar();
    if let Some(a) = aviso {
        crate::pacote::avisar(a);
    }
    let novo = Box::into_raw(Box::new(tk));
    match ATUAL.compare_exchange(std::ptr::null_mut(), novo, Ordering::AcqRel, Ordering::Acquire) {
        // SAFETY: acabou de ser criado por `Box::into_raw` e agora é o ponteiro publicado
        Ok(_) => unsafe { &*novo },
        Err(outro) => {
            // SAFETY: `novo` não foi publicado; ninguém mais o vê
            drop(unsafe { Box::from_raw(novo) });
            // SAFETY: publicado por outra chamada, nunca liberado
            unsafe { &*outro }
        }
    }
}

/// Só a parte das letras do tamanho pedido: o resto é da escala da interface (`acesso_ui::partes_do_texto`).
/// Relê os tokens (pacote trocado, arquivo do pacote editado ou escala nova). Devolve o aviso se o
/// pacote não carregou (o app segue com o padrão).
pub fn recarregar(nova_escala: f32) -> Option<String> {
    let (letras, _) = crate::acesso_ui::partes_do_texto(nova_escala);
    ESCALA.store(letras.to_bits(), Ordering::Relaxed);
    let (tk, aviso) = carregar();
    ATUAL.store(Box::into_raw(Box::new(tk)), Ordering::Release);
    aviso
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cor::contraste;

    #[test]
    fn tokens_do_repositorio_sao_completos() {
        let t = Tokens::ler(FONTE).unwrap();
        for nome in ["snappy", "smooth", "bouncy", "flight", "gentle", "drag"] {
            assert!(t.molas.contains_key(nome), "{nome}");
        }
        assert_eq!(t.tipo.familia, "Figtree");
        assert_eq!(t.tipo.body.tamanho, 14.0);
        assert_eq!(t.esp("x4"), 16.0);
        assert_eq!(t.som.abaixar_db, -9.0);
    }

    #[test]
    fn pacote_muda_so_o_que_traz_e_recusa_texto_ilegivel() {
        let t = com_pacote("[radius]\ncard = 2\n[type]\nfamily = \"Outra\"\n").unwrap();
        assert_eq!(t.raio.card, 2.0);
        assert_eq!(t.tipo.familia, "Outra");
        assert_eq!(t.tipo.body.tamanho, 14.0, "o resto continua o padrão");
        assert!(com_pacote("[theme.dark]\ntext = \"#16181D\"\n").is_err());
        assert!(com_pacote("isto não é toml [").is_err());
    }

    #[test]
    fn texto_dos_tres_temas_passa_no_wcag_aa() {
        let t = Tokens::ler(FONTE).unwrap();
        for p in [t.escuro, t.claro, t.preto] {
            for fundo in [p.bg, p.surface, p.surface_raised, p.surface_overlay] {
                assert!(contraste(p.text, fundo) >= 4.5);
                assert!(
                    contraste(p.text_muted, fundo) >= 4.5,
                    "{:?} sobre {:?}",
                    p.text_muted,
                    fundo
                );
            }
        }
    }
}
