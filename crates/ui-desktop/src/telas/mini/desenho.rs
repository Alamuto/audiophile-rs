//! O desenho do miniplayer: a janela parada (a capa, ou a barra) e a gaveta que desliza de trás dela com os
//! controles e as opções (`crate::telas::mini` cuida das janelas e do movimento). Nada é desenhado sobre a capa.
//!
//! A principal fica minimizada, sem quadros, então aqui não se usam as molas da casca: o hover é dos
//! estilos do próprio GPUI, e o deslize anda pelos quadros da janela do mini.

use crate::render::*;
use crate::telas::mini::{ABA, FOLGA_ARRASTO, LADO_CAPA, LadoGaveta, REPOUSO};

/// Altura da área de clique da linha do tempo (o traço tem 4 px).
const ALVO_TRILHA: f32 = 20.0;

impl Casca {
    /// A janela do mini.
    pub(crate) fn mini_vista(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.quadro_acesso(window, cx);
        let v = self.v_quadro();
        mini_conferir_tamanho(window);
        self.mini_aplicar(&mut Desenho { v: &v, cx }, window);
        let (titulo, art) = self.mini_textos();
        let hash = self.atual.as_ref().and_then(|a| a.capa.clone());
        let (formato_capa, opacidade) = {
            let c = &self.motor.config().tocando;
            (c.mini_estilo == "capa", c.mini_opacidade.clamp(0.3, 1.0))
        };
        // inteiro com o mouse em cima dele ou da gaveta
        let aberta = self.mini.gaveta.as_ref().is_some_and(|g| g.aberta);
        let raiz = div()
            .id("mini_raiz")
            .size_full()
            .opacity(if aberta { 1.0 } else { opacidade })
            .hover(|s| s.opacity(1.0))
            .bg(v.sup())
            .font_family(t().tipo.familia.clone())
            .text_color(v.texto())
            .on_hover(cx.listener(|me, e: &bool, _, _| me.mini_sobre(0, *e)))
            .on_mouse_move(cx.listener(|me, _: &MouseMoveEvent, _, cx| me.mini_abrir_gaveta(cx)))
            .capture_any_mouse_down(cx.listener(|me, _: &MouseDownEvent, _, cx| me.mini_tocou(cx)))
            .child(ouvir_mouse(
                cx.entity(),
                |_| {},
                |me, ev, w, cx| me.mini_puxar(ev, w, cx),
                |me, _| {
                    me.mini.pega = None;
                    me.acesso.mini_levado = None;
                },
            ));
        if formato_capa {
            // a janela inteira é a capa, sem nada por cima, e a capa inteira é a alça
            return raiz
                .child(
                    self.mini_alca("mini_capa", cx)
                        .child(self.capa(hash.as_deref(), LADO_CAPA, 0.0, &v)),
                )
                .into_any_element();
        }
        let controles = self.mini_controles(&mut Desenho { v: &v, cx });
        let trilha = self.mini_linha_do_tempo(&mut Desenho { v: &v, cx });
        raiz.child(
            div()
                .size_full()
                .p(px(12.0))
                .overflow_hidden()
                .flex()
                .gap(px(12.0))
                .child(self.mini_alca("mini_capa", cx).flex_none().child(self.capa(
                    hash.as_deref(),
                    88.0,
                    t().raio.medium,
                    &v,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_between()
                        // as opções estão na gaveta: o nome usa a largura toda
                        .child(
                            self.mini_alca("mini_textos", cx)
                                .min_w_0()
                                .child(mini_nome(titulo, art, &v)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .children(controles)
                                .child(div().flex_1().min_w_0().ml(px(6.0)).child(trilha))
                                .child(mini_relogio(self.mini_posicao(), &v)),
                        ),
                ),
        )
        .into_any_element()
    }

    /// A janela da gaveta: no formato capa, o nome, os controles, a linha do tempo e as opções; no formato
    /// barra (que já mostra o resto), só as opções. A aba é a parte que continua atrás do mini.
    pub(crate) fn mini_gaveta_vista(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        mini_conferir_tamanho(window);
        let v = self.v_quadro();
        let lado = self.mini.gaveta.as_ref().map_or(LadoGaveta::Cima, |g| g.lado());
        let (formato_capa, sempre) = {
            let c = &self.motor.config().tocando;
            (c.mini_estilo == "capa", c.mini_sempre_musica)
        };
        let raiz = div()
            .id("mini_gaveta")
            .size_full()
            .bg(v.sup())
            .font_family(t().tipo.familia.clone())
            .text_color(v.texto())
            .map(|d| match lado {
                LadoGaveta::Cima => d.pb(px(ABA)),
                LadoGaveta::Baixo => d.pt(px(ABA)),
                LadoGaveta::Esquerda => d.pr(px(ABA)),
                LadoGaveta::Direita => d.pl(px(ABA)),
            })
            .on_hover(cx.listener(|me, e: &bool, _, _| me.mini_sobre(1, *e)))
            .on_mouse_move(cx.listener(|me, _: &MouseMoveEvent, _, cx| me.mini_abrir_gaveta(cx)))
            .capture_any_mouse_down(cx.listener(|me, _: &MouseDownEvent, _, cx| me.mini_tocou(cx)));
        let [formato, topo, trava, expandir] = self.mini_opcoes(&mut Desenho { v: &v, cx });
        if !formato_capa {
            // o nome da opção sob o mouse (uma dica flutuante taparia os botões desta janelinha), ou o álbum
            let dica = self.mini.dica.map_or_else(
                || self.atual.as_ref().map(|a| a.album.clone()).unwrap_or_default(),
                |id| self.mini_nome_opcao(id).to_owned(),
            );
            return raiz
                .flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .pl(px(16.0))
                        .pr(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(v.fraco())
                                .child(dica),
                        )
                        .child(formato)
                        .child(topo)
                        .child(trava)
                        .child(expandir),
                )
                .into_any_element();
        }
        let (titulo, mut art) = self.mini_textos();
        // com o mouse numa opção, o nome dela toma a linha do artista: nada flutua por cima dos botões
        if let Some(id) = self.mini.dica {
            art = self.mini_nome_opcao(id).into();
        }
        let dur = self.duracao();
        let pos = self.mini_posicao();
        // a fatia que fica à vista com a música sempre visível
        let musica = div()
            .flex_none()
            .h(px(REPOUSO))
            .px(px(16.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(6.0))
            .child(mini_nome(titulo, art, &v))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(mini_relogio(pos, &v))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.mini_linha_do_tempo(&mut Desenho { v: &v, cx })),
                    )
                    .when_some(dur, |d, s| d.child(mini_relogio(s, &v))),
            );
        let controles = self.mini_controles(&mut Desenho { v: &v, cx });
        let linha = || div().flex_1().px(px(10.0)).flex().items_center().justify_between();
        let botoes = if alvo(0.0) > 0.0 {
            // sete botões de 44 px não cabem lado a lado
            div()
                .flex_1()
                .flex()
                .flex_col()
                .child(linha().justify_center().gap(px(16.0)).children(controles))
                .child(linha().child(formato).child(topo).child(trava).child(expandir))
        } else {
            linha()
                .child(formato)
                .child(topo)
                .children(controles)
                .child(trava)
                .child(expandir)
        };
        // em repouso para baixo só a ponta de baixo aparece: é lá que o nome fica
        let nome_na_ponta = lado == LadoGaveta::Baixo && sempre;
        raiz.flex()
            .flex_col()
            .map(|d| {
                if nome_na_ponta {
                    d.child(botoes).child(musica)
                } else {
                    d.child(musica).child(botoes)
                }
            })
            .into_any_element()
    }

    /// O que as opções mudam nas janelas: a moldura, o "por cima" e o formato.
    fn mini_aplicar(&mut self, ds: &mut Desenho, window: &mut Window) {
        let v = ds.v;
        let (no_topo, formato_capa) = {
            let c = &self.motor.config().tocando;
            (c.mini_no_topo, c.mini_estilo == "capa")
        };
        if self.mini.topo != Some(no_topo) {
            let [mini, gaveta] = self.mini_hwnds();
            // a gaveta primeiro: o mini fica por cima dela
            for h in [gaveta, mini] {
                // cantos redondos do Windows 11 e uma borda fina do tema (as janelas são opacas)
                crate::sistema::moldura_mini(h, v.p.outline);
                crate::sistema::por_cima(h, no_topo);
            }
            self.mini_por_gaveta();
            // sem janelas ainda (o primeiro desenho é durante a abertura), aplica no próximo
            self.mini.topo = (mini != 0 || !cfg!(windows)).then_some(no_topo);
        }
        let formato = (formato_capa, alvo(0.0) > 0.0);
        match self.mini.formato {
            // no toque a gaveta tem outro tamanho; com o dedo na tela a janela não se refaz
            Some(f) if f != formato && !window.dedo_na_tela() => crate::telas::mini::reabrir(self, window, ds.cx),
            Some(_) => {}
            None => self.mini.formato = Some(formato),
        }
    }

    fn mini_textos(&self) -> (String, String) {
        self.atual
            .as_ref()
            .map(|a| (a.titulo.clone(), artistas(&a.artistas)))
            .unwrap_or_else(|| (tr!("Nada tocando").into(), tr!("Audiophile").into()))
    }

    /// A posição a mostrar: a do arrasto, enquanto a linha do tempo é puxada.
    fn mini_posicao(&self) -> f64 {
        match (self.mini.arrasto, self.duracao()) {
            (Some(f), Some(d)) => f64::from(f) * d,
            _ => self.posicao_agora(),
        }
    }

    fn mini_sobre(&mut self, janela: usize, sim: bool) {
        if let Some(g) = &mut self.mini.gaveta {
            g.sobre[janela] = sim;
        }
    }

    /// Anterior, tocar e próxima.
    fn mini_controles(&self, ds: &mut Desenho) -> [AnyElement; 3] {
        let v = ds.v;
        let tocando = self.inst.estado == Estado::Tocando;
        let hover = hsla(com_alfa(v.p.text, 0.10));
        let pular = |id: &'static str, icone: &'static str, dica: &'static str| {
            div()
                .id(id)
                .flex_none()
                .size(px(alvo(34.0)))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(|s| s.opacity(0.6))
                .child(ico(icone, 16.0, v.texto()))
                .botao_a11y(dica)
        };
        let play = div()
            .id("mini_play")
            .flex_none()
            .size(px(alvo(40.0)))
            .rounded_full()
            .bg(v.ac())
            .hover(|s| s.opacity(0.9))
            .active(|s| s.opacity(0.75))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(ico(if tocando { "pause" } else { "play" }, 17.0, V::h(v.sobre_ui)))
            .botao_a11y(if tocando { tr!("Pausar") } else { tr!("Tocar") })
            .on_click(ds.cx.listener(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        [
            pular("mini_ant", "skip-back", tr!("Anterior"))
                .on_click(ds.cx.listener(|me, _, w, cx| me.executar(&Acao::Anterior, w, cx)))
                .into_any_element(),
            play.into_any_element(),
            pular("mini_prox", "skip-forward", tr!("Próxima"))
                .on_click(ds.cx.listener(|me, _, w, cx| me.executar(&Acao::Proxima, w, cx)))
                .into_any_element(),
        ]
    }

    /// O que a opção faz (ou como está), para o leitor de tela e para a linha que a nomeia sob o mouse.
    fn mini_nome_opcao(&self, id: &str) -> &'static str {
        let c = &self.motor.config().tocando;
        match id {
            "mini_formato" if c.mini_estilo == "capa" => tr!("Formato barra"),
            "mini_formato" => tr!("Formato capa"),
            "mini_topo" if c.mini_no_topo => tr!("Sempre por cima (ligado)"),
            "mini_topo" => tr!("Sempre por cima (desligado)"),
            "mini_trava" if c.mini_travado => tr!("Posição travada"),
            "mini_trava" => tr!("Travar a posição"),
            _ => tr!("Voltar à janela completa"),
        }
    }

    /// Formato, por cima, cadeado e voltar à janela completa.
    fn mini_opcoes(&self, ds: &mut Desenho) -> [AnyElement; 4] {
        let v = ds.v;
        let (no_topo, travado, formato_capa) = {
            let c = &self.motor.config().tocando;
            (c.mini_no_topo, c.mini_travado, c.mini_estilo == "capa")
        };
        let hover = hsla(com_alfa(v.p.text, 0.10));
        let pisca = self.mini.pisca_trava;
        let opcao = |id: &'static str, icone: &'static str, ligado: bool| {
            let aviso = id == "mini_trava" && pisca;
            let cor = match (aviso, ligado) {
                (true, _) => V::h(v.sobre_ui),
                (_, true) => v.ac(),
                _ => v.fraco(),
            };
            div()
                .id(id)
                .flex_none()
                .size(px(alvo(30.0)))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(ligado, |d| d.bg(hsla(com_alfa(v.acento, 0.16))))
                .when(!aviso, |d| d.hover(move |s| s.bg(hover)))
                .when(aviso, |d| d.bg(v.ac()))
                .active(|s| s.opacity(0.6))
                .child(ico(icone, 14.0, cor))
                .botao_a11y(self.mini_nome_opcao(id))
                .on_hover(ds.cx.listener(move |me, e: &bool, _, cx| {
                    if *e {
                        me.mini.dica = Some(id);
                    } else if me.mini.dica == Some(id) {
                        me.mini.dica = None;
                    }
                    cx.notify();
                }))
        };
        let icone = if formato_capa { "picture-in-picture-2" } else { "square" };
        let formato = opcao("mini_formato", icone, false).on_click(ds.cx.listener(move |me, _, _, cx| {
            let novo = if formato_capa { "barra" } else { "capa" };
            let _ = me.motor.mudar_config(|c| c.tocando.mini_estilo = novo.into());
            cx.notify();
        }));
        let topo = opcao("mini_topo", if no_topo { "pin" } else { "pin-off" }, no_topo).on_click(ds.cx.listener(
            |me, _, _, cx| {
                let _ = me
                    .motor
                    .mudar_config(|c| c.tocando.mini_no_topo = !c.tocando.mini_no_topo);
                cx.notify();
            },
        ));
        let trava = opcao("mini_trava", if travado { "lock" } else { "lock-open" }, travado).on_click(ds.cx.listener(
            |me, _, _, cx| {
                let _ = me
                    .motor
                    .mudar_config(|c| c.tocando.mini_travado = !c.tocando.mini_travado);
                cx.notify();
            },
        ));
        let expandir = opcao("mini_expandir", "maximize-2", false)
            .on_click(ds.cx.listener(|me, _, w, cx| me.executar(&Acao::AlternarMini, w, cx)));
        [
            formato.into_any_element(),
            topo.into_any_element(),
            trava.into_any_element(),
            expandir.into_any_element(),
        ]
    }

    /// A linha do tempo: clique ou arrasto em toda a altura dela. O arrasto segue valendo fora da janela.
    fn mini_linha_do_tempo(&self, ds: &mut Desenho) -> AnyElement {
        let v = ds.v;
        let dur = self.duracao();
        let frac = dur.map_or(0.0, |d| (self.mini_posicao() / d).clamp(0.0, 1.0)) as f32;
        let puxando = self.mini.arrasto.is_some();
        let cel = self.mini.trilha.clone();
        div()
            .id("mini_trilha")
            .group("mini_trilha")
            .relative()
            .w_full()
            .h(px(alvo(ALVO_TRILHA)))
            .com_papel(Role::Slider, tr!("Posição na música"))
            .aria_value(tempo(self.mini_posicao()))
            .aria_numeric_value(self.mini_posicao())
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(dur.unwrap_or(0.0))
            .focavel()
            .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Horizontal)
            .on_key_down(ds.cx.listener(|me, ev: &KeyDownEvent, w, cx| {
                if let (Some(d), Some(dur)) = (crate::acesso_ui::passo_da_tecla(ev), me.duracao()) {
                    cx.stop_propagation();
                    let s = (me.inst.posicao + f64::from(d) * 5.0).clamp(0.0, dur);
                    me.executar(&Acao::BuscarPara(s), w, cx);
                    cx.notify();
                }
            }))
            .flex()
            .items_center()
            .when(dur.is_some(), |d| d.cursor_pointer())
            .child(ouvir_mouse(
                ds.cx.entity(),
                move |b| cel.set(b),
                |me, ev, _, cx| {
                    if me.mini.arrasto.is_some() {
                        me.mini.arrasto = Some(fracao(&me.mini.trilha.get(), ev.position.x));
                        cx.notify();
                    }
                },
                |me, cx| me.mini_soltar_tempo(cx),
            ))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(4.0))
                    .rounded_full()
                    .bg(hsla(com_alfa(v.p.text, 0.16)))
                    .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac()))
                    .when(dur.is_some(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(relative(frac))
                                .top(px(-4.0))
                                .ml(px(-6.0))
                                .size(px(12.0))
                                .rounded_full()
                                .bg(v.texto())
                                .opacity(if puxando { 1.0 } else { revelar(0.0) })
                                .group_hover("mini_trilha", |s| s.opacity(1.0)),
                        )
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                ds.cx.listener(|me, ev: &MouseDownEvent, _, cx| {
                    if me.duracao().is_some() {
                        me.mini.arrasto = Some(fracao(&me.mini.trilha.get(), ev.position.x));
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }

    fn mini_soltar_tempo(&mut self, cx: &mut Context<Self>) {
        let (Some(f), Some(d)) = (self.mini.arrasto.take(), self.duracao()) else {
            return;
        };
        let s = f64::from(f) * d;
        self.player.buscar(s);
        self.inst.posicao = s;
        self.pos_ref = (s, Instant::now());
        cx.notify();
    }

    /// Uma parte do mini que arrasta a janela. Só ela: apertar um botão nunca começa um arrasto.
    fn mini_alca(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(id)
            .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Livre)
            .when(!self.motor.config().tocando.mini_travado, |d| d.cursor_grab())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|me, ev: &MouseDownEvent, _, cx| {
                    if me.motor.config().tocando.mini_travado {
                        me.mini_avisar_trava(cx);
                    } else {
                        me.mini.pega = Some(ev.position);
                    }
                }),
            )
    }

    /// Com a alça apertada, o mouse andou: entrega o arrasto ao Windows. (Começar já no aperto deixava um
    /// clique rápido preso no laço de mover.)
    fn mini_puxar(&mut self, ev: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.mini.pega else { return };
        if ev.pressed_button != Some(MouseButton::Left) {
            self.mini.pega = None;
            return;
        }
        let (dx, dy) = (f32::from(ev.position.x - p.x), f32::from(ev.position.y - p.y));
        if gpui_kit::acesso::ultima_entrada() == gpui_kit::acesso::Entrada::Toque {
            if dx.hypot(dy) >= FOLGA_ARRASTO || self.acesso.mini_levado.is_some() {
                self.mini_levar((ev.position.x.into(), ev.position.y.into()), w, cx);
            }
            return;
        }
        if dx.hypot(dy) >= FOLGA_ARRASTO {
            self.mini.pega = None;
            w.start_window_move();
            cx.notify();
        }
    }

    /// Travado, o mini fica onde está e o cadeado acende um instante (com a gaveta aberta, para ser visto).
    fn mini_avisar_trava(&mut self, cx: &mut Context<Self>) {
        self.mini_abrir_gaveta(cx);
        self.mini.pisca_trava = true;
        cx.notify();
        cx.spawn(async move |me, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(900))
                .await;
            let _ = me.update(cx, |me, cx| {
                me.mini.pisca_trava = false;
                cx.notify();
            });
        })
        .detach();
    }
}

/// O movimento e a soltura do mouse na janela inteira, e fora dela com o botão apertado: num puxão rápido o
/// primeiro movimento já cai fora, e os ouvintes de um elemento só valem em cima dele.
fn ouvir_mouse(
    casca: gpui_kit::Entity<Casca>,
    medir: impl FnOnce(gpui_kit::Bounds<gpui_kit::Pixels>) + 'static,
    mexer: impl Fn(&mut Casca, &MouseMoveEvent, &mut Window, &mut Context<Casca>) + 'static,
    soltar: impl Fn(&mut Casca, &mut Context<Casca>) + 'static,
) -> impl IntoElement {
    canvas(
        move |b, _, _| medir(b),
        move |_, _, w, _| {
            let outra = casca.clone();
            w.on_mouse_event(move |ev: &MouseMoveEvent, fase, w, cx| {
                if fase == gpui_kit::DispatchPhase::Bubble {
                    casca.update(cx, |me, cx| mexer(me, ev, w, cx));
                }
            });
            w.on_mouse_event(move |_: &gpui_kit::MouseUpEvent, fase, _, cx| {
                if fase == gpui_kit::DispatchPhase::Bubble {
                    outra.update(cx, |me, cx| soltar(me, cx));
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// O GPUI pode perder o aviso de tamanho de uma janela que nasce escondida (as mensagens chegam umas dentro
/// das outras) e seguir desenhando na medida antiga: com as duas diferentes, manda reler.
fn mini_conferir_tamanho(window: &Window) {
    let (a, b) = (window.viewport_size(), window.bounds().size);
    if f32::from(a.width - b.width).abs() > 0.5 || f32::from(a.height - b.height).abs() > 0.5 {
        window.on_next_frame(|w, cx| w.bounds_changed(cx));
    }
}

fn mini_relogio(s: f64, v: &V) -> Div {
    tipo(div(), t().tipo.caption)
        .flex_none()
        .font_features(tnum())
        .text_color(v.fraco())
        .child(tempo(s))
}

/// O nome da faixa e o artista, uma linha cada, cortados com reticências.
fn mini_nome(titulo: String, art: String, v: &V) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(
            tipo(div(), t().tipo.callout)
                .font_weight(peso(600.0))
                .truncate()
                .child(titulo),
        )
        .child(
            tipo(div(), t().tipo.caption)
                .text_color(v.fraco())
                .truncate()
                .child(art),
        )
}
