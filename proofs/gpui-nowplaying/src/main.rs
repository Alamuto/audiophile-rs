//! Prova 1 da R0: a tela "tocando agora" em GPUI.
//!
//! O que esta prova mostra: capa voando da grade para "tocando agora" com mola interrompível, acento e
//! fundo nascendo da capa, hover e pressão com mola, movimento reduzido, e a medição de cada quadro.
//!
//!   gpui-nowplaying                 interativo (clique numa capa; Esc volta; R movimento reduzido; D demo)
//!   gpui-nowplaying --demo          sequência automática; imprime as medidas de quadro e fecha
//!   gpui-nowplaying --estado P      congela o voo da capa 6 em P (0..1), para capturas de tela

mod mola;

use std::time::Instant;

use gpui::{
    App, Bounds, BoxShadow, Context, FocusHandle, FontWeight, Hsla, KeyDownEvent, Rgba, SharedString, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, linear_color_stop, linear_gradient, prelude::*, px, size,
};
use gpui_platform::application;
use mola::Mola;

type Rgb = [f32; 3];

#[derive(Clone, Copy)]
struct Album {
    titulo: &'static str,
    artista: &'static str,
    ano: u16,
    faixas: u8,
    a: Rgb,
    b: Rgb,
}

const fn hex(h: u32) -> Rgb {
    [
        ((h >> 16) & 0xff) as f32 / 255.0,
        ((h >> 8) & 0xff) as f32 / 255.0,
        (h & 0xff) as f32 / 255.0,
    ]
}

// Álbuns fictícios; as capas são gradientes gerados (sem arte de terceiros).
const ALBUNS: [Album; 12] = [
    Album {
        titulo: "Maré Alta",
        artista: "Lia Moraes",
        ano: 2021,
        faixas: 11,
        a: hex(0x1E3C72),
        b: hex(0x2A9D8F),
    },
    Album {
        titulo: "Cidade de Vidro",
        artista: "Os Persas",
        ano: 2019,
        faixas: 9,
        a: hex(0x8E2DE2),
        b: hex(0x4A00E0),
    },
    Album {
        titulo: "Poeira Dourada",
        artista: "Raul Teixeira",
        ano: 2023,
        faixas: 12,
        a: hex(0xF7971E),
        b: hex(0xC0392B),
    },
    Album {
        titulo: "Noturno nº 3",
        artista: "Quarteto Aurora",
        ano: 2018,
        faixas: 6,
        a: hex(0x0F2027),
        b: hex(0x2C5364),
    },
    Album {
        titulo: "Verão Infinito",
        artista: "Bárbara Lins",
        ano: 2024,
        faixas: 10,
        a: hex(0xFF5F6D),
        b: hex(0xFFC371),
    },
    Album {
        titulo: "Linhas de Fuga",
        artista: "Coletivo Norte",
        ano: 2022,
        faixas: 8,
        a: hex(0x11998E),
        b: hex(0x38EF7D),
    },
    Album {
        titulo: "Sal e Ferro",
        artista: "Tomás Reis",
        ano: 2020,
        faixas: 13,
        a: hex(0x6A3093),
        b: hex(0xA044FF),
    },
    Album {
        titulo: "Antes do Sol",
        artista: "Mar Aberto",
        ano: 2017,
        faixas: 10,
        a: hex(0xEB5757),
        b: hex(0x3D1C4F),
    },
    Album {
        titulo: "Estações",
        artista: "Duo Arandela",
        ano: 2025,
        faixas: 7,
        a: hex(0x56CCF2),
        b: hex(0x2F80ED),
    },
    Album {
        titulo: "Ruído Branco",
        artista: "Fábrica 9",
        ano: 2016,
        faixas: 14,
        a: hex(0xBDC3C7),
        b: hex(0x2C3E50),
    },
    Album {
        titulo: "Canções de Abril",
        artista: "Helena Prado",
        ano: 2023,
        faixas: 9,
        a: hex(0xF2994A),
        b: hex(0xF2C94C),
    },
    Album {
        titulo: "Órbita",
        artista: "Satélite Azul",
        ano: 2021,
        faixas: 11,
        a: hex(0x00C9FF),
        b: hex(0x92FE9D),
    },
];

// Tokens (design/tokens.toml, tema escuro)
const BG: Rgb = hex(0x0E0F12);
const TEXTO: Rgb = hex(0xECEDEF);
const TEXTO_FRACO: Rgb = hex(0xA3A8B3);
const ACENTO_PADRAO: Rgb = hex(0x7C6CF2);
const CAPA: f32 = 176.0;
const ESPACO: f32 = 28.0;
const LEGENDA: f32 = 48.0;
const MARGEM: f32 = 48.0;
const TOPO: f32 = 112.0;

fn cor(c: Rgb, alfa: f32) -> Hsla {
    Hsla::from(Rgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: alfa,
    })
}

fn mistura(x: Rgb, y: Rgb, t: f32) -> Rgb {
    [
        x[0] + (y[0] - x[0]) * t,
        x[1] + (y[1] - x[1]) * t,
        x[2] + (y[2] - x[2]) * t,
    ]
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Rampa suave entre `a` e `b` (0 antes, 1 depois).
fn suave(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn luminancia(c: Rgb) -> f32 {
    let canal = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * canal(c[0]) + 0.7152 * canal(c[1]) + 0.0722 * canal(c[2])
}

fn contraste(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Acento da capa com contraste garantido (WCAG AA, 4,5:1) sobre o fundo escuro.
fn acento_da_capa(al: &Album) -> Rgb {
    let base = if luminancia(al.a) > luminancia(al.b) {
        al.a
    } else {
        al.b
    };
    let mut c = base;
    let mut t = 0.0;
    while contraste(c, BG) < 4.5 && t < 1.0 {
        t += 0.05;
        c = mistura(base, [1.0, 1.0, 1.0], t);
    }
    c
}

#[derive(Clone, Copy)]
struct Retangulo {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Retangulo {
    fn lerp(self, o: Retangulo, t: f32) -> Retangulo {
        Retangulo {
            x: lerp(self.x, o.x, t),
            y: lerp(self.y, o.y, t),
            w: lerp(self.w, o.w, t),
            h: lerp(self.h, o.h, t),
        }
    }
}

#[derive(Default)]
struct Medidas {
    /// Intervalos entre quadros consecutivos durante animação, em ms.
    intervalos: Vec<f32>,
    /// Só os quadros de transição da capa (voo em andamento).
    voo: Vec<f32>,
}

fn percentil(v: &[f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    s[((s.len() - 1) as f32 * p).round() as usize]
}

enum Modo {
    Interativo,
    Demo { inicio: Instant, passo: usize },
    Congelado,
}

struct Prova {
    foco: FocusHandle,
    aberto: Option<usize>,
    voo: Mola,
    acento: [Mola; 3],
    hover: Vec<Mola>,
    botao: Mola,
    tocando: bool,
    posicao: f32,
    ultimo: Option<Instant>,
    animava: bool,
    reduzido: bool,
    medidas: Medidas,
    modo: Modo,
}

impl Prova {
    fn new(cx: &mut Context<Self>, modo: Modo, congelar: Option<f32>) -> Self {
        let mut p = Self {
            foco: cx.focus_handle(),
            aberto: None,
            voo: Mola::flight(0.0),
            acento: ACENTO_PADRAO.map(Mola::gentle),
            hover: (0..ALBUNS.len()).map(|_| Mola::snappy(1.0)).collect(),
            botao: Mola::snappy(1.0),
            tocando: true,
            posicao: 42.0,
            ultimo: None,
            animava: false,
            reduzido: cx.reduce_motion(),
            medidas: Medidas::default(),
            modo,
        };
        if let Some(t) = congelar {
            p.aberto = Some(5);
            p.voo = Mola::flight(t);
            let alvo = acento_da_capa(&ALBUNS[5]);
            for (i, m) in p.acento.iter_mut().enumerate() {
                *m = Mola::gentle(lerp(ACENTO_PADRAO[i], alvo[i], t));
            }
            p.tocando = false;
        }
        p
    }

    fn abrir(&mut self, i: usize) {
        self.aberto = Some(i);
        self.voo.alvo = 1.0;
        let alvo = acento_da_capa(&ALBUNS[i]);
        for (m, v) in self.acento.iter_mut().zip(alvo) {
            m.alvo = v;
        }
        self.posicao = 0.0;
        self.tocando = true;
        if self.reduzido {
            self.voo.saltar();
            self.acento.iter_mut().for_each(Mola::saltar);
        }
    }

    fn fechar(&mut self) {
        self.voo.alvo = 0.0;
        for (m, v) in self.acento.iter_mut().zip(ACENTO_PADRAO) {
            m.alvo = v;
        }
        if self.reduzido {
            self.voo.saltar();
            self.acento.iter_mut().for_each(Mola::saltar);
        }
    }

    fn passo_demo(&mut self, t: f32) -> bool {
        // (instante em s, ação). Inclui uma interrupção no meio do voo (4,25 s).
        const ROTEIRO: [(f32, i8); 9] = [
            (0.8, 5),
            (2.8, -1),
            (4.0, 2),
            (4.25, -1),
            (5.2, 9),
            (7.2, -1),
            (8.4, 0),
            (10.2, -1),
            (11.6, 99),
        ];
        let Modo::Demo { passo, .. } = self.modo else {
            return false;
        };
        let mut proximo = passo;
        let mut acabou = false;
        while proximo < ROTEIRO.len() && t >= ROTEIRO[proximo].0 {
            match ROTEIRO[proximo].1 {
                99 => acabou = true,
                -1 => self.fechar(),
                i => self.abrir(i as usize),
            }
            proximo += 1;
        }
        if let Modo::Demo { passo, .. } = &mut self.modo {
            *passo = proximo;
        }
        acabou
    }

    fn grade(&self, largura: f32, i: usize) -> Retangulo {
        let colunas = (((largura - 2.0 * MARGEM + ESPACO) / (CAPA + ESPACO)).floor() as usize).max(2);
        let (l, c) = (i / colunas, i % colunas);
        Retangulo {
            x: MARGEM + c as f32 * (CAPA + ESPACO),
            y: TOPO + l as f32 * (CAPA + LEGENDA + ESPACO),
            w: CAPA,
            h: CAPA,
        }
    }

    fn palco(largura: f32, altura: f32) -> Retangulo {
        let s = (altura - 220.0).min(largura * 0.42).clamp(240.0, 560.0);
        Retangulo {
            x: (largura * 0.08).max(48.0),
            y: (altura - s) / 2.0 - 10.0,
            w: s,
            h: s,
        }
    }

    fn relatorio(&self) -> String {
        let iv = &self.medidas.intervalos;
        let voo = &self.medidas.voo;
        let media = iv.iter().sum::<f32>() / iv.len().max(1) as f32;
        format!(
            "{{\"quadros\":{},\"fps_medio\":{:.1},\"intervalo_ms\":{{\"p50\":{:.2},\"p95\":{:.2},\"p99\":{:.2},\"max\":{:.2}}},\
             \"voo\":{{\"quadros\":{},\"p50\":{:.2},\"p99\":{:.2},\"max\":{:.2},\"acima_8_3ms\":{},\"acima_16_7ms\":{}}}}}",
            iv.len(),
            1000.0 / media.max(0.001),
            percentil(iv, 0.5),
            percentil(iv, 0.95),
            percentil(iv, 0.99),
            percentil(iv, 1.0),
            voo.len(),
            percentil(voo, 0.5),
            percentil(voo, 0.99),
            percentil(voo, 1.0),
            voo.iter().filter(|&&x| x > 8.34).count(),
            voo.iter().filter(|&&x| x > 16.67).count(),
        )
    }
}

fn capa(al: &Album, r: Retangulo, raio: f32, sombra: f32) -> gpui::Div {
    div()
        .absolute()
        .left(px(r.x))
        .top(px(r.y))
        .w(px(r.w))
        .h(px(r.h))
        .rounded(px(raio))
        .bg(linear_gradient(
            135.0,
            linear_color_stop(cor(al.a, 1.0), 0.0),
            linear_color_stop(cor(al.b, 1.0), 1.0),
        ))
        .shadow(vec![
            BoxShadow::new(
                px(0.0),
                px(lerp(2.0, 6.0, sombra)),
                cor([0.0; 3], lerp(0.25, 0.35, sombra)),
            )
            .blur_radius(px(lerp(4.0, 12.0, sombra))),
            BoxShadow::new(
                px(0.0),
                px(lerp(6.0, 32.0, sombra)),
                cor([0.0; 3], lerp(0.18, 0.45, sombra)),
            )
            .blur_radius(px(lerp(14.0, 72.0, sombra))),
        ])
        .flex()
        .items_center()
        .justify_center()
        .child(
            // Disco discreto: dá profundidade à arte gerada.
            div()
                .w(px(r.w * 0.46))
                .h(px(r.w * 0.46))
                .rounded_full()
                .border(px((r.w * 0.012).max(1.0)))
                .border_color(cor([1.0; 3], 0.22))
                .bg(cor([1.0; 3], 0.06)),
        )
}

fn tempo(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Render for Prova {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // ── relógio e molas ────────────────────────────────────────────────────────────────────
        let agora = Instant::now();
        let dt = self.ultimo.map_or(0.0, |u| (agora - u).as_secs_f32());
        if self.animava && dt > 0.0 {
            let ms = dt * 1000.0;
            self.medidas.intervalos.push(ms);
            if !self.voo.repousou() {
                self.medidas.voo.push(ms);
            }
        }
        self.ultimo = Some(agora);
        if let Modo::Demo { inicio, .. } = self.modo
            && self.passo_demo((agora - inicio).as_secs_f32())
        {
            println!("{}", self.relatorio());
            cx.quit();
        }
        let congelado = matches!(self.modo, Modo::Congelado);
        if !congelado {
            let dt = dt.min(0.05);
            self.voo.avancar(dt);
            self.acento.iter_mut().for_each(|m| m.avancar(dt));
            self.hover.iter_mut().for_each(|m| m.avancar(dt));
            self.botao.avancar(dt);
            if self.tocando && self.aberto.is_some() {
                self.posicao = (self.posicao + dt) % 245.0;
            }
        }
        if self.aberto.is_some() && self.voo.alvo == 0.0 && self.voo.repousou() {
            self.aberto = None;
        }
        let movendo = !congelado
            && (!self.voo.repousou()
                || self.acento.iter().any(|m| !m.repousou())
                || self.hover.iter().any(|m| !m.repousou())
                || !self.botao.repousou()
                || (self.tocando && self.aberto.is_some())
                || matches!(self.modo, Modo::Demo { .. }));
        self.animava = movendo;
        if movendo {
            window.request_animation_frame();
        }

        // ── layout ─────────────────────────────────────────────────────────────────────────────
        let vp = window.viewport_size();
        let (largura, altura) = (f32::from(vp.width), f32::from(vp.height));
        let p = self.voo.pos;
        let pv = p.clamp(0.0, 1.0);
        let acento = [self.acento[0].pos, self.acento[1].pos, self.acento[2].pos];
        let palco = Self::palco(largura, altura);

        let mut raiz = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(cor(BG, 1.0))
            .font_family("Segoe UI Variable Display")
            .text_color(cor(TEXTO, 1.0))
            .track_focus(&self.foco)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    "escape" => this.fechar(),
                    "r" => this.reduzido = !this.reduzido,
                    "d" => {
                        this.modo = Modo::Demo {
                            inicio: Instant::now(),
                            passo: 0,
                        }
                    }
                    "space" => this.tocando = !this.tocando,
                    "right" | "left" => {
                        if let Some(i) = this.aberto {
                            let n = ALBUNS.len();
                            let j = if ev.keystroke.key == "right" {
                                (i + 1) % n
                            } else {
                                (i + n - 1) % n
                            };
                            this.aberto = Some(j);
                            let alvo = acento_da_capa(&ALBUNS[j]);
                            for (m, v) in this.acento.iter_mut().zip(alvo) {
                                m.alvo = v;
                            }
                        }
                    }
                    _ => return,
                }
                cx.notify();
            }));

        // Grade: recua e escurece enquanto a capa voa.
        let mut grade = div()
            .absolute()
            .size_full()
            .opacity(1.0 - 0.92 * suave(0.0, 0.55, pv))
            .child(
                div()
                    .absolute()
                    .left(px(MARGEM))
                    .top(px(40.0))
                    .text_size(px(30.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Coleção"),
            )
            .child(
                div()
                    .absolute()
                    .left(px(MARGEM))
                    .top(px(80.0))
                    .text_size(px(13.0))
                    .text_color(cor(TEXTO_FRACO, 1.0))
                    .child(format!("{} álbuns · clique numa capa", ALBUNS.len())),
            );
        for (i, al) in ALBUNS.iter().enumerate() {
            let r = self.grade(largura, i);
            if r.y > altura {
                break;
            }
            let escala = self.hover[i].pos;
            let voando = self.aberto == Some(i);
            let rr = Retangulo {
                x: r.x - r.w * (escala - 1.0) / 2.0,
                y: r.y - r.h * (escala - 1.0) / 2.0,
                w: r.w * escala,
                h: r.h * escala,
            };
            let elevar = (escala - 1.0) / 0.04;
            let mut c = capa(al, rr, 12.0, elevar * 0.4).id(("capa", i)).cursor_pointer();
            if voando {
                c = c.opacity(0.0); // o lugar fica vazio enquanto a capa está no palco
            }
            grade = grade
                .child(
                    c.on_hover(cx.listener(move |this, h: &bool, _, cx| {
                        this.hover[i].alvo = if *h { 1.04 } else { 1.0 };
                        if this.reduzido {
                            this.hover[i].saltar();
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.abrir(i);
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(r.x))
                        .top(px(r.y + r.h + 10.0))
                        .w(px(r.w))
                        .opacity(if voando { 1.0 - pv } else { 1.0 })
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(al.titulo),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(cor(TEXTO_FRACO, 1.0))
                                .truncate()
                                .child(al.artista),
                        ),
                );
        }
        raiz = raiz.child(grade);

        if let Some(i) = self.aberto {
            let al = &ALBUNS[i];
            // Fundo da capa: o GPUI ainda não tem desfoque de elemento; gradientes amplos da capa, escurecidos,
            // fazem o papel (ver README da prova).
            raiz = raiz
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .opacity(suave(0.0, 0.7, pv))
                        .bg(linear_gradient(
                            160.0,
                            linear_color_stop(cor(mistura(al.a, BG, 0.55), 1.0), 0.0),
                            linear_color_stop(cor(mistura(al.b, BG, 0.80), 1.0), 1.0),
                        ))
                        .id("fundo")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fechar();
                            cx.notify();
                        })),
                )
                .child(div().absolute().size_full().opacity(pv * 0.35).bg(linear_gradient(
                    90.0,
                    linear_color_stop(cor([0.0; 3], 0.0), 0.3),
                    linear_color_stop(cor([0.0; 3], 0.9), 1.0),
                )));

            // Painel de texto: entra deslizando quando a capa já chegou perto.
            let tp = suave(0.82, 1.0, p);
            let x = palco.x + palco.w + 64.0;
            let largura_painel = (largura - x - 64.0).clamp(200.0, 560.0);
            let progresso = self.posicao / 245.0;
            let escala_botao = self.botao.pos;
            raiz = raiz.child(
                div()
                    .absolute()
                    .left(px(x + (1.0 - tp) * 24.0))
                    .top(px(palco.y + palco.h * 0.18))
                    .w(px(largura_painel))
                    .opacity(tp)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(cor(acento, 1.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("TOCANDO AGORA"),
                    )
                    .child(
                        div()
                            .text_size(px(40.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(46.0))
                            .child(al.titulo),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .text_color(cor(TEXTO_FRACO, 1.0))
                            .child(SharedString::from(format!(
                                "{} · {} · {} faixas",
                                al.artista, al.ano, al.faixas
                            ))),
                    )
                    .child(
                        div()
                            .mt(px(36.0))
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(cor(TEXTO, 0.14))
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(progresso))
                                    .rounded_full()
                                    .bg(cor(acento, 1.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(12.0))
                            .text_color(cor(TEXTO_FRACO, 1.0))
                            .child(tempo(self.posicao))
                            .child(tempo(245.0)),
                    )
                    .child(
                        div().mt(px(20.0)).child(
                            div()
                                .id("tocar")
                                .w(px(64.0 * escala_botao))
                                .h(px(64.0 * escala_botao))
                                .ml(px(32.0 * (1.0 - escala_botao)))
                                .rounded_full()
                                .bg(cor(acento, 1.0))
                                .shadow(vec![
                                    BoxShadow::new(px(0.0), px(10.0), cor(acento, 0.35)).blur_radius(px(28.0)),
                                ])
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_color(cor(BG, 1.0))
                                .text_size(px(22.0))
                                .font_weight(FontWeight::BOLD)
                                .child(if self.tocando { "❚❚" } else { "▶" })
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.botao.alvo = 0.92;
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_up(
                                    gpui::MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.botao.alvo = 1.0;
                                        cx.notify();
                                    }),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.tocando = !this.tocando;
                                    cx.notify();
                                })),
                        ),
                    ),
            );

            // A capa voando, por cima de tudo.
            let r = self.grade(largura, i).lerp(palco, p);
            raiz = raiz.child(capa(al, r, lerp(12.0, 18.0, pv), pv));
        }

        // Medidor (canto superior direito).
        let ultimos = &self.medidas.intervalos[self.medidas.intervalos.len().saturating_sub(240)..];
        let media = ultimos.iter().sum::<f32>() / ultimos.len().max(1) as f32;
        raiz.child(
            div()
                .absolute()
                .top(px(16.0))
                .right(px(16.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .bg(cor([0.0; 3], 0.45))
                .text_size(px(11.0))
                .text_color(cor(TEXTO_FRACO, 1.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(format!(
                    "{:.0} qps · p99 {:.1} ms",
                    if media > 0.0 { 1000.0 / media } else { 0.0 },
                    percentil(ultimos, 0.99)
                ))
                .child(format!(
                    "voo: {} quadros, {} > 8,3 ms",
                    self.medidas.voo.len(),
                    self.medidas.voo.iter().filter(|&&x| x > 8.34).count()
                ))
                .child(if self.reduzido {
                    "movimento reduzido (R)"
                } else {
                    "movimento normal (R)"
                }),
        )
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().any(|a| a == "--demo");
    let congelar = args
        .iter()
        .position(|a| a == "--estado")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<f32>().ok());
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1440.0), px(900.0)), cx);
        let janela = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Audiophile, prova 1: tocando agora".into()),
                        ..Default::default()
                    }),
                    focus: true,
                    ..Default::default()
                },
                move |window, cx| {
                    let modo = if demo {
                        Modo::Demo {
                            inicio: Instant::now(),
                            passo: 0,
                        }
                    } else if congelar.is_some() {
                        Modo::Congelado
                    } else {
                        Modo::Interativo
                    };
                    let view = cx.new(|cx| Prova::new(cx, modo, congelar));
                    let foco = view.read(cx).foco.clone();
                    window.focus(&foco, cx);
                    view
                },
            )
            .expect("abrir a janela");
        let _ = janela;
        cx.activate(true);
    });
}
