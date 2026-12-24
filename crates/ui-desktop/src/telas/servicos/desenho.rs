//! Telas do diálogo "Serviços e integração" e dos passos de cada conta.

use std::cell::RefCell;
use std::time::Instant;

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::playlists::AcaoLista;
use crate::telas::servicos::{AcaoServico, Opcao};

fn s(a: AcaoServico) -> Acao {
    Acao::Servico(a)
}

type Resumo = (u64, usize, usize);
pub(crate) type LinhasServicos = (Vec<Stateful<Div>>, Vec<Stateful<Div>>, Vec<Stateful<Div>>);

/// Números dos downloads, relidos no máximo a cada 2 s (a tela pede a cada quadro).
fn resumo_fundo(motor: &engine::Motor) -> Resumo {
    thread_local! {
        static CACHE: RefCell<Option<(Instant, Resumo)>> = const { RefCell::new(None) };
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((t, v)) = *c
            && t.elapsed().as_secs_f32() < 2.0
        {
            return v;
        }
        let letras = motor.com_banco(|b| b.contar_letras()).map(|x| x.1).unwrap_or(0);
        let artistas = motor.com_banco(|b| b.artistas_info()).unwrap_or_default();
        let v = (
            letras,
            artistas.iter().filter(|a| !a.imagem.is_empty()).count(),
            artistas.iter().filter(|a| !a.bio.is_empty()).count(),
        );
        *c = Some((Instant::now(), v));
        v
    })
}

/// Tom do estado de um serviço.
#[derive(Clone, Copy, PartialEq)]
enum Tom {
    Ok,
    Erro,
    Neutro,
}

impl Casca {
    /// Interruptor liga/desliga com o botão deslizando em mola.
    pub(crate) fn chave_liga(&mut self, id: &str, ligado: bool, habilitado: bool, v: &V) -> Div {
        let chave = format!("sw_{id}");
        let alvo = if ligado { 1.0 } else { 0.0 };
        if !self.molas.contains_key(&chave) {
            self.mola(&chave, || crate::mola::Mola::de("snappy", alvo));
        }
        self.alvo(&chave, "snappy", alvo);
        let k = self.v(&chave, alvo).clamp(0.0, 1.0);
        // desligada, o contorno puro some sobre uma superfície elevada (diálogo, linha apontada)
        let trilho = cor::misturar(cor::misturar(v.p.outline, v.p.text, 0.18), v.acento, k);
        let a = if habilitado { 1.0 } else { 0.4 };
        div()
            .w(px(38.0))
            .h(px(22.0))
            .flex_none()
            .rounded_full()
            .bg(hsla(com_alfa(trilho, a)))
            .relative()
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + 16.0 * k))
                    .size(px(16.0))
                    .rounded_full()
                    .bg(hsla(com_alfa(cor::sobre(trilho), a)))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(1.0), hsla(com_alfa(gpui_kit_preto(), 0.25))).blur_radius(px(3.0)),
                    ]),
            )
    }

    fn titulo_secao(texto: &str, v: &V) -> Div {
        tipo(div(), t().tipo.micro)
            .mt(px(18.0))
            .mb(px(6.0))
            .px(px(4.0))
            .text_color(v.tenue())
            .child(texto.to_owned())
    }

    /// Linha de uma opção liga/desliga: título, explicação e o interruptor. A linha toda é clicável.
    #[allow(clippy::too_many_arguments)]
    fn linha_opcao(
        &mut self,
        id: &'static str,
        icone: &'static str,
        titulo: &str,
        sub: String,
        o: Opcao,
        habilitado: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ligado = o.ler(&self.motor.config());
        let chave = format!("h_{id}");
        let h = self.v(&chave, 0.0);
        let sw = self.chave_liga(id, ligado, habilitado, v);
        div()
            .id(id)
            .min_h(px(52.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.045 * h)))
            .flex()
            .items_center()
            .gap(px(12.0))
            .when(habilitado, |d| d.cursor_pointer())
            .opacity(if habilitado { 1.0 } else { 0.55 })
            .child(
                div()
                    .size(px(30.0))
                    .flex_none()
                    .rounded(px(8.0))
                    .bg(v.ac_a(0.10 + 0.06 * h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone, 15.0, v.ac())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(560.0))
                            .child(titulo.to_owned()),
                    )
                    .when(!sub.is_empty(), |d| {
                        d.child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(sub))
                    }),
            )
            .child(sw)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .when(habilitado, |d| {
                d.on_click(cx.listener(move |me, _, w, cx| {
                    me.executar(&s(AcaoServico::Alternar(o)), w, cx);
                    cx.notify();
                }))
            })
    }

    /// Linha de uma conta: ícone, nome, estado (com bolinha colorida) e o botão.
    #[allow(clippy::too_many_arguments)]
    fn linha_conta(
        &mut self,
        id: &'static str,
        icone: &'static str,
        nome: &str,
        estado: String,
        tom: Tom,
        botao: (&'static str, &str, Estilo, Acao),
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let cor_tom = match tom {
            Tom::Ok => t().tom_ok,
            Tom::Erro => t().tom_erro,
            Tom::Neutro => v.p.text_muted,
        };
        let (bid, brot, best, bacao) = botao;
        let b = self.botao_dialogo(bid, brot, best, v, cx, bacao);
        div()
            .id(id)
            .min_h(px(60.0))
            .px(px(10.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(38.0))
                    .flex_none()
                    .rounded(px(10.0))
                    .bg(v.ac_a(0.12))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone, 18.0, v.ac())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        tipo(div(), t().tipo.body)
                            .font_weight(peso(600.0))
                            .child(nome.to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().size(px(7.0)).flex_none().rounded_full().bg(hsla(cor_tom)))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .min_w_0()
                                    .truncate()
                                    .text_color(if tom == Tom::Erro {
                                        crate::acesso_ui::tom(t().tom_erro)
                                    } else {
                                        v.fraco()
                                    })
                                    .child(estado),
                            ),
                    ),
            )
            .child(b)
    }

    /// As linhas do painel de serviços: (contas, em segundo plano, Windows). O diálogo e a tela de
    /// configurações usam as mesmas.
    pub(crate) fn linhas_servicos(&mut self, v: &V, cx: &mut Context<Self>) -> LinhasServicos {
        let c = self.motor.config();
        let painel = self.motor.painel();
        let cred = self.motor.credenciais();
        let (letras, fotos, resumos) = resumo_fundo(&self.motor);

        // Last.fm
        let lfm_conectado = c.lastfm.ligado && !cred.lastfm.sessao.is_empty();
        let (lfm_estado, lfm_tom) = if lfm_conectado {
            let fila = if painel.lastfm.pendentes > 0 {
                trf!(" · {a0} na fila", a0 = painel.lastfm.pendentes)
            } else {
                String::new()
            };
            if !painel.lastfm.ok && !painel.lastfm.mensagem.is_empty() && painel.lastfm.mensagem != "conectado" {
                (i18n::traduzir(&painel.lastfm.mensagem), Tom::Erro)
            } else {
                (
                    trf!("Conectado como {a0}{fila}", a0 = c.lastfm.usuario, fila = fila),
                    Tom::Ok,
                )
            }
        } else if c.lastfm.ligado {
            (tr!("Falta entrar de novo").into(), Tom::Erro)
        } else {
            (tr!("Scrobbling e “amei” no seu perfil").into(), Tom::Neutro)
        };
        let lfm_botao = if lfm_conectado {
            (
                "srv_lfm",
                tr!("Sair"),
                Estilo::Secundario,
                s(AcaoServico::Desconectar("lastfm")),
            )
        } else {
            (
                "srv_lfm",
                tr!("Conectar"),
                Estilo::Primario,
                s(AcaoServico::Conectar("lastfm")),
            )
        };
        let lfm = self.linha_conta(
            "conta_lfm",
            "radio",
            tr!("Last.fm"),
            lfm_estado,
            lfm_tom,
            lfm_botao,
            v,
            cx,
        );

        // ListenBrainz
        let lb_conectado = c.listenbrainz.ligado && !cred.listenbrainz.token.is_empty();
        let (lb_estado, lb_tom) = if lb_conectado {
            if !painel.listenbrainz.ok
                && !painel.listenbrainz.mensagem.is_empty()
                && painel.listenbrainz.mensagem != "conectado"
            {
                (i18n::traduzir(&painel.listenbrainz.mensagem), Tom::Erro)
            } else {
                let fila = if painel.listenbrainz.pendentes > 0 {
                    trf!(" · {a0} na fila", a0 = painel.listenbrainz.pendentes)
                } else {
                    String::new()
                };
                (
                    trf!("Conectado como {a0}{fila}", a0 = c.listenbrainz.usuario, fila = fila),
                    Tom::Ok,
                )
            }
        } else {
            (tr!("Escutas num serviço aberto, da MetaBrainz").into(), Tom::Neutro)
        };
        let lb_botao = if lb_conectado {
            (
                "srv_lb",
                tr!("Sair"),
                Estilo::Secundario,
                s(AcaoServico::Desconectar("listenbrainz")),
            )
        } else {
            (
                "srv_lb",
                tr!("Conectar"),
                Estilo::Primario,
                s(AcaoServico::Conectar("listenbrainz")),
            )
        };
        let lb = self.linha_conta(
            "conta_lb",
            "headphones",
            tr!("ListenBrainz"),
            lb_estado,
            lb_tom,
            lb_botao,
            v,
            cx,
        );

        // Discord
        let (dc_estado, dc_tom) = if c.discord.ligado {
            if painel.discord.ok {
                (tr!("Mostrando o que está tocando").into(), Tom::Ok)
            } else if painel.discord.mensagem.is_empty() {
                (tr!("Conectado; aparece quando algo tocar").into(), Tom::Ok)
            } else {
                (painel.discord.mensagem.clone(), Tom::Erro)
            }
        } else {
            (tr!("“Ouvindo” no seu perfil, pelo Discord aberto").into(), Tom::Neutro)
        };
        let dc_botao = if c.discord.ligado {
            (
                "srv_dc",
                tr!("Desconectar"),
                Estilo::Secundario,
                s(AcaoServico::Desconectar("discord")),
            )
        } else {
            (
                "srv_dc",
                tr!("Conectar"),
                Estilo::Primario,
                s(AcaoServico::Conectar("discord")),
            )
        };
        let dc = self.linha_conta(
            "conta_dc",
            "message-circle",
            tr!("Discord"),
            dc_estado,
            dc_tom,
            dc_botao,
            v,
            cx,
        );

        let plural_n = |n: usize, um: &str, varios: &str| {
            if n == 1 {
                format!("1 {um}")
            } else {
                format!("{n} {varios}")
            }
        };
        let letras_sub = if letras > 0 {
            trf!("LRCLIB · {a0} baixadas até agora", a0 = letras)
        } else {
            tr!("LRCLIB · só para as faixas sem letra").into()
        };
        let artistas_sub = if fotos + resumos > 0 {
            trf!(
                "Wikipédia e Commons · {a0} e {a1}",
                a0 = plural_n(fotos, tr!("foto"), tr!("fotos")),
                a1 = plural_n(resumos, tr!("resumo"), tr!("resumos"))
            )
        } else {
            tr!("Wikipédia e Wikimedia Commons, pelo MusicBrainz").into()
        };
        let o_letras = self.linha_opcao(
            "op_letras",
            "text-quote",
            tr!("Letras que faltam"),
            letras_sub,
            Opcao::Letras,
            true,
            v,
            cx,
        );
        let o_art = self.linha_opcao(
            "op_art",
            "image",
            tr!("Fotos e resumos dos artistas"),
            artistas_sub,
            Opcao::Artistas,
            true,
            v,
            cx,
        );
        let o_pop = self.linha_opcao(
            "op_pop",
            "flame",
            tr!("Mais tocadas dos artistas"),
            tr!("ListenBrainz e MusicBrainz · as gravações mais ouvidas; sai só o nome do artista, nada sobre você")
                .into(),
            Opcao::MaisTocadas,
            true,
            v,
            cx,
        );
        let o_mb = self.linha_opcao(
            "op_mb",
            "database",
            tr!("Dados dos álbuns"),
            tr!("MusicBrainz · data, gravadora e tipo, pelo ID das tags (Picard)").into(),
            Opcao::MusicBrainz,
            true,
            v,
            cx,
        );
        let o_capas = self.linha_opcao(
            "op_capas",
            "disc-3",
            tr!("Capas que faltam"),
            tr!("Cover Art Archive · quando as músicas não trazem a capa certa").into(),
            Opcao::Capas,
            true,
            v,
            cx,
        );

        let icone = c.sistema.icone_na_bandeja;
        let at = &c.sistema.atalhos;
        let atalhos_sub = trf!(
            "{a0} tocar · {a1} próxima · {a2} anterior · {a3} amei · {a4} mostrar",
            a0 = at.tocar_pausar,
            a1 = at.proxima,
            a2 = at.anterior,
            a3 = at.amei,
            a4 = at.mostrar
        );
        let atalhos_sub = if self.integracao.atalhos_ocupados.is_empty() || !c.sistema.atalhos_globais {
            atalhos_sub
        } else {
            trf!(
                "{atalhos_sub} · já usados por outro programa: {a0}",
                atalhos_sub = atalhos_sub,
                a0 = self.integracao.atalhos_ocupados.join(", ")
            )
        };
        let o_midia = self.linha_opcao(
            "op_midia",
            "audio-lines",
            tr!("Controles de mídia do Windows"),
            tr!("Teclas de mídia, painel de volume e tela de bloqueio").into(),
            Opcao::Midia,
            true,
            v,
            cx,
        );
        let o_icone = self.linha_opcao(
            "op_icone",
            "app-window",
            tr!("Ícone na área de notificação"),
            tr!("Clique mostra ou esconde; botão direito, os controles").into(),
            Opcao::Icone,
            true,
            v,
            cx,
        );
        let o_min = self.linha_opcao(
            "op_min",
            "minimize-2",
            tr!("Minimizar para a área de notificação"),
            String::new(),
            Opcao::Minimizar,
            icone,
            v,
            cx,
        );
        let o_fechar = self.linha_opcao(
            "op_fechar",
            "x",
            tr!("Fechar para a área de notificação"),
            tr!("A música continua; “Sair” no ícone encerra").into(),
            Opcao::Fechar,
            icone,
            v,
            cx,
        );
        let o_inv = self.linha_opcao(
            "op_inv",
            "contrast",
            tr!("Ícone escuro"),
            tr!("Para barras de tarefas claras").into(),
            Opcao::Inverter,
            icone,
            v,
            cx,
        );
        let o_capa = self.linha_opcao(
            "op_capa_icone",
            "disc-3",
            tr!("Capa no ícone da barra de tarefas"),
            tr!("O ícone do Audiophile mostra a capa do que está tocando; numa playlist, o mosaico dela").into(),
            Opcao::CapaNoIcone,
            true,
            v,
            cx,
        );
        let o_at = self.linha_opcao(
            "op_at",
            "keyboard",
            tr!("Atalhos globais"),
            atalhos_sub,
            Opcao::Atalhos,
            true,
            v,
            cx,
        );

        (
            vec![lfm, lb, dc],
            vec![o_letras, o_art, o_pop, o_mb, o_capas],
            vec![o_midia, o_capa, o_icone, o_min, o_fechar, o_inv, o_at],
        )
    }

    pub(crate) fn dialogo_servicos(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let (contas, fundo, windows) = self.linhas_servicos(v, cx);
        let lista = div()
            .id("servicos_lista")
            .max_h(px((altura - 210.0).max(240.0)))
            .min_h_0()
            .flex_shrink(1.0)
            .overflow_y_scroll()
            .mx(px(-10.0))
            .flex()
            .flex_col()
            .child(Self::titulo_secao(tr!("CONTAS"), v))
            .children(contas)
            .child(Self::titulo_secao(tr!("EM SEGUNDO PLANO · SÓ NO COMPUTADOR"), v))
            .children(fundo)
            .child(Self::titulo_secao(tr!("WINDOWS"), v))
            .children(windows)
            // folga: a última linha sai de baixo do esmaecido quando a rolagem chega ao fim
            .child(div().h(px(28.0)).flex_none());
        // esmaecido embaixo: diz que a lista continua
        // encolhe junto com a janela (só a lista rola; o título e o "Pronto" ficam no cartão)
        let lista = div()
            .relative()
            .min_h_0()
            .flex_shrink(1.0)
            .flex()
            .flex_col()
            .child(lista)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(-10.0))
                    .right(px(-10.0))
                    .h(px(40.0))
                    .bg(gpui_kit::linear_gradient(
                        180.0,
                        gpui_kit::linear_color_stop(hsla(com_alfa(v.p.surface_overlay, 0.0)), 0.0),
                        gpui_kit::linear_color_stop(hsla(v.p.surface_overlay), 1.0),
                    )),
            );
        let ok = self.botao_dialogo(
            "dlg_ok",
            tr!("Pronto"),
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(AcaoLista::Confirmar),
        );
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(tr!("Serviços e integração")))
            .child(tipo(div(), t().tipo.callout).pt(px(4.0)).text_color(v.fraco()).child(
                tr!("Tudo é opcional. O que vem da internet fica no banco do programa; nada é gravado nos seus arquivos."),
            ))
            .child(lista)
            .child(div().mt(px(18.0)).flex().justify_end().child(ok))
    }

    /// Passos numerados de um diálogo de conta.
    #[allow(clippy::type_complexity)]
    pub(crate) fn passos(
        &mut self,
        passos: &[(&str, Option<(&'static str, &str, String)>)],
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut d = div().mt(px(14.0)).flex().flex_col().gap(px(10.0));
        for (i, (texto, link)) in passos.iter().enumerate() {
            let mut linha = div()
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(
                    tipo(div(), t().tipo.caption)
                        .size(px(20.0))
                        .flex_none()
                        .rounded_full()
                        .bg(v.ac_a(0.14))
                        .text_color(v.ac())
                        .font_weight(peso(700.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(format!("{}", i + 1)),
                )
                .child(
                    div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0)).child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.texto())
                            .child((*texto).to_owned()),
                    ),
                );
            if let Some((id, rotulo, url)) = link {
                let l = self.link_servico(id, rotulo, url.clone(), v, cx);
                linha = linha.child(l);
            }
            d = d.child(linha);
        }
        d
    }

    fn link_servico(
        &mut self,
        id: &'static str,
        rotulo: &str,
        url: String,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_{id}");
        let h = self.v(&chave, 0.0);
        tipo(div(), t().tipo.caption)
            .id(id)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .h(px(24.0))
            .rounded_full()
            .bg(v.ac_a(0.08 + 0.08 * h))
            .text_color(v.ac())
            .font_weight(peso(600.0))
            .cursor_pointer()
            .child(rotulo.to_owned())
            .child(ico("arrow-up-right", 11.0, v.ac()))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&s(AcaoServico::AbrirUrl(url.clone())), w, cx)))
    }

    pub(crate) fn rotulo_campo(texto: &str, v: &V) -> Div {
        tipo(div(), t().tipo.caption)
            .mt(px(12.0))
            .mb(px(4.0))
            .text_color(v.fraco())
            .child(texto.to_owned())
    }

    pub(crate) fn rodape_servico(&mut self, botao: &str, v: &V, cx: &mut Context<Self>) -> Div {
        let voltar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Voltar"),
            Estilo::Secundario,
            v,
            cx,
            s(AcaoServico::VoltarAoPainel),
        );
        let ok = self.botao_dialogo(
            "dlg_ok",
            botao,
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(AcaoLista::Confirmar),
        );
        div()
            .mt(px(22.0))
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(px(10.0))
            .child(voltar)
            .child(ok)
    }

    pub(crate) fn cabeca_conta(icone: &str, titulo: &str, sub: &str, v: &V) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .size(px(44.0))
                    .flex_none()
                    .rounded(px(12.0))
                    .bg(v.ac_a(0.14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone, 20.0, v.ac())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.headline).child(titulo.to_owned()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.fraco())
                            .child(sub.to_owned()),
                    ),
            )
    }

    pub(crate) fn campo_servico(&mut self, i: usize, v: &V) -> Div {
        match self.servicos.campos.get(i).cloned() {
            Some(e) => {
                let secreto = matches!(
                    self.dialogos.dialogo,
                    Some(crate::dialogos::Dialogo::Lastfm | crate::dialogos::Dialogo::ListenBrainz)
                ) || (matches!(self.dialogos.dialogo, Some(crate::dialogos::Dialogo::Soulseek))
                    && i == 1);
                div().flex().child(self.campo_com(&e, None, secreto, v))
            }
            None => div(),
        }
    }

    pub(crate) fn mensagem_dialogo(&self, v: &V) -> Option<Div> {
        let e = self.dialogos.erro_dialogo.clone()?;
        // mensagens de andamento ("Falando com…") não são erro
        if e.ends_with('…') {
            Some(
                tipo(div(), t().tipo.callout)
                    .mt(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(v.fraco())
                    .child(Self::girando(14.0, v))
                    .child(e),
            )
        } else {
            self.linha_erro()
        }
    }

    /// Ícone de carregando, girando.
    pub(crate) fn girando(tamanho: f32, v: &V) -> gpui_kit::Svg {
        let t0 = crate::render::segundos_desde_inicio();
        ico("loader-circle", tamanho, v.ac()).with_transformation(gpui_kit::Transformation::rotate(gpui_kit::radians(
            t0 * std::f32::consts::TAU * 0.9,
        )))
    }

    pub(crate) fn dialogo_lastfm(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let passos = self.passos(
            &[
                (
                    tr!("Crie uma chave da API no Last.fm (em “Application name” ponha Audiophile). Desde 01/12/2026 uma chave nova exige o Last.fm Pro; a que você já tem continua fazendo scrobble de graça. Sem Pro, o ListenBrainz é a opção livre."),
                    Some((
                        "lk_lfm_api",
                        tr!("Criar chave"),
                        "https://www.last.fm/api/account/create".to_owned(),
                    )),
                ),
                (tr!("Cole aqui a chave e o segredo que aparecem na página."), None),
                (
                    tr!("Autorize o Audiophile no navegador. A sua senha fica só no Last.fm."),
                    None,
                ),
            ],
            v,
            cx,
        );
        let c0 = self.campo_servico(0, v);
        let c1 = self.campo_servico(1, v);
        let rodape = self.rodape_servico(tr!("Continuar"), v, cx);
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "radio",
                tr!("Conectar ao Last.fm"),
                tr!("scrobbling e “amei” no seu perfil"),
                v,
            ))
            .child(passos)
            .child(Self::rotulo_campo(tr!("Chave da API"), v))
            .child(c0)
            .child(Self::rotulo_campo(tr!("Segredo compartilhado"), v))
            .child(c1)
            .when_some(self.mensagem_dialogo(v), |d, e| d.child(e))
            .child(rodape)
    }

    pub(crate) fn dialogo_lastfm_espera(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let reabrir = self.botao_dialogo(
            "dlg_reabrir",
            tr!("Abrir a página de novo"),
            Estilo::Secundario,
            v,
            cx,
            s(AcaoServico::ReabrirLastfm),
        );
        let voltar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            s(AcaoServico::VoltarAoPainel),
        );
        let pulso = crate::render::pulso_lento();
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .size(px(72.0))
                    .rounded_full()
                    .bg(v.ac_a(0.08 + 0.06 * pulso))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Self::girando(30.0, v)),
            )
            .child(tipo(div(), t().tipo.headline).mt(px(16.0)).child(tr!("Esperando você autorizar")))
            .child(
                tipo(div(), t().tipo.callout)
                    .mt(px(6.0))
                    .text_center()
                    .text_color(v.fraco())
                    .child(tr!("Na página do Last.fm que abriu no navegador, clique em “Yes, allow access”. Esta janela continua sozinha.")),
            )
            .child(div().mt(px(22.0)).flex().flex_wrap().gap(px(10.0)).child(voltar).child(reabrir))
    }

    pub(crate) fn dialogo_listenbrainz(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let passos = self.passos(
            &[
                (
                    tr!("Entre no ListenBrainz e abra as configurações."),
                    Some(("lk_lb", tr!("Abrir"), "https://listenbrainz.org/settings/".to_owned())),
                ),
                (tr!("Copie o “User token” e cole aqui."), None),
            ],
            v,
            cx,
        );
        let c0 = self.campo_servico(0, v);
        let rodape = self.rodape_servico(tr!("Conectar"), v, cx);
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "headphones",
                tr!("Conectar ao ListenBrainz"),
                tr!("escutas num serviço aberto"),
                v,
            ))
            .child(passos)
            .child(Self::rotulo_campo(tr!("Token do usuário"), v))
            .child(c0)
            .when_some(self.mensagem_dialogo(v), |d, e| d.child(e))
            .child(rodape)
    }

    pub(crate) fn dialogo_discord(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let passos = self.passos(
            &[
                (
                    tr!("Crie um aplicativo no Discord Developer Portal com o nome Audiophile (é o nome que aparece em “Ouvindo”)."),
                    Some(("lk_dc", tr!("Abrir"), "https://discord.com/developers/applications".to_owned())),
                ),
                (tr!("Copie o “Application ID” e cole aqui. O Discord precisa estar aberto neste computador."), None),
            ],
            v,
            cx,
        );
        let c0 = self.campo_servico(0, v);
        let rodape = self.rodape_servico(tr!("Conectar"), v, cx);
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "message-circle",
                tr!("Mostrar no Discord"),
                tr!("“Ouvindo” no seu perfil"),
                v,
            ))
            .child(passos)
            .child(Self::rotulo_campo(tr!("ID do aplicativo"), v))
            .child(c0)
            .when_some(self.mensagem_dialogo(v), |d, e| d.child(e))
            .child(rodape)
    }
}

fn gpui_kit_preto() -> crate::cor::Cor {
    [0.0, 0.0, 0.0, 1.0]
}
