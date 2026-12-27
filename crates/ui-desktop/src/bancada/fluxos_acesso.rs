//! Os fluxos de acesso: o dedo (tocar, rolar, segurar, arrastar por cima de um botão, alternar com o mouse), o foco pelo
//! teclado em menus e diálogos, e a seção Acessibilidade das Configurações.

use gpui_kit::{Modifiers, MouseMoveEvent, PlatformInput, point, px};

use super::sem_janela::Bancada;
use super::{Acao, Elemento, acoes_feitas};
use crate::acesso_ui;
use crate::app::{self, Tela};
use crate::telas::buscar::Categoria;
use crate::telas::config::{AcaoConfig, Chave, Secao};
use crate::telas::playlists::AcaoLista;

fn tocar(b: &mut Bancada, alvo: &str) -> Result<(), String> {
    b.acao(&Acao::Tocar { alvo: alvo.into() })
}

fn deslizar(b: &mut Bancada, alvo: &str, dx: f32, dy: f32) -> Result<(), String> {
    b.acao(&Acao::Deslizar {
        alvo: alvo.into(),
        dx,
        dy,
    })
}

/// O mouse de verdade anda (longe do ponto em que estava).
fn mexer_o_mouse(b: &mut Bancada) {
    for x in [300.0, 340.0, 400.0] {
        let janela = b.janela.into();
        let _ = b.cx.update_window(janela, |_, w, cx| {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: point(px(x), px(300.0)),
                    pressed_button: None,
                    modifiers: Modifiers::default(),
                }),
                cx,
            )
        });
        b.cx.run_until_parked();
    }
    b.quadros(2);
}

/// Uma linha com menu do botão direito, inteira à vista, no meio da tela.
fn linha_com_menu(b: &mut Bancada) -> Result<Elemento, String> {
    let arv = b.arvore();
    let meio = arv.janela[1] / 2.0;
    arv.acionaveis()
        .filter(|e| e.nome.rsplit('.').next().is_some_and(|u| u.starts_with("tf-")))
        .filter(|e| !e.coberto && e.visivel[3] >= e.area[3] - 0.5)
        .min_by(|a, b| (a.area[1] - meio).abs().total_cmp(&(b.area[1] - meio).abs()))
        .cloned()
        .ok_or_else(|| "nenhuma linha com menu à vista".into())
}

fn y_de(b: &mut Bancada, nome: &str) -> Option<f32> {
    b.arvore().elementos.iter().find(|e| e.nome == nome).map(|e| e.area[1])
}

fn com_toque(b: &mut Bancada, opcao: &str) {
    let o = opcao.to_owned();
    b.com_casca(move |me, _, _| {
        let _ = me.motor.mudar_config(|c| c.acessibilidade.toque = o);
    });
    b.quadros(2);
}

/// O dedo em toda parte: cada gesto faz só o que devia.
pub(super) fn gestos(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut antes = String::new();
    b.com_casca(|me, _, _| antes = me.motor.config().acessibilidade.toque.clone());
    com_toque(b, "auto");
    b.ir(Tela::Faixas);
    b.quadros(4);
    if linha_com_menu(b).is_err() {
        com_toque(b, &antes);
        return Ok(Some("a janela não tem lugar para uma linha inteira da lista".into()));
    }
    let r = gestos_no_automatico(b);
    b.com_casca(|me, w, cx| {
        me.executar(&app::Acao::FecharMenu, w, cx);
    });
    mexer_o_mouse(b);
    com_toque(b, &antes);
    r.map(|()| None)
}

fn gestos_no_automatico(b: &mut Bancada) -> Result<(), String> {
    b.ir(Tela::Faixas);
    mexer_o_mouse(b);
    b.quadros(4);
    if acesso_ui::toque() {
        return Err("com o mouse, o modo toque devia estar desligado".into());
    }
    // o primeiro toque liga o modo, e a tela se rearruma ao soltar: as medidas valem a partir do segundo
    let l = linha_com_menu(b)?;
    acoes_feitas();
    deslizar(b, &l.nome, 0.0, -60.0)?;
    b.quadros(20);
    let feitas = acoes_feitas();
    if !feitas.is_empty() {
        return Err(format!("o primeiro toque, arrastando, acionou {feitas:?}"));
    }
    // rolar com o dedo a partir de uma linha: anda, e não toca nem seleciona nada
    let l = linha_com_menu(b)?;
    deslizar(b, &l.nome, 0.0, -90.0)?;
    b.quadros(4);
    if !acesso_ui::toque() {
        return Err("o primeiro toque devia ligar o modo toque".into());
    }
    let feitas = acoes_feitas();
    if !feitas.is_empty() {
        return Err(format!("rolar com o dedo acionou {feitas:?}"));
    }
    let mut muitas = false;
    b.com_casca(|me, _, _| muitas = me.colecao.as_ref().is_some_and(|c| c.faixas.len() > 20));
    match y_de(b, &l.nome) {
        // a linha pode ter saído de cena (a lista é virtual); à vista, tem de ter subido
        // com uma música só não há para onde rolar
        Some(y) if y > l.area[1] - 40.0 && muitas => {
            return Err(format!("o dedo andou 90 px e a linha foi de {} para {y}", l.area[1]));
        }
        _ => {}
    }
    // segurar: abre o menu do botão direito
    let l = linha_com_menu(b)?;
    b.acao(&Acao::Segurar { alvo: l.nome.clone() })?;
    let mut menu = false;
    b.com_casca(|me, _, _| menu = me.menu.is_some());
    if !menu {
        return Err(format!("segurar o dedo em “{}” não abriu o menu", l.nome));
    }
    b.com_casca(|me, w, cx| me.executar(&app::Acao::FecharMenu, w, cx));
    b.quadros(3);
    // arrastar começando num botão: nada se aciona; tocar nele, sim
    acoes_feitas();
    deslizar(b, "topo_config", 0.0, 70.0)?;
    let feitas = acoes_feitas();
    if !feitas.is_empty() {
        return Err(format!("arrastar a partir de um botão acionou {feitas:?}"));
    }
    tocar(b, "topo_config")?;
    let mut tela = Tela::Inicio;
    b.com_casca(|me, _, _| tela = me.tela);
    if tela != Tela::Config {
        return Err("tocar no botão das Configurações não abriu".into());
    }
    if b.arvore().achar("volume").is_ok_and(|e| e.visivel[2] > 40.0) {
        let mut antes = 0.0;
        b.com_casca(|me, _, _| {
            me.definir_volume(0.5);
            antes = me.inst.volume;
        });
        b.quadros(2);
        deslizar(b, "volume", 25.0, 0.0)?;
        let mut depois = 0.0;
        b.com_casca(|me, _, _| depois = me.inst.volume);
        if depois <= antes + 0.05 {
            return Err(format!("o dedo puxou o volume e ele foi de {antes} para {depois}"));
        }
    }
    // o mouse volta: a densidade de antes também; e o toque liga de novo
    mexer_o_mouse(b);
    if acesso_ui::toque() {
        return Err("o mouse de verdade devia desligar o modo toque".into());
    }
    tocar(b, "topo_config")?;
    if !acesso_ui::toque() {
        return Err("o toque depois do mouse devia religar o modo toque".into());
    }
    Ok(())
}

/// Tab não sai de um menu nem de um diálogo; ao fechar, o foco volta para onde estava.
pub(super) fn foco(b: &mut Bancada) -> Result<Option<String>, String> {
    let teclas = |b: &mut Bancada, t: &str| b.acao(&Acao::Teclas { teclas: t.into() });
    let focado = |b: &mut Bancada| b.arvore().elementos.iter().find(|e| e.focado).map(|e| e.nome.clone());
    b.ir(Tela::Config);
    b.quadros(3);
    teclas(b, "tab")?;
    teclas(b, "tab")?;
    let antes = focado(b).ok_or("o Tab não pôs o foco em nada")?;
    b.com_casca(|me, w, cx| {
        me.executar(
            &app::Acao::Lista(AcaoLista::NovaPlaylist {
                pasta: None,
                caminhos: Vec::new(),
            }),
            w,
            cx,
        )
    });
    b.quadros(30);
    for i in 0..25 {
        teclas(b, if i % 7 == 6 { "shift-tab" } else { "tab" })?;
        let f = focado(b).ok_or("o foco sumiu dentro do diálogo")?;
        if !f.contains("dialogo") {
            return Err(format!("o Tab saiu do diálogo para “{f}”"));
        }
    }
    teclas(b, "escape")?;
    b.quadros(30);
    // com as animações ligadas ele ainda se despede por alguns quadros
    let mut aberto = true;
    b.com_casca(|me, _, _| aberto = me.dialogos.dialogo.is_some() && !me.dialogos.dialogo_fechando);
    if aberto {
        return Err("um Esc não fechou o diálogo".into());
    }
    let depois = focado(b);
    if depois.as_ref() != Some(&antes) {
        return Err(format!(
            "ao fechar, o foco devia voltar a “{antes}”, está em {depois:?}"
        ));
    }
    Ok(None)
}

/// Cada opção da seção Acessibilidade muda a configuração, e "Voltar ao padrão" desfaz todas.
pub(super) fn opcoes(b: &mut Bancada) -> Result<Option<String>, String> {
    let guardado = b.casca_config();
    b.ir(Tela::Config);
    let fazer = |b: &mut Bancada, a: AcaoConfig| {
        b.com_casca(move |me, w, cx| me.executar_config(&a, w, cx));
        b.quadros(3);
    };
    fazer(b, AcaoConfig::AcessibilidadePadrao);
    let fabrica = engine::config::Config::default();
    fazer(b, AcaoConfig::Secao(Secao::Acessibilidade));
    fazer(b, AcaoConfig::ModoToque("sempre"));
    fazer(b, AcaoConfig::AltoContraste("sim"));
    fazer(b, AcaoConfig::TamanhoTexto(2.0));
    for k in [Chave::FocoSempre, Chave::AlvosMaiores, Chave::BarraLarga] {
        fazer(b, AcaoConfig::Alternar(k));
    }
    let c = b.casca_config();
    let a = &c.acessibilidade;
    let r = if !(a.foco_sempre && a.alvos_maiores && a.barra_larga && a.toque == "sempre" && a.alto_contraste == "sim")
    {
        Err(format!("alguma opção não gravou: {a:?}"))
    } else if !(acesso_ui::toque() && acesso_ui::contraste()) {
        Err("o modo toque e o alto contraste deviam valer na hora".into())
    } else {
        Ok(None)
    };
    fazer(b, AcaoConfig::AcessibilidadePadrao);
    let c = b.casca_config();
    let voltou =
        c.acessibilidade == fabrica.acessibilidade && c.interface.tamanho_texto == fabrica.interface.tamanho_texto;
    b.com_casca(move |me, _, cx| {
        let _ = me.motor.mudar_config(|c| {
            c.acessibilidade = guardado.acessibilidade.clone();
            c.interface.tamanho_texto = guardado.interface.tamanho_texto;
            c.interface.reduzir_movimento = guardado.interface.reduzir_movimento.clone();
        });
        me.acesso.reler_windows();
        me.reler_movimento(cx);
    });
    let texto = b_texto(b);
    fazer(b, AcaoConfig::TamanhoTexto(texto));
    if r.is_ok() && !voltou {
        return Err("“Voltar ao padrão” não desfez tudo".into());
    }
    r
}

fn b_texto(b: &mut Bancada) -> f32 {
    b.casca_config().interface.tamanho_texto
}

/// Com a barra de rolagem larga, nenhuma tela deixa texto embaixo dela.
pub(super) fn barra_larga(b: &mut Bancada) -> Result<Option<String>, String> {
    let antes = b.casca_config().acessibilidade.barra_larga;
    let por = |b: &mut Bancada, v: bool| {
        if b.casca_config().acessibilidade.barra_larga != v {
            b.com_casca(|me, w, cx| me.executar_config(&AcaoConfig::Alternar(Chave::BarraLarga), w, cx));
            b.quadros(3);
        }
    };
    por(b, true);
    let mut cobertos = Vec::new();
    let mut ver = |b: &mut Bancada, onde: String| {
        b.quadros(3);
        for p in b.arvore().problemas.iter().filter(|p| p.tipo == "barra_cobre") {
            cobertos.push(format!("{onde}: {} por cima de “{}”", p.onde, p.texto));
        }
    };
    for tela in Tela::TODAS {
        b.ir(tela);
        ver(b, format!("{tela:?}"));
    }
    // os cartões vão até a borda nas categorias e nos resultados
    b.ir(Tela::Buscar);
    for k in [1970, 1980, 1990, 2000, 2010, 2020]
        .map(Categoria::Decada)
        .into_iter()
        .chain([Categoria::Chegou])
    {
        b.com_casca(move |me, _, _| me.buscar.categoria = Some(k));
        ver(b, format!("Buscar, {k:?}"));
    }
    b.com_casca(|me, _, _| me.buscar.categoria = None);
    b.com_casca(|me, w, cx| me.buscar.campo.update(cx, |s, cx| s.set_value("a", w, cx)));
    for aba in 0..5 {
        b.com_casca(move |me, _, _| me.buscar.aba = aba);
        ver(b, format!("Buscar, aba {aba}"));
    }
    b.com_casca(|me, w, cx| {
        me.buscar.aba = 0;
        me.buscar.campo.update(cx, |s, cx| s.set_value("", w, cx));
    });
    por(b, antes);
    if cobertos.is_empty() {
        Ok(None)
    } else {
        Err(cobertos.join("; "))
    }
}
