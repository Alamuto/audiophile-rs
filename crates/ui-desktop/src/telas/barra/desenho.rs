//! O desenho da barra de reprodução, das ilhas dela (progresso) e da letra flutuante.

use crate::registro_ui::Ouvir as _;
use crate::render::*;
use crate::telas::barra::visual;

/// R7.13: as peças com nome na ordem do layout; as que não estão na lista ficam de fora.
pub(crate) fn ordenar_pecas(ordem: &[&'static str], mut pecas: Vec<(&str, AnyElement)>) -> Vec<AnyElement> {
    let mut out = Vec::with_capacity(ordem.len());
    for nome in ordem {
        if let Some(i) = pecas.iter().position(|(n, _)| n == nome) {
            out.push(pecas.swap_remove(i).1);
        }
    }
    out
}

/// Retorno R9, item 21: a largura das laterais da barra (controles e ações), crescendo com a janela.
pub(crate) fn lado_barra(largura: f32) -> f32 {
    if largura < 980.0 {
        260.0
    } else {
        (largura * 0.24).clamp(320.0, 560.0)
    }
}

impl Casca {
    /// As ilhas (visualizador e progresso) são pintadas por cima de tudo; o que cobre a janela inteira
    /// (a capa cheia, um diálogo) as esconde, senão a barra de baixo vaza através dele.
    pub(crate) fn ilhas_cobertas(&self) -> bool {
        self.tocando.capa_cheia || self.dialogos.dialogo.is_some() || self.guia.boas_vindas.is_some()
    }

    /// R8.9: diz à ilha do progresso o que pintar; se mudou, acorda a ilha.
    pub(crate) fn publicar_prog(
        &mut self,
        ativo: bool,
        frac: f32,
        texto: String,
        onda: crate::ilhas::OndaProg,
        ds: &mut Desenho,
    ) {
        let v = ds.v;
        let ativo = ativo && !self.ilhas_cobertas();
        let novo = {
            let e = self.barra.prog_estado.borrow();
            crate::ilhas::EstadoProg {
                ativo,
                trilha: e.trilha,
                rotulo: e.rotulo,
                frac,
                texto,
                onda,
                feito: v.ac(),
                botao: hsla(v.p.text),
                texto_cor: v.tenue(),
                escuro: self.escuro(),
            }
        };
        if self.barra.prog_estado.borrow().igual(&novo) {
            return;
        }
        *self.barra.prog_estado.borrow_mut() = novo;
        if let Some(p) = self.barra.prog.clone() {
            ds.cx.defer(move |cx| {
                let _ = p.update(cx, |_, cx| cx.notify());
            });
        }
    }

    pub(crate) fn barra(&mut self, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        use crate::telas::barra::AcaoBarra;
        let tocando = self.inst.estado == Estado::Tocando;
        let dur = self.duracao();
        let pos = self
            .barra
            .arrastando_busca
            .map_or(self.inst.posicao, |f| f as f64 * dur.unwrap_or(0.0));
        let frac = dur.map_or(0.0, |d| (pos / d).clamp(0.0, 1.0)) as f32;
        self.tique_da_barra(tocando, ds.cx);
        let (onda_ligada, grossas) = {
            let i = &self.motor.config().interface;
            (i.barra_onda, i.barras_grossas)
        };
        // larguras: abaixo de 1180 px o selo e a rádio/letra vão para o "Mais"; abaixo de 980, o volume vira só o botão
        let estreita = largura < 1180.0;
        let apertada = largura < 980.0;

        // ---------------------------------------------------------------- centro: capa e faixa
        let tt = self.v("titulo", 1.0);
        let atual = self.atual.clone();
        let (titulo, art, album) = atual
            .as_ref()
            .map(|a| (a.titulo.clone(), artistas(&a.artistas), a.album.clone()))
            .unwrap_or_else(|| {
                (
                    tr!("Nada tocando").into(),
                    tr!("Ctrl K para buscar").into(),
                    String::new(),
                )
            });
        let id_atual = atual.as_ref().map(|a| a.id);
        let primeiro_artista = atual
            .as_ref()
            .and_then(|a| core_library::delimitado::de_delimitado(&a.artistas).into_iter().next());
        let link = |id: &'static str, texto: String, h: Hsla, acao: Option<Acao>, cx: &mut Context<Self>| {
            use crate::telas::esteira::AlvoEsteira;
            let alvo = match &acao {
                Some(Acao::AbrirArtistaDoNome(n)) => Some(AlvoEsteira::Artista(n.clone())),
                Some(Acao::AbrirAlbumDaFaixa(id)) => Some(AlvoEsteira::AlbumDaFaixa(*id)),
                _ => id_atual.map(AlvoEsteira::Faixa),
            };
            let tem = acao.is_some();
            Self::com_esteira(
                div()
                    .id(id)
                    .min_w_0()
                    .truncate()
                    .text_color(h)
                    .when(tem, |d| d.cursor_pointer().hover(|s| s.underline()))
                    // são três links em duas linhas de texto; com o dedo, "Tocando agora" leva ao artista e ao álbum
                    .alvo_livre("links da faixa que toca; a tela Tocando tem os mesmos, maiores")
                    .child(texto),
                alvo,
                cx,
            )
            .when_some(acao, |d, a| {
                d.on_click(cx.ouvir(move |me, _, w, cx| me.executar(&a, w, cx)))
            })
        };
        let linha2 = div()
            .flex()
            .min_w_0()
            .gap(px(4.0))
            .child(
                link(
                    "barra_artista",
                    art,
                    v.fraco(),
                    primeiro_artista.map(Acao::AbrirArtistaDoNome),
                    ds.cx,
                )
                .flex_shrink_0()
                .max_w(relative(0.6)),
            )
            .when(!album.is_empty(), |d| {
                d.child(div().flex_none().text_color(v.tenue()).child("·")).child(
                    link(
                        "barra_album",
                        album,
                        v.fraco(),
                        id_atual.map(Acao::AbrirAlbumDaFaixa),
                        ds.cx,
                    )
                    .flex_1(),
                )
            });
        let mut textos = div().relative().flex_1().min_w_0().h(px(40.0)).child(
            div()
                .absolute()
                .top(px(4.0 * (1.0 - tt)))
                .w_full()
                .opacity(tt)
                .flex()
                .flex_col()
                .child(
                    tipo(div(), t().tipo.body)
                        .font_weight(peso(600.0))
                        .flex()
                        .min_w_0()
                        .child(link(
                            "barra_titulo",
                            titulo,
                            v.texto(),
                            id_atual.map(|_| Acao::Ir(Tela::Tocando)),
                            ds.cx,
                        )),
                )
                .child(tipo(div(), t().tipo.callout).child(linha2)),
        );
        if let Some((ta, aa)) = self.titulo_anterior.clone()
            && tt < 1.0
        {
            textos = textos.child(
                div()
                    .absolute()
                    .top(px(-4.0 * tt))
                    .w_full()
                    .opacity(1.0 - tt)
                    .flex()
                    .flex_col()
                    .child(tipo(div(), t().tipo.body).font_weight(peso(600.0)).truncate().child(ta))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .truncate()
                            .child(artistas(&aa)),
                    ),
            );
        }
        let capa_hash = atual.as_ref().and_then(|a| a.capa.clone());
        let centro = div().flex_1().min_w_0().flex().items_center().justify_center().child(
            div()
                .w_full()
                .max_w(px((largura * 0.34).clamp(460.0, 760.0)))
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(Self::com_esteira(
                    div()
                        .id("barra_capa")
                        .relative()
                        .flex_none()
                        .opacity(if self.tocando.voo.is_some() { 0.0 } else { 1.0 })
                        .child({
                            let c = self.tocando.caixa_capa_barra.clone();
                            canvas(move |b, _, _| c.set(b), |_, _, _, _| {}).absolute().size_full()
                        })
                        .rounded(px(t().raio.small))
                        .shadow(sombra(2, self.escuro()))
                        .cursor_pointer()
                        .child(self.capa(capa_hash.as_deref(), 52.0, t().raio.small, v))
                        .tooltip(|w, cx| Tooltip::new(tr!("Abrir Tocando agora")).build(w, cx))
                        .botao_a11y(tr!("Abrir Tocando agora"))
                        .on_click(ds.cx.ouvir(|me, _, _, cx| {
                            me.ir(Tela::Tocando);
                            cx.notify();
                        })),
                    id_atual.map(crate::telas::esteira::AlvoEsteira::Faixa),
                    ds.cx,
                ))
                .child(textos)
                .when_some(self.visualizador(ds), |d, e| d.child(e)),
        );

        // ---------------------------------------------------------------- esquerda: controles e onda
        let pr = self.v("p_play", 1.0);
        let hp = self.v("h_play", 0.0);
        let lado = 38.0 * pr;
        let play = div()
            .id("play")
            .size(px(40.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(lado))
                    .rounded_full()
                    .bg(hsla(cor::misturar(v.acento, v.sobre_ui, 0.08 * hp)))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(4.0 + 3.0 * hp), v.ac_a(0.30 + 0.15 * hp))
                            .blur_radius(px(14.0 + 6.0 * hp)),
                    ])
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(if tocando { "pause" } else { "play" }, 17.0 * pr, V::h(v.sobre_ui))),
            )
            .cursor_pointer()
            .tooltip(move |w, cx| {
                Tooltip::new(if tocando {
                    tr!("Pausar (Espaço)")
                } else {
                    tr!("Tocar (Espaço)")
                })
                .build(w, cx)
            })
            .botao_a11y(if tocando {
                tr!("Pausar (Espaço)")
            } else {
                tr!("Tocar (Espaço)")
            })
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_play", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                ds.cx.ouvir(|me, _, _, cx| {
                    me.alvo("p_play", "snappy", 0.9);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                ds.cx.ouvir(|me, _, _, cx| {
                    me.alvo("p_play", "snappy", 1.0);
                    cx.notify();
                }),
            )
            .on_click(ds.cx.ouvir(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        let repetir_icone = if self.inst.repetir == Repetir::Uma {
            "repeat-1"
        } else {
            "repeat"
        };
        let aleatorio = self.inst.aleatorio;
        let repetir_ativo = self.inst.repetir != Repetir::Desligado;
        let b_alea = self.botao_icone(
            "alea",
            Icone("shuffle", 16.0),
            aleatorio,
            tr!("Aleatório (Ctrl S)"),
            ds,
            Acao::AlternarAleatorio,
        );
        let b_ant = self.botao_icone(
            "ant",
            Icone("skip-back", 18.0),
            false,
            tr!("Anterior (Ctrl ←)"),
            ds,
            Acao::Anterior,
        );
        let b_prox = self.botao_icone(
            "prox",
            Icone("skip-forward", 18.0),
            false,
            tr!("Próxima (Ctrl →)"),
            ds,
            Acao::Proxima,
        );
        let b_rep = self.botao_icone(
            "rep",
            Icone(repetir_icone, 16.0),
            repetir_ativo,
            tr!("Repetir (Ctrl R)"),
            ds,
            Acao::CiclarRepetir,
        );
        let b_parar = self
            .motor
            .config()
            .interface
            .botao_parar
            .then(|| self.botao_icone("parar", Icone("square", 15.0), false, tr!("Parar"), ds, Acao::Parar));
        // R7.13: a ordem e a presença dos controles vêm do layout
        let lay = crate::layout::atual();
        let mut pecas_ctl: Vec<(&str, AnyElement)> = vec![
            ("aleatorio", b_alea.into_any_element()),
            ("anterior", b_ant.into_any_element()),
            ("tocar", play.into_any_element()),
            ("proxima", b_prox.into_any_element()),
            ("repetir", b_rep.into_any_element()),
        ];
        if let Some(b) = b_parar {
            pecas_ctl.push(("parar", b.into_any_element()));
        }
        let controles = div()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .children(ordenar_pecas(&lay.controles, pecas_ctl));

        // linha do tempo: a forma de onda da faixa quando a análise já chegou; senão, a linha (ou a senoide)
        let hb = self.v("h_busca", 0.0).max(if self.barra.arrastando_busca.is_some() {
            1.0
        } else {
            0.0
        });
        let picos = self.onda_atual();
        let cresce = self.v("onda_real", 0.0);
        let com_picos = picos.is_some();
        let alt_busca = alvo(if com_picos { 20.0 } else { 18.0 });
        let base = if grossas { 7.0 } else { 4.0 };
        let grossura = base + 2.0 * hb;
        let amp_alvo = if onda_ligada && !com_picos && tocando && self.barra.arrastando_busca.is_none() {
            1.0
        } else {
            0.0
        };
        self.alvo("onda", "gentle", amp_alvo);
        let amp = self.v("onda", amp_alvo) * if grossas { 3.2 } else { 2.6 };
        let com_onda = !com_picos && onda_ligada && amp > 0.05;
        // R8.9: sem a senoide, a parte tocada, o botão e o relógio são da ilha `Progresso`
        let ilha = !com_onda && self.barra.prog.is_some();
        self.publicar_prog(
            ilha,
            frac,
            tempo(pos),
            crate::ilhas::OndaProg {
                picos: picos.clone(),
                cresce,
                hb,
                grossura,
            },
            ds,
        );
        let frac_casca = if ilha { 0.0 } else { frac };
        let hb_casca = if ilha { 0.0 } else { hb };
        let fase = if self.aparencia.reduzido {
            0.0
        } else {
            visual::fase_onda()
        };
        let cor_onda = v.ac();
        let resto = hsla(com_alfa(v.p.text, 0.20 + 0.08 * hb));
        let cel = self.barra.busca_bounds.clone();
        let (prog_c, prog_e) = (self.barra.prog_estado.clone(), self.barra.prog.clone());
        let meio_y = alt_busca / 2.0;
        let busca = div()
            .id("busca")
            .relative()
            .flex_1()
            .h(px(alt_busca))
            // sem música não há para onde ir
            .when(dur.is_some(), |d| d.cursor_pointer())
            .com_papel(Role::Slider, tr!("Posição na música"))
            .aria_value(tempo(pos))
            .aria_numeric_value(pos)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(dur.unwrap_or(0.0))
            .focavel()
            .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Horizontal)
            .on_key_down(ds.cx.ouvir(|me, ev: &KeyDownEvent, w, cx| {
                if let (Some(d), Some(dur)) = (crate::acesso_ui::passo_da_tecla(ev), me.duracao()) {
                    cx.stop_propagation();
                    let s = (me.inst.posicao + f64::from(d) * 5.0).clamp(0.0, dur);
                    me.executar(&Acao::BuscarPara(s), w, cx);
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |b, _, cx| {
                        cel.set(b);
                        let mut e = prog_c.borrow_mut();
                        if e.trilha != Some(b) {
                            e.trilha = Some(b);
                            if let Some(p) = prog_e.clone() {
                                cx.defer(move |cx| {
                                    let _ = p.update(cx, |_, cx| cx.notify());
                                });
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .when_some(picos, |d, o| {
                d.child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, w, _| {
                            let n = ((f32::from(b.size.width) / 4.0) as usize).clamp(24, 200);
                            let p = o.em(n);
                            visual::pintar_picos(b, &p, frac_casca, cresce, cor_onda, resto, w);
                        },
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .when(!com_picos, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(meio_y - grossura / 2.0))
                        .h(px(grossura))
                        .rounded_full()
                        .bg(hsla(com_alfa(v.p.text, 0.12)))
                        .when(!com_onda && !ilha, |d| {
                            d.child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac()))
                        }),
                )
            })
            .when(com_onda, |d| {
                d.child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, w, _| visual::pintar_onda(b, frac, grossura, amp, fase, cor_onda, w),
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .when(hb_casca > 0.01, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(relative(frac_casca))
                        .top(px(meio_y - if com_picos { 9.0 * hb } else { 6.0 * hb }))
                        .ml(px(if com_picos { -1.5 * hb } else { -6.0 * hb }))
                        .w(px(if com_picos { 3.0 * hb } else { 12.0 * hb }))
                        .h(px(if com_picos { 18.0 * hb } else { 12.0 * hb }))
                        .rounded_full()
                        .bg(hsla(v.p.text))
                        .shadow(sombra(2, true)),
                )
            })
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_busca", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                ds.cx.ouvir(|me, ev: &MouseDownEvent, _, cx| {
                    if me.duracao().is_some() {
                        me.barra.arrastando_busca = Some(fracao(&me.barra.busca_bounds.get(), ev.position.x));
                        cx.notify();
                    }
                }),
            );
        // a barra pega a cor da capa enquanto toca e volta ao cinza na pausa
        self.alvo("barra_cor", "gentle", if tocando { 1.0 } else { 0.0 });
        let k = self.v("barra_cor", 0.0);
        let fundo = cor::misturar(v.p.surface, v.acento, (if self.escuro() { 0.16 } else { 0.10 }) * k);
        // o texto apagado é feito para o fundo sem tinta: na barra tingida ele sumia
        let apagado = cor::legivel(v.p.text_faint, fundo, 4.6);
        // retorno R9, item 21: a largura dos tempos segue a duração ("1:02:34" não cabe em 40 px)
        let w_tempo = if dur.is_some_and(|d| d >= 3600.0) { 56.0 } else { 40.0 };
        let tempo_txt = |s: String| {
            tipo(div(), t().tipo.caption)
                .w(px(w_tempo))
                .flex_none()
                .text_color(hsla(apagado))
                .font_features(tnum())
                .child(s)
        };
        let esquerda = div()
            .w(px(lado_barra(largura)))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.0))
            .child(controles)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(if ilha {
                        // o relógio é pintado pela ilha; aqui fica a caixa (e onde ela está)
                        let c = self.barra.prog_estado.clone();
                        let prog = self.barra.prog.clone();
                        tempo_txt(String::new()).relative().h(px(t().tipo.caption.linha)).child(
                            canvas(
                                move |b, _, cx| {
                                    let mut e = c.borrow_mut();
                                    if e.rotulo != Some(b) {
                                        e.rotulo = Some(b);
                                        if let Some(p) = prog.clone() {
                                            cx.defer(move |cx| {
                                                let _ = p.update(cx, |_, cx| cx.notify());
                                            });
                                        }
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                    } else {
                        tempo_txt(tempo(pos))
                    })
                    .child(busca)
                    .child(
                        tempo_txt(dur.map(tempo).unwrap_or_else(|| "–:––".into()))
                            .flex()
                            .justify_end(),
                    ),
            );

        // ---------------------------------------------------------------- direita: ações
        let selo = (!estreita).then(|| self.inst.saida.clone()).flatten().map(|s| {
            let f = s.formato;
            let khz = format!("{:.1}", f.taxa as f64 / 1000.0);
            let khz = khz.strip_suffix(".0").unwrap_or(&khz).replace('.', i18n::virgula());
            let bits = match f.amostra {
                TipoAmostra::Int { bits, .. } => format!("{bits}/"),
                TipoAmostra::F32 => String::new(),
            };
            let (cor_s, texto, icone_s, nome) = if s.bitperfect {
                (t().tom_ok, format!("{bits}{khz}"), "shield-check", tr!("Bit-perfect"))
            } else if f.exclusivo {
                (v.p.text_muted, format!("{bits}{khz}"), "speaker", tr!("Exclusivo"))
            } else {
                (v.p.text_faint, format!("{khz} kHz"), "speaker", tr!("Compartilhado"))
            };
            let cor_s = cor::legivel(cor_s, cor::misturar(fundo, cor_s, 0.12), 4.6);
            let dica: SharedString = format!(
                "{nome}: {}",
                s.caminho.iter().map(|e| e.rotulo()).collect::<Vec<_>>().join("  →  ")
            )
            .into();
            tipo(div(), t().tipo.caption)
                .id("selo")
                .h(px(24.0))
                .px(px(8.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.0))
                .rounded_full()
                .bg(hsla(com_alfa(cor_s, 0.12)))
                .text_color(hsla(cor_s))
                .font_weight(peso(600.0))
                .font_features(tnum())
                .cursor_pointer()
                .child(ico(icone_s, 12.0, hsla(cor_s)))
                .child(texto)
                .botao_a11y(dica.clone())
                .tooltip(move |w, cx| Tooltip::new(dica.clone()).build(w, cx))
                .on_click(ds.cx.ouvir(|me, _, _, cx| {
                    me.ir(Tela::Tocando);
                    cx.notify();
                }))
        });
        let amei = atual.as_ref().map(|a| a.caminho.clone()).map(|c| {
            let (_, amada) = self.avaliacao_de(&c);
            self.coracao_el("barra_amei", vec![c], amada, 16.0, ds)
        });
        let b_playlist = self.botao_icone(
            "barra_playlist",
            Icone("list-plus", 16.0),
            false,
            tr!("Adicionar à playlist"),
            ds,
            Acao::Barra(AcaoBarra::Playlist),
        );
        let radio = self.barra.radio.as_ref().map(|r| r.nome.clone());
        let b_radio = (!estreita).then(|| {
            self.botao_icone(
                "barra_radio",
                Icone("radio-tower", 16.0),
                radio.is_some(),
                if radio.is_some() {
                    tr!("Rádio ligada: clique para desligar")
                } else {
                    tr!("Começar rádio desta faixa")
                },
                ds,
                Acao::Barra(AcaoBarra::Radio),
            )
        });
        let b_letra = (!estreita).then(|| {
            self.botao_icone(
                "barra_letra",
                Icone("mic-vocal", 16.0),
                self.barra.letra_flutuante,
                tr!("Letra (Ctrl L)"),
                ds,
                Acao::Barra(AcaoBarra::Letra),
            )
        });
        let no_tocando = self.tela == Tela::Tocando;
        let painel = self.tocando.painel;
        let b_fila = self.botao_icone(
            "barra_fila",
            Icone("list-music", 16.0),
            no_tocando && painel == crate::telas::tocando::Painel::Fila,
            tr!("Fila (Ctrl Q)"),
            ds,
            Acao::Painel(crate::telas::tocando::Painel::Fila),
        );
        let b_disp = self.botao_icone(
            "barra_disp",
            Icone("monitor-speaker", 16.0),
            self.tela == Tela::Aparelhos,
            tr!("Dispositivos"),
            ds,
            Acao::Ir(Tela::Aparelhos),
        );
        let vol = if self.inst.mudo { 0.0 } else { self.inst.volume };
        let icone_vol = if vol == 0.0 {
            "volume-x"
        } else if vol < 0.5 {
            "volume-1"
        } else {
            "volume-2"
        };
        let hv = self
            .v("h_vol", 0.0)
            .max(if self.barra.arrastando_volume { 1.0 } else { 0.0 });
        let celv = self.barra.volume_bounds.clone();
        let base_vol = if grossas { 7.0 } else { 4.0 };
        let alt_vol = alvo(18.0);
        let b_mudo = self.botao_icone(
            "mudo",
            Icone(icone_vol, 16.0),
            false,
            tr!("Sem som"),
            ds,
            Acao::AlternarMudo,
        );
        let volume = (!apertada).then(|| {
            div()
                .id("volume")
                .relative()
                .w(px(if alvo(0.0) > 0.0 { 120.0 } else { 88.0 }))
                .h(px(alt_vol))
                .cursor_pointer()
                .com_papel(Role::Slider, tr!("Volume"))
                .aria_value(format!("{:.0}%", vol * 100.0))
                .aria_numeric_value(f64::from(vol * 100.0))
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .focavel()
                .on_key_down(ds.cx.ouvir(|me, ev: &KeyDownEvent, _, cx| {
                    if let Some(d) = crate::acesso_ui::passo_da_tecla(ev) {
                        cx.stop_propagation();
                        me.definir_volume(me.inst.volume + d * 0.05);
                        cx.notify();
                    }
                }))
                .child(
                    canvas(move |b, _, _| celv.set(b), |_, _, _, _| {})
                        .absolute()
                        .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(alt_vol / 2.0 - (base_vol / 2.0 + hv)))
                        .h(px(base_vol + 2.0 * hv))
                        .rounded_full()
                        .bg(hsla(com_alfa(v.p.text, 0.12)))
                        .child(div().h_full().w(relative(vol)).rounded_full().bg(hsla(cor::misturar(
                            v.p.text_muted,
                            v.acento,
                            hv,
                        )))),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(vol))
                        .top(px(alt_vol / 2.0 - 6.0 * hv))
                        .ml(px(-6.0 * hv))
                        .size(px(12.0 * hv))
                        .rounded_full()
                        .bg(hsla(v.p.text)),
                )
                .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                    me.alvo("h_vol", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    ds.cx.ouvir(|me, ev: &MouseDownEvent, _, cx| {
                        me.barra.arrastando_volume = true;
                        let f = fracao(&me.barra.volume_bounds.get(), ev.position.x);
                        me.definir_volume(f);
                        cx.notify();
                    }),
                )
                .arrasta_com_o_dedo(gpui_kit::acesso::ArrastoDoDedo::Horizontal)
                .on_scroll(ds.cx.ouvir(|me, ev: &gpui_kit::ScrollEvent, w, cx| {
                    // passar o dedo por cima rolando a tela não é girar a roda
                    if w.last_input_was_touch() {
                        return;
                    }
                    let d = f32::from(ev.delta.pixel_delta(px(20.0)).y);
                    let v = me.inst.volume + d.signum() * 0.05;
                    me.definir_volume(v);
                    cx.notify();
                }))
        });
        let b_mais = self.botao_icone(
            "barra_mais",
            Icone("ellipsis", 16.0),
            false,
            tr!("Mais"),
            ds,
            Acao::Barra(AcaoBarra::Mais),
        );
        let b_expandir = self.botao_icone(
            "barra_expandir",
            Icone(if no_tocando { "minimize-2" } else { "maximize-2" }, 15.0),
            no_tocando,
            if no_tocando {
                tr!("Voltar")
            } else {
                tr!("Tocando agora")
            },
            ds,
            if no_tocando {
                Acao::Voltar
            } else {
                Acao::Ir(Tela::Tocando)
            },
        );
        let mut pecas_acao: Vec<(&str, AnyElement)> = Vec::new();
        if let Some(s) = selo {
            pecas_acao.push(("selo", s.into_any_element()));
        }
        if let Some(c) = amei {
            pecas_acao.push(("amei", div().ml(px(6.0)).child(c).into_any_element()));
        }
        pecas_acao.push(("playlist", b_playlist.into_any_element()));
        if let Some(b) = b_radio {
            pecas_acao.push(("radio", b.into_any_element()));
        }
        if let Some(b) = b_letra {
            pecas_acao.push(("letra", b.into_any_element()));
        }
        pecas_acao.push(("fila", b_fila.into_any_element()));
        pecas_acao.push(("dispositivos", b_disp.into_any_element()));
        // o volume é o botão de mudo e a barrinha juntos
        pecas_acao.push((
            "volume",
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(b_mudo)
                .children(volume)
                .into_any_element(),
        ));
        pecas_acao.push(("mais", b_mais.into_any_element()));
        pecas_acao.push(("expandir", b_expandir.into_any_element()));
        // as duas laterais com a mesma largura: o centro fica no meio da janela de verdade
        let direita = div()
            .flex_none()
            .min_w(px(lado_barra(largura)))
            .flex()
            .items_center()
            .flex_wrap()
            .justify_end()
            .gap(px(4.0))
            .children(ordenar_pecas(&lay.acoes, pecas_acao));

        div()
            .relative()
            .h(px(altura_barra()))
            .flex_none()
            .w_full()
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(20.0))
            .bg(hsla(fundo))
            .map(|d| {
                if lay.barra_em_cima {
                    d.border_b_1()
                } else {
                    d.border_t_1()
                }
            })
            .border_color(hsla(com_alfa(cor::misturar(v.p.outline, v.acento, 0.4 * k), 0.7)))
            .children(ordenar_pecas(
                &lay.zonas,
                vec![
                    ("controles", esquerda.into_any_element()),
                    ("faixa", centro.into_any_element()),
                    ("acoes", direita.into_any_element()),
                ],
            ))
    }

    /// A letra flutuante (R7.3): um cartão sobre a barra, à direita, com a linha que toca e as vizinhas.
    pub(crate) fn cartao_letra(&mut self, ds: &mut Desenho) -> Option<Stateful<Div>> {
        let v = ds.v;
        self.alvo(
            "letra_flut",
            "snappy",
            if self.barra.letra_flutuante { 1.0 } else { 0.0 },
        );
        let a = self.v("letra_flut", 0.0);
        if a < 0.01 {
            return None;
        }
        let ms = (self.posicao_agora() * 1000.0) as u64;
        let (antes, agora, depois): (String, String, String) =
            match self.letra.atual.as_ref().and_then(|(_, l)| l.clone()) {
                Some(l) => match &l.0 {
                    core_meta::letras::Letra::Sincronizada(linhas) => {
                        let i = core_meta::letras::linha_em(linhas, ms);
                        let txt = |j: Option<usize>| {
                            j.and_then(|j| linhas.get(j))
                                .map(|x| {
                                    if x.texto.trim().is_empty() {
                                        "♪".to_owned()
                                    } else {
                                        x.texto.clone()
                                    }
                                })
                                .unwrap_or_default()
                        };
                        match i {
                            Some(i) => (txt(i.checked_sub(1)), txt(Some(i)), txt(Some(i + 1))),
                            None => (String::new(), "♪".into(), txt(Some(0))),
                        }
                    }
                    core_meta::letras::Letra::Simples(linhas) => {
                        let mut it = linhas.iter().filter(|s| !s.trim().is_empty());
                        let um = it.next().cloned().unwrap_or_default();
                        let dois = it.next().cloned().unwrap_or_default();
                        (tr!("Letra sem tempos").into(), um, dois)
                    }
                },
                None => (String::new(), tr!("Sem letra para esta faixa").into(), String::new()),
            };
        let linha = |s: String, forte: bool| {
            tipo(div(), if forte { t().tipo.headline } else { t().tipo.callout })
                .when(forte, |d| d.font_weight(peso(700.0)))
                .text_color(if forte { v.texto() } else { v.fraco() })
                .line_clamp(2)
                .text_ellipsis()
                .child(if s.is_empty() { " ".to_owned() } else { s })
        };
        Some(
            div()
                .id("letra_flutuante")
                .absolute()
                .occlude()
                .right(px(20.0))
                .bottom(px(altura_barra() + 12.0 - 10.0 * (1.0 - a)))
                .w(px(380.0))
                .opacity(a)
                .p(px(18.0))
                .rounded(px(t().raio.large))
                .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.14)))
                .border_1()
                .border_color(v.ac_a(0.25))
                .shadow(sombra(4, self.escuro()))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(ico("mic-vocal", 13.0, v.ac()))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .flex_1()
                                .text_color(v.ac())
                                .font_weight(peso(600.0))
                                .child(tr!("Letra")),
                        )
                        .child(
                            div()
                                .id("letra_flut_fechar")
                                .botao_a11y(tr!("Fechar"))
                                .cursor_pointer()
                                .child(ico("x", 14.0, v.fraco()))
                                .on_click(ds.cx.ouvir(|me, _, w, cx| {
                                    me.executar(&Acao::Barra(crate::telas::barra::AcaoBarra::Letra), w, cx)
                                })),
                        ),
                )
                .child(linha(antes, false))
                .child(linha(agora, true))
                .child(linha(depois, false)),
        )
    }
}
