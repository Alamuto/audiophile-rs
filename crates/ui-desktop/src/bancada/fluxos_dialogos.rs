//! O fluxo `dialogos`: em cada diálogo do app, os gestos que uma pessoa faz sem querer (arrastar a janela na hora em
//! que ele aparece, um clique que já estava a caminho) não podem fechá-lo nem confirmar nada. Os eventos são de
//! mouse de verdade, pela mesma porta do Windows. Passa por todas as `CAPTURAS` e cobra uma de cada variante de
//! `Dialogo`, lidas do próprio código: um diálogo novo sem captura faz o fluxo falhar.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui_kit::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, point, px,
};

use super::sem_janela::Bancada;
use super::{Acao, Elemento};
use crate::app::{self, Tela};

type P = Point<Pixels>;
/// Quantos `dialogos_N` há em `FLUXOS`.
const FATIAS: usize = 8;
const FONTE: &str = include_str!("../listas.rs");

/// As variantes de `enum Dialogo`, lidas do código.
fn variantes() -> BTreeSet<String> {
    let corpo = FONTE.split_once("pub enum Dialogo {").map_or("", |x| x.1);
    let corpo = corpo.split_once("\n}").map_or("", |x| x.0);
    corpo
        .lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|l| l.chars().take_while(|c| c.is_ascii_alphanumeric()).collect())
        .collect()
}

/// Entrega o evento; devolve se ele seguiu adiante (na barra de título, é o que deixa o Windows mover a janela).
fn evento(b: &mut Bancada, e: PlatformInput) -> bool {
    let janela = b.janela.into();
    let r = b.cx.update_window(janela, |_, w, cx| w.dispatch_event(e, cx).propagate);
    b.cx.run_until_parked();
    r.unwrap_or(false)
}

fn apertar(b: &mut Bancada, p: P, vezes: usize) -> bool {
    mover(b, p, None);
    evento(
        b,
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: p,
            modifiers: Modifiers::default(),
            click_count: vezes,
            first_mouse: false,
        }),
    )
}

fn soltar(b: &mut Bancada, p: P, vezes: usize) {
    evento(
        b,
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: p,
            modifiers: Modifiers::default(),
            click_count: vezes,
        }),
    );
}

fn mover(b: &mut Bancada, p: P, botao: Option<MouseButton>) {
    evento(
        b,
        PlatformInput::MouseMove(MouseMoveEvent {
            position: p,
            pressed_button: botao,
            modifiers: Modifiers::default(),
        }),
    );
}

fn arrastar(b: &mut Bancada, de: P, ate: P) {
    for i in 1..=8 {
        let f = i as f32 / 8.0;
        let p = point(de.x + (ate.x - de.x) * f, de.y + (ate.y - de.y) * f);
        mover(b, p, Some(MouseButton::Left));
    }
}

fn clicar(b: &mut Bancada, p: P, vezes: usize) {
    apertar(b, p, vezes);
    soltar(b, p, vezes);
}

/// O tempo de a pessoa ver o diálogo.
fn esperar(b: &mut Bancada) {
    b.cx.advance_clock(Duration::from_millis(700));
    b.quadros(2);
}

fn aberto(b: &mut Bancada) -> Option<(&'static str, bool)> {
    let mut r = None;
    b.com_casca(|me, _, _| {
        r = me
            .listas
            .dialogo
            .as_ref()
            .filter(|_| !me.listas.dialogo_fechando)
            .map(|d| d.regra());
    });
    r
}

/// Volta ao começo e abre o diálogo da captura de novo; o primeiro quadro dele já está desenhado.
fn abrir(b: &mut Bancada, captura: &str) -> Option<(&'static str, bool)> {
    // as páginas embaixo buscariam fotos e textos na internet, com espera de verdade entre as tentativas
    b.com_casca(|me, _, _| {
        let s = me.motor.config().servicos;
        if s.imagens_de_artistas || s.baixar_capas {
            let _ = me.motor.mudar_config(|c| {
                (c.servicos.imagens_de_artistas, c.servicos.baixar_capas) = (false, false);
            });
        }
    });
    voltar(b);
    reabrir(b, captura)
}

/// Sem diálogo nem menu, no Início (direto: as saídas de verdade têm o seu teste em `conferir`).
fn voltar(b: &mut Bancada) {
    b.com_casca(|me, w, cx| {
        me.listas.dialogo = None;
        me.listas.dialogo_fechando = false;
        me.listas.suspenso = None;
        me.executar(&app::Acao::FecharMenu, w, cx);
        me.executar(&app::Acao::Ir(Tela::Inicio), w, cx);
    });
    b.quadros(1);
}

fn reabrir(b: &mut Bancada, captura: &str) -> Option<(&'static str, bool)> {
    // as boas-vindas de uma captura anterior ficariam por cima do diálogo
    b.com_casca(|me, _, _| me.boas_vindas = None);
    b.abrir(captura);
    b.quadros(1);
    super::acoes_feitas();
    aberto(b)
}

fn centro(e: &Elemento) -> P {
    let [x, y, w, h] = e.visivel;
    point(px(x + w / 2.), px(y + h / 2.))
}

/// Os botões e campos do cartão que estão à vista.
fn do_cartao(b: &mut Bancada) -> Vec<Elemento> {
    b.arvore()
        .acionaveis()
        .filter(|e| no_cartao(e) && !e.coberto && e.visivel[2] > 1.0 && e.visivel[3] > 1.0)
        .cloned()
        .collect()
}

fn no_cartao(e: &Elemento) -> bool {
    e.nome.contains("dialogo_rolagem.")
}

fn botao(v: &[Elemento], nomes: &[&str]) -> Option<P> {
    v.iter()
        .find(|e| nomes.iter().any(|n| e.nome.ends_with(&format!(".{n}"))))
        .map(centro)
}

/// O que cada gesto tem de deixar como estava.
fn intacto(b: &mut Bancada, nome: &str, gesto: &str) -> Result<(), String> {
    b.quadros(2);
    let feitas = super::acoes_feitas();
    match aberto(b) {
        Some((n, _)) if n == nome && feitas.is_empty() => Ok(()),
        a => Err(format!(
            "{gesto}: ficou {:?} e fez {feitas:?}",
            a.map_or("fechado", |x| x.0)
        )),
    }
}

/// Um Esc só fecha o diálogo (nos passos de Serviços, volta ao painel).
fn esc_sai(b: &mut Bancada, nome: &str, quando: &str) -> Result<(), String> {
    b.acao(&Acao::Teclas {
        teclas: "escape".into(),
    })?;
    let passo = ["Lastfm", "LastfmEspera", "ListenBrainz", "Discord"].contains(&nome);
    match aberto(b).map(|x| x.0) {
        None => Ok(()),
        Some("Servicos") if passo => Ok(()),
        Some(ficou) => Err(format!("Esc {quando}: ficou {ficou}")),
    }
}

fn conferir(b: &mut Bancada, captura: &str, nome: &'static str, fecha_fora: bool) -> Vec<String> {
    let mut erros = Vec::new();
    let mut ver = |r: Result<(), String>| erros.extend(r.err());
    let mut tamanho = (0.0, 0.0);
    b.com_casca(|_, w, _| {
        let t = w.viewport_size();
        tamanho = (f32::from(t.width), f32::from(t.height));
    });
    let (larg, alt) = tamanho;
    let fora = point(px(14.0), px(alt * 0.6));
    let fora2 = point(px(10.0), px(alt * 0.3));
    let titulo = point(px(larg * 0.5), px(1.5));

    // clique imediato: em cada botão do cartão e no fundo, antes de dar tempo de ver
    abrir(b, captura);
    let alvos = do_cartao(b);
    // os botões podem estar abaixo da rolagem numa janela baixa; o cartão, não
    let cartao = |e: &Elemento| e.nome.ends_with("dialogo_rolagem") && e.visivel[3] > 40.0;
    if !b.arvore().elementos.iter().any(cartao) {
        return vec!["o cartão não apareceu na tela".into()];
    }
    for e in &alvos {
        clicar(b, centro(e), 1);
    }
    clicar(b, fora, 1);
    ver(intacto(b, nome, "clique imediato"));

    abrir(b, captura);
    esperar(b);
    let v = do_cartao(b);
    let ok = botao(&v, &["dlg_ok", "guia_dlg_ok", "dlg_cancelar"]).unwrap_or(fora);

    // arrastar a partir do fundo, inclusive voltando ao ponto de partida
    apertar(b, fora, 1);
    arrastar(b, fora, fora2);
    soltar(b, fora2, 1);
    ver(intacto(b, nome, "arrastar no fundo"));
    abrir(b, captura);
    esperar(b);
    apertar(b, fora, 1);
    arrastar(b, fora, fora2);
    arrastar(b, fora2, fora);
    soltar(b, fora, 1);
    ver(intacto(b, nome, "arrastar no fundo e voltar"));

    // arrastar a janela pela barra de título: na hora em que ele abre e depois (o Windows fica com o soltar)
    for tarde in [false, true] {
        abrir(b, captura);
        if tarde {
            esperar(b);
        }
        let seguiu = apertar(b, titulo, 1);
        ver(intacto(b, nome, "arrastar a janela"));
        if !seguiu {
            ver(Err("a barra de título não arrasta a janela com o diálogo aberto".into()));
        }
        // e o caso de o soltar chegar, no mesmo ponto da janela
        soltar(b, titulo, 1);
        ver(intacto(b, nome, "soltar a janela arrastada"));
    }

    // do cartão para fora: da borda dele e de um botão
    abrir(b, captura);
    esperar(b);
    let borda = b
        .arvore()
        .elementos
        .iter()
        .find(|e| e.nome.ends_with("dialogo"))
        .map(|e| {
            let [x, y, ..] = e.visivel;
            point(px(x + 8.0), px(y + 8.0))
        });
    for de in borda.into_iter().chain([ok]) {
        if de == fora {
            continue;
        }
        apertar(b, de, 1);
        arrastar(b, de, fora);
        soltar(b, fora, 1);
        ver(intacto(b, nome, "arrastar do cartão e soltar fora"));
    }

    // apertado antes de abrir e solto depois, no fundo e onde o botão apareceu
    for onde in [fora, ok] {
        voltar(b);
        apertar(b, onde, 1);
        reabrir(b, captura);
        soltar(b, onde, 1);
        ver(intacto(b, nome, "apertar antes e soltar logo"));
        voltar(b);
        apertar(b, onde, 1);
        reabrir(b, captura);
        esperar(b);
        soltar(b, onde, 1);
        ver(intacto(b, nome, "apertar antes e soltar depois"));
        // o segundo clique de um duplo que começou antes de ele abrir
        voltar(b);
        clicar(b, onde, 1);
        reabrir(b, captura);
        clicar(b, onde, 2);
        esperar(b);
        clicar(b, onde, 3);
        ver(intacto(b, nome, "clique duplo que começou antes"));
    }

    // o diálogo troca por outro igual com o botão apertado: soltar não vale para o novo
    abrir(b, captura);
    esperar(b);
    apertar(b, ok, 1);
    b.com_casca(|me, _, _| me.listas.dialogo = None);
    reabrir(b, captura);
    esperar(b);
    soltar(b, ok, 1);
    ver(intacto(b, nome, "apertar num diálogo e soltar no seguinte"));

    // clique duplo no fundo e o clique simples: fecham só quem não guarda nada
    for vezes in [2, 1] {
        abrir(b, captura);
        esperar(b);
        for n in 1..=vezes {
            clicar(b, fora, n);
        }
        if fecha_fora {
            b.quadros(2);
            if aberto(b).is_some() {
                ver(Err(format!("{vezes} clique(s) fora não fecharam")));
            }
        } else {
            ver(intacto(b, nome, "clique fora num diálogo que guarda trabalho"));
        }
    }

    // e as saídas continuam: Esc e, em quem não fecha por fora, o Cancelar
    // (com o foco onde ele ficou ao abrir; perdido num campo que saiu da tela; e em cada campo do diálogo)
    abrir(b, captura);
    esperar(b);
    ver(esc_sai(b, nome, "ao abrir"));
    voltar(b);
    b.com_casca(|_, w, cx| {
        let sumido = cx.focus_handle();
        w.focus(&sumido, cx);
    });
    reabrir(b, captura);
    esperar(b);
    ver(esc_sai(b, nome, "com o foco num campo que saiu da tela"));
    for i in 0.. {
        abrir(b, captura);
        esperar(b);
        let Some(campo) = do_cartao(b).iter().filter(|e| e.papel == "campo").map(centro).nth(i) else {
            break;
        };
        clicar(b, campo, 1);
        b.quadros(1);
        ver(esc_sai(b, nome, &format!("com o foco no campo {}", i + 1)));
    }
    if !fecha_fora {
        abrir(b, captura);
        esperar(b);
        let r = super::fluxos::clicar_visivel(b, "dlg_cancelar");
        b.quadros(2);
        if r.is_err() || aberto(b).is_some_and(|x| x.0 == nome) {
            ver(Err(format!("Cancelar não saiu ({r:?})")));
        }
    }
    erros
}

/// Clique duplo no botão que confirma, com a animação de saída: a ação roda uma vez só.
fn confirma_uma_vez(b: &mut Bancada) -> Result<(), String> {
    let mut antes = false;
    b.com_casca(|me, _, _| antes = std::mem::replace(&mut me.reduzido, false));
    abrir(b, "dlg_instalar_varios");
    b.quadros(60);
    esperar(b);
    let v = do_cartao(b);
    let ok = botao(&v, &["dlg_ok"]);
    if let Some(ok) = ok {
        clicar(b, ok, 1);
        b.quadros(1);
        clicar(b, ok, 2);
    }
    let feitas = super::acoes_feitas();
    b.com_casca(|me, _, _| me.reduzido = antes);
    b.quadros(4);
    match feitas.iter().filter(|a| *a == "Lista Confirmar").count() {
        1 => Ok(()),
        n => Err(format!("o clique duplo confirmou {n} vezes: {feitas:?}")),
    }
}

/// `dialogos_todos` cobra uma captura de cada variante; `dialogos_N` faz os gestos numa fatia das capturas (a bancada
/// roda as fatias em paralelo).
pub fn rodar(b: &mut Bancada, qual: &str) -> Result<Option<String>, String> {
    let fatia = qual.strip_prefix("dialogos_").and_then(|n| n.parse::<usize>().ok());
    let mut faixas = 0;
    b.com_casca(|me, _, _| faixas = me.colecao.as_ref().map_or(0, |c| c.faixas.len()));
    // os gestos não dependem do tamanho da coleção: numa enorme (ou sem nenhuma, num núcleo só) só demorariam
    if fatia.is_some() && !(1..=10_000).contains(&faixas) {
        return Ok(Some("os gestos rodam nos cenários com até 10 mil faixas".into()));
    }
    let (mut buscava, mut preparo) = ((false, false), Ok(()));
    b.com_casca(|me, _, _| {
        let s = me.motor.config().servicos;
        buscava = (s.imagens_de_artistas, s.baixar_capas);
        // "Apagar playlist" pergunta sobre a escolhida
        me.listas.sel = me.listas.sel.or_else(|| me.listas.playlists.first().map(|p| p.id));
        // e a ficha do navegador, sobre um instalado
        preparo = super::fluxos::navegador_de_mentira(me);
    });
    preparo?;
    let erros = match fatia {
        Some(n) => gestos(b, n),
        None => cobertura(b, faixas > 0),
    };
    b.ir(Tela::Inicio);
    b.com_casca(|me, _, _| {
        let _ = me.motor.plugins().remover_navegador();
        me.plugins.quadro = None;
        let _ = me.motor.mudar_config(|c| {
            (c.servicos.imagens_de_artistas, c.servicos.baixar_capas) = buscava;
        });
    });
    if erros.is_empty() {
        return Ok(None);
    }
    Err(format!("{} falhas:\n{}", erros.len(), erros.join("\n")))
}

fn gestos(b: &mut Bancada, fatia: usize) -> Vec<String> {
    let mut erros = Vec::new();
    for k in crate::render::playlists::CAPTURAS.iter().skip(fatia).step_by(FATIAS) {
        b.ir(Tela::Inicio);
        let Some((nome, fecha)) = abrir(b, k) else { continue };
        for e in conferir(b, k, nome, fecha) {
            erros.push(format!("{k} ({nome}): {e}"));
        }
    }
    erros
}

fn cobertura(b: &mut Bancada, com_biblioteca: bool) -> Vec<String> {
    let vistos: BTreeSet<&str> = crate::render::playlists::CAPTURAS
        .iter()
        .filter_map(|k| {
            b.ir(Tela::Inicio);
            abrir(b, k).map(|x| x.0)
        })
        .collect();
    let mut erros: Vec<String> = confirma_uma_vez(b).err().into_iter().collect();
    let todas = variantes();
    let faltam: Vec<&String> = todas.iter().filter(|v| !vistos.contains(v.as_str())).collect();
    // sem biblioteca, alguns diálogos não têm sobre o que perguntar
    if todas.is_empty() || (com_biblioteca && !faltam.is_empty()) {
        erros.push(format!(
            "diálogos sem captura (uma chave em CAPTURAS e o caso em abrir_para_captura_agora): {faltam:?}"
        ));
    }
    erros
}
