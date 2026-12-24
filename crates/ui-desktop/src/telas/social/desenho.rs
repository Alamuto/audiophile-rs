//! Tela da Comunidade (R3.7): salas, conversas privadas, amigos e interesses, no mesmo desenho da
//! tela do Soulseek (topo, abas com sublinhado em mola, estados vazios, peças comuns).

use std::time::Duration;

use engine::soulseek::cliente::config::Amigo;
use gpui_kit::component::input::InputState;
use gpui_kit::{ElementId, Entity, uniform_list};

use crate::render::*;
use crate::telas::slsk::desenho::{AMBAR, VERDE, VERMELHO};
use crate::telas::slsk::{AcaoSlsk, plural, velocidade};
use crate::telas::social::{AbaSocial, AcaoSocial, Mensagem, ha_quanto};

fn so(a: AcaoSocial) -> Acao {
    Acao::Social(a)
}

const ALTURA_SALA: f32 = 40.0;
const ALTURA_MEMBRO: f32 = 36.0;
const ALTURA_CATALOGO: f32 = 48.0;

/// Cores dos autores no chat: tons médios que leem bem nos dois temas.
const CORES_AUTOR: [Cor; 8] = [
    [0.47, 0.62, 0.98, 1.0],
    [0.94, 0.56, 0.36, 1.0],
    [0.35, 0.76, 0.56, 1.0],
    [0.86, 0.46, 0.72, 1.0],
    [0.92, 0.72, 0.28, 1.0],
    [0.62, 0.54, 0.97, 1.0],
    [0.33, 0.74, 0.86, 1.0],
    [0.92, 0.46, 0.46, 1.0],
];

fn cor_autor(nome: &str, v: &V) -> Hsla {
    let h = nome.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b));
    crate::acesso_ui::tom(cor::misturar(CORES_AUTOR[(h % 8) as usize], v.p.text, 0.18))
}

fn cor_status(st: Option<u32>, v: &V) -> Hsla {
    match st {
        Some(2) => crate::acesso_ui::tom(VERDE),
        Some(1) => crate::acesso_ui::tom(AMBAR),
        _ => v.tenue(),
    }
}

fn texto_status(st: Option<u32>) -> &'static str {
    match st {
        Some(2) => tr!("Conectado"),
        Some(1) => tr!("Ausente"),
        Some(_) => tr!("Desconectado"),
        None => tr!("Status chegando…"),
    }
}

impl Casca {
    /// Algo animando na Comunidade (mensagem chegando).
    pub(crate) fn social_anima(&self) -> bool {
        self.tela == Tela::Comunidade
            && self
                .social
                .chegou
                .is_some_and(|t| t.elapsed() < Duration::from_millis(450))
    }

    pub(crate) fn tela_comunidade(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let cfg = self.motor.config();
        let cfg = &cfg.soulseek;
        let sem_conta = cfg.usuario.trim().is_empty() || !self.motor.soulseek_tem_senha();
        let demo = matches!(&self.slsk.estado, engine::soulseek::Estado::Conectado { usuario, .. } if usuario == "ouvinte_exemplo");
        let online = cfg
            .amigos
            .iter()
            .filter(|a| self.social.status.get(&a.nome).is_some_and(|s| *s != 0))
            .count();
        let sub = trf!(
            "{salas} · {conversas} · {online} de {amigos} conectados",
            salas = plural(self.social.salas.len(), tr!("sala aberta"), tr!("salas abertas")),
            conversas = plural(self.social.privadas.len(), tr!("conversa"), tr!("conversas")),
            online = online,
            amigos = plural(cfg.amigos.len(), tr!("amigo"), tr!("amigos")),
        );
        let topo = self.topo_slsk(
            tr!("Comunidade"),
            Some(sub),
            tr!("Salas, mensagens e amigos do Soulseek."),
            p,
            v,
            cx,
        );
        if sem_conta && !demo {
            return div().size_full().flex().flex_col().child(topo).child(Self::entrar(
                self.convite_comunidade(v, cx),
                2,
                p,
            ));
        }
        let abas = self.abas_social(v, cx);
        let corpo = match self.social.aba {
            AbaSocial::Salas => self.aba_salas(v, largura, cx),
            AbaSocial::Conversas => self.aba_conversas(v, cx),
            AbaSocial::Amigos => self.aba_amigos(v, cx),
            AbaSocial::Interesses => self.aba_interesses(v, cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(topo)
            .child(Self::entrar(abas, 1, p))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pt(px(16.0))
                    .opacity(suave(0.1, 0.9, p))
                    .child(corpo),
            )
    }

    fn convite_comunidade(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let criar = self.botao(
            "social_criar",
            Some("user-plus"),
            tr!("Criar conta"),
            true,
            v,
            cx,
            Acao::Slsk(AcaoSlsk::CriarConta),
        );
        let entrar = self.botao(
            "social_entrar",
            Some("plug"),
            tr!("Já tenho conta"),
            false,
            v,
            cx,
            Acao::Slsk(AcaoSlsk::Entrar),
        );
        let item = |icone: &str, titulo: &str, texto: &str, v: &V| {
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .rounded(px(9.0))
                        .bg(v.ac_a(0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ico(icone, 16.0, v.ac())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            tipo(div(), t().tipo.body)
                                .font_weight(peso(600.0))
                                .child(titulo.to_owned()),
                        )
                        .child(
                            tipo(div(), t().tipo.callout)
                                .text_color(v.fraco())
                                .child(texto.to_owned()),
                        ),
                )
        };
        div().pt(px(40.0)).flex().justify_center().child(
            div()
                .w(px(560.0))
                .p(px(28.0))
                .rounded(px(t().raio.large))
                .bg(hsla(v.p.surface_raised))
                .border_1()
                .border_color(hsla(com_alfa(v.p.outline, 0.6)))
                .flex()
                .flex_col()
                .gap(px(18.0))
                .child(Self::cabeca_conta(
                    "messages-square",
                    tr!("Converse com quem ouve o mesmo"),
                    tr!("Para isso, use a sua conta do Soulseek."),
                    v,
                ))
                .child(item(
                    "hash",
                    tr!("Salas"),
                    tr!("Rodas de conversa por gênero, cena ou assunto; crie a sua."),
                    v,
                ))
                .child(item(
                    "users",
                    tr!("Amigos"),
                    tr!("Passam na frente da fila e podem ver as pastas de confiança."),
                    v,
                ))
                .child(item(
                    "sparkles",
                    tr!("Interesses"),
                    tr!("Diga do que gosta e receba recomendações e pessoas parecidas."),
                    v,
                ))
                .child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(criar)
                        .child(entrar),
                ),
        )
    }

    fn abas_social(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        const W: f32 = 148.0;
        let i_sel = AbaSocial::TODAS.iter().position(|a| *a == self.social.aba).unwrap_or(0) as f32;
        self.alvo("social_aba", "smooth", i_sel);
        let x = self.v("social_aba", i_sel);
        let sc = &self.social;
        let amigos = self.motor.config();
        let amigos = &amigos.soulseek.amigos;
        // (número, destaque): menções e não lidas pedem atenção; o resto só conta
        let contagem = |a: AbaSocial| -> (usize, bool) {
            match a {
                AbaSocial::Salas => {
                    let m = sc.nao_lidas_salas();
                    if m > 0 { (m, true) } else { (sc.salas.len(), false) }
                }
                AbaSocial::Conversas => {
                    let n = sc.nao_lidas_privadas();
                    if n > 0 { (n, true) } else { (sc.privadas.len(), false) }
                }
                AbaSocial::Amigos => (
                    amigos
                        .iter()
                        .filter(|a| sc.status.get(&a.nome).is_some_and(|s| *s != 0))
                        .count(),
                    false,
                ),
                AbaSocial::Interesses => (0, false),
            }
        };
        let contagens: Vec<(usize, bool)> = AbaSocial::TODAS.iter().map(|a| contagem(*a)).collect();
        let mut fila = div()
            .relative()
            .flex()
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .child(
                div()
                    .absolute()
                    .bottom(px(-1.0))
                    .left(px(W * x + 16.0))
                    .w(px(W - 32.0))
                    .h(px(2.0))
                    .rounded_full()
                    .bg(v.ac()),
            );
        for (i, a) in AbaSocial::TODAS.into_iter().enumerate() {
            let sel = a == self.social.aba;
            let h = self.v(&format!("h_social_aba{i}"), 0.0);
            let cor_t = if sel {
                v.texto()
            } else {
                hsla(cor::misturar(v.p.text_muted, v.p.text, h))
            };
            let (n, destaque) = contagens[i];
            fila = fila.child(
                tipo(div(), t().tipo.callout)
                    .id(("social_aba", i))
                    .w(px(W))
                    .h(px(42.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .rounded_t(px(t().raio.medium))
                    .bg(v.ac_a(if sel { 0.0 } else { 0.05 * h }))
                    .text_color(cor_t)
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(ico(a.icone(), 16.0, if sel { v.ac() } else { cor_t }))
                    .child(a.nome())
                    .when(n > 0, |d| {
                        let forte = sel || destaque;
                        d.child(
                            tipo(div(), t().tipo.micro)
                                .min_w(px(20.0))
                                .h(px(18.0))
                                .px(px(6.0))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(if forte { v.ac() } else { v.ac_a(0.14) })
                                .text_color(if forte { V::h(v.sobre) } else { v.ac() })
                                .font_features(tnum())
                                .child(formatar_num(n as u64)),
                        )
                    })
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("h_social_aba{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&so(AcaoSocial::Aba(a)), w, cx))),
            );
        }
        fila
    }

    // ------------------------------------------------------------------ peças

    fn painel(v: &V) -> Div {
        div()
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
    }

    fn rotulo_secao(texto: &str, v: &V) -> Div {
        tipo(div(), t().tipo.micro)
            .px(px(10.0))
            .pt(px(6.0))
            .pb(px(4.0))
            .text_color(v.tenue())
            .child(texto.to_uppercase())
    }

    fn ponto_status(st: Option<u32>, v: &V) -> Div {
        div().size(px(8.0)).flex_none().rounded_full().bg(cor_status(st, v))
    }

    /// Avatar com o ponto de status no canto.
    fn avatar_status(nome: &str, lado: f32, st: Option<u32>, v: &V) -> Div {
        let ponto = (lado * 0.3).max(9.0);
        div()
            .relative()
            .size(px(lado))
            .flex_none()
            .child(Self::avatar(nome, lado))
            .child(
                div()
                    .absolute()
                    .right(px(-1.0))
                    .bottom(px(-1.0))
                    .size(px(ponto))
                    .rounded_full()
                    .border_2()
                    .border_color(hsla(v.p.surface_raised))
                    .bg(cor_status(st, v)),
            )
    }

    /// Selo de número (não lidas, menções).
    fn selo_n(n: usize, forte: bool, v: &V) -> Div {
        tipo(div(), t().tipo.micro)
            .min_w(px(20.0))
            .h(px(18.0))
            .px(px(6.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(if forte { v.ac() } else { v.ac_a(0.14) })
            .text_color(if forte { V::h(v.sobre) } else { v.ac() })
            .font_features(tnum())
            .child(if n > 99 { "99+".to_owned() } else { n.to_string() })
    }

    /// Campo de mensagem com o botão de mandar.
    #[allow(clippy::too_many_arguments)]
    fn compositor(
        &mut self,
        campo: &Entity<InputState>,
        id: &'static str,
        acao: AcaoSocial,
        ligado: bool,
        dica: Option<String>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let h = self.v(&format!("h_{id}"), 0.0);
        let enviar = div()
            .id(id)
            .size(px(40.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(if ligado {
                hsla(cor::misturar(v.acento, v.p.text, 0.12 * h))
            } else {
                v.ac_a(0.12)
            })
            .child(ico("send", 17.0, if ligado { V::h(v.sobre_ui) } else { v.tenue() }))
            .tooltip(|w, cx| Tooltip::new(tr!("Mandar (Enter)")).build(w, cx))
            .botao_a11y(tr!("Mandar (Enter)"))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&so(acao.clone()), w, cx)));
        let linha = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Self::campo_slsk(campo, "message-circle", v)),
            )
            .child(enviar);
        // os comandos numa linha de dica embaixo do campo (quebra linha se precisar, nunca é cortada)
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(t().esp("x1")))
            .child(linha)
            .when_some(dica, |d, dica| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .px(px(t().esp("x3")))
                        .text_color(v.tenue())
                        .child(dica),
                )
            })
    }

    /// Ficha pequena com texto e um x (interesses, pessoas).
    #[allow(clippy::too_many_arguments)]
    fn ficha_x(
        &mut self,
        id: (&'static str, usize),
        texto: &str,
        destaque: bool,
        clique: Option<Acao>,
        tirar: Option<Acao>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_{}{}", id.0, id.1);
        let h = self.v(&chave, 0.0);
        let fundo = if destaque {
            cor::misturar(v.p.surface_raised, v.acento, 0.14 + 0.08 * h)
        } else {
            cor::misturar(v.p.surface_raised, v.acento, 0.05 + 0.07 * h)
        };
        let mut d = tipo(div(), t().tipo.callout)
            .id(ElementId::from(id))
            .h(px(30.0))
            .pl(px(12.0))
            .pr(px(if tirar.is_some() { 6.0 } else { 12.0 }))
            .rounded_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .bg(hsla(fundo))
            .border_1()
            .border_color(hsla(cor::misturar(
                v.p.outline,
                v.acento,
                if destaque { 0.5 } else { 0.15 * h },
            )))
            .text_color(if destaque { v.ac() } else { v.texto() })
            .child(texto.to_owned())
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }));
        if let Some(a) = clique {
            d = d
                .cursor_pointer()
                .on_click(cx.listener(move |me, _, w, cx| me.executar(&a, w, cx)));
        }
        if let Some(a) = tirar {
            d = d.child(
                div()
                    .id(ElementId::from((id.0, id.1 + 100_000)))
                    .size(px(20.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(v.ac_a(0.06 * h))
                    .child(ico("x", 12.0, v.fraco()))
                    .botao_a11y(tr!("Tirar da lista"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |me, _, w, cx| {
                        cx.stop_propagation();
                        me.executar(&a, w, cx);
                    })),
            );
        }
        d
    }

    /// Uma mensagem de sala: hora, autor colorido e texto.
    /// Aviso do sistema numa conversa (entrou, saiu, recado).
    fn linha_sistema(m: &Mensagem, v: &V) -> Div {
        tipo(div(), t().tipo.caption)
            .w_full()
            .py(px(4.0))
            .flex()
            .justify_center()
            .gap(px(6.0))
            .text_color(v.tenue())
            .child(m.hora.clone())
            .child("·")
            .child(m.texto.clone())
    }

    /// Uma mensagem de sala: hora, autor colorido (clicável: abre o perfil) e texto.
    fn linha_mensagem_sala(
        &self,
        j: usize,
        m: &Mensagem,
        ultima: bool,
        chegou: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        if m.sistema {
            return Self::linha_sistema(m, v);
        }
        let k = if ultima { chegou } else { 1.0 };
        let autor = if m.nossa { v.ac() } else { cor_autor(&m.autor, v) };
        let corpo = if m.acao {
            div()
                .flex_1()
                .min_w_0()
                .italic()
                .text_color(v.fraco())
                .child(format!("{} {}", m.autor, m.texto))
        } else {
            div().flex_1().min_w_0().child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(self.autor_sala(j, m, autor, v, cx))
                    .child(div().flex_1().min_w_0().text_color(v.texto()).child(m.texto.clone())),
            )
        };
        tipo(div(), t().tipo.body)
            .relative()
            .w_full()
            .px(px(12.0))
            .py(px(5.0))
            .rounded(px(t().raio.small))
            .flex()
            .items_start()
            .gap(px(12.0))
            .opacity(if m.antiga { 0.62 } else { 1.0 } * suave(0.0, 1.0, k))
            .left(px(10.0 * (1.0 - k)))
            .when(m.mencao, |d| {
                d.bg(v.ac_a(0.09)).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(4.0))
                        .bottom(px(4.0))
                        .w(px(3.0))
                        .rounded_full()
                        .bg(v.ac()),
                )
            })
            .child(
                tipo(div(), t().tipo.caption)
                    .w(px(40.0))
                    .flex_none()
                    .pt(px(2.0))
                    .text_color(v.tenue())
                    .font_features(tnum())
                    .child(m.hora.clone()),
            )
            .child(corpo)
    }

    /// Nome de quem escreveu: clicar abre os arquivos e o perfil da pessoa na tela do Soulseek.
    fn autor_sala(&self, j: usize, m: &Mensagem, cor_nome: Hsla, v: &V, cx: &mut Context<Self>) -> AnyElement {
        let nome = div()
            .flex_none()
            .font_weight(peso(600.0))
            .text_color(cor_nome)
            .child(m.autor.clone());
        if m.nossa {
            return nome.into_any_element();
        }
        let quem = m.autor.clone();
        let dica = trf!("Ver perfil de {quem}", quem = quem);
        let fundo = v.ac_a(0.12);
        nome.id(("social_autor", j))
            .px(px(4.0))
            .mx(px(-4.0))
            .rounded(px(t().raio.small))
            .cursor_pointer()
            .hover(move |s| s.bg(fundo))
            .botao_a11y(dica.clone())
            .tooltip(move |w, cx| Tooltip::new(dica.clone()).build(w, cx))
            .on_click(cx.listener(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(&so(AcaoSocial::VerUsuario(quem.clone())), w, cx);
            }))
            .into_any_element()
    }

    /// Uma mensagem privada em balão: as nossas à direita, no acento.
    fn balao(m: &Mensagem, ultima: bool, chegou: f32, v: &V) -> Div {
        if m.sistema {
            return Self::linha_sistema(m, v);
        }
        let k = if ultima { chegou } else { 1.0 };
        let (fundo, frente) = if m.nossa {
            (hsla(v.acento), V::h(v.sobre))
        } else {
            (hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.06)), v.texto())
        };
        let texto = if m.acao {
            format!("{} {}", m.autor, m.texto)
        } else {
            m.texto.clone()
        };
        let bolha = tipo(div(), t().tipo.body)
            .max_w(relative(0.72))
            .px(px(14.0))
            .py(px(9.0))
            .rounded(px(16.0))
            .when(m.nossa, |d| d.rounded_br(px(5.0)))
            .when(!m.nossa, |d| d.rounded_bl(px(5.0)))
            .bg(fundo)
            .text_color(frente)
            .when(m.acao, |d| d.italic())
            .when(m.mencao, |d| d.border_1().border_color(v.ac()))
            .child(texto);
        div()
            .w_full()
            .py(px(3.0))
            .flex()
            .flex_col()
            .when(m.nossa, |d| d.items_end())
            .when(!m.nossa, |d| d.items_start())
            .opacity(if m.antiga { 0.62 } else { 1.0 } * suave(0.0, 1.0, k))
            .top(px(8.0 * (1.0 - k)))
            .relative()
            .gap(px(3.0))
            .child(bolha)
            .child(
                tipo(div(), t().tipo.micro)
                    .px(px(6.0))
                    .text_color(v.tenue())
                    .font_features(tnum())
                    .child(m.hora.clone()),
            )
    }

    fn progresso_chegada(&self) -> f32 {
        self.social
            .chegou
            .map_or(1.0, |t| (t.elapsed().as_secs_f32() / 0.35).clamp(0.0, 1.0))
    }

    // ------------------------------------------------------------------ salas

    fn aba_salas(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let lista = self.lista_salas_abertas(v, cx);
        let centro = match self.social.sala_sel.filter(|i| *i < self.social.salas.len()) {
            None => self.catalogo_salas(v, cx),
            Some(i) => self.chat_sala(i, v, cx),
        };
        let membros = self
            .social
            .sala_sel
            .filter(|i| *i < self.social.salas.len() && largura > 1000.0)
            .map(|i| self.membros_sala(i, v, cx));
        div()
            .size_full()
            .flex()
            .gap(px(16.0))
            .child(lista)
            .child(div().flex_1().min_w_0().h_full().child(centro))
            .when_some(membros, |d, m| d.child(m))
    }

    fn lista_salas_abertas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let catalogo_sel = self.social.sala_sel.is_none();
        let h = self.v("h_social_catalogo", 0.0);
        let catalogo = tipo(div(), t().tipo.callout)
            .id("social_catalogo")
            .h(px(alvo(ALTURA_SALA)))
            .px(px(10.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .bg(v.ac_a(if catalogo_sel { 0.14 } else { 0.06 * h }))
            .text_color(if catalogo_sel {
                v.texto()
            } else {
                hsla(cor::misturar(v.p.text_muted, v.p.text, h))
            })
            .font_weight(peso(if catalogo_sel { 600.0 } else { 500.0 }))
            .child(ico("compass", 16.0, if catalogo_sel { v.ac() } else { v.fraco() }))
            .child(tr!("Explorar salas"))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_social_catalogo", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(|me, _, w, cx| me.executar(&so(AcaoSocial::SelSala(None)), w, cx)));
        let mut col = div()
            .w(px(250.0))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(catalogo)
            .child(div().h(px(8.0)))
            .child(Self::rotulo_secao(tr!("Em que estou"), v));
        if self.social.salas.is_empty() {
            col = col.child(
                tipo(div(), t().tipo.callout)
                    .px(px(10.0))
                    .py(px(6.0))
                    .text_color(v.tenue())
                    .child(if self.slsk.conectado() {
                        tr!("Nenhuma ainda. Explore ou entre pelo nome.")
                    } else {
                        tr!("Conecte para entrar nas salas.")
                    }),
            );
        }
        let n = self.social.salas.len();
        for i in 0..n {
            let s = &self.social.salas[i];
            let sel = self.social.sala_sel == Some(i);
            let nome = s.nome.clone();
            let (nl, mc, privada) = (s.nao_lidas, s.mencoes, s.privada.is_some());
            let chave = format!("h_social_sala{i}");
            let h = self.v(&chave, 0.0);
            let cor_t = if sel || nl > 0 {
                v.texto()
            } else {
                hsla(cor::misturar(v.p.text_muted, v.p.text, h))
            };
            col = col.child(
                tipo(div(), t().tipo.callout)
                    .id(("social_sala", i))
                    .h(px(alvo(ALTURA_SALA)))
                    .px(px(10.0))
                    .rounded(px(t().raio.medium))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .bg(v.ac_a(if sel { 0.14 } else { 0.06 * h }))
                    .text_color(cor_t)
                    .font_weight(peso(if sel || nl > 0 { 600.0 } else { 500.0 }))
                    .child(ico(
                        if privada { "lock" } else { "hash" },
                        15.0,
                        if sel { v.ac() } else { v.fraco() },
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(nome))
                    .when(mc > 0, |d| d.child(Self::selo_n(mc, true, v)))
                    .when(mc == 0 && nl > 0, |d| d.child(Self::selo_n(nl, false, v)))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&so(AcaoSocial::SelSala(Some(i))), w, cx))),
            );
        }
        let privada = self.social.criar_privada;
        let ficha = self.ficha_slsk(
            "social_privada",
            "lock",
            tr!("Criar como privada"),
            privada,
            v,
            cx,
            so(AcaoSocial::AlternarCriarPrivada),
        );
        let entrar = self.mini_botao(
            ("social_entrar_sala", 0),
            "door-open",
            tr!("Entrar na sala (Enter)"),
            true,
            v,
            cx,
            so(AcaoSocial::EntrarSala),
        );
        col.child(div().flex_1()).child(
            div()
                .pt(px(10.0))
                .border_t_1()
                .border_color(hsla(com_alfa(v.p.outline, 0.5)))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Self::campo_slsk(&self.social.campo_sala, "hash", v)),
                        )
                        .child(entrar),
                )
                .child(div().flex().child(ficha)),
        )
    }

    fn catalogo_salas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        if !self.slsk.conectado() {
            return Self::vazio_slsk(
                "compass",
                tr!("Salas aparecem ao conectar"),
                tr!("Conecte ao Soulseek para ver e entrar nas salas."),
                false,
                None,
                v,
            );
        }
        let Some(lista) = self.social.lista_salas.clone() else {
            return Self::vazio_slsk("compass", tr!("Pedindo a lista de salas"), "", true, None, v);
        };
        let filtro = self.social.filtro_salas.read(cx).value().trim().to_lowercase();
        let mut salas: Vec<(String, u32, bool)> = lista
            .nossas
            .iter()
            .chain(lista.membro.iter())
            .map(|(n, c)| (n.clone(), *c, true))
            .chain(lista.publicas.iter().map(|(n, c)| (n.clone(), *c, false)))
            .filter(|(n, _, _)| filtro.is_empty() || n.to_lowercase().contains(&filtro))
            .collect();
        salas.dedup_by(|a, b| a.0 == b.0);
        let maior = salas.iter().map(|s| s.1).max().unwrap_or(1).max(1);
        let total = lista.publicas.len() + lista.nossas.len() + lista.membro.len();
        let recarregar = self.mini_botao(
            ("social_rec_salas", 0),
            "refresh-cw",
            tr!("Pedir a lista de novo"),
            false,
            v,
            cx,
            so(AcaoSocial::ListarSalas),
        );
        let cab = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .w(px(320.0))
                    .child(Self::campo_slsk(&self.social.filtro_salas, "search", v)),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .flex_1()
                    .text_color(v.tenue())
                    .font_features(tnum())
                    .child(if filtro.is_empty() {
                        plural(total, tr!("sala"), tr!("salas"))
                    } else {
                        trf!(
                            "{a0} de {a1}",
                            a0 = salas.len(),
                            a1 = plural(total, tr!("sala"), tr!("salas"))
                        )
                    }),
            )
            .child(recarregar);
        let corpo = if salas.is_empty() {
            Self::vazio_slsk(
                "search",
                tr!("Nenhuma sala com esse nome"),
                tr!("Entre mesmo assim: a sala é criada quando alguém entra nela."),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            let abertas: Vec<String> = self.social.salas.iter().map(|s| s.nome.clone()).collect();
            let salas = std::rc::Rc::new(salas);
            let vv = *v;
            uniform_list(
                "social_catalogo",
                salas.len(),
                cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| {
                        let (nome, n, privada) = &salas[i];
                        let aberta = abertas.contains(nome);
                        me.linha_catalogo(i, nome, *n, maior, *privada, aberta, &vv, cx)
                            .into_any_element()
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("social_catalogo"))
            .size_full()
            .into_any_element()
        };
        Self::painel(v)
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(cab)
            .child(div().flex_1().min_h_0().child(corpo))
    }

    #[allow(clippy::too_many_arguments)]
    fn linha_catalogo(
        &mut self,
        i: usize,
        nome: &str,
        n: u32,
        maior: u32,
        privada: bool,
        aberta: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_social_cat{i}");
        let h = self.v(&chave, 0.0);
        let nome_s = nome.to_owned();
        let fracao = (n as f32 / maior as f32).clamp(0.04, 1.0);
        div()
            .id(("social_cat", i))
            .w_full()
            .h(px(ALTURA_CATALOGO))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .bg(v.ac_a(0.06 * h))
            .child(ico(if privada { "lock" } else { "hash" }, 16.0, v.fraco()))
            .child(
                tipo(div(), t().tipo.body)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(v.texto())
                    .child(nome.to_owned()),
            )
            .child(
                div()
                    .w(px(140.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(v.ac_a(0.10))
                            .child(div().h_full().w(relative(fracao)).rounded_full().bg(v.ac_a(0.55))),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .w(px(44.0))
                            .text_right()
                            .text_color(v.fraco())
                            .font_features(tnum())
                            .child(formatar_num(u64::from(n))),
                    ),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .w(px(64.0))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_color(if aberta {
                        crate::acesso_ui::tom(VERDE)
                    } else {
                        hsla(cor::misturar(v.p.text_muted, v.acento, h))
                    })
                    .font_weight(peso(600.0))
                    .child(if aberta { tr!("Aberta") } else { tr!("Entrar") }),
            )
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                cx.listener(move |me, _, w, cx| me.executar(&so(AcaoSocial::EntrarSalaNome(nome_s.clone())), w, cx)),
            )
    }

    fn chat_sala(&mut self, i: usize, v: &V, cx: &mut Context<Self>) -> Div {
        if self.social.descer {
            self.social.rolagem_sala.scroll_to_bottom();
            self.social.descer = false;
        }
        let chegou = self.progresso_chegada();
        let s = &self.social.salas[i];
        let nome = s.nome.clone();
        let pessoas = s.membros.len();
        // o recado (ticker) troca a cada 6 s
        let ticker = (!s.tickers.is_empty()).then(|| {
            let seg = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let n = (seg / 6) as usize % s.tickers.len();
            s.tickers[n].clone()
        });
        let privada = s.privada.clone();
        let total = s.mensagens.len();
        let mensagens: Vec<Div> = s
            .mensagens
            .iter()
            .enumerate()
            .map(|(j, m)| self.linha_mensagem_sala(j, m, j + 1 == total, chegou, v, cx))
            .collect();
        let vazio = mensagens.is_empty();
        let sair = self.mini_botao(
            ("social_sair", i),
            "log-out",
            tr!("Sair da sala"),
            false,
            v,
            cx,
            so(AcaoSocial::SairSala(i)),
        );
        let sub = match &privada {
            Some((dono, _)) => trf!(
                "{a0} · sala privada de {dono}",
                a0 = plural(pessoas, tr!("pessoa"), tr!("pessoas")),
                dono = dono
            ),
            None => plural(pessoas, tr!("pessoa"), tr!("pessoas")),
        };
        let cab = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .pb(px(12.0))
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .rounded(px(12.0))
                    .bg(v.ac_a(0.12))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(if privada.is_some() { "lock" } else { "hash" }, 18.0, v.ac())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.headline).truncate().child(nome))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .flex_none()
                                    .text_color(v.fraco())
                                    .child(sub),
                            )
                            .when_some(ticker, |d, (u, txt)| {
                                d.child(
                                    tipo(div(), t().tipo.caption)
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_color(v.fraco())
                                        .child(ico("megaphone", 12.0, v.ac()))
                                        .child(div().truncate().child(format!("{u}: {txt}"))),
                                )
                            }),
                    ),
            )
            .child(sair);
        let corpo = if vazio {
            Self::vazio_slsk(
                "hash",
                tr!("Começo da conversa"),
                tr!("As mensagens desta sala aparecem aqui. Diga oi!"),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            div()
                .id("social_msgs_sala")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.social.rolagem_sala)
                .py(px(8.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .children(mensagens)
                .into_any_element()
        };
        let conectado = self.slsk.conectado();
        let campo = self.social.campo_msg_sala.clone();
        let dica = crate::telas::social::dividir_dica(tr!(
            "Mensagem para a sala  (/me age, /np anuncia a faixa, /ticker deixa recado)"
        ))
        .1;
        let comp = self.compositor(
            &campo,
            "social_enviar_sala",
            AcaoSocial::EnviarSala,
            conectado,
            dica,
            v,
            cx,
        );
        Self::painel(v)
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(cab)
            .child(div().flex_1().min_h_0().child(corpo))
            .child(comp)
    }

    fn membros_sala(&mut self, i: usize, v: &V, cx: &mut Context<Self>) -> Div {
        let s = &self.social.salas[i];
        let membros = std::rc::Rc::new(s.membros.clone());
        let n = membros.len();
        let amigos: Vec<String> = self
            .motor
            .config()
            .soulseek
            .amigos
            .clone()
            .into_iter()
            .map(|a| a.nome)
            .collect();
        let nosso = self.motor.config().soulseek.usuario.clone();
        // sala privada nossa (ou em que somos operadores): dá para convidar
        let pode_convidar = s
            .privada
            .as_ref()
            .is_some_and(|(dono, ops)| *dono == nosso || ops.contains(&nosso));
        let vv = *v;
        let lista = uniform_list(
            "social_membros",
            n,
            cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                r.map(|j| {
                    let m = &membros[j];
                    me.linha_membro(
                        j,
                        &m.nome,
                        m.status,
                        m.velocidade,
                        amigos.contains(&m.nome),
                        m.nome == nosso,
                        &vv,
                        cx,
                    )
                    .into_any_element()
                })
                .collect()
            }),
        )
        .track_scroll(&self.rolagem("social_membros"))
        .size_full();
        Self::painel(v)
            .w(px(240.0))
            .flex_none()
            .h_full()
            .p(px(8.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Self::rotulo_secao(tr!("Pessoas"), v))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .px(px(10.0))
                            .text_color(v.tenue())
                            .font_features(tnum())
                            .child(formatar_num(n as u64)),
                    ),
            )
            .child(div().flex_1().min_h_0().child(lista))
            .when(pode_convidar, |d| {
                let convidar = self.mini_botao(
                    ("social_convidar", i),
                    "user-plus",
                    tr!("Dar acesso à sala"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::Convidar(i)),
                );
                d.child(
                    div()
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(hsla(com_alfa(v.p.outline, 0.5)))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Self::campo_slsk(&self.social.campo_convidar, "lock", v)),
                        )
                        .child(convidar),
                )
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn linha_membro(
        &mut self,
        j: usize,
        nome: &str,
        st: u32,
        vel: u32,
        amigo: bool,
        eu: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_social_mb{j}");
        let h = self.v(&chave, 0.0);
        let (n1, n2, n3) = (nome.to_owned(), nome.to_owned(), nome.to_owned());
        let botoes = (revelar(h) > 0.05 && !eu).then(|| {
            let mut b = div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .opacity(revelar(h))
                .child(self.mini_botao(
                    ("social_mb_msg", j),
                    "message-circle",
                    tr!("Conversar"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::ConversarCom(n1)),
                ))
                .child(self.mini_botao(
                    ("social_mb_ver", j),
                    "folder-open",
                    tr!("Ver arquivos e perfil"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::VerUsuario(n2)),
                ));
            if !amigo {
                b = b.child(self.mini_botao(
                    ("social_mb_amigo", j),
                    "user-plus",
                    tr!("Adicionar aos amigos"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::AdicionarAmigoNome(n3)),
                ));
            }
            b
        });
        div()
            .id(("social_mb", j))
            .w_full()
            .h(px(alvo(ALTURA_MEMBRO)))
            .px(px(10.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(v.ac_a(0.05 * h))
            .child(Self::ponto_status(Some(st), v))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if eu { v.ac() } else { v.texto() })
                    .when(amigo, |d| d.font_weight(peso(600.0)))
                    .child(nome.to_owned()),
            )
            .when(amigo && botoes.is_none(), |d| d.child(ico("user-check", 12.0, v.ac())))
            .when(botoes.is_none() && vel > 0, |d| {
                d.child(
                    tipo(div(), t().tipo.micro)
                        .flex_none()
                        .text_color(v.tenue())
                        .font_features(tnum())
                        .child(velocidade(u64::from(vel))),
                )
            })
            .when_some(botoes, |d, b| d.child(b))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }

    // ------------------------------------------------------------------ conversas

    fn aba_conversas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let lista = self.lista_conversas(v, cx);
        let centro = if self.social.privadas.is_empty() {
            Self::vazio_slsk(
                "message-circle",
                tr!("Nenhuma conversa aberta"),
                tr!("Escreva o nome de alguém ao lado, ou abra pela lista de pessoas de uma sala."),
                false,
                None,
                v,
            )
        } else {
            let i = self.social.privada_sel.min(self.social.privadas.len() - 1);
            self.chat_privado(i, v, cx)
        };
        div()
            .size_full()
            .flex()
            .gap(px(16.0))
            .child(lista)
            .child(div().flex_1().min_w_0().h_full().child(centro))
    }

    fn lista_conversas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        // a mais recente em cima, sem perder o índice real
        let mut ordem: Vec<usize> = (0..self.social.privadas.len()).collect();
        ordem.sort_by(|a, b| self.social.privadas[*b].ultima.cmp(&self.social.privadas[*a].ultima));
        let abrir = self.mini_botao(
            ("social_nova", 0),
            "message-square",
            tr!("Abrir conversa"),
            false,
            v,
            cx,
            so(AcaoSocial::NovaConversa),
        );
        let mut col = div()
            .w(px(290.0))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pb(px(6.0))
                    .child(div().flex_1().min_w_0().child(Self::campo_slsk(
                        &self.social.campo_conversa,
                        "user-round",
                        v,
                    )))
                    .child(abrir),
            );
        for i in ordem {
            let p = &self.social.privadas[i];
            let sel = self.social.privada_sel == i;
            let usuario = p.usuario.clone();
            let nl = p.nao_lidas;
            let ultima = p.mensagens.back().cloned();
            let st = self.social.status.get(&usuario).copied();
            let chave = format!("h_social_pv{i}");
            let h = self.v(&chave, 0.0);
            let previa = ultima.as_ref().map_or(String::new(), |m| {
                if m.nossa {
                    trf!("Você: {a0}", a0 = m.texto)
                } else {
                    m.texto.clone()
                }
            });
            let hora = ultima.map(|m| m.hora).unwrap_or_default();
            let fechar = (revelar(h) > 0.05).then(|| {
                self.mini_botao(
                    ("social_pv_x", i),
                    "x",
                    tr!("Fechar conversa"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::FecharPrivada(i)),
                )
                .opacity(revelar(h))
            });
            col = col.child(
                div()
                    .id(("social_pv", i))
                    .h(px(60.0))
                    .px(px(10.0))
                    .rounded(px(t().raio.medium))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .bg(v.ac_a(if sel { 0.14 } else { 0.06 * h }))
                    .child(Self::avatar_status(&usuario, 36.0, st, v))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        tipo(div(), t().tipo.callout)
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(v.texto())
                                            .font_weight(peso(if nl > 0 || sel { 600.0 } else { 500.0 }))
                                            .child(usuario),
                                    )
                                    .child(
                                        tipo(div(), t().tipo.micro)
                                            .flex_none()
                                            .text_color(v.tenue())
                                            .font_features(tnum())
                                            .child(hora),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        tipo(div(), t().tipo.caption)
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(if nl > 0 { v.texto() } else { v.fraco() })
                                            .child(previa),
                                    )
                                    .when(nl > 0, |d| d.child(Self::selo_n(nl, true, v))),
                            ),
                    )
                    .when_some(fechar, |d, f| d.child(f))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&so(AcaoSocial::SelPrivada(i)), w, cx))),
            );
        }
        col
    }

    fn chat_privado(&mut self, i: usize, v: &V, cx: &mut Context<Self>) -> Div {
        if self.social.descer {
            self.social.rolagem_privada.scroll_to_bottom();
            self.social.descer = false;
        }
        let chegou = self.progresso_chegada();
        let p = &self.social.privadas[i];
        let usuario = p.usuario.clone();
        let st = self.social.status.get(&usuario).copied();
        let numeros = self.social.numeros.get(&usuario).copied();
        let total = p.mensagens.len();
        let baloes: Vec<Div> = p
            .mensagens
            .iter()
            .enumerate()
            .map(|(j, m)| Self::balao(m, j + 1 == total, chegou, v))
            .collect();
        let amigo = self.motor.config().soulseek.amigos.iter().any(|a| a.nome == usuario);
        let mut linha_status = texto_status(st).to_owned();
        if let Some((vel, arq)) = numeros {
            linha_status = format!(
                "{linha_status} · {} · {}",
                velocidade(u64::from(vel)),
                plural(arq as usize, tr!("arquivo"), tr!("arquivos"))
            );
        }
        let ver = self.botao(
            "social_pv_ver",
            Some("folder-open"),
            tr!("Ver arquivos"),
            false,
            v,
            cx,
            so(AcaoSocial::VerUsuario(usuario.clone())),
        );
        let mut acoes = div().flex().items_center().gap(px(8.0)).child(ver);
        if !amigo {
            acoes = acoes.child(self.mini_botao(
                ("social_pv_amigo", 0),
                "user-plus",
                tr!("Adicionar aos amigos"),
                false,
                v,
                cx,
                so(AcaoSocial::AdicionarAmigoNome(usuario.clone())),
            ));
        }
        acoes = acoes.child(self.mini_botao(
            ("social_pv_fechar", 0),
            "x",
            tr!("Fechar conversa"),
            false,
            v,
            cx,
            so(AcaoSocial::FecharPrivada(i)),
        ));
        let cab = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .pb(px(12.0))
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .child(Self::avatar_status(&usuario, 42.0, st, v))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(tipo(div(), t().tipo.headline).truncate().child(usuario))
                            .when(amigo, |d| d.child(ico("user-check", 14.0, v.ac()))),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.fraco())
                            .font_features(tnum())
                            .child(linha_status),
                    ),
            )
            .child(acoes);
        let corpo = if baloes.is_empty() {
            Self::vazio_slsk(
                "message-circle",
                tr!("Nada ainda"),
                tr!("Mande a primeira mensagem."),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            div()
                .id("social_msgs_pv")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.social.rolagem_privada)
                .py(px(8.0))
                .px(px(4.0))
                .flex()
                .flex_col()
                .children(baloes)
                .into_any_element()
        };
        let conectado = self.slsk.conectado();
        let campo = self.social.campo_msg_privada.clone();
        let dica = crate::telas::social::dividir_dica(tr!("Mensagem  (/me age, /np anuncia a faixa)")).1;
        let comp = self.compositor(
            &campo,
            "social_enviar_pv",
            AcaoSocial::EnviarPrivada,
            conectado,
            dica,
            v,
            cx,
        );
        Self::painel(v)
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(cab)
            .child(div().flex_1().min_h_0().child(corpo))
            .child(comp)
    }

    // ------------------------------------------------------------------ amigos

    fn aba_amigos(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let mut amigos = self.motor.config().soulseek.amigos.clone();
        let st = |a: &Amigo, s: &crate::telas::social::Social| s.status.get(&a.nome).copied();
        // conectados primeiro, depois ausentes, depois o resto; por nome
        amigos.sort_by(|a, b| {
            let ra = match st(a, &self.social) {
                Some(2) => 0,
                Some(1) => 1,
                _ => 2,
            };
            let rb = match st(b, &self.social) {
                Some(2) => 0,
                Some(1) => 1,
                _ => 2,
            };
            ra.cmp(&rb)
                .then_with(|| a.nome.to_lowercase().cmp(&b.nome.to_lowercase()))
        });
        let online = amigos
            .iter()
            .filter(|a| st(a, &self.social).is_some_and(|s| s != 0))
            .count();
        let adicionar = self.botao(
            "social_add_amigo",
            Some("user-plus"),
            tr!("Adicionar"),
            false,
            v,
            cx,
            so(AcaoSocial::AdicionarAmigo),
        );
        let cab = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .w(px(320.0))
                    .child(Self::campo_slsk(&self.social.campo_amigo, "user-round", v)),
            )
            .child(adicionar)
            .child(div().flex_1())
            .when(!amigos.is_empty(), |d| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .text_color(v.tenue())
                        .font_features(tnum())
                        .child(trf!("{online} de {a0} conectados", online = online, a0 = amigos.len())),
                )
            });
        if amigos.is_empty() {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(cab)
                .child(Self::vazio_slsk(
                    "users",
                    tr!("Nenhum amigo ainda"),
                    tr!("Amigos passam na frente da fila, podem ver as pastas de confiança e avisam quando entram."),
                    false,
                    None,
                    v,
                ));
        }
        let mut lista = div().flex().flex_col().gap(px(8.0));
        for (j, a) in amigos.iter().enumerate() {
            let s = st(a, &self.social);
            lista = lista.child(self.cartao_amigo(j, a, s, v, cx));
        }
        div().size_full().flex().flex_col().gap(px(12.0)).child(cab).child(
            div()
                .id("social_amigos")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(lista),
        )
    }

    fn cartao_amigo(&mut self, j: usize, a: &Amigo, st: Option<u32>, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let nome = a.nome.clone();
        let chave = format!("h_social_am{j}");
        let h = self.v(&chave, 0.0);
        let numeros = self.social.numeros.get(&nome).copied();
        let mut linha = match st {
            Some(0) | None if a.visto > 0 => trf!("Visto {a0}", a0 = ha_quanto(a.visto)),
            _ => texto_status(st).to_owned(),
        };
        if let (Some((vel, arq)), Some(s)) = (numeros, st)
            && s != 0
        {
            linha = format!(
                "{linha} · {} · {}",
                velocidade(u64::from(vel)),
                plural(arq as usize, tr!("arquivo"), tr!("arquivos"))
            );
        }
        let editando = self.social.nota_editando.as_deref() == Some(nome.as_str());
        let nota: AnyElement = if editando {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Self::campo_slsk(&self.social.campo_nota, "pencil", v)),
                )
                .child(self.botao(
                    "social_nota_ok",
                    Some("check"),
                    tr!("Salvar"),
                    true,
                    v,
                    cx,
                    so(AcaoSocial::SalvarNota),
                ))
                .into_any_element()
        } else if a.nota.trim().is_empty() {
            tipo(div(), t().tipo.caption)
                .text_color(v.tenue())
                .child(tr!("Sem nota"))
                .into_any_element()
        } else {
            tipo(div(), t().tipo.callout)
                .italic()
                .text_color(v.fraco())
                .truncate()
                .child(a.nota.clone())
                .into_any_element()
        };
        let ids = ["social_av", "social_cf", "social_pr"];
        let fichas = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(self.ficha_amigo(
                (ids[0], j),
                "bell",
                tr!("Avisar"),
                tr!("Avisa quando entra e sai"),
                a.avisar,
                v,
                cx,
                so(AcaoSocial::AlternarAvisar(nome.clone())),
            ))
            .child(self.ficha_amigo(
                (ids[1], j),
                "shield-check",
                tr!("Confiável"),
                tr!("Vê as pastas de confiança"),
                a.confiavel,
                v,
                cx,
                so(AcaoSocial::AlternarConfiavel(nome.clone())),
            ))
            .child(self.ficha_amigo(
                (ids[2], j),
                "zap",
                tr!("Prioridade"),
                tr!("Os pedidos dele passam na frente"),
                a.prioridade,
                v,
                cx,
                so(AcaoSocial::AlternarPrioridade(nome.clone())),
            ));
        let acoes = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(self.mini_botao(
                ("social_am_msg", j),
                "message-circle",
                tr!("Conversar"),
                false,
                v,
                cx,
                so(AcaoSocial::ConversarCom(nome.clone())),
            ))
            .child(self.mini_botao(
                ("social_am_ver", j),
                "folder-open",
                tr!("Ver arquivos e perfil"),
                false,
                v,
                cx,
                so(AcaoSocial::VerUsuario(nome.clone())),
            ))
            .child(self.mini_botao(
                ("social_am_nota", j),
                "pencil",
                tr!("Editar a nota"),
                false,
                v,
                cx,
                so(AcaoSocial::EditarNota(nome.clone())),
            ))
            .child(self.mini_botao(
                ("social_am_x", j),
                "user-minus",
                tr!("Tirar dos amigos"),
                false,
                v,
                cx,
                so(AcaoSocial::RemoverAmigo(nome.clone())),
            ));
        Self::painel(v)
            .id(("social_am", j))
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .border_color(hsla(cor::misturar(com_alfa(v.p.outline, 0.6), v.acento, 0.25 * h)))
            .child(Self::avatar_status(&nome, 44.0, st, v))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.0))
                            .child(tipo(div(), t().tipo.headline).truncate().child(nome))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .text_color(v.fraco())
                                    .font_features(tnum())
                                    .truncate()
                                    .child(linha),
                            ),
                    )
                    .child(nota),
            )
            .child(fichas)
            .child(acoes)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }

    /// Ficha liga/desliga de um amigo (com dica).
    #[allow(clippy::too_many_arguments)]
    fn ficha_amigo(
        &mut self,
        id: (&'static str, usize),
        icone: &'static str,
        rotulo: &'static str,
        dica: &'static str,
        ligada: bool,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
        let base = format!("{}{}", id.0, id.1);
        let h = self.v(&format!("h_{base}"), 0.0);
        let k_chave = format!("k_{base}");
        self.alvo(&k_chave, "snappy", if ligada { 1.0 } else { 0.0 });
        let k = self.v(&k_chave, if ligada { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
        let fundo = cor::misturar(v.p.surface_raised, v.acento, 0.05 * h + 0.16 * k);
        let frente = hsla(cor::misturar(v.p.text_muted, v.acento, k));
        tipo(div(), t().tipo.caption)
            .id(ElementId::from(id))
            .h(px(28.0))
            .px(px(10.0))
            .rounded_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.0))
            .cursor_pointer()
            .bg(hsla(fundo))
            .border_1()
            .border_color(hsla(cor::misturar(v.p.outline, v.acento, 0.6 * k)))
            .text_color(frente)
            .font_weight(peso(if ligada { 600.0 } else { 500.0 }))
            .child(ico(icone, 13.0, frente))
            .child(rotulo)
            .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
            .botao_a11y(dica)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{base}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    // ------------------------------------------------------------------ interesses

    fn aba_interesses(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let int = self.motor.config();
        let int = &int.soulseek.interesses;
        let gosto = self.botao(
            "social_gosto",
            Some("thumbs-up"),
            tr!("Gosto"),
            true,
            v,
            cx,
            so(AcaoSocial::AdicionarInteresse(true)),
        );
        let nao = self.botao(
            "social_nao_gosto",
            Some("thumbs-down"),
            tr!("Não gosto"),
            false,
            v,
            cx,
            so(AcaoSocial::AdicionarInteresse(false)),
        );
        let cab = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .w(px(360.0))
                    .child(Self::campo_slsk(&self.social.campo_interesse, "sparkles", v)),
            )
            .child(gosto)
            .child(nao);
        let gostos = self.caixa_interesses(tr!("Do que gosto"), "thumbs-up", &int.gosta, true, v, cx);
        let nao_gostos = self.caixa_interesses(tr!("Do que não gosto"), "thumbs-down", &int.nao_gosta, false, v, cx);
        let recs = self.caixa_recomendacoes(v, cx);
        let pessoas = self.caixa_semelhantes(v, cx);
        div().size_full().child(
            div()
                .id("social_interesses")
                .size_full()
                .overflow_y_scroll()
                .pb(px(24.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(cab)
                .child(div().flex().gap(px(14.0)).child(gostos).child(nao_gostos))
                .child(div().flex().gap(px(14.0)).items_start().child(recs).child(pessoas)),
        )
    }

    fn caixa_interesses(
        &mut self,
        titulo: &str,
        icone: &str,
        itens: &[String],
        gosta: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = if gosta { "social_ig" } else { "social_in" };
        let mut fichas = div().flex().flex_wrap().gap(px(8.0));
        for (i, it) in itens.iter().enumerate() {
            fichas = fichas.child(self.ficha_x(
                (id, i),
                it,
                gosta,
                Some(so(AcaoSocial::Item(it.clone()))),
                Some(so(AcaoSocial::RemoverInteresse(it.clone(), gosta))),
                v,
                cx,
            ));
        }
        Self::painel(v)
            .flex_1()
            .min_w_0()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico(icone, 16.0, if gosta { v.ac() } else { v.fraco() }))
                    .child(tipo(div(), t().tipo.headline).child(titulo.to_owned()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .font_features(tnum())
                            .child(itens.len().to_string()),
                    ),
            )
            .child(if itens.is_empty() {
                tipo(div(), t().tipo.callout).text_color(v.tenue()).child(if gosta {
                    tr!("Escreva acima e toque em Gosto: artistas, gêneros, cenas.")
                } else {
                    tr!("O que você prefere não ver nas recomendações.")
                })
            } else {
                fichas
            })
    }

    fn caixa_recomendacoes(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        // um item escolhido: quem gosta dele e o que mais combina
        if let Some((item, quem, parecidos)) = self.social.item.clone() {
            let voltar = self.mini_botao(
                ("social_item_x", 0),
                "arrow-left",
                tr!("Voltar às recomendações"),
                false,
                v,
                cx,
                so(AcaoSocial::FecharItem),
            );
            let mut pessoas = div().flex().flex_wrap().gap(px(8.0));
            match &quem {
                None => pessoas = pessoas.child(Self::girando(16.0, v)),
                Some(q) if q.is_empty() => {
                    pessoas = pessoas.child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.tenue())
                            .child(tr!("Ninguém conectado gosta disso agora.")),
                    );
                }
                Some(q) => {
                    for (i, u) in q.iter().take(40).enumerate() {
                        pessoas = pessoas.child(self.ficha_x(
                            ("social_iq", i),
                            u,
                            false,
                            Some(so(AcaoSocial::VerUsuario(u.clone()))),
                            None,
                            v,
                            cx,
                        ));
                    }
                }
            }
            let mut mais = div().flex().flex_wrap().gap(px(8.0));
            match &parecidos {
                None => mais = mais.child(Self::girando(16.0, v)),
                Some(p) => {
                    for (i, (it, _)) in p.iter().take(30).enumerate() {
                        mais = mais.child(self.ficha_x(
                            ("social_ip", i),
                            it,
                            false,
                            Some(so(AcaoSocial::Item(it.clone()))),
                            None,
                            v,
                            cx,
                        ));
                    }
                }
            }
            return Self::painel(v)
                .flex_1()
                .min_w_0()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(voltar)
                        .child(tipo(div(), t().tipo.headline).truncate().child(item)),
                )
                .child(Self::rotulo_secao(tr!("Quem gosta"), v).px_0())
                .child(pessoas)
                .child(Self::rotulo_secao(tr!("Combina com"), v).px_0())
                .child(mais);
        }
        let global = self.social.recomendacoes.as_ref().is_some_and(|r| r.0);
        let seg_meu = self.ficha_slsk(
            "social_rec_meu",
            "user-round",
            tr!("Para mim"),
            !global,
            v,
            cx,
            so(AcaoSocial::Recomendacoes(false)),
        );
        let seg_rede = self.ficha_slsk(
            "social_rec_rede",
            "globe",
            tr!("Rede toda"),
            global,
            v,
            cx,
            so(AcaoSocial::Recomendacoes(true)),
        );
        let corpo = match &self.social.recomendacoes {
            None if self.social.pedindo_recomendacoes => div().py(px(12.0)).child(Self::girando(18.0, v)),
            None => tipo(div(), t().tipo.callout)
                .text_color(v.tenue())
                .child(if self.slsk.conectado() {
                    tr!("Adicione do que gosta para receber recomendações.")
                } else {
                    tr!("Conecte ao Soulseek para ver recomendações.")
                }),
            Some((_, itens)) if itens.is_empty() => tipo(div(), t().tipo.callout)
                .text_color(v.tenue())
                .child(tr!("Sem recomendações ainda: adicione mais do que gosta.")),
            Some((_, itens)) => {
                let itens = itens.clone();
                let maior = itens.iter().map(|(_, n)| n.unsigned_abs()).max().unwrap_or(1).max(1);
                let mut col = div().flex().flex_col().gap(px(2.0));
                for (i, (it, n)) in itens.iter().take(40).enumerate() {
                    col = col.child(self.linha_recomendacao(i, it, *n, maior, v, cx));
                }
                col
            }
        };
        Self::painel(v)
            .flex_1()
            .min_w_0()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico("sparkles", 16.0, v.ac()))
                    .child(tipo(div(), t().tipo.headline).flex_1().child(tr!("Recomendações")))
                    .child(seg_meu)
                    .child(seg_rede),
            )
            .child(corpo)
    }

    #[allow(clippy::too_many_arguments)]
    fn linha_recomendacao(
        &mut self,
        i: usize,
        item: &str,
        n: i32,
        maior: u32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_social_rc{i}");
        let h = self.v(&chave, 0.0);
        let it = item.to_owned();
        let it2 = item.to_owned();
        let fracao = (n.unsigned_abs() as f32 / maior as f32).clamp(0.04, 1.0);
        let gostar = (revelar(h) > 0.05).then(|| {
            self.mini_botao(
                ("social_rc_add", i),
                "thumbs-up",
                tr!("Também gosto"),
                false,
                v,
                cx,
                so(AcaoSocial::Item(it2.clone())),
            )
            .opacity(revelar(h))
        });
        div()
            .id(("social_rc", i))
            .h(px(36.0))
            .px(px(10.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .bg(v.ac_a(0.06 * h))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(v.texto())
                    .child(item.to_owned()),
            )
            .child(
                div()
                    .w(px(120.0))
                    .h(px(4.0))
                    .flex_none()
                    .rounded_full()
                    .bg(v.ac_a(0.10))
                    .child(div().h_full().w(relative(fracao)).rounded_full().bg(if n < 0 {
                        crate::acesso_ui::tom(VERMELHO)
                    } else {
                        v.ac_a(0.6)
                    })),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .w(px(32.0))
                    .text_right()
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(n.to_string()),
            )
            .when_some(gostar, |d, g| d.child(g))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&so(AcaoSocial::Item(it.clone())), w, cx)))
    }

    fn caixa_semelhantes(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let recarregar = self.mini_botao(
            ("social_sem_rec", 0),
            "refresh-cw",
            tr!("Procurar de novo"),
            false,
            v,
            cx,
            so(AcaoSocial::Semelhantes),
        );
        let corpo = match self.social.semelhantes.clone() {
            None => tipo(div(), t().tipo.callout)
                .text_color(v.tenue())
                .child(tr!("Pessoas com gostos parecidos aparecem aqui.")),
            Some(u) if u.is_empty() => tipo(div(), t().tipo.callout)
                .text_color(v.tenue())
                .child(tr!("Ninguém parecido conectado agora.")),
            Some(u) => {
                let maior = u.iter().map(|(_, n)| *n).max().unwrap_or(1).max(1);
                let mut col = div().flex().flex_col().gap(px(2.0));
                for (i, (nome, n)) in u.iter().take(30).enumerate() {
                    col = col.child(self.linha_semelhante(i, nome, *n, maior, v, cx));
                }
                col
            }
        };
        Self::painel(v)
            .w(px(360.0))
            .flex_none()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico("users", 16.0, v.ac()))
                    .child(tipo(div(), t().tipo.headline).flex_1().child(tr!("Pessoas parecidas")))
                    .child(recarregar),
            )
            .child(corpo)
    }

    #[allow(clippy::too_many_arguments)]
    fn linha_semelhante(
        &mut self,
        i: usize,
        nome: &str,
        n: u32,
        maior: u32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_social_sm{i}");
        let h = self.v(&chave, 0.0);
        let st = self.social.status.get(nome).copied();
        let (a, b) = (nome.to_owned(), nome.to_owned());
        let botoes = (revelar(h) > 0.05).then(|| {
            div()
                .flex()
                .gap(px(2.0))
                .opacity(revelar(h))
                .child(self.mini_botao(
                    ("social_sm_msg", i),
                    "message-circle",
                    tr!("Conversar"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::ConversarCom(a)),
                ))
                .child(self.mini_botao(
                    ("social_sm_ver", i),
                    "folder-open",
                    tr!("Ver arquivos e perfil"),
                    false,
                    v,
                    cx,
                    so(AcaoSocial::VerUsuario(b)),
                ))
        });
        let pontos = (n as f32 / maior as f32 * 5.0).round().clamp(1.0, 5.0) as usize;
        div()
            .id(("social_sm", i))
            .h(px(44.0))
            .px(px(8.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(10.0))
            .bg(v.ac_a(0.06 * h))
            .child(Self::avatar_status(nome, 30.0, st, v))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(v.texto())
                    .child(nome.to_owned()),
            )
            .when(botoes.is_none(), |d| {
                // afinidade em cinco pontinhos
                let mut p = div().flex().gap(px(3.0)).flex_none();
                for k in 0..5 {
                    p = p.child(
                        div()
                            .size(px(6.0))
                            .rounded_full()
                            .bg(if k < pontos { v.ac() } else { v.ac_a(0.15) }),
                    );
                }
                d.child(p)
            })
            .when_some(botoes, |d, b| d.child(b))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }
}
