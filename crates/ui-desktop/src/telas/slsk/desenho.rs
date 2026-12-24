//! Tela do Soulseek (R3.6): buscar, downloads, envios e usuários (navegar e perfil), e o diálogo
//! de entrar. Listas longas são virtuais; tudo que muda anda em mola.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use engine::soulseek::cliente::busca::Resultado;
use engine::soulseek::cliente::transferencia::{EstadoTransf, IdTransf};
use gpui_kit::{ElementId, uniform_list};

use crate::dialogos::ItemSuspenso;
use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::playlists::AcaoLista;
use crate::telas::slsk::{
    Aba, AcaoSlsk, LinhaRes, ListaUsuario, ModoBusca, Tom, bytes, plural, sem_perda, texto_conexao, texto_estado,
    velocidade,
};

fn s(a: AcaoSlsk) -> Acao {
    Acao::Slsk(a)
}

const ALTURA_RES: f32 = 40.0;
const ALTURA_TRANSF: f32 = 60.0;
const ALTURA_PASTA: f32 = 34.0;
const ALTURA_ARQ: f32 = 40.0;
/// estados: verde (bom), âmbar (andando), vermelho (falhou); os mesmos tons em todos os temas
pub(crate) const VERDE: Cor = [0.184, 0.702, 0.416, 1.0];
pub(crate) const AMBAR: Cor = [0.91, 0.64, 0.227, 1.0];
pub(crate) const VERMELHO: Cor = [0.898, 0.282, 0.302, 1.0];

pub(crate) fn cor_tom(t: Tom, v: &V) -> Hsla {
    match t {
        Tom::Bom => crate::acesso_ui::tom(VERDE),
        Tom::Andando => crate::acesso_ui::tom(AMBAR),
        Tom::Ruim => crate::acesso_ui::tom(VERMELHO),
        Tom::Neutro => v.tenue(),
    }
}

/// "3:05".
fn duracao(seg: u32) -> String {
    if seg == 0 {
        return String::new();
    }
    if seg >= 3600 {
        format!("{}:{:02}:{:02}", seg / 3600, (seg % 3600) / 60, seg % 60)
    } else {
        format!("{}:{:02}", seg / 60, seg % 60)
    }
}

/// Qualidade de um arquivo da lista de um usuário (pelos atributos).
fn qualidade_arq(nome: &str, attrs: &[(u32, u32)]) -> String {
    let at = |c: u32| attrs.iter().find(|(k, _)| *k == c).map(|(_, v)| *v).unwrap_or(0);
    let ext = nome.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_uppercase());
    let (kbps, taxa, bits) = (at(0), at(4), at(5));
    if bits > 0 && taxa > 0 {
        let khz = taxa as f64 / 1000.0;
        let khz = if (khz - khz.round()).abs() < 0.05 {
            format!("{}", khz.round() as u32)
        } else {
            format!("{khz:.1}").replace('.', i18n::virgula())
        };
        format!("{ext} {bits}/{khz}")
    } else if kbps > 0 {
        format!("{ext} {kbps}")
    } else {
        ext
    }
}

/// Último pedaço de um caminho com `\`.
fn ultimo(c: &str) -> &str {
    c.rsplit('\\').next().unwrap_or(c)
}

/// Os dois últimos pedaços ("Artista\Álbum"), que dizem mais que só o álbum.
fn dois_ultimos(c: &str) -> String {
    let mut it = c.rsplit('\\');
    match (it.next(), it.next()) {
        (Some(a), Some(b)) => format!("{b} › {a}"),
        (Some(a), None) => a.to_owned(),
        _ => String::new(),
    }
}

impl Casca {
    /// Há algo girando ou pulsando na tela do Soulseek (pede quadros).
    pub(crate) fn slsk_anima(&self) -> bool {
        if self.tela != Tela::Soulseek {
            return false;
        }
        let sl = &self.slsk;
        matches!(sl.estado, engine::soulseek::Estado::Conectando)
            || !sl.novos.is_empty()
            || sl.compartilhado.0
            || sl
                .buscas
                .get(sl.busca_sel)
                .is_some_and(|b| b.resultados.is_empty() && b.inicio.elapsed() < Duration::from_secs(20))
            || sl.usuarios.get(sl.usuario_sel).is_some_and(|u| {
                u.lista.is_none() && u.pedido_em.is_some_and(|t| t.elapsed() < Duration::from_secs(60))
            })
    }

    pub(crate) fn tela_soulseek(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let cfg = self.motor.config();
        let cfg = &cfg.soulseek;
        let sem_conta = cfg.usuario.trim().is_empty() || !self.motor.soulseek_tem_senha();
        let demo = matches!(&self.slsk.estado, engine::soulseek::Estado::Conectado { usuario, .. } if usuario == "ouvinte_exemplo");
        let topo = self.topo_slsk(
            tr!("Soulseek"),
            None,
            tr!("A rede de troca de música, dentro do player."),
            p,
            v,
            cx,
        );
        if sem_conta && !demo {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(topo)
                .child(Self::entrar(self.convite_slsk(v, cx), 2, p));
        }
        let abas = self.abas_slsk(v, cx);
        let k = self.v("slsk_entrada", 1.0).clamp(0.0, 1.0);
        let corpo = match self.slsk.aba {
            Aba::Buscar => self.aba_buscar(v, largura, cx),
            Aba::Downloads => self.aba_transferencias(false, v, cx),
            Aba::Envios => self.aba_transferencias(true, v, cx),
            Aba::Usuarios => self.aba_usuarios(v, largura, cx),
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
                    .relative()
                    .top(px(8.0 * (1.0 - k)))
                    .opacity(suave(0.0, 0.8, k) * suave(0.1, 0.9, p))
                    .child(corpo),
            )
    }

    // ------------------------------------------------------------------ topo

    pub(crate) fn topo_slsk(
        &mut self,
        titulo: &str,
        sub_conectado: Option<String>,
        sub_desconectado: &str,
        p: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let (mut texto, tom) = texto_conexao(&self.slsk.estado, self.slsk.conta_ativa);
        if let (engine::soulseek::Estado::Substituido, Some(p)) = (&self.slsk.estado, self.slsk.outro_programa) {
            texto = trf!("Conta em outro lugar: feche o {programa}", programa = p);
        }
        let conectado_ja = self.slsk.conectado();
        let sl = &self.slsk;
        let (esc, pastas, arquivos) = sl.compartilhado;
        let sub = if let (true, Some(x)) = (sl.conectado(), sub_conectado) {
            x
        } else if sl.conectado() {
            let comp = if esc {
                tr!("Lendo as pastas compartilhadas…").to_owned()
            } else if arquivos == 0 {
                tr!("Nada compartilhado ainda").to_owned()
            } else {
                trf!(
                    "Compartilhando {a0} em {a1}",
                    a0 = plural(arquivos as usize, tr!("arquivo"), tr!("arquivos")),
                    a1 = plural(pastas as usize, tr!("pasta"), tr!("pastas"))
                )
            };
            let (dl, up) = (sl.velocidade(false), sl.velocidade(true));
            if dl + up > 0 {
                format!("{comp} · ↓ {} · ↑ {}", velocidade(dl), velocidade(up))
            } else {
                comp
            }
        } else {
            sub_desconectado.to_owned()
        };
        // ponto de estado: pulsa enquanto conecta
        let pulso = if tom == Tom::Andando { pulso_lento() } else { 1.0 };
        let cor_ponto = cor_tom(tom, v);
        let ponto = div()
            .relative()
            .size(px(10.0))
            .flex_none()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .bg(cor_ponto)
                    .opacity(0.25 + 0.35 * pulso),
            )
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(2.0))
                    .size(px(6.0))
                    .rounded_full()
                    .bg(cor_ponto),
            );
        let ausente = sl.conectado() && self.motor.config().soulseek.ausente;
        let cor_ponto = if ausente {
            crate::acesso_ui::tom(AMBAR)
        } else {
            cor_ponto
        };
        let ponto = if ausente {
            div().size(px(10.0)).flex_none().rounded_full().bg(cor_ponto)
        } else {
            ponto
        };
        let texto = if ausente {
            trf!("{texto} · ausente", texto = texto)
        } else {
            texto
        };
        let h_pil = self.v("h_slsk_pilula", 0.0);
        let pilula = tipo(div(), t().tipo.callout)
            .id("slsk_pilula")
            .h(px(36.0))
            .px(px(14.0))
            .rounded_full()
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(10.0))
            .max_w(px(420.0))
            .min_w_0()
            .flex_shrink(1.0)
            .child(ponto)
            // sem espaço, o texto encolhe com "…" (o ponto de estado e o ícone ficam)
            .child(div().min_w_0().truncate().text_color(v.texto()).child(texto))
            .when(conectado_ja, |d| {
                d.cursor_pointer()
                    .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.06 * h_pil)))
                    .child(ico(if ausente { "sun" } else { "moon" }, 13.0, v.tenue()))
                    .tooltip(move |w, cx| {
                        Tooltip::new(if ausente {
                            tr!("Voltar a ficar disponível")
                        } else {
                            tr!("Ficar ausente")
                        })
                        .build(w, cx)
                    })
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_slsk_pilula", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(|me, _, w, cx| {
                        me.executar(
                            &s(AcaoSlsk::Cfg(crate::telas::slsk::cfg::AcaoCfg::AlternarAusente)),
                            w,
                            cx,
                        )
                    }))
            });
        let conectado = sl.conectado();
        let andando = matches!(
            sl.estado,
            engine::soulseek::Estado::Conectando | engine::soulseek::Estado::Esperando { .. }
        );
        let botao = if conectado || andando {
            self.botao(
                "slsk_desconectar",
                Some("log-out"),
                if andando { tr!("Parar") } else { tr!("Desconectar") },
                false,
                v,
                cx,
                s(AcaoSlsk::Desconectar),
            )
        } else {
            self.botao(
                "slsk_conectar",
                Some("plug"),
                tr!("Conectar"),
                true,
                v,
                cx,
                s(AcaoSlsk::Conectar),
            )
        };
        Self::entrar(
            div()
                .flex()
                .items_end()
                .justify_between()
                .flex_wrap()
                .gap(px(16.0))
                .pb(px(18.0))
                .child(Self::cabecalho_flex(titulo, &sub, v))
                .child(div().flex().items_center().gap(px(10.0)).child(pilula).child(botao)),
            0,
            p,
        )
    }

    /// Sem conta: o convite para entrar, com o que esperar.
    fn convite_slsk(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let criar = self.botao(
            "slsk_criar",
            Some("user-plus"),
            tr!("Criar conta"),
            true,
            v,
            cx,
            s(AcaoSlsk::CriarConta),
        );
        let entrar = self.botao(
            "slsk_entrar",
            Some("plug"),
            tr!("Já tenho conta"),
            false,
            v,
            cx,
            s(AcaoSlsk::Entrar),
        );
        let ajuda = self.link_ajuda("slsk_ajuda", crate::telas::guia::Topico::Soulseek, v, cx);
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
                    "radio",
                    tr!("Entre no Soulseek"),
                    tr!("busque, baixe e compartilhe música com quem gosta do mesmo"),
                    v,
                ))
                .child(item(
                    "user-round",
                    tr!("Uma conta, sem cadastro"),
                    tr!("Escolha um nome livre e uma senha: o Soulseek cria a conta no primeiro login."),
                    v,
                ))
                .child(item(
                    "hard-drive",
                    tr!("Compartilhar é o combinado"),
                    tr!("Quem compartilha recebe mais. A pasta da coleção já é compartilhada, só com as músicas e o que acompanha os discos."),
                    v,
                ))
                .child(item(
                    "shield",
                    tr!("A senha fica neste computador"),
                    tr!("Num arquivo à parte, fora da configuração e dos registros."),
                    v,
                ))
                .child(
                    div()
                        .pt(px(4.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(criar)
                        .child(entrar)
                        .child(div().flex_1())
                        .child(ajuda),
                ),
        )
    }

    fn abas_slsk(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        const W: f32 = 148.0;
        let i_sel = Aba::TODAS.iter().position(|a| *a == self.slsk.aba).unwrap_or(0) as f32;
        self.alvo("slsk_aba", "smooth", i_sel);
        let x = self.v("slsk_aba", i_sel);
        let sl = &self.slsk;
        let contagem = |a: Aba| -> usize {
            match a {
                Aba::Buscar => sl.buscas.len(),
                Aba::Downloads => sl.downloads.values().filter(|t| !t.estado.terminada()).count(),
                Aba::Envios => sl.envios.values().filter(|t| !t.estado.terminada()).count(),
                Aba::Usuarios => sl.usuarios.len(),
            }
        };
        let contagens: Vec<usize> = Aba::TODAS.iter().map(|a| contagem(*a)).collect();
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
        for (i, a) in Aba::TODAS.into_iter().enumerate() {
            let sel = a == self.slsk.aba;
            let h = self.v(&format!("h_slsk_aba{i}"), 0.0);
            let cor_t = if sel {
                v.texto()
            } else {
                hsla(cor::misturar(v.p.text_muted, v.p.text, h))
            };
            let n = contagens[i];
            fila = fila.child(
                tipo(div(), t().tipo.callout)
                    .id(("slsk_aba", i))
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
                        d.child(
                            tipo(div(), t().tipo.micro)
                                .min_w(px(20.0))
                                .h(px(18.0))
                                .px(px(6.0))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(if sel { v.ac() } else { v.ac_a(0.14) })
                                .text_color(if sel { V::h(v.sobre) } else { v.ac() })
                                .font_features(tnum())
                                .child(formatar_num(n as u64)),
                        )
                    })
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("h_slsk_aba{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&s(AcaoSlsk::Aba(a)), w, cx))),
            );
        }
        fila
    }

    // ------------------------------------------------------------------ peças

    /// Botãozinho redondo de ação numa linha (dica no hover).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mini_botao(
        &mut self,
        id: (&'static str, usize),
        icone: &'static str,
        dica: &'static str,
        destaque: bool,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
        let chave = format!("h_{}{}", id.0, id.1);
        let h = self.v(&chave, 0.0);
        let cor_i = if destaque || h > 0.01 {
            hsla(cor::misturar(
                v.p.text_muted,
                v.acento,
                0.4 + 0.6 * h.max(if destaque { 1.0 } else { 0.0 }),
            ))
        } else {
            v.fraco()
        };
        div()
            .id(ElementId::from(id))
            .size(px(30.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(v.ac_a(0.06 + 0.10 * h))
            .child(ico(icone, 15.0, cor_i))
            .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
            .botao_a11y(dica)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(&acao, w, cx);
            }))
    }

    /// Ficha liga/desliga (filtros rápidos).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ficha_slsk(
        &mut self,
        id: &'static str,
        icone: &'static str,
        rotulo: &str,
        ligada: bool,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
        let h = self.v(&format!("h_{id}"), 0.0);
        let k_chave = format!("k_{id}");
        self.alvo(&k_chave, "snappy", if ligada { 1.0 } else { 0.0 });
        let k = self.v(&k_chave, if ligada { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
        let fundo = cor::misturar(v.p.surface_raised, v.acento, 0.06 * h + 0.16 * k);
        let frente = hsla(cor::misturar(v.p.text_muted, v.acento, k));
        tipo(div(), t().tipo.callout)
            .id(id)
            .h(px(32.0))
            .px(px(12.0))
            .rounded_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .bg(hsla(fundo))
            .border_1()
            .border_color(hsla(cor::misturar(v.p.outline, v.acento, 0.6 * k)))
            .text_color(frente)
            .font_weight(peso(if ligada { 600.0 } else { 500.0 }))
            .child(ico(if ligada { "check" } else { icone }, 14.0, frente))
            .child(rotulo.to_owned())
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    pub(crate) fn campo_slsk(
        ent: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
        icone: &str,
        v: &V,
    ) -> Div {
        div()
            .h(px(alvo(40.0)))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(ico(icone, 16.0, v.tenue()))
            .child(div().flex_1().min_w_0().child(Entrada::nova(ent, v).limpavel()))
    }

    /// Estado vazio no meio da área: ícone num círculo, título, texto e um botão opcional.
    pub(crate) fn vazio_slsk(
        icone: &str,
        titulo: &str,
        texto: &str,
        girando: bool,
        extra: Option<AnyElement>,
        v: &V,
    ) -> Div {
        let simbolo = if girando {
            Self::girando(22.0, v).into_any_element()
        } else {
            ico(icone, 22.0, v.ac()).into_any_element()
        };
        div()
            .size_full()
            .pt(px(56.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .size(px(56.0))
                    .rounded_full()
                    .bg(v.ac_a(0.10))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(simbolo),
            )
            .child(tipo(div(), t().tipo.headline).child(titulo.to_owned()))
            .child(
                tipo(div(), t().tipo.callout)
                    .max_w(px(460.0))
                    .text_center()
                    .text_color(v.fraco())
                    .child(texto.to_owned()),
            )
            .when_some(extra, |d, e| d.child(div().pt(px(6.0)).child(e)))
    }

    // ------------------------------------------------------------------ buscar

    fn aba_buscar(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let modos = [
            (ModoBusca::Rede, "globe", tr!("Rede")),
            (ModoBusca::Amigos, "users", tr!("Amigos")),
            (ModoBusca::Usuario, "user-round", tr!("Usuário")),
        ];
        let i_modo = modos.iter().position(|m| m.0 == self.slsk.modo_busca).unwrap_or(0);
        let opcoes: Vec<(&'static str, &'static str)> = modos.iter().map(|m| (m.1, m.2)).collect();
        let acoes = modos.iter().map(|m| s(AcaoSlsk::ModoBusca(m.0))).collect();
        let seg = self.segmentos("slsk_modo", &opcoes, i_modo, 104.0, acoes, v, cx);
        let buscar = self.botao(
            "slsk_buscar",
            Some("search"),
            tr!("Buscar"),
            true,
            v,
            cx,
            s(AcaoSlsk::Buscar),
        );
        let buscar = if self.slsk.conectado() {
            buscar.into_any_element()
        } else {
            Self::desligado("slsk_buscar_off", buscar, tr!("Conecte ao Soulseek para buscar")).into_any_element()
        };
        let campo = Self::campo_slsk(&self.slsk.campo_busca, "search", v);
        let campo = self.guia_alvo("slsk_campo", campo, v, cx);
        let mut barra = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            // a sintaxe fica na dica (no campo ela cortava o texto em idiomas longos)
            .child(
                div()
                    .id("slsk_campo_sintaxe")
                    .flex_1()
                    .min_w_0()
                    .child(campo)
                    .tooltip(|w, cx| Tooltip::new(tr!("-palavra tira, *parte casa o fim")).build(w, cx)),
            );
        if self.slsk.modo_busca == ModoBusca::Usuario {
            barra = barra.child(
                div()
                    .w(px(200.0))
                    .child(Self::campo_slsk(&self.slsk.campo_usuario, "user-round", v)),
            );
        }
        let n_desejos = self.motor.config().soulseek.busca.desejos.len();
        let rotulo = if n_desejos == 0 {
            tr!("Wishlist").to_owned()
        } else {
            trf!("Wishlist · {n_desejos}", n_desejos = n_desejos)
        };
        let wish = self.ficha_slsk(
            "slsk_wish",
            "star",
            &rotulo,
            self.slsk.ver_desejos,
            v,
            cx,
            s(AcaoSlsk::VerDesejos),
        );
        barra = barra.child(seg).child(buscar).child(wish.h(px(40.0)));

        let corpo = if self.slsk.ver_desejos {
            self.painel_desejos(v, cx).into_any_element()
        } else if self.slsk.buscas.is_empty() {
            self.busca_vazia(v, cx).into_any_element()
        } else {
            let chips = self.chips_buscas(v, cx);
            let res = self.resultados(v, largura, cx);
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(chips)
                .child(res)
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(barra)
            .child(corpo)
    }

    fn busca_vazia(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let historico: Vec<String> = self
            .motor
            .config()
            .soulseek
            .busca
            .historico
            .iter()
            .take(10)
            .cloned()
            .collect();
        let dicas = div().flex().flex_wrap().justify_center().gap(px(8.0)).children(
            [
                (tr!("-ao vivo"), tr!("tira o que tem a palavra")),
                ("*mix", tr!("casa o fim da palavra")),
                (tr!("\"lado b\""), tr!("frase exata")),
            ]
            .into_iter()
            .map(|(k, txt)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(Self::kbd(k, v))
                    .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(txt))
            }),
        );
        let ajuda = self.link_ajuda("slsk_busca_ajuda", crate::telas::guia::Topico::Resultados, v, cx);
        let mut d = div().flex_1().flex().flex_col().items_center().child(Self::vazio_slsk(
            "search",
            tr!("O que você quer ouvir?"),
            tr!("A busca vai para a rede inteira; as respostas chegam aos poucos, por até um minuto."),
            false,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.0))
                    .child(dicas)
                    .child(ajuda)
                    .into_any_element(),
            ),
            v,
        ));
        if !historico.is_empty() {
            let mut fila = div().flex().flex_wrap().justify_center().gap(px(8.0)).max_w(px(640.0));
            for (i, h) in historico.into_iter().enumerate() {
                let chave = format!("h_slsk_hist{i}");
                let hv = self.v(&chave, 0.0);
                let termo = h.clone();
                fila = fila.child(
                    tipo(div(), t().tipo.callout)
                        .id(("slsk_hist", i))
                        .h(px(30.0))
                        .px(px(12.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.08 * hv)))
                        .border_1()
                        .border_color(v.borda())
                        .text_color(v.texto())
                        .child(ico("history", 13.0, v.tenue()))
                        .child(h)
                        .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                            me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |me, _, w, cx| {
                            me.executar(&s(AcaoSlsk::BuscarTermo(termo.clone())), w, cx)
                        })),
                );
            }
            d = d
                .child(
                    tipo(div(), t().tipo.micro)
                        .pt(px(28.0))
                        .pb(px(8.0))
                        .text_color(v.tenue())
                        .child(tr!("BUSCAS RECENTES")),
                )
                .child(fila);
        }
        d
    }

    /// A wishlist: o que buscar sozinho, de tempos em tempos (o servidor dá o intervalo).
    fn painel_desejos(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let desejos = self.motor.config();
        let desejos = &desejos.soulseek.busca.desejos;
        let intervalo = self.slsk.intervalo_desejos;
        let guardar = self.botao(
            "slsk_wish_add",
            Some("star-plus"),
            tr!("Guardar"),
            true,
            v,
            cx,
            s(AcaoSlsk::AdicionarDesejo),
        );
        let topo = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Self::campo_slsk(&self.slsk.campo_desejo, "star", v)),
            )
            .child(guardar);
        let explica = match intervalo {
            0 => tr!("Cada item é buscado sozinho, um por vez, quando o Soulseek está conectado. Quando aparece algo novo, o app avisa; “Buscar agora” mostra os resultados.").to_owned(),
            m => trf!("Cada item é buscado sozinho, um a cada {m} min, em rodízio. Quando aparece algo novo, o app avisa; “Buscar agora” mostra os resultados.", m = m),
        };
        let mut corpo = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(topo)
            .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(explica));
        if desejos.is_empty() {
            return corpo.child(Self::vazio_slsk(
                "star",
                tr!("Nada na wishlist ainda"),
                tr!("Guarde o que você procura e não acha: o app busca sozinho e avisa quando aparecer. A estrela numa busca aberta também guarda."),
                false,
                None,
                v,
            ));
        }
        let p = self.v("slsk_entrada", 1.0);
        let mut lista = div()
            .id("slsk_wish_lista")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .overflow_y_scroll();
        for (i, d) in desejos.iter().enumerate() {
            let achados = self
                .slsk
                .buscas
                .iter()
                .find(|b| b.termo == d.termo && b.modo == engine::soulseek::Modo::Desejo)
                .map(|b| b.resultados.len());
            let sub = match (d.adicionado, achados) {
                (0, Some(n)) => trf!(
                    "{a0} na última busca",
                    a0 = plural(n, tr!("resultado"), tr!("resultados"))
                ),
                (a, Some(n)) => trf!(
                    "Guardado {a0} · {a1} na última busca",
                    a0 = crate::telas::social::ha_quanto(a),
                    a1 = plural(n, tr!("resultado"), tr!("resultados"))
                ),
                (0, None) => tr!("Ainda não buscado nesta sessão").to_owned(),
                (a, None) => trf!(
                    "Guardado {a0} · ainda não buscado nesta sessão",
                    a0 = crate::telas::social::ha_quanto(a)
                ),
            };
            let chave = format!("h_slsk_wish{i}");
            let h = self.v(&chave, 0.0);
            let buscar = self.mini_botao(
                ("slsk_wish_buscar", i),
                "search",
                tr!("Buscar agora"),
                true,
                v,
                cx,
                s(AcaoSlsk::BuscarDesejo(d.termo.clone())),
            );
            let tirar = self.mini_botao(
                ("slsk_wish_x", i),
                "x",
                tr!("Tirar da wishlist"),
                false,
                v,
                cx,
                s(AcaoSlsk::RemoverDesejo(d.termo.clone())),
            );
            let entra = (p * 1.4 - i as f32 * 0.08).clamp(0.0, 1.0);
            lista = lista.child(
                div()
                    .id(("slsk_wish", i))
                    .min_h(px(56.0))
                    .px(px(14.0))
                    .py(px(8.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.05 * h)))
                    .border_1()
                    .border_color(v.borda())
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .opacity(entra)
                    .mt(px(8.0 * (1.0 - entra)))
                    .child(
                        div()
                            .size(px(34.0))
                            .flex_none()
                            .rounded_full()
                            .bg(v.ac_a(0.12 + 0.08 * h))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico("star-fill", 16.0, v.ac())),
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
                                    .font_weight(peso(560.0))
                                    .truncate()
                                    .child(d.termo.clone()),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .text_color(v.fraco())
                                    .truncate()
                                    .child(sub),
                            ),
                    )
                    .child(buscar)
                    .child(tirar)
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    })),
            );
        }
        corpo = corpo.child(div().flex_1().min_h_0().child(lista));
        corpo
    }

    fn chips_buscas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let mut fila = div().flex().flex_wrap().gap(px(8.0));
        let n = self.slsk.buscas.len();
        for i in 0..n {
            let b = &self.slsk.buscas[i];
            let sel = i == self.slsk.busca_sel;
            let procurando =
                b.resultados.is_empty() && b.inicio.elapsed() < Duration::from_secs(20) && b.falhou.is_none();
            let termo = b.termo.clone();
            let total = b.resultados.len();
            let modo = match &b.modo {
                engine::soulseek::Modo::Usuario(u) => Some(format!("em {u}")),
                engine::soulseek::Modo::Amigos => Some("amigos".into()),
                engine::soulseek::Modo::Desejo => Some("wishlist".into()),
                _ => None,
            };
            let guardada = self
                .motor
                .config()
                .soulseek
                .busca
                .desejos
                .iter()
                .any(|d| d.termo == termo);
            let chave = format!("h_slsk_chip{i}");
            let h = self.v(&chave, 0.0);
            let fundo = if sel {
                cor::misturar(v.p.surface_raised, v.acento, 0.16)
            } else {
                cor::misturar(v.p.surface_raised, v.acento, 0.06 * h)
            };
            let fechar = self.mini_botao(
                ("slsk_chip_x", i),
                "x",
                tr!("Fechar esta busca"),
                false,
                v,
                cx,
                s(AcaoSlsk::FecharBusca(i)),
            );
            let estrela = sel.then(|| {
                self.mini_botao(
                    ("slsk_chip_wish", i),
                    if guardada { "star-fill" } else { "star" },
                    if guardada {
                        tr!("Tirar da wishlist")
                    } else {
                        tr!("Guardar na wishlist: buscada sozinha de tempos em tempos")
                    },
                    guardada,
                    v,
                    cx,
                    s(AcaoSlsk::GuardarBusca(i)),
                )
            });
            fila = fila.child(
                tipo(div(), t().tipo.callout)
                    .id(("slsk_chip", i))
                    .h(px(36.0))
                    .pl(px(14.0))
                    .pr(px(4.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .bg(hsla(fundo))
                    .border_1()
                    .border_color(if sel { v.ac_a(0.5) } else { v.borda() })
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(if procurando {
                        Self::girando(14.0, v).into_any_element()
                    } else {
                        ico("search", 14.0, if sel { v.ac() } else { v.tenue() }).into_any_element()
                    })
                    .child(div().max_w(px(220.0)).truncate().child(termo))
                    .when_some(modo, |d, m| {
                        d.child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(m))
                    })
                    .child(
                        tipo(div(), t().tipo.micro)
                            .px(px(7.0))
                            .h(px(18.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .bg(v.ac_a(if sel { 0.22 } else { 0.10 }))
                            .text_color(if sel { v.texto() } else { v.ac() })
                            .font_features(tnum())
                            .child(formatar_num(total as u64)),
                    )
                    .when_some(estrela, |d, e| d.child(e.size(px(26.0))))
                    .child(fechar.size(px(26.0)))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&s(AcaoSlsk::SelBusca(i)), w, cx))),
            );
        }
        fila
    }

    fn resultados(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let filtro = self.slsk.filtro.read(cx).value().to_string();
        let sel = self.slsk.busca_sel.min(self.slsk.buscas.len().saturating_sub(1));
        let (linhas, total, usuarios, rapidos, falhou, idade) = {
            let sem_privados = !self.motor.config().soulseek.busca.mostrar_privados;
            let b = &mut self.slsk.buscas[sel];
            b.rapidos.sem_privados = sem_privados;
            let l = b.linhas(&filtro);
            (
                l,
                b.resultados.len(),
                b.usuarios,
                b.rapidos,
                b.falhou.clone(),
                b.inicio.elapsed(),
            )
        };
        let n_pastas = linhas.iter().filter(|l| matches!(l, LinhaRes::Pasta { .. })).count();
        let n_arq: usize = linhas
            .iter()
            .map(|l| match l {
                LinhaRes::Pasta { arquivos, .. } => *arquivos,
                LinhaRes::Arquivo(_) => 0,
            })
            .sum();
        let resumo = if total == 0 {
            String::new()
        } else if n_arq == total {
            trf!(
                "{arquivos} de {usuarios} em {pastas}",
                arquivos = plural(total, tr!("arquivo"), tr!("arquivos")),
                usuarios = plural(usuarios, tr!("usuário"), tr!("usuários")),
                pastas = plural(n_pastas, tr!("pasta"), tr!("pastas"))
            )
        } else {
            trf!(
                "{a0} de {a1} · {a2}",
                a0 = formatar_num(n_arq as u64),
                a1 = formatar_num(total as u64),
                a2 = plural(n_pastas, tr!("pasta"), tr!("pastas"))
            )
        };
        let f1 = self.ficha_slsk(
            "slsk_f_sp",
            "audio-waveform",
            tr!("Sem perda"),
            rapidos.sem_perda,
            v,
            cx,
            s(AcaoSlsk::AlternarSemPerda),
        );
        let f2 = self.ficha_slsk(
            "slsk_f_vaga",
            "users",
            tr!("Sem fila"),
            rapidos.vaga_livre,
            v,
            cx,
            s(AcaoSlsk::AlternarVagaLivre),
        );
        let f_q = self.ficha_slsk(
            "slsk_f_q",
            "arrow-down-wide-narrow",
            tr!("Melhor qualidade primeiro"),
            rapidos.por_qualidade,
            v,
            cx,
            s(AcaoSlsk::AlternarQualidade),
        );
        let repetir = self.mini_botao(
            ("slsk_repetir", sel),
            "refresh-cw",
            tr!("Buscar de novo"),
            false,
            v,
            cx,
            s(AcaoSlsk::RepetirBusca(sel)),
        );
        let n_av = self.slsk.buscas[sel].filtros.ativos();
        let rot_av = if n_av == 0 {
            tr!("Filtros").to_owned()
        } else {
            trf!("Filtros · {n_av}", n_av = n_av)
        };
        let f3 = self.ficha_slsk(
            "slsk_f_av",
            "sliders-horizontal",
            &rot_av,
            self.slsk.ver_filtros || n_av > 0,
            v,
            cx,
            s(AcaoSlsk::VerFiltros),
        );
        // sem espaço, as fichas de filtro quebram linha em vez de passar da borda
        let barra = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(240.0))
                    .flex_shrink(1.0)
                    .min_w(px(t().medida("label-min")))
                    .child(Self::campo_slsk(&self.slsk.filtro, "list-filter", v)),
            )
            .child(f_q)
            .child(f1)
            .child(f2)
            .child(f3)
            .child(div().flex_1())
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(resumo),
            )
            .child(repetir);
        self.alvo(
            "slsk_painel_filtros",
            "smooth",
            if self.slsk.ver_filtros { 1.0 } else { 0.0 },
        );
        let k_av = self.v("slsk_painel_filtros", 0.0).clamp(0.0, 1.0);
        let painel = (k_av > 0.01).then(|| self.painel_filtros(sel, k_av, v, cx));
        let corpo = if total == 0 {
            let (icone, titulo, texto, gira) = if let Some(m) = falhou {
                ("circle-alert", tr!("A busca não saiu").to_owned(), m, false)
            } else if idade < Duration::from_secs(20) {
                (
                    "search",
                    tr!("Perguntando à rede…").to_owned(),
                    tr!("Cada usuário responde quando pode; os primeiros resultados costumam chegar em segundos.")
                        .to_owned(),
                    true,
                )
            } else if self.slsk.buscas_paradas {
                (
                    "shield-alert",
                    tr!("O Soulseek parou de responder às suas buscas").to_owned(),
                    tr!("Buscas que antes achavam coisas voltaram vazias várias vezes seguidas. O servidor costuma segurar as buscas de uma conta por um tempo depois de muitas em pouco tempo. Pausei as buscas automáticas; espere algumas horas e tente de novo.")
                        .to_owned(),
                    false,
                )
            } else if matches!(self.slsk.porta, Some(Err(_))) {
                (
                    "search-x",
                    tr!("Ninguém respondeu").to_owned(),
                    tr!("Tente menos palavras, outra grafia ou sem o ano. A sua porta de escuta está fechada, então só respondem os usuários com a porta deles aberta: chegam menos resultados.")
                        .to_owned(),
                    false,
                )
            } else {
                (
                    "search-x",
                    tr!("Ninguém respondeu").to_owned(),
                    tr!("Tente menos palavras, outra grafia ou sem o ano. Respostas atrasadas ainda podem chegar.")
                        .to_owned(),
                    false,
                )
            };
            let texto = if icone == "search-x" {
                let dica = tr!(
                    "A rede também ignora o nome de alguns artistas: nesse caso, procure só pelo nome da música ou do álbum."
                );
                format!("{texto} {dica}")
            } else {
                texto
            };
            let extra = (!gira).then(|| {
                let repetir = self.botao(
                    "slsk_repetir_vazio",
                    Some("refresh-cw"),
                    tr!("Buscar de novo"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::RepetirBusca(sel)),
                );
                let rede = self.botao(
                    "slsk_ver_rede",
                    Some("globe"),
                    tr!("Conferir a rede"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::VerRede),
                );
                div().flex().gap(px(10.0)).child(repetir).child(rede).into_any_element()
            });
            Self::vazio_slsk(icone, &titulo, &texto, gira, extra, v).into_any_element()
        } else if linhas.is_empty() {
            Self::vazio_slsk(
                "list-filter",
                tr!("Nada com esse filtro"),
                tr!("Os resultados continuam aqui; afrouxe o filtro ou desligue as fichas."),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            let cab = Self::cab_resultados(v);
            let lista = self.lista_resultados(linhas, largura, v, cx);
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(cab)
                .child(div().flex_1().min_h_0().pt(px(2.0)).child(lista))
                .into_any_element()
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(barra)
            .when_some(painel, |d, p| d.child(p))
            .child(corpo)
    }

    /// Filtros avançados da busca aberta, na sintaxe do Nicotine+. Valem enquanto se digita.
    fn painel_filtros(&mut self, sel: usize, k: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let f = self.slsk.buscas[sel].filtros.clone();
        let c = self.motor.config();
        let c = &c.soulseek.busca;
        let padrao = c.filtros_ligados && c.filtros_padrao == f && f.ativos() > 0;
        use crate::telas::slsk::CampoFiltro as C;
        let campos = self.slsk.campos_filtro.clone();
        let celula = |campo: C, v: &V| {
            let e = campos.iter().find(|(c, _)| *c == campo).map(|(_, e)| e.clone());
            let ativo = !campo.ler(&f).trim().is_empty();
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    tipo(div(), t().tipo.micro)
                        .text_color(if ativo { v.ac() } else { v.tenue() })
                        .child(campo.rotulo().to_uppercase()),
                )
                .when_some(e, |d, e| {
                    d.child(
                        Self::campo_slsk(&e, "list-filter", v)
                            .h(px(36.0))
                            .border_color(if ativo { v.ac_a(0.5) } else { v.borda() }),
                    )
                })
        };
        let linha = |cs: &[C], v: &V| div().flex().gap(px(10.0)).children(cs.iter().map(|c| celula(*c, v)));
        let grade = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(linha(&[C::Incluir, C::Excluir, C::Tipo], v))
            .child(linha(&[C::Tamanho, C::Bitrate, C::Duracao, C::Pais], v));
        let limpar = self.botao(
            "slsk_f_limpar",
            Some("x"),
            tr!("Limpar"),
            false,
            v,
            cx,
            s(AcaoSlsk::LimparFiltros),
        );
        let sempre = self.ficha_slsk(
            "slsk_f_padrao",
            "pin",
            tr!("Usar em toda busca"),
            padrao,
            v,
            cx,
            s(AcaoSlsk::FiltrosPadrao),
        );
        let ajuda = tr!(
            "Com e Sem: palavras ou expressão regular. Números: >, >=, <, <=, = e !, vários de uma vez. Tamanho em k, m, g (sem unidade: MiB). Duração em m:ss. País: códigos, !XX tira. Tipo: extensões ou audio, imagem, video."
        );
        div()
            .p(px(14.0))
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .opacity(k)
            .mt(px(-8.0 * (1.0 - k)))
            .child(grade)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .flex_1()
                            .min_w_0()
                            .text_color(v.fraco())
                            .child(ajuda),
                    )
                    .child(sempre)
                    .child(limpar),
            )
    }

    fn cab_resultados(v: &V) -> Div {
        let col = |t_: &'static str, w: f32, direita: bool| {
            tipo(div(), t().tipo.micro)
                .w(px(w))
                .flex_none()
                .text_color(v.tenue())
                .when(direita, |d| d.flex().justify_end())
                .child(t_)
        };
        div()
            .h(px(28.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .child(div().w(px(20.0)))
            .child(
                tipo(div(), t().tipo.micro)
                    .flex_1()
                    .text_color(v.tenue())
                    .child(tr!("ARQUIVO")),
            )
            .child(col(tr!("QUALIDADE"), 104.0, false))
            .child(col(tr!("DURAÇÃO"), 56.0, true))
            .child(col(tr!("TAMANHO"), 72.0, true))
            .child(col(tr!("USUÁRIO"), 190.0, false))
            .child(div().w(px(66.0)))
    }

    fn lista_resultados(
        &mut self,
        linhas: Rc<Vec<LinhaRes>>,
        _largura: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vv = *v;
        // o que já está nos downloads (usuário, caminho) → estado
        let baixando: Rc<HashMap<(String, String), EstadoTransf>> = Rc::new(
            self.slsk
                .downloads
                .values()
                .map(|t| ((t.usuario.clone(), t.caminho.clone()), t.estado.clone()))
                .collect(),
        );
        uniform_list(
            "slsk_resultados",
            linhas.len(),
            cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                r.map(|i| me.linha_resultado(i, &linhas[i], &baixando, &vv, cx).into_any_element())
                    .collect()
            }),
        )
        .track_scroll(&self.rolagem("slsk_resultados"))
        .size_full()
        .into_any_element()
    }

    fn linha_resultado(
        &mut self,
        i: usize,
        linha: &LinhaRes,
        baixando: &HashMap<(String, String), EstadoTransf>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let sel = self.slsk.busca_sel;
        let Some(b) = self.slsk.buscas.get(sel) else {
            return div().id(("slsk_res", i));
        };
        let chave = format!("h_slsk_res{i}");
        let h = self.v(&chave, 0.0);
        let base = div()
            .id(("slsk_res", i))
            .w_full()
            .h(px(alvo(ALTURA_RES)))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .rounded(px(t().raio.medium))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }));
        // botão direito: baixar o arquivo, o álbum (a pasta inteira) ou ver o que a pessoa tem
        let (menu_usuario, menu_pasta, menu_arquivo) = match linha {
            LinhaRes::Pasta { usuario, pasta, .. } => (usuario.clone(), pasta.clone(), None),
            LinhaRes::Arquivo(ri) => {
                let r: &Resultado = &b.resultados[*ri];
                (
                    r.usuario.clone(),
                    r.pasta().to_owned(),
                    Some((*ri, r.nome().to_owned())),
                )
            }
        };
        let base = base.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |me, e: &MouseDownEvent, _, cx| {
                let mut itens = Vec::new();
                if let Some((ri, nome)) = &menu_arquivo {
                    itens.push(ItemSuspenso::novo(
                        "download",
                        trf!("Baixar “{nome}”", nome = nome),
                        s(AcaoSlsk::BaixarResultado(*ri)),
                    ));
                }
                itens.push(ItemSuspenso::novo(
                    "disc-album",
                    tr!("Baixar o álbum (a pasta inteira)"),
                    s(AcaoSlsk::BaixarPastaResultado(menu_usuario.clone(), menu_pasta.clone())),
                ));
                let mut ver = ItemSuspenso::novo(
                    "folder-search",
                    trf!("Ver os arquivos de {menu_usuario}", menu_usuario = menu_usuario),
                    s(AcaoSlsk::Navegar(menu_usuario.clone())),
                );
                ver.separador_antes = true;
                itens.push(ver);
                me.abrir_suspenso(itens, f32::from(e.position.x), f32::from(e.position.y), 300.0);
                cx.notify();
            }),
        );
        match linha {
            LinhaRes::Pasta {
                usuario,
                pasta,
                arquivos,
                bytes: tam,
                primeiro,
            } => {
                let r: &Resultado = &b.resultados[*primeiro];
                let recolhida = b.recolhidas.contains(&(usuario.clone(), pasta.clone()));
                let (vaga, vel, fila) = (r.vaga_livre, r.velocidade, r.fila);
                let (u1, p1) = (usuario.clone(), pasta.clone());
                let (u2, p2) = (usuario.clone(), pasta.clone());
                let u3 = usuario.clone();
                let baixar = self.mini_botao(
                    ("slsk_res_bp", i),
                    "download",
                    tr!("Baixar a pasta inteira"),
                    true,
                    v,
                    cx,
                    s(AcaoSlsk::BaixarPastaResultado(u2, p2)),
                );
                let navegar = self.mini_botao(
                    ("slsk_res_nav", i),
                    "folder-search",
                    tr!("Ver os arquivos deste usuário"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::Navegar(u3)),
                );
                let usuario_el = self.celula_usuario(usuario, vaga, vel, fila, v);
                base.mt(px(2.0))
                    .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.03 + 0.05 * h)))
                    .cursor_pointer()
                    .child(ico(
                        if recolhida { "chevron-right" } else { "chevron-down" },
                        16.0,
                        v.tenue(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(ico("folder", 16.0, v.ac()))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .font_weight(peso(600.0))
                                    .truncate()
                                    .child(dois_ultimos(pasta)),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .flex_none()
                                    .text_color(v.tenue())
                                    .child(plural(*arquivos, tr!("arquivo"), tr!("arquivos"))),
                            ),
                    )
                    .child(div().w(px(104.0)).flex_none())
                    .child(div().w(px(56.0)).flex_none())
                    .child(
                        tipo(div(), t().tipo.caption)
                            .w(px(72.0))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(v.fraco())
                            .font_features(tnum())
                            .child(bytes(*tam)),
                    )
                    .child(usuario_el)
                    .child(
                        div()
                            .w(px(66.0))
                            .flex_none()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap(px(6.0))
                            .child(navegar)
                            .child(baixar),
                    )
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&s(AcaoSlsk::Recolher(u1.clone(), p1.clone())), w, cx)
                    }))
            }
            LinhaRes::Arquivo(ri) => {
                let r: &Resultado = &b.resultados[*ri];
                let qual = r.qualidade().replace('.', i18n::virgula());
                let perda = !sem_perda(r);
                let hi = r.bits > 16 || r.taxa > 48_000;
                let nome = r.nome().to_owned();
                let privado = r.privado;
                let dur = duracao(r.segundos);
                let tam = bytes(r.tamanho);
                let estado = baixando.get(&(r.usuario.clone(), r.caminho.clone())).cloned();
                let ri = *ri;
                let acao: AnyElement = match estado {
                    None => self
                        .mini_botao(
                            ("slsk_res_b", i),
                            "download",
                            tr!("Baixar"),
                            false,
                            v,
                            cx,
                            s(AcaoSlsk::BaixarResultado(ri)),
                        )
                        .into_any_element(),
                    Some(e) => Self::selo_estado(&e, v).into_any_element(),
                };
                let selo = tipo(div(), t().tipo.micro)
                    .h(px(20.0))
                    .px(px(7.0))
                    .rounded(px(t().raio.small))
                    .flex()
                    .items_center()
                    .bg(if perda {
                        hsla(com_alfa(v.p.text, 0.06))
                    } else if hi {
                        v.ac_a(0.18)
                    } else {
                        v.ac_a(0.10)
                    })
                    .text_color(if perda {
                        v.fraco()
                    } else {
                        // legível também sobre a etiqueta tingida com o próprio acento
                        let etiqueta = cor::misturar(v.p.surface_raised, v.acento, 0.2);
                        hsla(cor::legivel(v.acento, etiqueta, 5.0))
                    })
                    .font_features(tnum())
                    .child(qual);
                base.bg(hsla(com_alfa(v.p.text, 0.035 * h)))
                    .child(div().w(px(20.0)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pl(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(if privado {
                                div()
                                    .id(("slsk_res_priv", i))
                                    .child(ico("lock", 14.0, crate::acesso_ui::tom(AMBAR)))
                                    .tooltip(|w, cx| {
                                        Tooltip::new(tr!("Privado: o dono só libera para amigos dele")).build(w, cx)
                                    })
                                    .into_any_element()
                            } else {
                                ico("music", 14.0, v.tenue()).into_any_element()
                            })
                            .child(tipo(div(), t().tipo.callout).truncate().child(nome)),
                    )
                    .child(div().w(px(104.0)).flex_none().flex().child(selo))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .w(px(56.0))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(v.fraco())
                            .font_features(tnum())
                            .child(dur),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .w(px(72.0))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(v.fraco())
                            .font_features(tnum())
                            .child(tam),
                    )
                    .child(div().w(px(190.0)).flex_none())
                    .child(div().w(px(66.0)).flex_none().flex().justify_end().child(acao))
            }
        }
    }

    /// Usuário de um resultado: vaga (ponto verde ou âmbar), nome, velocidade e fila.
    fn celula_usuario(&self, usuario: &str, vaga: bool, vel: u32, fila: u32, v: &V) -> Div {
        let det = if vaga {
            velocidade(u64::from(vel))
        } else {
            trf!("fila {fila} · {a0}", fila = fila, a0 = velocidade(u64::from(vel)))
        };
        div()
            .w(px(190.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().size(px(8.0)).flex_none().rounded_full().bg(if vaga {
                crate::acesso_ui::tom(VERDE)
            } else {
                crate::acesso_ui::tom(AMBAR)
            }))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.texto())
                            .child(usuario.to_owned()),
                    )
                    .child(
                        tipo(div(), t().tipo.micro)
                            .text_color(v.tenue())
                            .font_features(tnum())
                            .child(det),
                    ),
            )
    }

    /// Ícone do estado de um download (na linha do resultado já pedido).
    fn selo_estado(e: &EstadoTransf, v: &V) -> Stateful<Div> {
        let (icone, cor_i, dica): (&str, Hsla, &'static str) = match e {
            EstadoTransf::Concluida => ("check", crate::acesso_ui::tom(VERDE), tr!("Já baixado")),
            EstadoTransf::Transferindo => ("download", v.ac(), tr!("Baixando")),
            EstadoTransf::Falhou(_) => (
                "circle-alert",
                crate::acesso_ui::tom(VERMELHO),
                tr!("Falhou; veja em Downloads"),
            ),
            EstadoTransf::Pausada => ("pause", v.fraco(), tr!("Pausado")),
            _ => ("clock", v.fraco(), tr!("Na fila")),
        };
        div()
            .id("slsk_selo")
            .size(px(30.0))
            .flex()
            .items_center()
            .justify_center()
            .child(ico(icone, 15.0, cor_i))
            .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
            .botao_a11y(dica)
    }

    // ------------------------------------------------------------------ transferências

    fn aba_transferencias(&mut self, envios: bool, v: &V, cx: &mut Context<Self>) -> Div {
        let filtro = crate::telas::playlists::dobrar_busca(&self.slsk.filtro.read(cx).value());
        let mapa = if envios {
            &self.slsk.envios
        } else {
            &self.slsk.downloads
        };
        let grupo = |e: &EstadoTransf| match e {
            EstadoTransf::Transferindo => 0,
            EstadoTransf::Pedindo => 1,
            EstadoTransf::NaFila { .. } => 2,
            EstadoTransf::Pausada => 3,
            EstadoTransf::Falhou(_) => 4,
            EstadoTransf::Concluida => 5,
        };
        let mut ids: Vec<IdTransf> = mapa
            .values()
            .filter(|t| {
                filtro.is_empty()
                    || crate::telas::playlists::dobrar_busca(&format!("{} {}", t.usuario, t.caminho))
                        .split_whitespace()
                        .count()
                        > 0
                        && filtro.split_whitespace().all(|w| {
                            crate::telas::playlists::dobrar_busca(&format!("{} {}", t.usuario, t.caminho)).contains(w)
                        })
            })
            .map(|t| t.id)
            .collect();
        ids.sort_by_key(|id| (grupo(&mapa[id].estado), *id));
        let total = mapa.len();
        let ativos = mapa.values().filter(|t| t.estado.ativa()).count();
        let fila = mapa.values().filter(|t| t.estado.na_fila()).count();
        let feitos = mapa.values().filter(|t| t.estado.terminada()).count();
        let pausaveis = mapa
            .values()
            .filter(|t| !t.estado.terminada() && t.estado != EstadoTransf::Pausada)
            .count();
        let retomaveis = mapa
            .values()
            .filter(|t| matches!(t.estado, EstadoTransf::Pausada | EstadoTransf::Falhou(_)))
            .count();
        let mapa_falhas = mapa
            .values()
            .filter(|t| matches!(t.estado, EstadoTransf::Falhou(_)))
            .count();
        let vel = self.slsk.velocidade(envios);
        let mut partes = Vec::new();
        if ativos > 0 {
            partes.push(format!(
                "{} · {}",
                plural(
                    ativos,
                    if envios { "enviando" } else { "baixando" },
                    if envios { "enviando" } else { "baixando" }
                ),
                velocidade(vel)
            ));
        }
        if fila > 0 {
            partes.push(trf!("{fila} na fila", fila = fila));
        }
        if feitos > 0 {
            partes.push(trf!("{feitos} terminados", feitos = feitos));
        }
        let resumo = partes.join(" · ");
        let mut acoes: Vec<AnyElement> = Vec::new();
        if !envios {
            if retomaveis > 0 {
                acoes.push(
                    self.botao(
                        "slsk_retomar_todos",
                        Some("play"),
                        tr!("Retomar"),
                        false,
                        v,
                        cx,
                        s(AcaoSlsk::RetomarTodos),
                    )
                    .into_any_element(),
                );
            }
            if pausaveis > 0 {
                acoes.push(
                    self.botao(
                        "slsk_pausar_todos",
                        Some("pause"),
                        tr!("Pausar tudo"),
                        false,
                        v,
                        cx,
                        s(AcaoSlsk::PausarTodos),
                    )
                    .into_any_element(),
                );
            }
            let falhas = mapa_falhas > 0;
            if falhas {
                acoes.push(
                    self.mini_botao(
                        ("slsk_copiar_falhas", 0),
                        "copy",
                        tr!("Copiar a lista do que falhou"),
                        false,
                        v,
                        cx,
                        Acao::Downloads(crate::telas::downloads::AcaoDownloads::CopiarFalhas),
                    )
                    .into_any_element(),
                );
            }
            acoes.push(
                self.mini_botao(
                    ("slsk_plano", 0),
                    "timer",
                    tr!("Plano da fila: hora e o que fazer no fim"),
                    false,
                    v,
                    cx,
                    Acao::Downloads(crate::telas::downloads::AcaoDownloads::Plano),
                )
                .into_any_element(),
            );
            acoes.push(
                self.botao(
                    "slsk_abrir_dl",
                    Some("folder-open"),
                    tr!("Abrir pasta"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::AbrirPastaDownloads),
                )
                .into_any_element(),
            );
        }
        let limpar = self.botao(
            if envios { "slsk_limpar_up" } else { "slsk_limpar_dl" },
            Some("trash-2"),
            tr!("Limpar terminados"),
            false,
            v,
            cx,
            s(if envios {
                AcaoSlsk::LimparEnvios
            } else {
                AcaoSlsk::LimparDownloads
            }),
        );
        acoes.push(if feitos > 0 {
            limpar.into_any_element()
        } else {
            Self::desligado(
                if envios {
                    "slsk_limpar_up_off"
                } else {
                    "slsk_limpar_dl_off"
                },
                limpar,
                tr!("Nada terminado para limpar"),
            )
            .into_any_element()
        });
        let barra = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .w(px(190.0))
                    .flex_none()
                    .child(Self::campo_slsk(&self.slsk.filtro, "list-filter", v)),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .flex_1()
                    .min_w(px(140.0))
                    .truncate()
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(resumo),
            )
            .children(acoes);
        let avisos = (!envios).then(|| self.avisos_downloads(v, cx)).flatten();
        let corpo = if total == 0 {
            if envios {
                Self::vazio_slsk(
                    "upload",
                    tr!("Ninguém baixando de você agora"),
                    tr!("Quando alguém pedir um arquivo das suas pastas compartilhadas, o envio aparece aqui."),
                    false,
                    None,
                    v,
                )
                .into_any_element()
            } else {
                let ir = self
                    .botao(
                        "slsk_ir_buscar",
                        Some("search"),
                        tr!("Buscar música"),
                        true,
                        v,
                        cx,
                        s(AcaoSlsk::Aba(Aba::Buscar)),
                    )
                    .into_any_element();
                Self::vazio_slsk(
                    "download",
                    tr!("Nenhum download"),
                    tr!("Baixe arquivos ou pastas inteiras na busca ou nos arquivos de um usuário."),
                    false,
                    Some(ir),
                    v,
                )
                .into_any_element()
            }
        } else if ids.is_empty() {
            Self::vazio_slsk(
                "list-filter",
                tr!("Nada com esse filtro"),
                tr!("Tente outro nome de arquivo ou usuário."),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            let vv = *v;
            let ids = Rc::new(ids);
            uniform_list(
                if envios { "slsk_envios" } else { "slsk_downloads" },
                ids.len(),
                cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| me.linha_transf(envios, ids[i], i, &vv, cx).into_any_element())
                        .collect()
                }),
            )
            .track_scroll(&self.rolagem(if envios { "slsk_envios" } else { "slsk_downloads" }))
            .size_full()
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(barra)
            .children(avisos)
            .child(div().flex_1().min_h_0().child(corpo))
    }

    fn linha_transf(&mut self, envio: bool, id: IdTransf, i: usize, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let mapa = if envio { &self.slsk.envios } else { &self.slsk.downloads };
        let Some(t) = mapa.get(&id).cloned() else {
            return div().id(("slsk_tr", i));
        };
        let brilho = self
            .slsk
            .novos
            .get(&id)
            .map_or(0.0, |t0| (1.0 - t0.elapsed().as_secs_f32() / 3.0).clamp(0.0, 1.0));
        let chave_h = format!("h_slsk_tr{}{id}", if envio { "u" } else { "d" });
        let h = self.v(&chave_h, 0.0);
        let frac = if t.tamanho > 0 {
            (t.feito as f32 / t.tamanho as f32).clamp(0.0, 1.0)
        } else if t.estado == EstadoTransf::Concluida {
            1.0
        } else {
            0.0
        };
        let chave_p = format!("prog_{}{id}", if envio { "u" } else { "d" });
        if !self.molas.contains_key(&chave_p) {
            self.mola(&chave_p, || crate::mola::Mola::de("smooth", frac));
        }
        self.alvo(&chave_p, "smooth", frac);
        let fp = self.v(&chave_p, frac).clamp(0.0, 1.0);
        let (icone, cor_i) = match &t.estado {
            EstadoTransf::Transferindo => (if envio { "upload" } else { "download" }, v.ac()),
            EstadoTransf::Pedindo => ("loader-circle", v.ac()),
            EstadoTransf::NaFila { .. } => ("clock", v.fraco()),
            EstadoTransf::Pausada => ("pause", v.fraco()),
            EstadoTransf::Concluida => ("check", crate::acesso_ui::tom(VERDE)),
            EstadoTransf::Falhou(_) => ("circle-alert", crate::acesso_ui::tom(VERMELHO)),
        };
        let simbolo = if t.estado == EstadoTransf::Pedindo {
            Self::girando(16.0, v).into_any_element()
        } else {
            ico(icone, 16.0, cor_i).into_any_element()
        };
        let estado_txt = texto_estado(&t, envio);
        let pasta = t
            .caminho
            .rsplit_once('\\')
            .map_or(String::new(), |(p, _)| dois_ultimos(p));
        let mut acoes = div().flex().items_center().gap(px(4.0)).flex_none();
        if envio {
            if matches!(t.estado, EstadoTransf::Falhou(_)) {
                acoes = acoes.child(self.mini_botao(
                    ("slsk_up_rep", i),
                    "rotate-ccw",
                    tr!("Tentar de novo"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::RepetirEnvio(id)),
                ));
            }
            if !t.estado.terminada() {
                acoes = acoes.child(self.mini_botao(
                    ("slsk_up_can", i),
                    "x",
                    tr!("Cancelar o envio"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::CancelarEnvio(id)),
                ));
            } else {
                acoes = acoes.child(self.mini_botao(
                    ("slsk_up_rem", i),
                    "trash-2",
                    tr!("Tirar da lista"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::RemoverEnvio(id)),
                ));
            }
        } else {
            match &t.estado {
                EstadoTransf::Pausada | EstadoTransf::Falhou(_) => {
                    acoes = acoes.child(self.mini_botao(
                        ("slsk_dl_ret", i),
                        "play",
                        tr!("Retomar"),
                        true,
                        v,
                        cx,
                        s(AcaoSlsk::RetomarDownload(id)),
                    ));
                }
                EstadoTransf::Concluida => {
                    acoes = acoes.child(self.mini_botao(
                        ("slsk_dl_ver", i),
                        "folder-open",
                        tr!("Mostrar na pasta"),
                        false,
                        v,
                        cx,
                        s(AcaoSlsk::MostrarDownload(id)),
                    ));
                }
                _ => {
                    acoes = acoes.child(self.mini_botao(
                        ("slsk_dl_pau", i),
                        "pause",
                        tr!("Pausar"),
                        false,
                        v,
                        cx,
                        s(AcaoSlsk::PausarDownload(id)),
                    ));
                }
            }
            acoes = acoes.child(self.mini_botao(
                ("slsk_dl_rem", i),
                "x",
                tr!("Tirar da lista"),
                false,
                v,
                cx,
                s(AcaoSlsk::RemoverDownload(id)),
            ));
        }
        let mostrar_barra =
            !matches!(t.estado, EstadoTransf::Concluida | EstadoTransf::NaFila { .. }) || fp > 0.0 && fp < 1.0;
        let cor_barra = match t.estado {
            EstadoTransf::Falhou(_) => hsla(com_alfa(VERMELHO, 0.7)),
            EstadoTransf::Pausada => v.tenue(),
            _ => v.ac(),
        };
        let usuario = t.usuario.clone();
        // retorno R9, item 15: o selo do detector de FLAC falso (girando enquanto analisa)
        let selo = (!envio)
            .then(|| self.slsk.laudos.get(&id).copied())
            .flatten()
            .map(|l| match l {
                None => div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .flex_none()
                    .child(Self::girando(12.0, v))
                    .child(
                        tipo(div(), crate::tokens::t().tipo.caption)
                            .text_color(v.tenue())
                            .child(tr!("Conferindo o espectro…")),
                    )
                    .into_any_element(),
                Some(l) => {
                    let (icone, texto, porque, tom) = l.selo();
                    let cor = match tom {
                        0 => crate::acesso_ui::tom(VERDE),
                        1 => crate::acesso_ui::tom(crate::tokens::t().tom_aviso),
                        2 => crate::acesso_ui::tom(VERMELHO),
                        _ => v.tenue(),
                    };
                    div()
                        .id(("slsk_selo", i))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .flex_none()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded_full()
                        .bg(cor.opacity(0.12))
                        .child(ico(icone, 12.0, cor))
                        .child(
                            tipo(div(), crate::tokens::t().tipo.caption)
                                .text_color(cor)
                                .child(texto),
                        )
                        .tooltip(move |w, cx| Tooltip::new(porque.clone()).build(w, cx))
                        .into_any_element()
                }
            });
        div()
            .id(("slsk_tr", i))
            .w_full()
            .h(px(ALTURA_TRANSF))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .rounded(px(crate::tokens::t().raio.medium))
            .bg(hsla(com_alfa(v.acento, 0.12 * brilho + 0.04 * h)))
            .child(
                div()
                    .size(px(34.0))
                    .flex_none()
                    .rounded(px(10.0))
                    .bg(hsla(com_alfa(v.p.text, 0.05)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(simbolo),
            )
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
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                tipo(div(), crate::tokens::t().tipo.callout)
                                    .font_weight(peso(560.0))
                                    .truncate()
                                    .child(t.nome().to_owned()),
                            )
                            .child(
                                tipo(div(), crate::tokens::t().tipo.caption)
                                    .flex_none()
                                    .text_color(v.tenue())
                                    .child(if envio {
                                        trf!("para {usuario}", usuario = usuario)
                                    } else {
                                        trf!("de {usuario}", usuario = usuario)
                                    }),
                            )
                            .children(selo),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                tipo(div(), crate::tokens::t().tipo.caption)
                                    .flex_none()
                                    .text_color(match t.estado {
                                        EstadoTransf::Falhou(_) => crate::acesso_ui::tom(VERMELHO),
                                        _ => v.fraco(),
                                    })
                                    .font_features(tnum())
                                    .child(estado_txt),
                            )
                            .when(!pasta.is_empty(), |d| {
                                d.child(
                                    tipo(div(), crate::tokens::t().tipo.caption)
                                        .truncate()
                                        .text_color(v.tenue())
                                        .child(format!("· {pasta}")),
                                )
                            }),
                    )
                    .when(mostrar_barra, |d| {
                        d.child(
                            div()
                                .mt(px(2.0))
                                .h(px(4.0))
                                .w_full()
                                .rounded_full()
                                .bg(hsla(com_alfa(v.p.text, 0.08)))
                                .child(div().h_full().w(relative(fp)).rounded_full().bg(cor_barra)),
                        )
                    }),
            )
            .child(acoes.opacity(0.55 + 0.45 * h.max(if t.estado.terminada() { 0.0 } else { 0.6 })))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave_h, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }

    // ------------------------------------------------------------------ usuários

    fn aba_usuarios(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let abrir = self.botao(
            "slsk_abrir_usuario",
            Some("folder-search"),
            tr!("Abrir"),
            false,
            v,
            cx,
            s(AcaoSlsk::AbrirUsuario),
        );
        let abrir = if self.slsk.conectado() {
            abrir.into_any_element()
        } else {
            Self::desligado(
                "slsk_abrir_usuario_off",
                abrir,
                tr!("Conecte ao Soulseek para ver usuários"),
            )
            .into_any_element()
        };
        let mut chips = div().flex().flex_wrap().items_center().gap(px(8.0)).flex_1();
        for i in 0..self.slsk.usuarios.len() {
            let u = &self.slsk.usuarios[i];
            let nome = u.nome.clone();
            let sel = i == self.slsk.usuario_sel;
            let carregando = u.lista.is_none();
            let status = u.status.map(|s| s.0);
            let chave = format!("h_slsk_uchip{i}");
            let h = self.v(&chave, 0.0);
            let fechar = self.mini_botao(
                ("slsk_uchip_x", i),
                "x",
                tr!("Fechar"),
                false,
                v,
                cx,
                s(AcaoSlsk::FecharUsuario(i)),
            );
            chips = chips.child(
                tipo(div(), t().tipo.callout)
                    .id(("slsk_uchip", i))
                    .h(px(36.0))
                    .pl(px(6.0))
                    .pr(px(4.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .bg(hsla(if sel {
                        cor::misturar(v.p.surface_raised, v.acento, 0.16)
                    } else {
                        cor::misturar(v.p.surface_raised, v.acento, 0.06 * h)
                    }))
                    .border_1()
                    .border_color(if sel { v.ac_a(0.5) } else { v.borda() })
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(Self::avatar(&nome, 24.0))
                    .child(div().max_w(px(160.0)).truncate().child(nome))
                    .when(carregando, |d| d.child(Self::girando(13.0, v)))
                    .when_some(status, |d, st| {
                        d.child(div().size(px(7.0)).rounded_full().bg(cor_status(st, v)))
                    })
                    .child(fechar.size(px(26.0)))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&s(AcaoSlsk::SelUsuario(i)), w, cx))),
            );
        }
        let barra = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(chips)
            .child(
                div()
                    .w(px(220.0))
                    .flex_none()
                    .child(Self::campo_slsk(&self.slsk.campo_usuario, "user-round", v)),
            )
            .child(abrir);
        let corpo = if self.slsk.usuarios.is_empty() {
            Self::vazio_slsk(
                "users",
                tr!("Veja o que alguém compartilha"),
                tr!("Escreva o nome de um usuário, ou toque na pasta de um resultado de busca para abrir os arquivos de quem tem."),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            self.usuario_aberto(v, largura, cx).into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(barra)
            .child(div().flex_1().min_h_0().child(corpo))
    }

    fn usuario_aberto(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let sel = self.slsk.usuario_sel.min(self.slsk.usuarios.len() - 1);
        let perfil = self.faixa_perfil(sel, v, cx);
        let navegar = self.navegar_usuario(sel, v, largura, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(perfil)
            .child(div().flex_1().min_h_0().child(navegar))
    }

    /// O perfil numa faixa: foto, nome e status, os números, a descrição e as ações.
    fn faixa_perfil(&mut self, sel: usize, v: &V, cx: &mut Context<Self>) -> Div {
        let u = &self.slsk.usuarios[sel];
        let nome = u.nome.clone();
        let (status_txt, status_cor) = match u.status {
            Some((2, p)) => (
                if p {
                    tr!("Conectado · privilegiado")
                } else {
                    tr!("Conectado")
                },
                crate::acesso_ui::tom(VERDE),
            ),
            Some((1, _)) => (tr!("Ausente"), crate::acesso_ui::tom(AMBAR)),
            Some(_) => (tr!("Desconectado"), v.tenue()),
            None => (tr!("Status chegando…"), v.tenue()),
        };
        let imagem = u
            .perfil
            .as_ref()
            .and_then(|p| p.as_ref().ok())
            .and_then(|p| p.imagem.clone());
        let avatar = match imagem {
            Some(i) => div()
                .size(px(64.0))
                .flex_none()
                .rounded_full()
                .overflow_hidden()
                .child(img(i).size_full().rounded_full().object_fit(ObjectFit::Cover))
                .into_any_element(),
            None => Self::avatar(&nome, 64.0).into_any_element(),
        };
        let numero = |rotulo: String, valor: String, v: &V| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(tipo(div(), t().tipo.headline).font_features(tnum()).child(valor))
                .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(rotulo))
        };
        let (arquivos, pastas) = u.arquivos.unwrap_or((0, 0));
        let tem_n = u.arquivos.is_some();
        let mut numeros = div()
            .flex_none()
            .flex()
            .gap(px(28.0))
            .child(numero(
                tr!("Velocidade").into(),
                u.velocidade.map_or("—".into(), |x| velocidade(u64::from(x))),
                v,
            ))
            .child(numero(
                tr!("Arquivos").into(),
                if tem_n {
                    formatar_num(u64::from(arquivos))
                } else {
                    "—".into()
                },
                v,
            ))
            .child(numero(
                tr!("Pastas").into(),
                if tem_n {
                    formatar_num(u64::from(pastas))
                } else {
                    "—".into()
                },
                v,
            ));
        let desc: AnyElement = match &u.perfil {
            None => div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(Self::girando(14.0, v))
                .child(
                    tipo(div(), t().tipo.callout)
                        .text_color(v.fraco())
                        .child(tr!("Pedindo o perfil…")),
                )
                .into_any_element(),
            Some(Err(m)) => tipo(div(), t().tipo.callout)
                .text_color(v.fraco())
                .child(trf!("Sem perfil: {m}", m = m))
                .into_any_element(),
            Some(Ok(p)) => {
                let rotulo = if p.vaga_livre {
                    tr!("Vagas · livre agora").to_owned()
                } else {
                    trf!("Vagas · {a0} na fila", a0 = formatar_num(u64::from(p.fila)))
                };
                numeros = numeros.child(numero(rotulo, format!("{}", p.vagas), v));
                let vazio = p.descricao.trim().is_empty();
                tipo(div(), t().tipo.callout)
                    .max_h(px(44.0))
                    .overflow_hidden()
                    .text_color(if vazio { v.tenue() } else { v.texto() })
                    .child(if vazio {
                        tr!("Sem descrição.").to_owned()
                    } else {
                        p.descricao.trim().replace(char::is_control, " ")
                    })
                    .into_any_element()
            }
        };
        let buscar = self.botao(
            "slsk_perfil_buscar",
            Some("search"),
            tr!("Buscar nos arquivos"),
            false,
            v,
            cx,
            s(AcaoSlsk::BuscarNoUsuario(nome.clone())),
        );
        let recarregar = self.mini_botao(
            ("slsk_perfil_rec", sel),
            "refresh-cw",
            tr!("Pedir lista e perfil de novo"),
            false,
            v,
            cx,
            s(AcaoSlsk::RecarregarUsuario(sel)),
        );
        let cfg = self.motor.config();
        let cfg = &cfg.soulseek;
        let amigo = cfg.amigos.iter().any(|a| a.nome == nome);
        let ignorado = cfg.ignorados.contains(&nome);
        let banido = cfg.banidos.contains(&nome);
        let conversar = self.mini_botao(
            ("slsk_perfil_msg", sel),
            "message-circle",
            tr!("Conversar em particular"),
            false,
            v,
            cx,
            Acao::Social(crate::telas::social::AcaoSocial::ConversarCom(nome.clone())),
        );
        let amizade = (!amigo).then(|| {
            self.mini_botao(
                ("slsk_perfil_amigo", sel),
                "user-plus",
                tr!("Adicionar aos amigos"),
                false,
                v,
                cx,
                Acao::Social(crate::telas::social::AcaoSocial::AdicionarAmigoNome(nome.clone())),
            )
        });
        use crate::telas::slsk::cfg::AcaoCfg;
        let ignorar = self.mini_botao(
            ("slsk_perfil_ign", sel),
            "eye-off",
            if ignorado {
                tr!("Deixar de ignorar")
            } else {
                tr!("Ignorar: mensagens e buscas dele somem")
            },
            ignorado,
            v,
            cx,
            s(AcaoSlsk::Cfg(AcaoCfg::Bloquear(nome.clone(), false, !ignorado))),
        );
        let banir = self.mini_botao(
            ("slsk_perfil_ban", sel),
            "ban",
            if banido {
                tr!("Desbanir")
            } else {
                tr!("Banir: não baixa mais de você")
            },
            banido,
            v,
            cx,
            s(AcaoSlsk::Cfg(AcaoCfg::Bloquear(nome.clone(), true, !banido))),
        );
        let bloqueio = (ignorado || banido).then(|| {
            let txt = match (ignorado, banido) {
                (true, true) => tr!("Ignorado e banido"),
                (true, false) => tr!("Ignorado"),
                _ => tr!("Banido"),
            };
            tipo(div(), t().tipo.micro)
                .px(px(8.0))
                .h(px(18.0))
                .rounded_full()
                .flex()
                .items_center()
                .bg(hsla(com_alfa(VERMELHO, 0.14)))
                .text_color(crate::acesso_ui::tom(VERMELHO))
                .child(txt)
        });
        div()
            .w_full()
            .p(px(18.0))
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(120.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(tipo(div(), t().tipo.title2).truncate().child(nome))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(div().size(px(8.0)).rounded_full().bg(status_cor))
                                    .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(status_txt))
                                    .when_some(bloqueio, |d, b| d.child(b)),
                            ),
                    )
                    .child(numeros)
                    .child(
                        div()
                            .w(px(1.0))
                            .h(px(44.0))
                            .flex_none()
                            .bg(hsla(com_alfa(v.p.outline, 0.5))),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .items_center()
                            .gap(px(6.0))
                            .child(buscar)
                            .child(conversar)
                            .when_some(amizade, |d, a| d.child(a))
                            .child(ignorar)
                            .child(banir)
                            .child(recarregar),
                    ),
            )
            .child(div().w_full().pl(px(84.0)).child(desc))
    }

    fn navegar_usuario(&mut self, sel: usize, v: &V, _largura: f32, cx: &mut Context<Self>) -> Div {
        let u = &self.slsk.usuarios[sel];
        let lista = match &u.lista {
            None => {
                let espera = u.pedido_em.map_or(0, |t| t.elapsed().as_secs());
                let texto = if espera > 15 {
                    tr!("Listas grandes demoram; a conexão continua aberta.")
                } else {
                    tr!("Pedindo a lista de arquivos…")
                };
                return Self::vazio_slsk("folder-search", tr!("Abrindo as pastas"), texto, true, None, v);
            }
            Some(Err(m)) => {
                let m = m.clone();
                let tentar = self
                    .botao(
                        "slsk_usuario_tentar",
                        Some("refresh-cw"),
                        tr!("Tentar de novo"),
                        false,
                        v,
                        cx,
                        s(AcaoSlsk::RecarregarUsuario(sel)),
                    )
                    .into_any_element();
                return Self::vazio_slsk(
                    "folder-x",
                    tr!("Não deu para ver os arquivos"),
                    &m,
                    false,
                    Some(tentar),
                    v,
                );
            }
            Some(Ok(l)) => l.clone(),
        };
        if lista.pastas.is_empty() {
            return Self::vazio_slsk(
                "folder",
                tr!("Nada compartilhado"),
                tr!("Este usuário não compartilha nenhum arquivo."),
                false,
                None,
                v,
            );
        }
        let filtro = self.slsk.filtro.read(cx).value().to_string();
        let visiveis = Rc::new(lista.filtradas(&filtro));
        let pasta_sel = u.pasta;
        let resumo = format!(
            "{} · {} · {}",
            plural(lista.pastas.len(), tr!("pasta"), tr!("pastas")),
            plural(lista.arquivos, tr!("arquivo"), tr!("arquivos")),
            bytes(lista.bytes)
        );
        let vv = *v;
        let l2 = lista.clone();
        let vis2 = visiveis.clone();
        let arvore = if visiveis.is_empty() {
            Self::vazio_slsk("list-filter", tr!("Nada com esse filtro"), "", false, None, v).into_any_element()
        } else {
            uniform_list(
                "slsk_pastas",
                visiveis.len(),
                cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| {
                        me.linha_pasta_usuario(&l2, vis2[i], i, pasta_sel == Some(vis2[i]), &vv, cx)
                            .into_any_element()
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("slsk_pastas"))
            .size_full()
            .into_any_element()
        };
        let esquerda = div()
            .w(px(300.0))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(Self::campo_slsk(&self.slsk.filtro, "list-filter", v))
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .font_features(tnum())
                    .child(resumo),
            )
            .child(div().flex_1().min_h_0().child(arvore));
        let direita = match pasta_sel.and_then(|p| lista.pastas.get(p).map(|x| (p, x))) {
            None => Self::vazio_slsk(
                "folder-open",
                tr!("Escolha uma pasta"),
                tr!("Os arquivos dela aparecem aqui."),
                false,
                None,
                v,
            ),
            Some((pi, (pasta, trancada))) => self.arquivos_da_pasta(&lista, pi, pasta, *trancada, v, cx),
        };
        div()
            .size_full()
            .flex()
            .gap(px(16.0))
            .child(esquerda)
            .child(div().flex_1().min_w_0().h_full().child(direita))
    }

    fn linha_pasta_usuario(
        &mut self,
        lista: &ListaUsuario,
        pi: usize,
        i: usize,
        sel: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (pasta, trancada) = &lista.pastas[pi];
        let nivel = pasta.caminho.matches('\\').count();
        let nome = ultimo(&pasta.caminho).to_owned();
        let n = pasta.arquivos.len();
        let chave = format!("h_slsk_pu{i}");
        let h = self.v(&chave, 0.0);
        let cor_t = if sel {
            v.texto()
        } else {
            hsla(cor::misturar(v.p.text_muted, v.p.text, h))
        };
        div()
            .id(("slsk_pu", i))
            .w_full()
            .h(px(alvo(ALTURA_PASTA)))
            .pl(px(8.0 + 14.0 * nivel.min(8) as f32))
            .pr(px(10.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(t().raio.medium))
            .cursor_pointer()
            .bg(if sel {
                v.ac_a(0.14)
            } else {
                hsla(com_alfa(v.p.text, 0.04 * h))
            })
            .text_color(cor_t)
            .child(ico(
                if *trancada {
                    "lock"
                } else if sel {
                    "folder-open"
                } else {
                    "folder"
                },
                15.0,
                if sel { v.ac() } else { v.tenue() },
            ))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(nome),
            )
            .when(n > 0, |d| {
                d.child(
                    tipo(div(), t().tipo.micro)
                        .flex_none()
                        .text_color(v.tenue())
                        .font_features(tnum())
                        .child(formatar_num(n as u64)),
                )
            })
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&s(AcaoSlsk::SelPasta(pi)), w, cx)))
    }

    fn arquivos_da_pasta(
        &mut self,
        lista: &Rc<ListaUsuario>,
        pi: usize,
        pasta: &engine::soulseek::cliente::Pasta,
        trancada: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let n = pasta.arquivos.len();
        let tam: u64 = pasta.arquivos.iter().map(|a| a.tamanho).sum();
        let baixar = self.botao(
            "slsk_baixar_pasta_u",
            Some("download"),
            tr!("Baixar a pasta"),
            true,
            v,
            cx,
            s(AcaoSlsk::BaixarPastaUsuario(pi)),
        );
        let baixar = if n == 0 {
            Self::desligado("slsk_baixar_pasta_u_off", baixar, tr!("Esta pasta não tem arquivos")).into_any_element()
        } else {
            baixar.into_any_element()
        };
        let cab = div()
            .flex()
            .items_end()
            .justify_between()
            .gap(px(12.0))
            .pb(px(12.0))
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
                            .when(trancada, |d| d.child(ico("lock", 16.0, v.fraco())))
                            .child(
                                tipo(div(), t().tipo.title2)
                                    .truncate()
                                    .child(ultimo(&pasta.caminho).to_owned()),
                            ),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.tenue())
                            .child(format!(
                                "{} · {} · {}",
                                pasta.caminho.replace('\\', " › "),
                                plural(n, tr!("arquivo"), tr!("arquivos")),
                                bytes(tam)
                            )),
                    )
                    .when(trancada, |d| {
                        d.child(
                            tipo(div(), t().tipo.caption)
                                .text_color(crate::acesso_ui::tom(AMBAR))
                                .child(tr!(
                                    "Pasta restrita: o usuário só libera para amigos; o pedido pode ser recusado."
                                )),
                        )
                    }),
            )
            .child(baixar);
        let corpo = if n == 0 {
            Self::vazio_slsk(
                "folder",
                tr!("Pasta sem arquivos"),
                tr!("Só tem subpastas; escolha uma na lista."),
                false,
                None,
                v,
            )
            .into_any_element()
        } else {
            let vv = *v;
            let l2 = lista.clone();
            let baixando: Rc<HashMap<String, EstadoTransf>> = {
                // a aba do usuário pode ter fechado entre um quadro e outro (achado da bancada)
                let u = self
                    .slsk
                    .usuarios
                    .get(self.slsk.usuario_sel)
                    .map(|x| x.nome.as_str())
                    .unwrap_or_default();
                Rc::new(
                    self.slsk
                        .downloads
                        .values()
                        .filter(|t| t.usuario == u)
                        .map(|t| (t.caminho.clone(), t.estado.clone()))
                        .collect(),
                )
            };
            uniform_list(
                "slsk_arquivos",
                n,
                cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| {
                        me.linha_arquivo_usuario(&l2, pi, i, &baixando, &vv, cx)
                            .into_any_element()
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("slsk_arquivos"))
            .size_full()
            .into_any_element()
        };
        div()
            .size_full()
            .p(px(20.0))
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .flex()
            .flex_col()
            .child(cab)
            .child(div().flex_1().min_h_0().child(corpo))
    }

    fn linha_arquivo_usuario(
        &mut self,
        lista: &ListaUsuario,
        pi: usize,
        ai: usize,
        baixando: &HashMap<String, EstadoTransf>,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (pasta, _) = &lista.pastas[pi];
        let a = &pasta.arquivos[ai];
        let chave = format!("h_slsk_au{ai}");
        let h = self.v(&chave, 0.0);
        let at = |c: u32| a.atributos.iter().find(|(k, _)| *k == c).map(|(_, v)| *v).unwrap_or(0);
        let qual = qualidade_arq(&a.caminho, &a.atributos);
        let completo = format!("{}\\{}", pasta.caminho, a.caminho);
        let acao: AnyElement = match baixando.get(&completo) {
            Some(e) => Self::selo_estado(e, v).into_any_element(),
            None => self
                .mini_botao(
                    ("slsk_au_b", ai),
                    "download",
                    tr!("Baixar"),
                    false,
                    v,
                    cx,
                    s(AcaoSlsk::BaixarArquivo(pi, ai)),
                )
                .into_any_element(),
        };
        div()
            .id(("slsk_au", ai))
            .w_full()
            .h(px(alvo(ALTURA_ARQ)))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.04 * h)))
            .child(ico("music", 14.0, v.tenue()))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(a.caminho.clone()),
            )
            .child(
                tipo(div(), t().tipo.micro)
                    .w(px(96.0))
                    .flex_none()
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(qual),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .w(px(52.0))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(duracao(at(1))),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .w(px(72.0))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(bytes(a.tamanho)),
            )
            .child(div().w(px(32.0)).flex_none().flex().justify_end().child(acao))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
    }

    // ------------------------------------------------------------------ diálogo

    pub(crate) fn dialogo_soulseek(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let criando = self.slsk.criando;
        let c0 = self.campo_servico(0, v);
        let c1 = self.campo_servico(1, v);
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(AcaoLista::Fechar),
        );
        let ok = self.botao_dialogo(
            "dlg_ok",
            if criando { tr!("Criar conta") } else { tr!("Entrar") },
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(AcaoLista::Confirmar),
        );
        let trocar = self.botao_dialogo(
            "dlg_modo_conta",
            if criando {
                tr!("Já tenho conta")
            } else {
                tr!("Não tenho conta")
            },
            Estilo::Secundario,
            v,
            cx,
            s(AcaoSlsk::ModoConta(!criando)),
        );
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "radio",
                if criando {
                    tr!("Criar conta no Soulseek")
                } else {
                    tr!("Entrar no Soulseek")
                },
                tr!("uma conta para buscar e compartilhar"),
                v,
            ))
            .child(
                tipo(div(), t().tipo.callout)
                    .mt(px(14.0))
                    .text_color(v.fraco())
                    .child(if criando {
                        tr!("O nome é público: todos na rede veem. A senha não pode ser recuperada: guarde-a, e não repita a de outro site. Não há e-mail nem cadastro.")
                    } else {
                        tr!("Use o nome e a senha da sua conta do Soulseek. Confira o nome: se ele não existir, o Soulseek cria uma conta nova com ele.")
                    }),
            )
            .child(Self::rotulo_campo(tr!("Usuário"), v))
            .child(c0)
            .child(Self::rotulo_campo(tr!("Senha"), v))
            .child(c1)
            .when_some(self.mensagem_dialogo(v), |d, e| d.child(e))
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .child(trocar)
                    .child(div().flex_1())
                    .child(cancelar)
                    .child(ok),
            )
    }

    /// Por que a busca volta vazia: cada peça da rede, se está boa, e o que fazer quando não está.
    pub(crate) fn dialogo_rede_slsk(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        use crate::telas::slsk::TesteBusca;
        let conectado = self.slsk.conectado();
        let (texto, tom_conta) = texto_conexao(&self.slsk.estado, self.slsk.conta_ativa);
        let mut linhas: Vec<(Tom, &str, String)> = vec![(tom_conta, tr!("Conta"), texto)];
        linhas.push(match self.slsk.teste {
            TesteBusca::Nenhum => (
                Tom::Neutro,
                tr!("Busca de teste"),
                tr!("Ainda não foi feita.").to_owned(),
            ),
            TesteBusca::Andando(_) => (
                Tom::Andando,
                tr!("Busca de teste"),
                tr!("Perguntando à rede: pode levar até 30 segundos.").to_owned(),
            ),
            TesteBusca::Respondeu(_) => {
                let min = self.slsk.teste_em.map_or(0, |t| t.elapsed().as_secs() / 60);
                let texto = if min < 2 {
                    tr!("A rede respondeu.").to_owned()
                } else {
                    trf!("A rede respondeu há {n} min.", n = min)
                };
                (Tom::Bom, tr!("Busca de teste"), texto)
            }
            TesteBusca::Vazia(_) => (
                Tom::Ruim,
                tr!("Busca de teste"),
                tr!("Ninguém respondeu em 30 segundos a uma palavra comum.").to_owned(),
            ),
        });
        if self.slsk.buscas_paradas {
            linhas.push((
                Tom::Ruim,
                tr!("Buscas automáticas"),
                tr!("Pausadas: as suas buscas voltaram vazias depois de terem achado coisas, sinal de que o servidor está segurando as buscas desta conta. Elas voltam sozinhas quando uma busca sua achar algo.")
                    .to_owned(),
            ));
        } else if let Some(vz) = self.motor.soulseek_vez().filter(|z| z.intervalo_s > 0) {
            linhas.push((
                Tom::Bom,
                tr!("Buscas automáticas"),
                trf!(
                    "Uma a cada {n} min, pelo caminho que o servidor dá para isso, para a conta não ser bloqueada. As suas buscas saem na hora.",
                    n = vz.intervalo_s.div_ceil(60)
                ),
            ));
        }
        if let Some(p) = self.slsk.outro_programa {
            linhas.push((
                Tom::Ruim,
                tr!("Outro programa"),
                trf!(
                    "O {programa} está aberto neste computador e pode disputar a conta e a porta. Feche-o.",
                    programa = p
                ),
            ));
        }
        linhas.push(match &self.slsk.porta {
            Some(Ok(m)) => (
                Tom::Bom,
                tr!("Porta de escuta"),
                trf!("Aberta no roteador ({m}).", m = m),
            ),
            Some(Err(_)) => (
                Tom::Andando,
                tr!("Porta de escuta"),
                tr!(
                    "O roteador não abriu a porta: só responde quem tem a dele aberta. Ligue o UPnP no roteador para receber mais resultados."
                )
                .to_owned(),
            ),
            None => (
                Tom::Neutro,
                tr!("Porta de escuta"),
                tr!("Ainda sem resposta do roteador.").to_owned(),
            ),
        });
        if !matches!(self.slsk.teste, TesteBusca::Respondeu(_)) {
            linhas.push((
                Tom::Neutro,
                tr!("Firewall ou antivírus"),
                tr!("Se ele perguntou sobre o Audiophile, permita. Uma VPN também pode barrar as respostas.")
                    .to_owned(),
            ));
        }
        let mut corpo = div().mt(px(18.0)).flex().flex_col().gap(px(14.0));
        for (tom, titulo, texto) in linhas {
            let icone = match tom {
                Tom::Bom => "circle-check",
                Tom::Ruim | Tom::Andando => "circle-alert",
                Tom::Neutro => "info",
            };
            corpo = corpo.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(div().flex_none().pt(px(2.0)).child(ico(icone, 16.0, cor_tom(tom, v))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .font_weight(peso(600.0))
                                    .child(titulo.to_owned()),
                            )
                            .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(texto)),
                    ),
            );
        }
        let porta = self.botao_dialogo(
            "dlg_porta",
            tr!("Testar a porta"),
            Estilo::Secundario,
            v,
            cx,
            s(AcaoSlsk::TestarPorta),
        );
        let testar = (conectado && !matches!(self.slsk.teste, TesteBusca::Andando(_))).then(|| {
            self.botao_dialogo(
                "dlg_testar_busca",
                tr!("Testar a busca"),
                Estilo::Secundario,
                v,
                cx,
                s(AcaoSlsk::TestarBusca),
            )
        });
        let ok = self.botao_dialogo(
            "dlg_ok",
            tr!("Fechar"),
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(AcaoLista::Confirmar),
        );
        div()
            .flex()
            .flex_col()
            .child(Self::cabeca_conta(
                "globe",
                tr!("A rede do Soulseek"),
                tr!("o que pode deixar as buscas vazias"),
                v,
            ))
            .child(corpo)
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(porta)
                    .children(testar)
                    .child(ok),
            )
    }
}

fn cor_status(st: u32, v: &V) -> Hsla {
    match st {
        2 => crate::acesso_ui::tom(VERDE),
        1 => crate::acesso_ui::tom(AMBAR),
        _ => v.tenue(),
    }
}

// ---------------------------------------------------------------------- configurações

use crate::telas::config::desenho::{Bloco, Linha};
use crate::telas::slsk::{LIMITES, VAGAS};

impl Casca {
    /// Linha liga/desliga do Soulseek (a configuração vai para o arquivo e para o cliente).
    #[allow(clippy::too_many_arguments)]
    fn op_slsk(
        &mut self,
        id: &'static str,
        icone: &'static str,
        titulo: &str,
        sub: &str,
        ligado: bool,
        acao: AcaoSlsk,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Linha {
        let sw = self.chave_liga(id, ligado, true, v).into_any_element();
        self.linha_cfg(id, icone, titulo, sub, Some(sw), Some(s(acao)), v, cx)
    }

    fn seg_limite(
        &mut self,
        id: &'static str,
        kib: u32,
        sem: bool,
        envio: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let atual = if sem {
            0
        } else {
            LIMITES
                .iter()
                .enumerate()
                .min_by_key(|(_, (k, _))| k.abs_diff(kib))
                .map_or(0, |(i, _)| i)
        };
        let opcoes: Vec<(&'static str, &'static str)> = LIMITES.iter().map(|(_, n)| ("", *n)).collect();
        let acoes = LIMITES
            .iter()
            .map(|(k, _)| {
                s(if envio {
                    AcaoSlsk::LimiteEnvio(*k)
                } else {
                    AcaoSlsk::LimiteDownload(*k)
                })
            })
            .collect();
        self.segmentos(id, &opcoes, atual, 82.0, acoes, v, cx)
            .into_any_element()
    }

    pub(crate) fn blocos_soulseek(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Bloco> {
        let c = self.motor.config();
        let c = &c.soulseek;
        let t_ = &c.transferencias;
        let tem_senha = self.motor.soulseek_tem_senha();
        let tem_conta = !c.usuario.trim().is_empty() && tem_senha;

        // conta
        let sub_conta = match &self.slsk.estado {
            engine::soulseek::Estado::Conectado { usuario, .. } => trf!("Conectado como {usuario}", usuario = usuario),
            _ if tem_conta => trf!("{a0} · senha guardada neste computador", a0 = c.usuario),
            _ => tr!("Nenhuma conta. Um nome livre e uma senha criam a conta no primeiro login.").to_owned(),
        };
        let mut ctl = div().flex().flex_wrap().items_center().gap(px(8.0));
        if !tem_conta {
            ctl = ctl.child(self.botao(
                "cfg_slsk_criar",
                Some("user-plus"),
                tr!("Criar conta"),
                true,
                v,
                cx,
                s(AcaoSlsk::CriarConta),
            ));
        }
        ctl = ctl.child(self.botao(
            "cfg_slsk_entrar",
            Some(if tem_conta { "pencil" } else { "plug" }),
            if tem_conta {
                tr!("Trocar")
            } else {
                tr!("Já tenho conta")
            },
            false,
            v,
            cx,
            s(AcaoSlsk::Entrar),
        ));
        if tem_conta {
            ctl = ctl.child(self.botao(
                "cfg_slsk_sair",
                Some("log-out"),
                tr!("Sair"),
                false,
                v,
                cx,
                s(AcaoSlsk::Sair),
            ));
        }
        let conta = self.linha_cfg(
            "cfg_slsk_conta",
            "user-round",
            tr!("Conta"),
            &sub_conta,
            Some(ctl.into_any_element()),
            None,
            v,
            cx,
        );
        let ao_abrir = self.op_slsk(
            "cfg_slsk_ao_abrir",
            "plug",
            tr!("Conectar ao abrir o app"),
            tr!("Entra no Soulseek sozinho quando o Audiophile abre"),
            c.conectar_ao_iniciar,
            AcaoSlsk::AlternarConectarAoIniciar,
            v,
            cx,
        );

        // rede
        let porta = match &self.slsk.estado {
            engine::soulseek::Estado::Conectado { porta, .. } => *porta,
            _ => c.porta_de,
        };
        let estado_porta = match &self.slsk.porta {
            Some(Ok(m)) => trf!("aberta no roteador ({m})", m = m),
            Some(Err(e)) => trf!("o roteador não abriu: {e}", e = e),
            None if c.mapear_porta => tr!("abre no roteador ao conectar").to_owned(),
            None => tr!("abertura automática desligada").to_owned(),
        };
        let testar = self.botao(
            "cfg_slsk_testar",
            Some("globe"),
            tr!("Testar"),
            false,
            v,
            cx,
            s(AcaoSlsk::TestarPorta),
        );
        let linha_porta = self.linha_cfg(
            "cfg_slsk_porta",
            "plug",
            tr!("Porta de escuta"),
            &trf!(
                "TCP {porta} · {estado_porta}. O teste abre a página do Soulseek no navegador",
                porta = porta,
                estado_porta = estado_porta
            ),
            Some(testar.into_any_element()),
            None,
            v,
            cx,
        );
        let mapear = self.op_slsk(
            "cfg_slsk_mapear",
            "shield-check",
            tr!("Abrir a porta no roteador"),
            tr!("NAT-PMP ou UPnP; sem porta aberta, só se fala com quem tem a dele aberta"),
            c.mapear_porta,
            AcaoSlsk::AlternarMapearPorta,
            v,
            cx,
        );

        // compartilhamento
        let mut comp = Vec::new();
        let todas: Vec<(u8, usize, engine::soulseek::cliente::config::Pasta)> =
            [&t_.compartilhadas, &t_.so_amigos, &t_.de_confianca]
                .into_iter()
                .enumerate()
                .flat_map(|(n, l)| l.iter().cloned().enumerate().map(move |(i, p)| (n as u8, i, p)))
                .collect();
        for (k, (nivel, i, p)) in todas.into_iter().enumerate() {
            let tirar = self.mini_botao(
                ("cfg_slsk_tirar", k),
                "x",
                tr!("Parar de compartilhar"),
                false,
                v,
                cx,
                s(AcaoSlsk::RemoverCompartilhada(nivel, i)),
            );
            let niveis: [(&'static str, &'static str); 3] = [
                ("globe", tr!("Todos")),
                ("users", tr!("Amigos")),
                ("shield-check", tr!("Confiáveis")),
            ];
            let acoes = (0..3u8)
                .map(|para| {
                    s(AcaoSlsk::Cfg(crate::telas::slsk::cfg::AcaoCfg::NivelPasta(
                        nivel, i, para,
                    )))
                })
                .collect();
            let id_seg: &'static str = [
                "cfg_slsk_nivel0",
                "cfg_slsk_nivel1",
                "cfg_slsk_nivel2",
                "cfg_slsk_nivel3",
                "cfg_slsk_nivel4",
                "cfg_slsk_nivel5",
                "cfg_slsk_nivel6",
                "cfg_slsk_nivel7",
            ]
            .get(k)
            .copied()
            .unwrap_or("cfg_slsk_nivel_x");
            let seg = self.segmentos(id_seg, &niveis, nivel as usize, 96.0, acoes, v, cx);
            let quem = [
                tr!("todos veem"),
                tr!("só amigos veem"),
                tr!("só amigos de confiança veem"),
            ][nivel as usize];
            let el = div()
                .id(("cfg_slsk_pasta", k))
                .min_h(px(52.0))
                .px(px(10.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .rounded(px(9.0))
                        .bg(v.ac_a(0.10))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ico(if nivel == 0 { "folder" } else { "lock" }, 16.0, v.ac())),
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
                                .font_weight(peso(560.0))
                                .child(p.nome.clone()),
                        )
                        .child(
                            tipo(div(), t().tipo.caption)
                                .truncate()
                                .text_color(v.fraco())
                                .child(format!("{} · {quem}", p.caminho.display())),
                        ),
                )
                .child(seg)
                .child(tirar)
                .into_any_element();
            comp.push(Linha {
                titulo: p.nome.clone(),
                sub: trf!("{a0} compartilhada, {quem}", a0 = p.caminho.display(), quem = quem),
                el,
            });
        }
        let adicionar = self.botao(
            "cfg_slsk_add",
            Some("folder-plus"),
            tr!("Adicionar"),
            false,
            v,
            cx,
            s(AcaoSlsk::AdicionarCompartilhada),
        );
        let sub_add = if t_.compartilhadas.is_empty() && t_.so_amigos.is_empty() && t_.de_confianca.is_empty() {
            tr!("Nada compartilhado ainda; quem compartilha costuma ser atendido primeiro")
        } else {
            tr!("Outra pasta para todos verem")
        };
        comp.push(self.linha_cfg(
            "cfg_slsk_add_l",
            "folder-plus",
            tr!("Compartilhar uma pasta"),
            sub_add,
            Some(adicionar.into_any_element()),
            None,
            v,
            cx,
        ));
        let (esc, np, na) = self.slsk.compartilhado;
        let sub_scan = if esc {
            tr!("Lendo as pastas…").to_owned()
        } else if self.slsk.rx.is_none() {
            tr!("Os números aparecem quando o Soulseek liga").to_owned()
        } else {
            format!(
                "{} em {}",
                plural(na as usize, tr!("arquivo"), tr!("arquivos")),
                plural(np as usize, tr!("pasta"), tr!("pastas"))
            )
        };
        let ler = self.botao(
            "cfg_slsk_ler",
            Some("refresh-cw"),
            tr!("Ler de novo"),
            false,
            v,
            cx,
            s(AcaoSlsk::Reescanear),
        );
        comp.push(self.linha_cfg(
            "cfg_slsk_scan",
            "hard-drive",
            tr!("Arquivos compartilhados"),
            &sub_scan,
            Some(ler.into_any_element()),
            None,
            v,
            cx,
        ));
        comp.push(self.op_slsk(
            "cfg_slsk_responder",
            "search",
            tr!("Responder a buscas"),
            tr!("Outros encontram seus arquivos quando buscam"),
            c.busca.responder,
            AcaoSlsk::AlternarResponder,
            v,
            cx,
        ));
        comp.push(self.op_slsk(
            "cfg_slsk_revelar",
            "lock",
            tr!("Mostrar pastas restritas trancadas"),
            tr!("Quem não é amigo vê que existem, mas não consegue baixar"),
            t_.revelar_amigos,
            AcaoSlsk::AlternarRevelar,
            v,
            cx,
        ));

        // downloads
        let destino = self.slsk_pasta_downloads();
        let mut ctl_d = div().flex().items_center().gap(px(8.0));
        ctl_d = ctl_d
            .child(self.botao(
                "cfg_slsk_dl_trocar",
                Some("folder-search"),
                tr!("Trocar"),
                false,
                v,
                cx,
                s(AcaoSlsk::PastaDownloads),
            ))
            .child(self.mini_botao(
                ("cfg_slsk_dl_abrir", 0),
                "folder-open",
                tr!("Abrir a pasta"),
                false,
                v,
                cx,
                s(AcaoSlsk::AbrirPastaDownloads),
            ));
        let pasta_dl = self.linha_cfg(
            "cfg_slsk_dl",
            "download",
            tr!("Pasta dos downloads"),
            &destino.display().to_string(),
            Some(ctl_d.into_any_element()),
            None,
            v,
            cx,
        );
        let subpasta = self.op_slsk(
            "cfg_slsk_subpasta",
            "user-round",
            tr!("Uma pasta por usuário"),
            tr!("Separa o que veio de cada pessoa"),
            t_.subpasta_por_usuario,
            AcaoSlsk::AlternarSubpasta,
            v,
            cx,
        );
        let limpar_dl = self.op_slsk(
            "cfg_slsk_limpar_dl",
            "trash-2",
            tr!("Tirar da lista ao concluir"),
            tr!("Os arquivos ficam na pasta; só a lista fica mais curta"),
            t_.limpar_downloads,
            AcaoSlsk::AlternarLimparDownloads,
            v,
            cx,
        );
        let lim_dl = self.seg_limite(
            "slsk_lim_dl",
            t_.download_kib,
            t_.limite_download == engine::soulseek::cliente::config::Limite::Sem,
            false,
            v,
            cx,
        );
        let limite_dl = self.linha_cfg(
            "cfg_slsk_lim_dl",
            "gauge",
            tr!("Velocidade dos downloads"),
            tr!("Limite total"),
            Some(lim_dl),
            None,
            v,
            cx,
        );

        // envios
        let i_vagas = VAGAS.iter().position(|n| *n == t_.vagas).unwrap_or_else(|| {
            VAGAS
                .iter()
                .enumerate()
                .min_by_key(|(_, n)| n.abs_diff(t_.vagas))
                .map_or(0, |(i, _)| i)
        });
        let nomes_vagas: [(&'static str, &'static str); 5] = [("", "1"), ("", "2"), ("", "3"), ("", "5"), ("", "10")];
        let acoes_vagas = VAGAS.iter().map(|n| s(AcaoSlsk::Vagas(*n))).collect();
        let seg_vagas = self
            .segmentos("slsk_vagas", &nomes_vagas, i_vagas, 44.0, acoes_vagas, v, cx)
            .into_any_element();
        let vagas = self.linha_cfg(
            "cfg_slsk_vagas",
            "users",
            tr!("Envios ao mesmo tempo"),
            tr!("Um por pessoa; o resto espera na fila"),
            Some(seg_vagas),
            None,
            v,
            cx,
        );
        let lim_up = self.seg_limite(
            "slsk_lim_up",
            t_.envio_kib,
            t_.limite_envio == engine::soulseek::cliente::config::Limite::Sem,
            true,
            v,
            cx,
        );
        let limite_up = self.linha_cfg(
            "cfg_slsk_lim_up",
            "gauge",
            tr!("Velocidade dos envios"),
            tr!("Limite total"),
            Some(lim_up),
            None,
            v,
            cx,
        );
        let amigos = self.op_slsk(
            "cfg_slsk_amigos",
            "users",
            tr!("Amigos furam a fila"),
            tr!("Pedidos de amigos são atendidos antes"),
            t_.amigos_primeiro,
            AcaoSlsk::AlternarAmigosPrimeiro,
            v,
            cx,
        );
        let limpar_up = self.op_slsk(
            "cfg_slsk_limpar_up",
            "trash-2",
            tr!("Tirar envios terminados da lista"),
            tr!("Concluídos saem sozinhos"),
            t_.limpar_envios,
            AcaoSlsk::AlternarLimparEnvios,
            v,
            cx,
        );
        let x = self.extras_slsk(c, v, cx);
        let mut conta_l = vec![conta, ao_abrir];
        conta_l.extend(x.conta);
        comp.extend(x.compartilhamento);
        let mut dl = vec![pasta_dl, subpasta, limpar_dl, limite_dl];
        dl.extend(x.downloads);
        let mut up = vec![vagas, limite_up, amigos, limpar_up];
        up.extend(x.envios);
        let mut blocos = vec![
            Bloco {
                titulo: tr!("Conta"),
                linhas: conta_l,
            },
            Bloco {
                titulo: tr!("Rede"),
                linhas: vec![linha_porta, mapear],
            },
            Bloco {
                titulo: tr!("Compartilhamento"),
                linhas: comp,
            },
            Bloco {
                titulo: tr!("Downloads"),
                linhas: dl,
            },
            Bloco {
                titulo: tr!("Envios"),
                linhas: up,
            },
        ];
        blocos.extend(self.blocos_slsk_extra(c, v, cx));
        blocos
    }
}
