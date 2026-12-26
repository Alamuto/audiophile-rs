//! A bancada de testes (docs/BANCADA.md): a interface vista e acionada pelo agente, sem coordenadas.
//!
//! O GPUI desta cópia (vendor/gpui-pre) grava, com a bancada ligada, o que cada quadro pintou: os elementos
//! com id ou área de mouse e cada linha de texto. Daqui sai a [`Arvore`]: cada elemento com nome interno
//! (o caminho de ids), texto, papel, estado e área, mais os problemas do quadro (texto cortado, elemento
//! fora da janela). As ações ([`Acao`]) acham o elemento pelo nome e viram eventos de entrada de verdade
//! (mouse, rolagem, teclas), entregues pela mesma porta que o Windows usa: o clique passa pelo mesmo
//! teste de área que um clique do usuário.
//!
//! Dois jeitos de usar: sem janela (`sem_janela`, só com a feature `bancada`), com executor
//! determinístico e relógio simulado; e o canal de controle do app de verdade (`canal`), só com
//! `--portatil` e `--bancada`.

pub mod acesso;
pub mod canal;
pub mod capturas;
#[cfg(feature = "bancada")]
mod falsos;
mod fluxos;
pub mod fluxos_abas;
mod fluxos_acesso;
mod fluxos_colecao;
mod fluxos_conferencia;
mod fluxos_dialogos;
mod fluxos_guia;
mod fluxos_letra;
pub mod fluxos_notif;
mod fluxos_repetidas;
mod fluxos_saidas;
mod fluxos_trecho;
mod fluxos_verif;
#[cfg(feature = "bancada")]
mod maquina;
#[cfg(feature = "bancada")]
mod modos;
pub mod mundo;
#[cfg(feature = "bancada")]
pub mod sem_janela;

use gpui_kit::bancada::{No, Quadro, Texto};
use gpui_kit::{
    App, Bounds, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, ScrollDelta, ScrollEvent, TouchEvent, TouchId, TouchPhase, Window, point, px,
};
use serde::{Deserialize, Serialize};

/// `[x, y, largura, altura]` em pixels lógicos.
pub type Area = [f32; 4];

fn area(b: &Bounds<Pixels>) -> Area {
    let r = |v: Pixels| (f32::from(v) * 10.0).round() / 10.0;
    [r(b.origin.x), r(b.origin.y), r(b.size.width), r(b.size.height)]
}

fn vazia(b: &Bounds<Pixels>) -> bool {
    f32::from(b.size.width) < 0.5 || f32::from(b.size.height) < 0.5
}

/// Um elemento da árvore.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Elemento {
    /// Índice nesta árvore (vale só para ela: `#12`).
    pub n: usize,
    /// O caminho de ids do GPUI, o nome interno estável (`janela.casca.aba-3`).
    pub nome: String,
    /// botao, campo, rolagem, arrastavel, menu (só botão direito), grupo, texto.
    pub papel: String,
    /// Os textos pintados dentro dele, na ordem, separados por " · ".
    pub texto: String,
    /// Área inteira.
    pub area: Area,
    /// A parte visível (vazia quando está escondido por um recorte ou rolagem).
    pub visivel: Area,
    /// O que dá para fazer com ele.
    pub acoes: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub focado: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub marcado: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub selecionado: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub valor: Option<String>,
    /// Um clique no centro chega em outro elemento (um diálogo por cima, por exemplo).
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub coberto: bool,
    #[serde(skip)]
    pub(crate) ordem: usize,
    #[serde(skip)]
    pub(crate) hitbox: Option<gpui_kit::HitboxId>,
}

/// Um problema visto num quadro.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Problema {
    /// texto_cortado, texto_fora, elemento_fora, e os de acesso ([`GRAVES`]).
    pub tipo: String,
    /// O elemento (nome interno) onde aconteceu.
    pub onde: String,
    /// O texto envolvido, quando há.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub texto: String,
    pub area: Area,
}

/// Os problemas que fazem o caso falhar: rolagem sem barra, barra por cima de texto, botão sem nome para o leitor de
/// tela ou fora do Tab, alvo pequeno no modo toque, texto com pouco contraste e dois elementos com o mesmo id (dividem
/// o clique, o foco e a rolagem).
pub const GRAVES: [&str; 7] = [
    "sem_barra",
    "barra_cobre",
    "sem_nome",
    "sem_teclado",
    "alvo_pequeno",
    "pouco_contraste",
    "id_repetido",
];

/// O que a tela mostra agora.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Arvore {
    /// Número do quadro de onde ela saiu.
    pub quadro: u64,
    /// Tamanho da janela em pixels lógicos.
    pub janela: [f32; 2],
    pub escala: f32,
    pub elementos: Vec<Elemento>,
    pub problemas: Vec<Problema>,
    /// Textos que o GPUI encurtou com reticências (de propósito; contados, não são erro).
    pub encurtados: usize,
    /// O que a tela declarou de propósito (rolagem sem barra, alvo menor), com o motivo.
    #[serde(default)]
    pub excecoes: Vec<String>,
}

fn papel_de(no: &No) -> &'static str {
    if let Some(p) = &no.papel {
        let v = match p.as_str() {
            "Button" | "Link" | "Tab" | "MenuItem" => "botao",
            "TextInput" | "SearchInput" | "MultilineTextInput" => "campo",
            "CheckBox" | "Switch" | "RadioButton" => "chave",
            "Slider" => "deslizante",
            "ListItem" | "Row" | "TreeItem" => "item",
            _ => "",
        };
        if !v.is_empty() {
            return v;
        }
    }
    papel_pelo_que_aceita(no)
}

fn papel_pelo_que_aceita(no: &No) -> &'static str {
    if no.clique || no.ponteiro {
        "botao"
    } else if no.focavel && !no.mouse && !no.rolagem {
        "campo"
    } else if no.mouse {
        "arrastavel"
    } else if no.clique_direito {
        "menu"
    } else if no.rolagem {
        "rolagem"
    } else {
        "grupo"
    }
}

/// O nome estável: o caminho de ids sem as partes que mudam de uma execução para outra (`view-4294967297`,
/// números soltos de entidades) nem os nomes de tipo do Rust (`gpui_component::title_bar::TitleBar`).
pub fn nome_estavel(caminho: &str) -> String {
    caminho
        .split('.')
        .filter(|s| {
            !s.is_empty()
                && !s.contains("::")
                && !s.bytes().all(|b| b.is_ascii_digit())
                && !(s.starts_with("view-") && s[5..].bytes().all(|b| b.is_ascii_digit()))
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn interessa(no: &No) -> bool {
    no.clique || no.clique_direito || no.mouse || no.rolagem || no.focavel || no.ponteiro || no.papel.is_some()
}

impl Arvore {
    /// Monta a árvore de um quadro. `no_ponto` diz, para um ponto, as áreas de mouse de cima para baixo.
    pub fn de(q: &Quadro, no_ponto: impl Fn(Point<Pixels>) -> Vec<gpui_kit::HitboxId>) -> Arvore {
        let janela = Bounds::new(point(px(0.), px(0.)), q.tamanho);
        let mut elementos: Vec<Elemento> = Vec::new();
        let mut nos: Vec<&No> = q.nos.iter().filter(|n| interessa(n)).collect();
        nos.sort_by_key(|n| n.ordem);
        for no in &nos {
            let mut acoes = Vec::new();
            if no.clique || no.ponteiro {
                acoes.push("clicar".into());
            }
            if no.clique_direito {
                acoes.push("clicar_direito".into());
            }
            if no.rolagem {
                acoes.push("rolar".into());
            }
            if no.mouse {
                acoes.push("arrastar".into());
            }
            if no.focavel {
                acoes.push("digitar".into());
            }
            elementos.push(Elemento {
                n: 0,
                nome: nome_estavel(&no.id),
                papel: papel_de(no).into(),
                texto: String::new(),
                area: area(&no.limites),
                visivel: area(&no.visivel),
                acoes,
                focado: no.focado,
                marcado: no.marcado,
                selecionado: no.selecionado,
                valor: no.valor.clone().or_else(|| no.rotulo.clone()),
                coberto: false,
                ordem: no.ordem,
                hitbox: no.hitbox,
            });
        }
        // cada texto vai para o menor elemento interativo que o contém e foi pintado antes dele
        let mut problemas = Vec::new();
        let mut ids: std::collections::HashMap<&str, usize> = Default::default();
        for (k, no) in nos
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.id.is_empty() && !vazia(&n.visivel))
        {
            if let Some(&antes) = ids.get(no.id.as_str()) {
                if nos[antes].limites != no.limites {
                    problemas.push(Problema {
                        tipo: "id_repetido".into(),
                        onde: elementos[k].nome.clone(),
                        texto: String::new(),
                        area: elementos[k].area,
                    });
                }
            } else {
                ids.insert(&no.id, k);
            }
        }
        let mut encurtados = 0;
        let mut soltos: Vec<(usize, &Texto)> = Vec::new();
        for (i, t) in q.textos.iter().enumerate() {
            if t.encurtado {
                encurtados += 1;
            }
            let c = t.visivel.center();
            let dono = nos
                .iter()
                .enumerate()
                .filter(|(_, n)| n.ordem < t.ordem && !vazia(&n.visivel) && n.visivel.contains(&c))
                .min_by(|(_, a), (_, b)| {
                    let aa = f32::from(a.limites.size.width) * f32::from(a.limites.size.height);
                    let bb = f32::from(b.limites.size.width) * f32::from(b.limites.size.height);
                    aa.total_cmp(&bb).then(b.ordem.cmp(&a.ordem))
                })
                .map(|(k, _)| k);
            let onde = match dono {
                Some(k) => {
                    let e = &mut elementos[k];
                    if !vazia(&t.visivel) {
                        if !e.texto.is_empty() {
                            e.texto.push_str(" · ");
                        }
                        e.texto.push_str(&t.texto);
                    }
                    e.nome.clone()
                }
                None => {
                    soltos.push((i, t));
                    String::new()
                }
            };
            if vazia(&t.visivel) {
                continue;
            }
            // cortado: o recorte comeu um pedaço da largura sem reticências
            let w = f32::from(t.limites.size.width);
            let wv = f32::from(t.visivel.size.width);
            // o que rola na horizontal, com barra, continua ao alcance; e num campo o texto digitado anda com o cursor
            let c_todo = t.limites.center().y;
            let rola = nos.iter().any(|n| {
                n.ordem < t.ordem
                    && (n.sobra.0 && n.barra_h.is_some() || n.id.ends_with("input-state"))
                    && n.visivel.contains(&point(t.visivel.center().x, c_todo))
            });
            if !t.encurtado && !rola && w - wv > 2.0 && w > 4.0 {
                let fora = f32::from(t.limites.right()) > f32::from(janela.right()) + 1.0;
                problemas.push(Problema {
                    tipo: if fora { "texto_fora" } else { "texto_cortado" }.into(),
                    onde,
                    texto: t.texto.clone(),
                    area: area(&t.limites),
                });
            }
        }
        // os textos que não estão em nenhum elemento interativo também aparecem (rótulos, títulos)
        for (_, t) in soltos {
            if vazia(&t.visivel) {
                continue;
            }
            elementos.push(Elemento {
                n: 0,
                nome: String::new(),
                papel: "texto".into(),
                texto: t.texto.clone(),
                area: area(&t.limites),
                visivel: area(&t.visivel),
                acoes: Vec::new(),
                focado: false,
                marcado: None,
                selecionado: None,
                valor: None,
                coberto: false,
                ordem: t.ordem,
                hitbox: None,
            });
        }
        elementos.sort_by_key(|e| e.ordem);
        // coberto e fora da janela
        let por_hitbox: std::collections::HashMap<_, _> =
            elementos.iter().filter_map(|e| e.hitbox.map(|h| (h, e.area))).collect();
        for e in elementos.iter_mut() {
            if e.acoes.is_empty() {
                continue;
            }
            let [x, y, w, h] = e.visivel;
            if w < 0.5 || h < 0.5 {
                continue;
            }
            let [ax, ay, aw, ah] = e.area;
            let jw = f32::from(q.tamanho.width);
            let jh = f32::from(q.tamanho.height);
            // passou da borda e nada o recortou antes dela (dentro de uma rolagem isso é normal)
            if (ax + aw > jw + 1.0 && x + w >= jw - 1.0) || (ay + ah > jh + 1.0 && y + h >= jh - 1.0) {
                problemas.push(Problema {
                    tipo: "elemento_fora".into(),
                    onde: e.nome.clone(),
                    texto: e.texto.clone(),
                    area: e.area,
                });
            }
            if let Some(hb) = e.hitbox {
                let ids = no_ponto(point(px(x + w / 2.), px(y + h / 2.)));
                // por cima dele só pode estar um filho (área dentro da dele)
                let dentro = |a: &Area| {
                    a[0] >= ax - 0.5 && a[1] >= ay - 0.5 && a[0] + a[2] <= ax + aw + 0.5 && a[1] + a[3] <= ay + ah + 0.5
                };
                e.coberto = !ids.contains(&hb)
                    || ids
                        .iter()
                        .take_while(|i| **i != hb)
                        .any(|i| por_hitbox.get(i).is_some_and(|a| !dentro(a)));
            }
        }
        for (i, e) in elementos.iter_mut().enumerate() {
            e.n = i;
        }
        problemas.extend(acesso::barras(q));
        problemas.extend(acesso::nomes(q));
        if crate::acesso_ui::alvo(0.0) > 0.0 {
            problemas.extend(acesso::alvos(q, crate::acesso_ui::alvo(0.0)));
        }
        problemas.extend(acesso::contrastes(q));
        let mut excecoes: Vec<String> = q
            .nos
            .iter()
            .flat_map(|n| {
                let barra = n.sem_barra.filter(|_| n.sobra.0 || n.sobra.1);
                [barra.map(|m| ("sem barra", m)), n.alvo_livre.map(|m| ("alvo livre", m))]
            })
            .flatten()
            .map(|(o_que, m)| format!("{o_que}: {m}"))
            .collect();
        excecoes.sort();
        excecoes.dedup();
        Arvore {
            quadro: q.numero,
            janela: [f32::from(q.tamanho.width), f32::from(q.tamanho.height)],
            escala: q.escala,
            elementos,
            problemas,
            encurtados,
            excecoes,
        }
    }

    /// A árvore do último quadro da janela (vazia com a bancada desligada).
    pub fn da_janela(window: &Window) -> Arvore {
        match window.bancada_quadro() {
            Some(q) => Arvore::de(q, |p| window.bancada_no_ponto(p)),
            None => Arvore::default(),
        }
    }

    /// Acha um elemento. `alvo`: `#N` (índice), o nome interno inteiro, o fim dele (`aba-3`, `casca.aba-3`),
    /// `texto=Configurações` (o texto contém, sem diferença de maiúsculas) ou `texto==Sair` (igual).
    /// `~aba-3`: ele mesmo ou, se não está à vista, o fim do nome sem os números, para um roteiro feito noutra biblioteca (a linha 7 vira a que houver).
    /// Entre vários, fica o visível, que aceita ações, não coberto e pintado por último.
    pub fn achar(&self, alvo: &str) -> Result<&Elemento, String> {
        if let Some(n) = alvo.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
            return self.elementos.get(n).ok_or_else(|| format!("não há #{n}"));
        }
        let candidatos: Vec<&Elemento> = if let Some(t) = alvo.strip_prefix("texto==") {
            self.elementos
                .iter()
                .filter(|e| e.texto.split(" · ").any(|p| p == t))
                .collect()
        } else if let Some(t) = alvo.strip_prefix("texto=") {
            let t = t.to_lowercase();
            self.elementos
                .iter()
                .filter(|e| e.texto.to_lowercase().contains(&t))
                .collect()
        } else if let Some(n) = alvo.strip_prefix('~') {
            let sem = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
            let (igual, fim) = (sem(n), format!(".{}", sem(n)));
            let exato: Vec<_> = self
                .elementos
                .iter()
                .filter(|e| e.nome == n && e.visivel[2] >= 0.5 && e.visivel[3] >= 0.5)
                .collect();
            if exato.is_empty() {
                self.elementos
                    .iter()
                    .filter(|e| {
                        let nome = sem(&e.nome);
                        nome == igual || nome.ends_with(&fim)
                    })
                    .collect()
            } else {
                exato
            }
        } else {
            let exato: Vec<_> = self.elementos.iter().filter(|e| e.nome == alvo).collect();
            if exato.is_empty() {
                let fim = format!(".{alvo}");
                self.elementos.iter().filter(|e| e.nome.ends_with(&fim)).collect()
            } else {
                exato
            }
        };
        let visivel = |e: &&Elemento| e.visivel[2] >= 0.5 && e.visivel[3] >= 0.5;
        candidatos
            .iter()
            .copied()
            .max_by_key(|e| (visivel(e), !e.acoes.is_empty(), !e.coberto, e.ordem))
            .ok_or_else(|| {
                let parecidos: Vec<&str> = self
                    .elementos
                    .iter()
                    .filter(|e| !e.nome.is_empty() && e.nome.contains(alvo.trim_start_matches("texto=")))
                    .take(8)
                    .map(|e| e.nome.as_str())
                    .collect();
                format!("nenhum elemento \"{alvo}\" (parecidos: {})", parecidos.join(", "))
            })
    }

    /// Só os elementos que aceitam ações e estão visíveis.
    pub fn acionaveis(&self) -> impl Iterator<Item = &Elemento> {
        self.elementos
            .iter()
            .filter(|e| !e.acoes.is_empty() && e.visivel[2] >= 0.5 && e.visivel[3] >= 0.5)
    }
}

/// Uma ação sobre a interface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "acao", rename_all = "snake_case")]
pub enum Acao {
    /// Clica no centro da parte visível.
    Clicar {
        alvo: String,
        #[serde(default)]
        duplo: bool,
    },
    ClicarDireito {
        alvo: String,
    },
    /// Passa o mouse por cima.
    Pairar {
        alvo: String,
    },
    /// Rola dentro do elemento (positivo desce).
    Rolar {
        alvo: String,
        dy: f32,
    },
    /// Arrasta do centro de `alvo` até o centro de `ate` (ou `dx`, `dy` a partir dele).
    Arrastar {
        alvo: String,
        #[serde(default)]
        ate: Option<String>,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
    },
    /// Um toque curto com o dedo no centro da parte visível.
    Tocar {
        alvo: String,
    },
    /// O dedo desce em `alvo`, anda (`dx`, `dy`) e sobe.
    Deslizar {
        alvo: String,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
    },
    /// O dedo fica parado em `alvo` mais que o tempo do menu.
    Segurar {
        alvo: String,
    },
    /// Clica no campo (se `alvo`) e digita o texto.
    Digitar {
        #[serde(default)]
        alvo: Option<String>,
        texto: String,
    },
    /// Teclas no formato do GPUI, separadas por espaço: `ctrl-k`, `escape`, `down down enter`.
    Teclas {
        teclas: String,
    },
    /// Clica num lugar da janela (o passo de um relato que não se sabe em que elemento foi).
    Ponto {
        x: f32,
        y: f32,
        #[serde(default)]
        direito: bool,
        #[serde(default)]
        duplo: bool,
    },
}

impl Acao {
    /// O nome do gesto, como no JSON.
    pub fn gesto(&self) -> &'static str {
        match self {
            Acao::Clicar { duplo: false, .. } => "clicar",
            Acao::Clicar { .. } => "duplo",
            Acao::ClicarDireito { .. } => "clicar_direito",
            Acao::Pairar { .. } => "pairar",
            Acao::Rolar { .. } => "rolar",
            Acao::Arrastar { .. } => "arrastar",
            Acao::Tocar { .. } => "tocar",
            Acao::Deslizar { .. } => "deslizar",
            Acao::Segurar { .. } => "segurar",
            Acao::Digitar { .. } => "digitar",
            Acao::Teclas { .. } => "teclas",
            Acao::Ponto { .. } => "ponto",
        }
    }

    pub fn alvo(&self) -> Option<&str> {
        match self {
            Acao::Clicar { alvo, .. }
            | Acao::ClicarDireito { alvo }
            | Acao::Pairar { alvo }
            | Acao::Rolar { alvo, .. }
            | Acao::Tocar { alvo }
            | Acao::Deslizar { alvo, .. }
            | Acao::Segurar { alvo }
            | Acao::Arrastar { alvo, .. } => Some(alvo),
            Acao::Digitar { alvo, .. } => alvo.as_deref(),
            Acao::Teclas { .. } | Acao::Ponto { .. } => None,
        }
    }
}

/// Um passo de entrada já resolvido.
#[derive(Clone, Debug)]
pub enum Passo {
    Entrada(PlatformInput),
    Tecla(Keystroke),
    /// O tempo passa (o gesto de segurar conta o relógio de verdade).
    Espera(std::time::Duration),
}

/// Um evento do dedo.
pub fn dedo(p: Point<Pixels>, phase: TouchPhase) -> Passo {
    Passo::Entrada(PlatformInput::Touch(TouchEvent {
        id: TouchId(1),
        phase,
        position: p,
        predicted_position: None,
        force: None,
    }))
}

fn centro(e: &Elemento) -> Point<Pixels> {
    let [x, y, w, h] = e.visivel;
    point(px(x + w / 2.), px(y + h / 2.))
}

fn mover(p: Point<Pixels>, botao: Option<MouseButton>) -> Passo {
    Passo::Entrada(PlatformInput::MouseMove(MouseMoveEvent {
        position: p,
        pressed_button: botao,
        modifiers: Modifiers::default(),
    }))
}

fn clique(p: Point<Pixels>, botao: MouseButton, vezes: usize) -> Vec<Passo> {
    let mut v = vec![mover(p, None)];
    for n in 1..=vezes {
        v.push(Passo::Entrada(PlatformInput::MouseDown(MouseDownEvent {
            button: botao,
            position: p,
            modifiers: Modifiers::default(),
            click_count: n,
            first_mouse: false,
        })));
        v.push(Passo::Entrada(PlatformInput::MouseUp(MouseUpEvent {
            button: botao,
            position: p,
            modifiers: Modifiers::default(),
            click_count: n,
        })));
    }
    v
}

/// Resolve a ação contra a árvore: os eventos de entrada, ou por que não deu.
pub fn passos(arv: &Arvore, acao: &Acao) -> Result<Vec<Passo>, String> {
    let achar = |a: &str| -> Result<&Elemento, String> {
        let e = arv.achar(a)?;
        if e.visivel[2] < 0.5 || e.visivel[3] < 0.5 {
            return Err(format!("\"{a}\" ({}) não está visível", e.nome));
        }
        Ok(e)
    };
    Ok(match acao {
        Acao::Ponto { x, y, direito, duplo } => clique(
            point(px(*x), px(*y)),
            if *direito {
                MouseButton::Right
            } else {
                MouseButton::Left
            },
            if *duplo { 2 } else { 1 },
        ),
        Acao::Clicar { alvo, duplo } => clique(centro(achar(alvo)?), MouseButton::Left, if *duplo { 2 } else { 1 }),
        Acao::ClicarDireito { alvo } => clique(centro(achar(alvo)?), MouseButton::Right, 1),
        Acao::Pairar { alvo } => vec![mover(centro(achar(alvo)?), None)],
        Acao::Rolar { alvo, dy } => {
            let p = centro(achar(alvo)?);
            vec![
                mover(p, None),
                Passo::Entrada(PlatformInput::Scroll(ScrollEvent {
                    position: p,
                    delta: ScrollDelta::Pixels(point(px(0.), px(-dy))),
                    modifiers: Modifiers::default(),
                    ..Default::default()
                })),
            ]
        }
        Acao::Arrastar { alvo, ate, dx, dy } => {
            let de = centro(achar(alvo)?);
            let para = match ate {
                Some(a) => centro(achar(a)?),
                None => point(de.x + px(*dx), de.y + px(*dy)),
            };
            let mut v = vec![
                mover(de, None),
                Passo::Entrada(PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: de,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                })),
            ];
            for i in 1..=8 {
                let f = i as f32 / 8.0;
                v.push(mover(
                    point(de.x + (para.x - de.x) * f, de.y + (para.y - de.y) * f),
                    Some(MouseButton::Left),
                ));
            }
            v.push(Passo::Entrada(PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: para,
                modifiers: Modifiers::default(),
                click_count: 1,
            })));
            v
        }
        Acao::Tocar { alvo } => {
            let p = centro(achar(alvo)?);
            vec![dedo(p, TouchPhase::Started), dedo(p, TouchPhase::Ended)]
        }
        Acao::Segurar { alvo } => {
            let p = centro(achar(alvo)?);
            vec![
                dedo(p, TouchPhase::Started),
                Passo::Espera(std::time::Duration::from_millis(650)),
                dedo(p, TouchPhase::Ended),
            ]
        }
        Acao::Deslizar { alvo, dx, dy } => {
            let de = centro(achar(alvo)?);
            let em = |f: f32| point(de.x + px(dx * f), de.y + px(dy * f));
            let mut v = vec![dedo(de, TouchPhase::Started)];
            for i in 1..=10 {
                v.push(Passo::Espera(std::time::Duration::from_millis(8)));
                v.push(dedo(em(i as f32 / 10.0), TouchPhase::Moved));
            }
            // parado antes de soltar: sem inércia, o teste mede só o que o dedo andou
            v.push(Passo::Espera(std::time::Duration::from_millis(120)));
            v.push(dedo(em(1.0), TouchPhase::Moved));
            v.push(dedo(em(1.0), TouchPhase::Ended));
            v
        }
        Acao::Digitar { alvo, texto } => {
            let mut v = match alvo {
                Some(a) => clique(centro(achar(a)?), MouseButton::Left, 1),
                None => Vec::new(),
            };
            for c in texto.chars() {
                let s = c.to_string();
                v.push(Passo::Tecla(Keystroke {
                    modifiers: Modifiers::default(),
                    key: s.to_lowercase(),
                    key_char: Some(s),
                }));
            }
            v
        }
        Acao::Teclas { teclas } => teclas
            .split_whitespace()
            // o GPUI quer `&'static str`: as teclas de um pedido são poucas e curtas
            .map(|t| {
                let s: &'static str = Box::leak(t.to_owned().into_boxed_str());
                Keystroke::parse(s)
                    .map(Passo::Tecla)
                    .map_err(|e| format!("tecla \"{t}\": {e}"))
            })
            .collect::<Result<_, _>>()?,
    })
}

thread_local! {
    static ACOES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Cada ação que o app executa (só o nome), para um fluxo conferir que um gesto não fez nada.
pub fn anotar_acao(a: &impl std::fmt::Debug) {
    let nome = engine::trilha::nome_da_acao(a);
    ACOES.with_borrow_mut(|v| {
        // no app aberto ninguém lê: a lista não cresce sem fim
        if v.len() >= 1000 {
            v.clear();
        }
        v.push(nome);
    });
}

/// A última marca posta no registro.
static MARCA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Uma linha `bancada.marca n=…` no registro: o juiz (tools/dev/juiz.py) sabe por ela que linhas são de que caso e de
/// que gesto. É um passo porque as linhas do app que se repetem são caladas.
pub fn marcar(o_que: &'static str) -> u64 {
    let n = MARCA.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    engine::trilha::passo("bancada.marca", &[("n", n.into()), ("o_que", o_que.into())]);
    n
}

pub fn ultima_marca() -> u64 {
    MARCA.load(std::sync::atomic::Ordering::Relaxed)
}

/// As ações desde a última chamada.
pub fn acoes_feitas() -> Vec<String> {
    ACOES.with_borrow_mut(std::mem::take)
}

/// Entrega um passo à janela, pela mesma porta das entradas do sistema.
pub fn entregar(passo: Passo, window: &mut Window, cx: &mut App) {
    match passo {
        Passo::Entrada(e) => {
            window.dispatch_event(e, cx);
        }
        // quem entrega espera de fora da janela
        Passo::Espera(_) => {}
        Passo::Tecla(k) => {
            // como o sistema: a tecla desce e sobe (um botão com foco atende Enter e Espaço ao subir)
            window.dispatch_keystroke(k.clone(), cx);
            window.dispatch_event(
                gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent { keystroke: k }),
                cx,
            );
        }
    }
}

/// Os casos da varredura: cada tela, cada seção da configuração e cada diálogo ou menu que o app sabe abrir.
/// Uma tela nova (`Tela::TODAS`) ou captura nova (`CAPTURAS`) entra sozinha.
pub fn casos() -> Vec<String> {
    use crate::app::Tela;
    let mut v: Vec<String> = Tela::TODAS.iter().map(|t| format!("tela:{}", t.chave())).collect();
    for i in 0..crate::telas::config::Secao::TODAS.len() {
        v.push(format!("abrir:config:{i}"));
    }
    for k in crate::bancada::capturas::CAPTURAS {
        v.push(format!("abrir:{k}"));
    }
    for k in fluxos::FLUXOS {
        v.push(format!("fluxo:{k}"));
    }
    v
}
