//! A tela Verificações: o painel de "Verificar agora" e da agenda, os resultados pendentes (versões melhores,
//! dados e metadados, letras) com filtros e ações em massa, e as trocas feitas, com desfazer.

use crate::registro_ui::Ouvir as _;
use std::sync::atomic::Ordering;

use engine::verificacoes::agenda::Agenda;
use engine::verificacoes::metadados::tamanho;
use engine::verificacoes::{Achado, Pendente, Tipo};

use crate::render::*;
use crate::telas::colecao::desenho::{duracao_longa, plural};
use crate::telas::plugins::desenho::etiqueta;
use crate::telas::verificacoes::{AcaoVerif, PAGINA};
use gpui_kit::ElementId;

fn a(x: AcaoVerif) -> Acao {
    Acao::Verificacoes(x)
}

fn mb(b: u64) -> String {
    tamanho(b as usize)
}

impl Casca {
    /// Botão de texto de um item da lista (o id leva o número do item).
    fn botao_verif(
        &mut self,
        id: (&'static str, usize),
        icone: &'static str,
        rotulo: &str,
        primario: bool,
        ds: &mut Desenho,
        acao: Acao,
    ) -> Stateful<Div> {
        let v = ds.v;
        let chave = format!("h_{}{}", id.0, id.1);
        let h = self.v(&chave, 0.0);
        let (fundo, frente) = if primario {
            (hsla(cor::misturar(v.acento, v.sobre, 0.10 * h)), V::h(v.sobre))
        } else {
            (hsla(cor::misturar(v.p.surface_raised, v.acento, 0.08 * h)), v.texto())
        };
        let rotulo: SharedString = rotulo.to_owned().into();
        let mut d = tipo(div(), t().tipo.callout)
            .id(ElementId::from(id))
            .h(px(t().esp("x8")))
            .px(px(t().esp("x3")))
            .rounded(px(t().raio.medium))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(t().esp("x1") + t().esp("x1") / 2.0))
            .bg(fundo)
            .text_color(frente)
            .font_weight(peso(600.0))
            .cursor_pointer()
            .child(ico(icone, 14.0, frente));
        if !primario {
            d = d.border_1().border_color(v.borda());
        }
        d.botao_a11y(rotulo.clone())
            .child(rotulo)
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(&acao, w, cx);
            }))
    }

    pub(crate) fn tela_verificacoes(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        if self.verificacoes_ui.estado.is_none() {
            self.verificacoes_reler();
        }
        let topo = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(t().esp("x3")))
            .child(Self::cabecalho_flex(
                tr!("Verificações"),
                tr!("Versões melhores, dados e letras, perguntando só aos seus plugins. Nada muda sem você aceitar."),
                v,
            ));
        let painel = self.verif_painel(ds);
        let agenda = self.verif_agenda(ds);
        let mut corpo = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(t().esp("x4")))
            .pb(px(t().esp("x12")))
            .child(Self::entrar(topo, 0, p))
            .child(Self::entrar(painel, 1, p))
            .child(Self::entrar(agenda, 2, p));
        corpo = self.verif_resultados(corpo, p, ds);
        corpo = self.verif_trocas(corpo, ds);
        div().size_full().child(
            div()
                .id("verif_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.verificacoes_ui.rolagem)
                .child(corpo),
        )
    }

    fn verif_cartao(v: &V) -> Div {
        div()
            .w_full()
            .p(px(t().esp("x4")))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .gap(px(t().esp("x2")))
    }

    /// "Verificar agora", ou o andamento com pausar e cancelar; e o resumo da última.
    fn verif_painel(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let cfg = self.motor.config();
        let cfg = &cfg.verificacoes;
        let mut cartao = Self::verif_cartao(v);
        match self.verificacoes_ui.rodando_agora() {
            Some(pr) => {
                let total = pr.total.load(Ordering::Relaxed);
                let feitas = pr.feitas.load(Ordering::Relaxed);
                let frac = if total == 0 { 0.0 } else { feitas as f32 / total as f32 };
                let pausada = pr.pausar.load(Ordering::Relaxed);
                let cancelando = pr.cancelar.load(Ordering::Relaxed);
                let atual = pr.atual.trava().clone();
                let achados = pr.versoes.load(Ordering::Relaxed)
                    + pr.metadados.load(Ordering::Relaxed)
                    + pr.letras.load(Ordering::Relaxed);
                let linha = if pr.esperando.load(Ordering::Relaxed) {
                    tr!("Esperando a vez: os plugins estão baixando pela esteira").to_owned()
                } else if pausada {
                    tr!("Pausada").to_owned()
                } else {
                    atual
                };
                // o ritmo, o que falta, as puladas e os plugins com problema
                let mut info: Vec<String> = Vec::new();
                if let Some((por_min, falta)) = pr.ritmo() {
                    info.push(trf!("{n} por minuto", n = formatar_num(por_min.round() as u64)));
                    info.push(trf!(
                        "falta cerca de {t}",
                        t = duracao_longa((falta.as_millis() as u64).max(60_000))
                    ));
                }
                let puladas = pr.puladas.load(Ordering::Relaxed);
                if puladas > 0 {
                    info.push(trf!("{n} já verificadas", n = formatar_num(puladas as u64)));
                }
                let estados = pr.plugins.trava().clone();
                let lentos: Vec<String> = estados.iter().filter(|e| e.lento).map(|e| e.nome.clone()).collect();
                let fora: Vec<String> = estados.iter().filter(|e| e.fora).map(|e| e.nome.clone()).collect();
                if !lentos.is_empty() {
                    info.push(trf!("lento: {q}", q = lentos.join(", ")));
                }
                if !fora.is_empty() {
                    info.push(trf!("fora da rodada: {q}", q = fora.join(", ")));
                }
                let info = info.join(" · ");
                let pausar = self.botao(
                    "verif_pausar",
                    Some(if pausada { "play" } else { "pause" }),
                    if pausada { tr!("Continuar") } else { tr!("Pausar") },
                    false,
                    ds,
                    a(AcaoVerif::Pausar(!pausada)),
                );
                let cancelar = self.botao(
                    "verif_cancelar",
                    Some("x"),
                    if cancelando {
                        tr!("Cancelando…")
                    } else {
                        tr!("Cancelar")
                    },
                    false,
                    ds,
                    a(AcaoVerif::Cancelar),
                );
                cartao = cartao
                    .child(
                        div()
                            .id("verif_progresso")
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(t().esp("x3")))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(t().medida("label-min")))
                                    .flex()
                                    .flex_col()
                                    .gap(px(t().esp("x1")))
                                    .child(tipo(div(), t().tipo.callout).font_features(tnum()).child(trf!(
                                        "Verificando {a0} de {a1} · {a2} achado(s)",
                                        a0 = formatar_num(feitas as u64),
                                        a1 = formatar_num(total as u64),
                                        a2 = formatar_num(achados as u64)
                                    )))
                                    .child(
                                        tipo(div(), t().tipo.caption)
                                            .truncate()
                                            .text_color(v.tenue())
                                            .child(linha),
                                    )
                                    .when(!info.is_empty(), |d| {
                                        d.child(
                                            tipo(div(), t().tipo.caption)
                                                .id("verif_ritmo")
                                                .font_features(tnum())
                                                .text_color(v.tenue())
                                                .child(info),
                                        )
                                    }),
                            )
                            .child(pausar)
                            .child(cancelar),
                    )
                    .child(
                        div()
                            .h(px(t().esp("x1")))
                            .w_full()
                            .rounded_full()
                            .bg(hsla(com_alfa(v.p.outline, 0.4)))
                            .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
                    );
            }
            None => {
                let ligadas = cfg.ligadas();
                let resumo = self.verificacoes_ui.estado.as_ref().and_then(|e| e.resumo.clone());
                let texto = match &resumo {
                    None => {
                        tr!("Ainda não verificou. A primeira vez leva um tempo, no ritmo dos plugins; depois, só o que mudou.")
                            .to_owned()
                    }
                    Some(r) => {
                        let quando = engine::soulseek::hora_local(r.quando);
                        let mut s = trf!(
                            "Última: {quando} · {a0} · {a1} versões, {a2} com dados, {a3} letras · {a4} instrumentais ok",
                            quando = quando,
                            a0 = plural(r.faixas, tr!("faixa"), tr!("faixas")),
                            a1 = formatar_num(r.versoes as u64),
                            a2 = formatar_num(r.metadados as u64),
                            a3 = formatar_num(r.letras as u64),
                            a4 = formatar_num(r.instrumentais as u64)
                        );
                        if r.aplicados > 0 {
                            s.push_str(&trf!(" · {n} aplicados sozinhos", n = formatar_num(r.aplicados as u64)));
                        }
                        if r.cancelada {
                            s.push_str(&format!(" · {}", tr!("cancelada")));
                        }
                        if r.puladas > 0 {
                            s.push_str(&trf!(" · {n} já verificadas", n = formatar_num(r.puladas as u64)));
                        }
                        if !r.fora.is_empty() {
                            s.push_str(&trf!(" · fora da rodada: {q}", q = r.fora.join(", ")));
                        }
                        if !r.sem_plugin.is_empty() {
                            let nomes: Vec<&str> = r.sem_plugin.iter().map(|t| t.nome()).collect();
                            s.push_str(&trf!(" · sem plugin para: {q}", q = nomes.join(", ")));
                        }
                        s
                    }
                };
                let botao: AnyElement = if ligadas.is_empty() {
                    Self::desligado(
                        "verif_agora_off",
                        self.botao(
                            "verif_agora_x",
                            Some("shield-check"),
                            tr!("Verificar agora"),
                            true,
                            ds,
                            a(AcaoVerif::Verificar),
                        ),
                        tr!("Ligue ao menos uma das verificações abaixo"),
                    )
                    .into_any_element()
                } else {
                    self.botao(
                        "verif_agora",
                        Some("shield-check"),
                        tr!("Verificar agora"),
                        true,
                        ds,
                        a(AcaoVerif::Verificar),
                    )
                    .into_any_element()
                };
                let de_novo = (resumo.is_some() && !ligadas.is_empty()).then(|| {
                    self.botao(
                        "verif_denovo",
                        Some("rotate-ccw"),
                        tr!("Verificar tudo de novo"),
                        false,
                        ds,
                        a(AcaoVerif::DeNovo),
                    )
                });
                cartao = cartao.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(t().esp("x3")))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .id("verif_resumo")
                                .flex_1()
                                .min_w(px(t().medida("label-min")))
                                .text_color(v.fraco())
                                .child(texto),
                        )
                        .children(de_novo)
                        .child(botao),
                );
            }
        }
        cartao
    }

    /// Quais verificações, os modos automáticos e a agenda.
    fn verif_agenda(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let c = self.motor.config();
        let cfg = c.verificacoes.clone();
        let mut cartao = Self::verif_cartao(v);
        let linhas: [(Tipo, &'static str, bool, bool, &'static str); 3] = [
            (
                Tipo::Versoes,
                "audio-lines",
                cfg.versoes,
                cfg.versoes_sozinho,
                tr!(
                    "Sem perda ganha de com perda; depois mais bits e taxa; depois o mesmo master. A antiga vai para _substituidos e a troca pode ser desfeita."
                ),
            ),
            (
                Tipo::Metadados,
                "tags",
                cfg.metadados,
                cfg.metadados_sozinho,
                if c.avaliacao.gravar_nos_arquivos {
                    tr!("Título, artista, álbum, ano, número, gênero e capa, campo a campo.")
                } else {
                    tr!(
                        "Título, artista, álbum, ano, número, gênero e capa, campo a campo. O modo automático só grava com \"Gravar as estrelas nos arquivos\" ligado em Configurações."
                    )
                },
            ),
            (
                Tipo::Letras,
                "scroll-text",
                cfg.letras,
                cfg.letras_sozinho,
                tr!("Faixas sem letra ou sem tempos procuram uma sincronizada. Instrumental está ok."),
            ),
        ];
        for (i, (tp, icone, ligada, sozinho, sub)) in linhas.into_iter().enumerate() {
            let chave = self.chave_liga(&format!("verif_liga{i}"), ligada, true, v);
            let ligar = div()
                .id(("verif_ligar", i))
                .cursor_pointer()
                .botao_a11y(tp.nome())
                .child(chave)
                .on_click(
                    ds.cx
                        .ouvir(move |me, _, w, cx| me.executar(&a(AcaoVerif::Ligar(tp)), w, cx)),
                );
            let auto = self.ficha_verif(("verif_sozinho", i), sozinho, ligada, ds, a(AcaoVerif::Sozinho(tp)));
            cartao = cartao.child(
                div()
                    .id(("verif_linha", i))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(t().esp("x3")))
                    .child(ico(icone, 16.0, if ligada { v.ac() } else { v.tenue() }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(t().medida("label-min")))
                            .flex()
                            .flex_col()
                            .child(tipo(div(), t().tipo.callout).font_weight(peso(600.0)).child(tp.nome()))
                            .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(sub)),
                    )
                    .child(auto)
                    .child(ligar),
            );
        }
        let opcoes: Vec<(&'static str, &'static str)> = vec![
            ("x", Agenda::Desligado.nome()),
            ("calendar", Agenda::Diario.nome()),
            ("calendar", Agenda::Semanal.nome()),
            ("clock", Agenda::Ocioso.nome()),
        ];
        let atual = Agenda::TODAS.iter().position(|x| *x == cfg.agenda).unwrap_or(0);
        let seg = self.segmentos(
            "verif_agenda",
            &opcoes,
            atual,
            t().medida("label-min"),
            Agenda::TODAS.iter().map(|x| a(AcaoVerif::Agenda(*x))).collect(),
            ds,
        );
        let menos = self.mini_botao(
            ("verif_hora", 0),
            "minus",
            tr!("Uma hora antes"),
            false,
            ds,
            a(AcaoVerif::Hora(-1)),
        );
        let mais = self.mini_botao(
            ("verif_hora", 1),
            "plus",
            tr!("Uma hora depois"),
            false,
            ds,
            a(AcaoVerif::Hora(1)),
        );
        let hora = div()
            .flex()
            .items_center()
            .gap(px(t().esp("x2")))
            .when(cfg.agenda == Agenda::Desligado, |d| d.opacity(0.5))
            .child(menos)
            .child(
                tipo(div(), t().tipo.callout)
                    .id("verif_hora_txt")
                    .font_features(tnum())
                    .child(trf!("a partir das {h}:00", h = format!("{:02}", cfg.hora))),
            )
            .child(mais);
        cartao
            .child(div().h(px(1.0)).bg(hsla(com_alfa(v.p.outline, 0.35))))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(t().esp("x3")))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(600.0))
                            .child(tr!("Verificar sozinho")),
                    )
                    .child(seg)
                    .child(hora),
            )
            .when(cfg.agenda == Agenda::Ocioso, |d| {
                d.child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(trf!(
                    "PC parado: depois de {n} min sem uso, só na tomada.",
                    n = engine::verificacoes::agenda::OCIOSO_MIN
                )))
            })
            .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(tr!(
                "Respeita o ritmo dos plugins e espera a vez quando a esteira está baixando por eles."
            )))
    }

    /// A ficha "Automático" de uma verificação.
    fn ficha_verif(
        &mut self,
        id: (&'static str, usize),
        ligada: bool,
        habilitada: bool,
        ds: &mut Desenho,
        acao: Acao,
    ) -> Stateful<Div> {
        let v = ds.v;
        let k = if ligada { 1.0 } else { 0.0 };
        let fundo = cor::misturar(v.p.surface_raised, v.acento, 0.16 * k);
        let frente = v.tinta_ficha(fundo, k);
        tipo(div(), t().tipo.caption)
            .id(ElementId::from(id))
            .h(px(t().esp("x6") + t().esp("x1")))
            .px(px(t().esp("x3")))
            .rounded_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(t().esp("x1")))
            .cursor_pointer()
            .when(!habilitada, |d| d.opacity(0.5))
            .bg(hsla(fundo))
            .border_1()
            .border_color(hsla(cor::misturar(v.p.outline, v.acento, 0.6 * k)))
            .text_color(frente)
            .child(ico(if ligada { "check" } else { "sparkles" }, 12.0, frente))
            .child(if ligada { tr!("Automático") } else { tr!("Só sugerir") })
            .botao_a11y(tr!("Automático ou só sugerir"))
            .on_click(ds.cx.ouvir(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    fn verif_resultados(&mut self, mut corpo: Div, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let pend: Vec<Pendente> = self
            .verificacoes_ui
            .estado
            .as_ref()
            .map(|e| e.pendentes.clone())
            .unwrap_or_default();
        let conta = |t: Option<Tipo>| pend.iter().filter(|x| t.is_none_or(|t| x.tipo() == t)).count();
        let opcoes: Vec<(&'static str, String)> = vec![
            ("list-checks", trf!("Todas ({n})", n = conta(None))),
            ("audio-lines", trf!("Versões ({n})", n = conta(Some(Tipo::Versoes)))),
            ("tags", trf!("Dados ({n})", n = conta(Some(Tipo::Metadados)))),
            ("scroll-text", trf!("Letras ({n})", n = conta(Some(Tipo::Letras)))),
        ];
        let filtro = self.verificacoes_ui.filtro;
        let seg = self.segmentos_prontos(
            "verif_filtro",
            &opcoes,
            filtro,
            t().medida("label-min") * 0.8,
            (0..4).map(|i| a(AcaoVerif::Filtro(i))).collect(),
            ds,
        );
        let tipo_f = self.verificacoes_ui.tipo_do_filtro();
        let lista: Vec<&Pendente> = pend.iter().filter(|x| tipo_f.is_none_or(|t| x.tipo() == t)).collect();
        let mut barra = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(t().esp("x2")))
            .child(div().flex_1().min_w_0().child(seg));
        if !lista.is_empty() {
            let todas = self.botao_verif(
                ("verif_todas", 0),
                "check",
                tr!("Aceitar todas"),
                true,
                ds,
                a(AcaoVerif::AceitarTodas),
            );
            let ign = self.botao_verif(
                ("verif_todas", 1),
                "eye-off",
                tr!("Ignorar todas"),
                false,
                ds,
                a(AcaoVerif::IgnorarTodas),
            );
            let nunca = self.botao_verif(
                ("verif_todas", 2),
                "ban",
                tr!("Nunca mais sugerir"),
                false,
                ds,
                a(AcaoVerif::NuncaTodas),
            );
            barra = barra.child(todas).child(ign).child(nunca);
        }
        corpo = corpo.child(Self::entrar(barra, 3, p));
        if lista.is_empty() {
            let rodando = self.verificacoes_ui.rodando_agora().is_some();
            return corpo.child(Self::entrar(
                div().child(Self::vazio_slsk(
                    "shield-check",
                    if rodando {
                        tr!("Procurando…")
                    } else {
                        tr!("Nada para revisar")
                    },
                    if rodando {
                        tr!("Os resultados aparecem aqui assim que os plugins responderem.")
                    } else {
                        tr!("Quando uma verificação achar algo melhor, aparece aqui para você decidir.")
                    },
                    rodando,
                    None,
                    v,
                )),
                4,
                p,
            ));
        }
        let mostrar = self.verificacoes_ui.mostrando.max(PAGINA);
        let total = lista.len();
        for (n, x) in lista.into_iter().take(mostrar).enumerate() {
            let c = self.verif_item(n, x, ds);
            corpo = corpo.child(Self::entrar(c, 4 + n.min(6), p));
        }
        if total > mostrar {
            let mais = self.botao(
                "verif_mais",
                Some("chevron-down"),
                tr!("Mostrar mais"),
                false,
                ds,
                a(AcaoVerif::MostrarMais),
            );
            corpo = corpo.child(div().flex().justify_center().child(mais));
        }
        corpo
    }

    fn verif_item(&mut self, n: usize, x: &Pendente, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let ocupado = self.verificacoes_ui.fazendo.contains(&x.id);
        let (icone, tom) = match x.tipo() {
            Tipo::Versoes => ("audio-lines", t().tom_ok),
            Tipo::Metadados => ("tags", v.p.text_muted),
            Tipo::Letras => ("scroll-text", v.p.text_muted),
        };
        let ignorar = self.mini_botao(
            ("verif_ign", n),
            "eye-off",
            tr!("Ignorar"),
            false,
            ds,
            a(AcaoVerif::Ignorar(x.id.clone())),
        );
        let nunca = self.mini_botao(
            ("verif_nunca", n),
            "ban",
            tr!("Nunca mais sugerir"),
            false,
            ds,
            a(AcaoVerif::Nunca(x.id.clone())),
        );
        let mut cartao = Self::verif_cartao(v).opacity(if ocupado { 0.6 } else { 1.0 }).child(
            div()
                .id(("verif_item", n))
                .flex()
                .items_center()
                .gap(px(t().esp("x3")))
                .child(ico(icone, 18.0, v.ac()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(tipo(div(), t().tipo.headline).truncate().child(x.titulo.clone()))
                        .child(tipo(div(), t().tipo.caption).truncate().text_color(v.tenue()).child(
                            if x.artista.is_empty() {
                                x.caminho.clone()
                            } else {
                                x.artista.clone()
                            },
                        )),
                )
                .child(etiqueta(x.tipo().nome(), tom))
                .when(ocupado, |d| d.child(Self::girando(18.0, v)))
                .when(!ocupado, |d| d.child(ignorar).child(nunca)),
        );
        match &x.achado {
            Achado::Versao {
                antes,
                depois,
                tamanho_antes,
                tamanho_depois,
                plugin,
                album,
                ..
            } => {
                let trocar = self.botao_verif(
                    ("verif_trocar", n),
                    "refresh-cw",
                    tr!("Trocar"),
                    true,
                    ds,
                    a(AcaoVerif::Aceitar(x.id.clone())),
                );
                cartao = cartao
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(t().esp("x2")))
                            .child(etiqueta(
                                &format!("{} · {}", antes.descrever(), mb(*tamanho_antes)),
                                v.p.text_muted,
                            ))
                            .child(ico("arrow-right", 14.0, v.tenue()))
                            .child(etiqueta(
                                &format!("{} · ≈{}", depois.descrever(), mb(*tamanho_depois)),
                                t().tom_ok,
                            ))
                            .child(div().flex_1())
                            .when(!ocupado, |d| d.child(trocar)),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.tenue())
                            .child(trf!("{plugin} · álbum {album}", plugin = plugin, album = album)),
                    );
            }
            Achado::Dados { diferencas, .. } => {
                for (j, d) in diferencas.iter().enumerate() {
                    let k = n * 16 + j;
                    let aceitar = self.botao_verif(
                        ("verif_campo", k),
                        "check",
                        tr!("Aceitar"),
                        false,
                        ds,
                        a(AcaoVerif::AceitarCampo(x.id.clone(), d.campo)),
                    );
                    let agora = if d.agora.is_empty() {
                        tr!("(vazio)").to_owned()
                    } else {
                        d.agora.clone()
                    };
                    cartao = cartao.child(
                        div()
                            .id(("verif_dif", k))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(t().esp("x2")))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .w(px(t().esp("x16") + t().esp("x8")))
                                    .flex_none()
                                    .text_color(v.tenue())
                                    .child(d.campo.nome()),
                            )
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .min_w_0()
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(agora),
                            )
                            .child(ico("arrow-right", 12.0, v.tenue()))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(peso(600.0))
                                    .child(d.sugerido.clone()),
                            )
                            .child(
                                tipo(div(), t().tipo.micro)
                                    .text_color(v.tenue())
                                    .child(d.plugin.clone()),
                            )
                            .when(!ocupado, |e| e.child(aceitar)),
                    );
                }
                if diferencas.len() > 1 && !ocupado {
                    let tudo = self.botao_verif(
                        ("verif_tudo", n),
                        "check",
                        tr!("Aceitar a faixa toda"),
                        true,
                        ds,
                        a(AcaoVerif::Aceitar(x.id.clone())),
                    );
                    cartao = cartao.child(div().flex().justify_end().child(tudo));
                }
            }
            Achado::Letra {
                sincronizada,
                texto,
                plugin,
                antes,
                palavras,
            } => {
                let de = match *antes {
                    0 => tr!("Sem letra"),
                    1 => tr!("Letra sem tempos"),
                    _ => tr!("Por linha"),
                };
                let rica = core_meta::letras::interpretar(texto).is_some_and(|l| l.rica());
                let para = if rica {
                    tr!("Palavra por palavra")
                } else if *sincronizada {
                    tr!("Sincronizada")
                } else {
                    tr!("Simples")
                };
                let previa: String = texto
                    .lines()
                    // a linha de informação não é letra
                    .filter(|l| !l.starts_with("[palavras:"))
                    .map(|l| {
                        l.trim_start_matches(|c: char| {
                            c == '[' || c.is_ascii_digit() || c == ':' || c == '.' || c == ']'
                        })
                    })
                    .filter(|l| !l.trim().is_empty())
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" / ");
                let guardar = self.botao_verif(
                    ("verif_letra", n),
                    "check",
                    tr!("Guardar"),
                    true,
                    ds,
                    a(AcaoVerif::Aceitar(x.id.clone())),
                );
                let instr = self.botao_verif(
                    ("verif_instr", n),
                    "mic-vocal",
                    tr!("É instrumental"),
                    false,
                    ds,
                    a(AcaoVerif::Instrumental(x.caminho.clone(), true)),
                );
                cartao = cartao
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(t().esp("x2")))
                            .child(etiqueta(de, v.p.text_muted))
                            .child(ico("arrow-right", 14.0, v.tenue()))
                            .child(etiqueta(para, t().tom_ok))
                            .child(tipo(div(), t().tipo.micro).text_color(v.tenue()).child(plugin.clone()))
                            .child(div().flex_1())
                            .when(!ocupado, |d| {
                                // quem já tem letra por linha não é instrumental
                                d.when(palavras.is_none(), |d| d.child(instr)).child(guardar)
                            }),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.tenue())
                            .italic()
                            .child(previa),
                    );
            }
        }
        cartao
    }

    /// As trocas feitas pelas verificações, com desfazer; e o "esquecer as recusas".
    fn verif_trocas(&mut self, mut corpo: Div, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let e = self.verificacoes_ui.estado.clone().unwrap_or_default();
        if e.trocas.is_empty() && e.nunca.is_empty() && e.instrumentais.is_empty() {
            return corpo;
        }
        corpo = corpo.child(
            tipo(div(), t().tipo.micro)
                .mt(px(t().esp("x2")))
                .px(px(t().esp("x1")))
                .text_color(v.tenue())
                .child(tr!("Feito")),
        );
        let mut cartao = Self::verif_cartao(v);
        for (i, tr_) in e.trocas.iter().rev().take(30).enumerate() {
            let ocupado = self.verificacoes_ui.fazendo.contains(&format!("troca:{}", tr_.pedido));
            let desfazer = self.botao_verif(
                ("verif_desfazer", i),
                "undo-2",
                tr!("Desfazer"),
                false,
                ds,
                a(AcaoVerif::Desfazer(tr_.pedido.clone())),
            );
            cartao = cartao.child(
                div()
                    .id(("verif_troca", i))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(t().esp("x2")))
                    .child(ico("history", 14.0, v.tenue()))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("{} · {} → {}", tr_.titulo, tr_.antes, tr_.depois)),
                    )
                    .child(if tr_.desfeita {
                        etiqueta(tr!("Desfeita"), v.p.text_muted).into_any_element()
                    } else if ocupado {
                        Self::girando(16.0, v).into_any_element()
                    } else {
                        desfazer.into_any_element()
                    }),
            );
        }
        for (i, c) in e.instrumentais.iter().take(30).enumerate() {
            let nome = std::path::Path::new(c)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let tirar = self.mini_botao(
                ("verif_desinstr", i),
                "x",
                tr!("Não é instrumental"),
                false,
                ds,
                a(AcaoVerif::Instrumental(c.clone(), false)),
            );
            cartao = cartao.child(
                div()
                    .id(("verif_instrumental", i))
                    .flex()
                    .items_center()
                    .gap(px(t().esp("x2")))
                    .child(ico("mic-vocal", 14.0, v.tenue()))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(trf!("{nome}: instrumental", nome = nome)),
                    )
                    .child(tirar),
            );
        }
        if !e.nunca.is_empty() {
            let esquecer = self.botao_verif(
                ("verif_esquecer", 0),
                "refresh-cw",
                &trf!("Voltar a sugerir as {n} recusadas", n = e.nunca.len()),
                false,
                ds,
                a(AcaoVerif::EsquecerNunca),
            );
            cartao = cartao.child(div().flex().child(esquecer));
        }
        corpo.child(cartao)
    }
}
