//! Audiophile para computador: a interface GPUI (R2.2, a casca).
//!
//!   audiophile-desktop                     abre o app
//!   audiophile-desktop --tela NOME         abre numa tela (inicio, albuns, tocando, config…)
//!   audiophile-desktop --tema NOME         força o tema nesta execução (escuro, claro, preto)
//!   audiophile-desktop --buscar TEXTO      paleta aberta já com a busca (capturas)
//!   audiophile-desktop --paleta            abre com a paleta de comandos aberta (capturas)
//!   audiophile-desktop --tocar             começa a tocar a fila restaurada (capturas)
//!   audiophile-desktop --volume N          volume nesta execução, 0 a 100
//!   audiophile-desktop --demo              roteiro automático; imprime a medida dos quadros e fecha

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod capa;
mod cor;
mod mola;
mod render;
mod sessao;
mod sons;
mod tokens;

use std::borrow::Cow;
use std::time::Instant;

use gpui_kit::component::TitleBar;
use gpui_kit::{App, AppContext, Bounds, WindowBounds, WindowOptions, px, size};

fn arg(nome: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == nome).and_then(|i| a.get(i + 1).cloned())
}

fn tem(nome: &str) -> bool {
    std::env::args().any(|x| x == nome)
}

fn main() {
    let locais = engine::Locais::padrao();
    let motor = match engine::Motor::abrir(locais) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("não consegui abrir a biblioteca: {e}");
            std::process::exit(1);
        }
    };
    let tela = arg("--tela").and_then(|t| app::Tela::de_chave(&t));
    let tema = arg("--tema").map(|t| app::ModoTema::de_chave(&t));
    let busca = arg("--buscar");
    let paleta = tem("--paleta") || busca.is_some();
    let demo = tem("--demo");
    let tocar = tem("--tocar");
    let volume = arg("--volume").and_then(|v| v.parse::<f32>().ok());

    gpui_kit::application()
        .with_assets(assets::Recursos)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            let _ = cx
                .text_system()
                .add_fonts(assets::INTER.iter().map(|f| Cow::Borrowed(*f)).collect());
            render::atalhos(cx);
            let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
            let opcoes = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.0), px(600.0))),
                focus: true,
                ..TitleBar::window_options()
            };
            let aberto = gpui_kit::open_window(opcoes, cx, move |window, cx| {
                let view = cx.new(|cx| app::Casca::new(motor, tela, window, cx));
                view.update(cx, |me, cx| {
                    if let Some(m) = tema {
                        me.papeis_de = app::Casca::papeis_do_modo(m, window);
                        me.papeis_para = me.papeis_de;
                        me.modo_tema = m;
                    }
                    if demo {
                        me.demo = Some((Instant::now(), 0));
                    }
                    window.focus(&me.foco, cx);
                    if let Some(v) = volume {
                        me.definir_volume(v / 100.0);
                    }
                    if tocar {
                        me.player.tocar();
                    }
                    if paleta {
                        me.abrir_paleta(window, cx);
                        if let Some(q) = &busca {
                            me.paleta.update(cx, |s, cx| s.set_value(q.clone(), window, cx));
                            me.atualizar_paleta(cx);
                        }
                    }
                });
                let v = view.clone();
                window.on_window_should_close(cx, move |_, cx| {
                    v.update(cx, |me, _| me.salvar());
                    true
                });
                view
            });
            if let Err(e) = aberto {
                eprintln!("não consegui abrir a janela: {e}");
                cx.quit();
            }
            cx.activate(true);
        });
}
