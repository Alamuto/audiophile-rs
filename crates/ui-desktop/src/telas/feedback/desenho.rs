//! A aba Feedback: relatar um problema, sugerir, opinar, o que já foi enviado, a prévia do que sai e o convite
//! depois de uma queda.

use crate::registro_ui::Ouvir as _;
use engine::relato::{Andamento, Envio, Gravidade, Tipo};
use gpui_kit::component::input::Textarea;

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::feedback::{AcaoFeedback, PERGUNTAS};
use crate::telas::playlists::AcaoLista;
use crate::telas::slsk::desenho::{AMBAR, VERDE};
use crate::telas::social::ha_quanto;

fn f(a: AcaoFeedback) -> Acao {
    Acao::Feedback(a)
}

/// Largura da coluna do formulário.
const LARGURA: f32 = 720.0;

fn nome_tipo(t: Tipo) -> (&'static str, &'static str) {
    match t {
        Tipo::Problema => ("bug", tr!("Problema")),
        Tipo::Ideia => ("lightbulb", tr!("Ideia")),
        Tipo::Opiniao => ("message-square-heart", tr!("Opinião")),
        Tipo::Queda => ("circle-alert", tr!("O app fechou sozinho")),
    }
}

impl Casca {
    pub(crate) fn tela_feedback(&mut self, p: f32, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        let topo = Self::cabecalho(
            tr!("Feedback"),
            tr!(
                "O Audiophile é feito por uma pessoa só, no tempo livre. Não tenho equipe de testes e não vejo o que \
                 acontece no seu computador: só fico sabendo de um problema quando alguém me conta. Cada relato, \
                 mesmo pequeno, me ajuda a consertar e a escolher o que fazer em seguida. Obrigado por estar aqui."
            ),
            v,
        );
        let form = self.formulario_feedback((largura - 74.0).min(LARGURA) - 42.0, ds);
        let envios = self.envios_feedback(ds);
        let ajustes = self.ajustes_feedback(ds);
        div().size_full().child(
            div()
                .id("feedback_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.feedback.rolagem)
                .child(
                    div()
                        .w_full()
                        .max_w(px(LARGURA))
                        .flex()
                        .flex_col()
                        .gap(px(24.0))
                        .pb(px(48.0))
                        .child(Self::entrar(topo, 0, p))
                        .child(Self::entrar(form, 1, p))
                        .children(envios.map(|e| Self::entrar(e, 2, p)))
                        .child(Self::entrar(ajustes, 3, p)),
                ),
        )
    }

    fn cartao_feedback_caixa(v: &V) -> Div {
        div()
            .p(px(20.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
    }

    fn formulario_feedback(&mut self, largura: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let tipo_atual = self.feedback.tipo;
        let tipos = [Tipo::Problema, Tipo::Ideia, Tipo::Opiniao];
        let opcoes = [
            ("bug", tr!("Relatar um problema")),
            ("lightbulb", tr!("Sugerir uma ideia")),
            ("message-square-heart", tr!("Dizer o que achou")),
        ];
        let i = tipos.iter().position(|x| *x == tipo_atual).unwrap_or(0);
        let acoes = tipos.iter().map(|x| f(AcaoFeedback::Tipo(*x))).collect();
        // lado a lado quando os três cabem; senão um por linha (a última opção ficava escondida numa rolagem)
        let cabem = Self::largura_segmento(&opcoes, 212.0) * 3.0 + 8.0 <= largura;
        let abas = if cabem {
            self.segmentos("fb_tipo", &opcoes, i, 212.0, acoes, ds)
        } else {
            Self::opcoes_em_coluna("fb_tipo", &opcoes, i, acoes, ds)
        };

        let mut corpo = Self::cartao_feedback_caixa(v)
            .gap(px(18.0))
            .child(div().flex().child(abas));
        if tipo_atual == Tipo::Opiniao {
            let notas = self.notas_feedback(ds);
            corpo = corpo.child(Self::rotulado(tr!("De 1 a 5, quanto você gosta do app?"), notas));
        }
        let campos = self.feedback.campos.clone();
        for (n, (perg, ent)) in PERGUNTAS
            .iter()
            .zip(campos)
            .filter(|(x, _)| x.tipo == tipo_atual)
            .enumerate()
        {
            let rotulo = i18n::tr(perg.titulo);
            let caixa = div()
                .h(px(if n == 0 { 92.0 } else { 64.0 }))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(t().raio.medium))
                .bg(hsla(v.p.surface_raised))
                .border_1()
                .border_color(v.borda())
                .child(
                    Textarea::new(&ent)
                        .aria_label(rotulo)
                        .appearance(false)
                        .bordered(false)
                        .h(px(if n == 0 { 80.0 } else { 52.0 })),
                );
            corpo = corpo.child(Self::rotulado(rotulo, caixa));
        }
        if tipo_atual == Tipo::Problema {
            let graus = [
                ("", tr!("Impede de usar")),
                ("", tr!("Incomoda")),
                ("", tr!("É um detalhe")),
            ];
            let g = [Gravidade::Impede, Gravidade::Incomoda, Gravidade::Detalhe];
            let mut linha = div().flex().flex_wrap().gap(px(8.0));
            for ((_, nome), grau) in graus.iter().zip(g) {
                let ativa = self.feedback.gravidade == Some(grau);
                linha = linha.child(self.pilula_feedback(
                    format!("fb_grau{nome}"),
                    nome,
                    ativa,
                    AcaoFeedback::Gravidade(grau),
                    ds,
                ));
            }
            corpo = corpo.child(Self::rotulado(tr!("Quanto atrapalha?"), linha));
        }
        // a chave única vale para todos os tipos de relato e para as quedas
        let dados = self.linha_dados("fb_dados", ds);
        let mut caixas = div().flex().flex_col().mx(px(-10.0)).child(dados);
        if tipo_atual == Tipo::Problema && self.motor.config().feedback.dados_anonimos {
            let m = self.feedback.com_musicas;
            let sw = self.chave_liga("fb_musicas", m, true, v).into_any_element();
            caixas = caixas.child(
                self.linha_cfg(
                    Rotulo::novo(
                        "fb_musicas",
                        "list-music",
                        tr!("Deixar os nomes das músicas"),
                        tr!("Só neste relato, quando o problema é com uma faixa ou um álbum específico"),
                    ),
                    Some(sw),
                    Some(f(AcaoFeedback::Musicas)),
                    ds,
                )
                .el,
            );
        }
        corpo = corpo.child(caixas);
        let contato = self.feedback.contato.clone();
        corpo = corpo.child(Self::campo_slsk(&contato, "send", v));
        let ocupado = self.feedback.ocupado;
        let rever = self.botao(
            "fb_rever",
            Some("arrow-right"),
            if ocupado {
                tr!("Um instante…")
            } else {
                tr!("Continuar")
            },
            true,
            ds,
            f(AcaoFeedback::Rever),
        );
        corpo.child(
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(
                    tipo(div(), t().tipo.caption)
                        .flex_1()
                        .min_w_0()
                        .text_color(v.tenue())
                        .child(tr!("Na próxima tela você lê tudo o que vai sair, antes de mandar.")),
                )
                .child(rever.opacity(if ocupado { 0.5 } else { 1.0 })),
        )
    }

    fn rotulado(rotulo: &str, el: Div) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                tipo(div(), t().tipo.body)
                    .font_weight(peso(560.0))
                    .child(rotulo.to_owned()),
            )
            .child(el)
    }

    fn pilula_feedback(
        &mut self,
        chave: String,
        nome: &str,
        ativa: bool,
        acao: AcaoFeedback,
        ds: &mut Desenho,
    ) -> Stateful<Div> {
        let v = ds.v;
        let hk = format!("h_{chave}");
        let h = self.v(&hk, 0.0);
        tipo(div(), t().tipo.callout)
            .id(SharedString::from(chave))
            .h(px(32.0))
            .px(px(14.0))
            .rounded_full()
            .flex()
            .items_center()
            .cursor_pointer()
            .font_weight(peso(if ativa { 600.0 } else { 500.0 }))
            .bg(if ativa {
                v.ac()
            } else {
                hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.05 * h))
            })
            .text_color(if ativa { V::h(v.sobre) } else { v.texto() })
            .child(nome.to_owned())
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(move |me, _, w, cx| me.executar(&f(acao.clone()), w, cx)))
    }

    fn notas_feedback(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let nota = self.feedback.nota.unwrap_or(0);
        let mut linha = div().flex().gap(px(6.0));
        for n in 1..=5u8 {
            let hk = format!("h_fb_nota{n}");
            let h = self.v(&hk, 0.0);
            linha = linha.child(
                div()
                    .id(("fb_nota", n as usize))
                    .aria_label(trf!("Nota {k} de 5", k = n))
                    .size(px(36.0))
                    .rounded_full()
                    .bg(v.ac_a(0.10 * h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(ico(
                        if n <= nota { "star-fill" } else { "star" },
                        20.0,
                        if n <= nota { v.ac() } else { v.tenue() },
                    ))
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        ds.cx
                            .ouvir(move |me, _, w, cx| me.executar(&f(AcaoFeedback::Nota(n)), w, cx)),
                    ),
            );
        }
        linha
    }

    fn envios_feedback(&mut self, ds: &mut Desenho) -> Option<Div> {
        let v = ds.v;
        let envios = self.feedback.estado.envios.clone();
        if envios.is_empty() {
            return None;
        }
        let mut lista = Self::cartao_feedback_caixa(v).p(px(8.0));
        for (i, e) in envios.into_iter().enumerate() {
            lista = lista.child(self.envio_feedback(i, e, ds));
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(tipo(div(), t().tipo.headline).child(tr!("Meus envios")))
                .child(lista),
        )
    }

    fn envio_feedback(&mut self, i: usize, e: Envio, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let hk = format!("h_fb_envio{i}");
        let h = self.v(&hk, 0.0);
        let (icone, nome) = nome_tipo(e.tipo);
        let (estado, cor_e) = match e.andamento {
            Andamento::NaFila => (tr!("Na fila: sai quando houver conexão").to_owned(), v.tenue()),
            Andamento::Recebido => (tr!("Recebido").to_owned(), v.ac()),
            Andamento::Andamento => (tr!("Em andamento").to_owned(), crate::acesso_ui::tom(AMBAR)),
            Andamento::Resolvido if e.versao.is_empty() => (tr!("Resolvido").to_owned(), crate::acesso_ui::tom(VERDE)),
            Andamento::Resolvido => (
                trf!("Resolvido na versão {v}", v = e.versao),
                crate::acesso_ui::tom(VERDE),
            ),
            Andamento::Recusado => (tr!("Recusado").to_owned(), crate::acesso_ui::tom(t().tom_erro)),
        };
        // sem texto (uma queda), o tipo já é o título
        let mut sub = if e.titulo.is_empty() {
            Vec::new()
        } else {
            vec![nome.to_owned()]
        };
        if let Some(n) = e.numero {
            sub.push(trf!("nº {n}", n = n));
        }
        sub.push(ha_quanto(e.criado.max(0) as u64));
        let titulo = if e.titulo.is_empty() { nome.to_owned() } else { e.titulo };
        let (id_ver, id_tirar) = (e.id.clone(), e.id);
        div()
            .id(("fb_envio", i))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.045 * h)))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .child(ico(icone, 16.0, v.fraco()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.body).truncate().child(titulo))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .truncate()
                            .child(sub.join(" · ")),
                    ),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .flex_none()
                    .text_color(cor_e)
                    .child(estado),
            )
            .child(
                div()
                    .id(("fb_tirar", i))
                    .size(px(28.0))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.35 + 0.65 * h)
                    .child(ico("x", 14.0, v.fraco()))
                    .botao_a11y(tr!("Tirar da lista"))
                    .tooltip(|w, cx| Tooltip::new(tr!("Tirar da lista")).build(w, cx))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        cx.stop_propagation();
                        me.executar(&f(AcaoFeedback::Esquecer(id_tirar.clone())), w, cx);
                    })),
            )
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .ouvir(move |me, _, w, cx| me.executar(&f(AcaoFeedback::Ver(id_ver.clone())), w, cx)),
            )
    }

    fn ajustes_feedback(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let trocar = self.botao(
            "fb_codigo",
            Some("refresh-cw"),
            tr!("Trocar"),
            false,
            ds,
            f(AcaoFeedback::NovoCodigo),
        );
        let inst = self.feedback.estado.instalacao.clone();
        let codigo = self
            .linha_cfg(
                Rotulo::novo(
                    "fb_codigo_l",
                    "hash",
                    &trf!("Código desta instalação: {c}", c = inst),
                    tr!("Aleatório. Serve para eu saber que dois relatos vieram do mesmo lugar, sem saber de quem"),
                ),
                Some(trocar.into_any_element()),
                None,
                ds,
            )
            .el;
        Self::cartao_feedback_caixa(v).p(px(8.0)).child(codigo)
    }

    /// A chave única dos dados anônimos (na aba, no aviso de queda e nas boas-vindas): fica como a pessoa deixar.
    pub(crate) fn linha_dados(&mut self, id: &'static str, ds: &mut Desenho) -> AnyElement {
        let v = ds.v;
        let liga = self.motor.config().feedback.dados_anonimos;
        let sw = self.chave_liga(id, liga, true, v).into_any_element();
        self.linha_cfg(
            Rotulo::novo(
                id,
                "send",
                tr!("Enviar dados anônimos"),
                tr!("O que você faz no app, o que ele faz sozinho, os ajustes e o estado do aparelho, nos relatos e quando ele cair. Sem nomes de música, buscas ou senhas. Fica ligado até você desligar."),
            ),
            Some(sw),
            Some(f(AcaoFeedback::Dados)),
            ds,
        )
        .el
    }

    // ------------------------------------------------------------------ diálogos

    pub(crate) fn dialogo_relato(&mut self, ds: &mut Desenho, altura: f32) -> Div {
        let v = ds.v;
        let Some(p) = &self.feedback.pronto else { return div() };
        let (enviado, texto) = (p.enviado, p.texto.clone());
        let ligado = self.feedback.ligado;
        let sub = if enviado {
            tr!("Foi isto que saiu do seu computador.")
        } else if ligado {
            tr!(
                "É isto, e só isto, que sai do seu computador. Vai para uma caixa privada que só o desenvolvedor lê. \
                 Os códigos entre < > estão no lugar de nomes, arquivos e endereços."
            )
        } else {
            tr!(
                "O envio direto ainda não está no ar. Salve em arquivo e mande para quem te passou o app. Os códigos \
                 entre < > estão no lugar de nomes, arquivos e endereços."
            )
        };
        let sub = if enviado {
            sub.to_string()
        } else {
            format!(
                "{sub} {}",
                tr!(
                    "Faixas, álbuns e pessoas viram códigos, como faixa:a1b2c3. O mesmo código é sempre a mesma coisa, \
                     e não dá para voltar dele ao nome."
                )
            )
        };
        let h = (altura - 375.0).clamp(160.0, 420.0);
        let caixa = div()
            .mt(px(16.0))
            .h(px(h))
            .p(px(8.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .child(
                Textarea::new(&texto)
                    .aria_label(tr!("O que vai sair"))
                    .readonly(true)
                    .appearance(false)
                    .bordered(false)
                    .h(px(h - 18.0)),
            );
        let fechar = self.botao_dialogo(
            "dlg_cancelar",
            if enviado { tr!("Fechar") } else { tr!("Voltar") },
            Estilo::Secundario,
            ds,
            Acao::Lista(AcaoLista::Fechar),
        );
        let salvar = self.botao_dialogo(
            "fb_salvar",
            tr!("Salvar em arquivo"),
            if ligado || enviado {
                Estilo::Secundario
            } else {
                Estilo::Primario
            },
            ds,
            f(AcaoFeedback::Salvar),
        );
        let enviar = (ligado && !enviado).then(|| {
            self.botao_dialogo(
                "fb_enviar",
                tr!("Enviar"),
                Estilo::Primario,
                ds,
                f(AcaoFeedback::Enviar),
            )
        });
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.title2).child(if enviado {
                tr!("O que foi enviado")
            } else {
                tr!("O que vai sair")
            }))
            .child(
                tipo(div(), t().tipo.callout)
                    .mt(px(6.0))
                    .text_color(v.fraco())
                    .child(sub),
            )
            .child(caixa)
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(fechar)
                    .child(salvar)
                    .children(enviar),
            )
    }

    pub(crate) fn dialogo_queda(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let ligado = self.feedback.ligado;
        let agora_nao = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Agora não"),
            Estilo::Secundario,
            ds,
            Acao::Lista(AcaoLista::Fechar),
        );
        let ver = self.botao_dialogo(
            "fb_queda_ver",
            tr!("Ver o relatório"),
            if ligado { Estilo::Secundario } else { Estilo::Primario },
            ds,
            f(AcaoFeedback::Queda { ver: true }),
        );
        let mandar = ligado.then(|| {
            self.botao_dialogo(
                "fb_queda_mandar",
                tr!("Mandar"),
                Estilo::Primario,
                ds,
                f(AcaoFeedback::Queda { ver: false }),
            )
        });
        let sempre = ligado.then(|| self.linha_dados("fb_dados_queda", ds));
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.title2).child(tr!("O app fechou sozinho da última vez")))
            .child(
                tipo(div(), t().tipo.callout)
                    .mt(px(8.0))
                    .text_color(v.fraco())
                    .child(tr!(
                        "Desculpe por isso. Se você mandar o relatório, consigo ver o que levou ao erro e corrigir. Ele \
                         não leva seu nome, suas senhas nem suas músicas."
                    )),
            )
            .children(sempre.map(|s| div().mt(px(14.0)).mx(px(-10.0)).child(s)))
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(agora_nao)
                    .child(ver)
                    .children(mandar),
            )
    }

    /// O cartão do Início, uma vez só, depois de uma semana.
    pub(crate) fn cartao_opiniao(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let nao = self.botao(
            "fb_cartao_nao",
            None,
            tr!("Agora não"),
            false,
            ds,
            f(AcaoFeedback::Cartao(false)),
        );
        let sim = self.botao(
            "fb_cartao_sim",
            Some("message-square-heart"),
            tr!("Dar opinião"),
            true,
            ds,
            f(AcaoFeedback::Cartao(true)),
        );
        div()
            .p(px(18.0))
            .rounded(px(t().raio.card))
            .bg(v.ac_a(0.08))
            .border_1()
            .border_color(v.ac_a(0.25))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(tipo(div(), t().tipo.headline).child(tr!("Você já usa o Audiophile há uma semana")))
                    .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(tr!(
                        "O que está funcionando e o que atrapalha? Dois minutos da sua opinião valem mais do que \
                         qualquer teste que eu consiga fazer sozinho."
                    ))),
            )
            .child(div().flex().flex_none().gap(px(8.0)).child(nao).child(sim))
    }
}
