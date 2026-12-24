//! A tela Aparelhos (R5.5): o canal, o QR de pareamento, os aparelhos (pendentes, permitidos e
//! revogados), as permissões de cada um, o que vai para ele e quanto já chegou. E o diálogo da escolha.

use core_model::Permission;
use sync::aparelhos::{Aparelho, EstadoAparelho, nome_permissao};

use crate::dialogos::Dialogo;
use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::aparelhos::{AcaoAparelhos, gb, resumo};
use crate::telas::playlists::AcaoLista;
use crate::telas::slsk::desenho::{AMBAR, VERDE};
use crate::telas::slsk::plural;
use crate::telas::social::ha_quanto;

fn a(x: AcaoAparelhos) -> Acao {
    Acao::Aparelhos(x)
}

/// Largura da coluna do QR quando cabe ao lado da lista.
const LARGURA_QR: f32 = 300.0;
/// O lado do QR desenhado.
const LADO_QR: f32 = 212.0;

const PERMISSOES: [(Permission, &str, &str); 4] = [
    (Permission::Request, "search", tr_chave!("Pedir álbuns")),
    (
        Permission::RemoteControl,
        "sliders-horizontal",
        tr_chave!("Controlar o player"),
    ),
    (Permission::Receive, "download", tr_chave!("Receber músicas")),
    (Permission::Listen, "headphones", tr_chave!("Ouvir a coleção")),
];

const MAIS: [u32; 5] = [0, 25, 50, 100, 200];
const MAIS_MUSICAS: [u32; 6] = [0, 50, 100, 200, 500, 1000];
/// Fichas das músicas marcadas uma a uma, no máximo (o resto vira "e mais N").
const FICHAS: usize = 120;
const LIMITES_GB: [u64; 6] = [0, 8, 16, 32, 64, 128];
const LIMPEZAS: [u32; 4] = [0, 3, 6, 12];

fn icone_do_tipo(tipo: &str) -> &'static str {
    match tipo {
        "pc" | "desktop" | "computador" => "laptop",
        _ => "smartphone",
    }
}

/// "123456" → "123 456".
fn codigo_legivel(c: &str) -> String {
    if c.len() == 6 && c.is_ascii() {
        format!("{} {}", &c[..3], &c[3..])
    } else {
        c.to_owned()
    }
}

fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// "vale mais 9 min", "vale menos de 1 min".
fn validade(vence: i64) -> String {
    let falta = vence - agora_s();
    if falta <= 60 {
        tr!("vale menos de 1 min").into()
    } else {
        trf!("vale mais {a0} min", a0 = falta / 60)
    }
}

impl Casca {
    pub(crate) fn tela_aparelhos(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        if !self.aparelhos.demo {
            self.aparelhos_ao_mostrar(cx);
        }
        let ligado = self.aparelhos.demo || self.motor.remoto().is_some();
        let topo = self.topo_aparelhos(ligado, p, v, cx);
        if !ligado {
            let botao = self.botao(
                "ap_ligar_v",
                Some("wifi"),
                tr!("Ligar a conexão"),
                true,
                v,
                cx,
                a(AcaoAparelhos::LigarCanal(true)),
            );
            return div().size_full().flex().flex_col().child(topo).child(Self::entrar(
                Self::vazio_slsk(
                    "smartphone",
                    tr!("A conexão com o celular está desligada"),
                    tr!(
                        "Ligada, o celular pareia pelo QR, toca a coleção do PC, pede álbuns, controla o player e guarda \
                     as músicas que você escolher. Nenhum aparelho entra sem você permitir, e cada um tem as \
                     próprias permissões."
                    ),
                    false,
                    Some(botao.into_any_element()),
                    v,
                ),
                2,
                p,
            ));
        }
        let lado_a_lado = largura >= 900.0;
        let qr = self.cartao_qr(v, cx);
        let lista = self.lista_aparelhos(v, cx);
        let corpo = if lado_a_lado {
            div()
                .flex()
                .items_start()
                .gap(px(20.0))
                .child(div().w(px(LARGURA_QR)).flex_none().child(Self::entrar(qr, 2, p)))
                .child(div().flex_1().min_w_0().child(Self::entrar(lista, 3, p)))
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(Self::entrar(qr, 2, p))
                .child(Self::entrar(lista, 3, p))
        };
        div().size_full().flex().flex_col().child(topo).child(
            div()
                .id("ap_rolagem")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pr(px(8.0))
                .pb(px(24.0))
                .child(corpo),
        )
    }

    fn topo_aparelhos(&mut self, ligado: bool, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let ap = &self.aparelhos;
        let pendentes = ap.lista.iter().filter(|x| x.estado == EstadoAparelho::Pendente).count();
        let permitidos = ap
            .lista
            .iter()
            .filter(|x| x.estado == EstadoAparelho::Permitido)
            .count();
        let conectados = ap.conectados.len();
        let sub = if !ligado {
            tr!("Parear o celular, permitir, escolher o que vai e acompanhar o envio.").to_owned()
        } else if ap.lista.is_empty() {
            tr!("Nenhum aparelho ainda: leia o QR no app do celular.").to_owned()
        } else {
            let mut partes = vec![plural(
                permitidos,
                tr!("aparelho permitido"),
                tr!("aparelhos permitidos"),
            )];
            if pendentes > 0 {
                partes.push(trf!("{pendentes} esperando você", pendentes = pendentes));
            }
            partes.join(" · ")
        };
        let (texto, cor_p) = if !ligado {
            (tr!("Desligado").to_owned(), v.tenue())
        } else if conectados > 0 {
            (
                plural(conectados, tr!("conectado"), tr!("conectados")),
                crate::acesso_ui::tom(VERDE),
            )
        } else {
            (tr!("Ligado").to_owned(), v.ac())
        };
        let pilula = tipo(div(), t().tipo.callout)
            .h(px(36.0))
            .px(px(14.0))
            .rounded_full()
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().size(px(8.0)).rounded_full().bg(cor_p))
            .child(div().text_color(v.texto()).child(texto));
        let botao = if ligado {
            self.botao(
                "ap_desligar",
                Some("wifi-off"),
                tr!("Desligar"),
                false,
                v,
                cx,
                a(AcaoAparelhos::LigarCanal(false)),
            )
        } else {
            self.botao(
                "ap_ligar",
                Some("wifi"),
                tr!("Ligar"),
                true,
                v,
                cx,
                a(AcaoAparelhos::LigarCanal(true)),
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
                .child(Self::cabecalho_flex(tr!("Aparelhos"), &sub, v))
                .child(div().flex().items_center().gap(px(10.0)).child(pilula).child(botao)),
            0,
            p,
        )
    }

    fn cartao_ap(v: &V) -> Div {
        div()
            .p(px(16.0))
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
    }

    /// O QR desenhado: módulos escuros em faixas por linha (uma div por trecho contínuo), sobre branco.
    fn desenho_qr(m: &[Vec<bool>]) -> Div {
        let n = m.len().max(1);
        let borda = 4.0;
        let modulo = (LADO_QR / (n as f32 + 2.0 * borda)).floor().max(1.0);
        let lado = modulo * (n as f32 + 2.0 * borda);
        let preto = hsla([0.07, 0.07, 0.08, 1.0]);
        let mut caixa = div()
            .size(px(lado))
            .rounded(px(10.0))
            .bg(hsla([1.0, 1.0, 1.0, 1.0]))
            .relative();
        for (y, linha) in m.iter().enumerate() {
            let mut x = 0;
            while x < linha.len() {
                if !linha[x] {
                    x += 1;
                    continue;
                }
                let ini = x;
                while x < linha.len() && linha[x] {
                    x += 1;
                }
                caixa = caixa.child(
                    div()
                        .absolute()
                        .left(px(modulo * (borda + ini as f32)))
                        .top(px(modulo * (borda + y as f32)))
                        .w(px(modulo * (x - ini) as f32))
                        .h(px(modulo))
                        .bg(preto),
                );
            }
        }
        caixa
    }

    fn cartao_qr(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let convite = self.aparelhos.convite.clone();
        let novo = self.botao(
            "ap_novo_codigo",
            Some("refresh-cw"),
            tr!("Novo código"),
            false,
            v,
            cx,
            a(AcaoAparelhos::NovoCodigo),
        );
        let copiar = self.botao(
            "ap_copiar",
            Some("copy"),
            tr!("Copiar link"),
            false,
            v,
            cx,
            a(AcaoAparelhos::CopiarLink),
        );
        let ajuda = self.link_ajuda("ap_ajuda", crate::telas::guia::Topico::Fora, v, cx);
        let aceita = self.motor.config().rede.aceitar_pareamento;
        let mut c = Self::cartao_ap(v).flex().flex_col().items_center().gap(px(12.0)).child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(ico("qr-code", 18.0, v.ac()))
                .child(tipo(div(), t().tipo.headline).child(tr!("Parear um aparelho"))),
        );
        let Some(convite) = convite else {
            return c.child(
                div()
                    .h(px(LADO_QR))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Self::girando(22.0, v)),
            );
        };
        if !aceita {
            return c.child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(tr!(
                "Pareamento recusado nas configurações (Rede): ligue \"aceitar pareamento\" para mostrar o QR."
            )));
        }
        c = c
            .child(tipo(div(), t().tipo.callout).w_full().text_color(v.fraco()).child(tr!(
                "No app do celular, toque em Parear e leia o código. Depois é só permitir aqui."
            )))
            .child(match &convite.qr {
                Some(m) => Self::desenho_qr(m),
                None => div()
                    .size(px(LADO_QR))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico("qr-code", 40.0, v.tenue())),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        tipo(div(), t().tipo.title2)
                            .font_family("monospace")
                            .text_color(v.texto())
                            .child(codigo_legivel(&convite.codigo)),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .child(trf!("Ou digite o código · {a0}", a0 = validade(convite.vence))),
                    ),
            )
            .child(div().flex().flex_wrap().gap(px(8.0)).child(novo).child(copiar))
            .child(ajuda);
        self.guia_alvo("ap_qr", c, v, cx)
    }

    /// Botão de linha (id dinâmico): secundário, primário ou perigo.
    #[allow(clippy::too_many_arguments)]
    fn botao_ap(
        &mut self,
        id: String,
        icone: &'static str,
        rotulo: &str,
        estilo: Estilo,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
        let chave = format!("h_{id}");
        let h = self.v(&chave, 0.0);
        let (fundo, frente, borda) = match estilo {
            Estilo::Primario => (cor::misturar(v.acento, v.sobre, 0.10 * h), V::h(v.sobre), None),
            Estilo::Perigo => (
                cor::misturar(v.p.surface_raised, t().tom_erro, 0.10 + 0.10 * h),
                crate::acesso_ui::tom(t().tom_erro),
                Some(hsla(com_alfa(t().tom_erro, 0.4))),
            ),
            Estilo::Secundario => (
                cor::misturar(v.p.surface, v.acento, 0.08 * h),
                v.texto(),
                Some(v.borda()),
            ),
        };
        tipo(div(), t().tipo.callout)
            .id(SharedString::from(id))
            .h(px(32.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .bg(hsla(fundo))
            .when_some(borda, |d, b| d.border_1().border_color(b))
            .text_color(frente)
            .font_weight(peso(600.0))
            .cursor_pointer()
            .child(ico(icone, 14.0, frente))
            .child(rotulo.to_owned())
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    /// Ficha liga/desliga com id dinâmico (permissões, artistas, playlists).
    fn ficha_ap(
        &mut self,
        id: String,
        rotulo: &str,
        ligada: bool,
        v: &V,
        cx: &mut Context<Self>,
        acao: Acao,
    ) -> Stateful<Div> {
        let h_chave = format!("h_{id}");
        let k_chave = format!("k_{id}");
        let h = self.v(&h_chave, 0.0);
        self.alvo(&k_chave, "snappy", if ligada { 1.0 } else { 0.0 });
        let k = self.v(&k_chave, if ligada { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
        let fundo = cor::misturar(v.p.surface, v.acento, 0.06 * h + 0.16 * k);
        let frente = hsla(cor::misturar(v.p.text_muted, v.acento, k));
        tipo(div(), t().tipo.caption)
            .id(SharedString::from(id))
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
            .child(ico(if ligada { "check" } else { "circle" }, 12.0, frente))
            .child(rotulo.to_owned())
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&h_chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    fn lista_aparelhos(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let lista = self.aparelhos.lista.clone();
        let mut d = div().flex().flex_col().gap(px(12.0));
        if lista.is_empty() {
            return d.child(Self::cartao_ap(v).child(Self::vazio_slsk(
                "smartphone",
                tr!("Nenhum aparelho pareado"),
                tr!("Instale o app no celular e leia o QR ao lado. O aparelho aparece aqui pedindo permissão."),
                false,
                None,
                v,
            )));
        }
        let revogados: Vec<&Aparelho> = lista.iter().filter(|x| x.estado == EstadoAparelho::Revogado).collect();
        for (i, ap) in lista
            .iter()
            .enumerate()
            .filter(|(_, x)| x.estado != EstadoAparelho::Revogado)
        {
            d = d.child(self.cartao_aparelho(i, ap, v, cx));
        }
        if !revogados.is_empty() {
            let ver = self.aparelhos.ver_revogados;
            let h = self.v("h_ap_revogados", 0.0);
            d = d.child(
                tipo(div(), t().tipo.callout)
                    .id("ap_revogados")
                    .h(px(34.0))
                    .px(px(10.0))
                    .rounded(px(t().raio.medium))
                    .bg(v.ac_a(0.05 * h))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .text_color(v.fraco())
                    .child(ico(if ver { "chevron-down" } else { "chevron-right" }, 14.0, v.tenue()))
                    .child(plural(
                        revogados.len(),
                        tr!("aparelho revogado"),
                        tr!("aparelhos revogados"),
                    ))
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_ap_revogados", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(|me, _, w, cx| me.executar(&a(AcaoAparelhos::VerRevogados), w, cx))),
            );
            if ver {
                if revogados.len() > 1 {
                    let todos = self.botao_ap(
                        "ap_esquecer_todos".to_owned(),
                        "trash-2",
                        tr!("Esquecer todos"),
                        Estilo::Perigo,
                        v,
                        cx,
                        a(AcaoAparelhos::EsquecerRevogados),
                    );
                    d = d.child(div().flex().child(todos));
                }
                for (i, ap) in lista
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| x.estado == EstadoAparelho::Revogado)
                {
                    d = d.child(self.cartao_aparelho(i, ap, v, cx).opacity(0.7));
                }
            }
        }
        d
    }

    fn cartao_aparelho(&mut self, i: usize, ap: &Aparelho, v: &V, cx: &mut Context<Self>) -> Div {
        let conectado = self.aparelhos.conectados.get(&ap.id).copied();
        let (linha, cor_ponto) = match ap.estado {
            EstadoAparelho::Pendente => (
                trf!("Quer parear · pediu {a0}", a0 = ha_quanto(ap.criado.max(0) as u64)),
                Some(crate::acesso_ui::tom(AMBAR)),
            ),
            EstadoAparelho::Revogado => (tr!("Revogado: não conecta mais").to_owned(), None),
            EstadoAparelho::Permitido => match (conectado, ap.visto) {
                (Some(c), _) => (trf!("Conectado agora · {c}", c = c), Some(crate::acesso_ui::tom(VERDE))),
                (None, Some(t)) => (trf!("Visto {a0}", a0 = ha_quanto(t.max(0) as u64)), None),
                (None, None) => (tr!("Ainda não conectou").to_owned(), None),
            },
        };
        let mut botoes = div().flex().items_center().gap(px(8.0));
        match ap.estado {
            EstadoAparelho::Pendente => {
                botoes = botoes
                    .child(self.botao_ap(
                        format!("ap_recusar{i}"),
                        "x",
                        tr!("Recusar"),
                        Estilo::Secundario,
                        v,
                        cx,
                        a(AcaoAparelhos::Recusar(ap.id.clone())),
                    ))
                    .child(self.botao_ap(
                        format!("ap_permitir{i}"),
                        "circle-check",
                        tr!("Permitir"),
                        Estilo::Primario,
                        v,
                        cx,
                        a(AcaoAparelhos::Permitir(ap.id.clone())),
                    ));
            }
            EstadoAparelho::Permitido => {
                botoes = botoes.child(self.botao_ap(
                    format!("ap_revogar{i}"),
                    "unplug",
                    tr!("Revogar"),
                    Estilo::Perigo,
                    v,
                    cx,
                    a(AcaoAparelhos::Revogar(ap.id.clone())),
                ));
            }
            EstadoAparelho::Revogado => {
                botoes = botoes
                    .child(self.botao_ap(
                        format!("ap_repermitir{i}"),
                        "circle-check",
                        tr!("Permitir de novo"),
                        Estilo::Secundario,
                        v,
                        cx,
                        a(AcaoAparelhos::Permitir(ap.id.clone())),
                    ))
                    .child(self.botao_ap(
                        format!("ap_esquecer{i}"),
                        "trash-2",
                        tr!("Esquecer"),
                        Estilo::Perigo,
                        v,
                        cx,
                        a(AcaoAparelhos::Esquecer(ap.id.clone())),
                    ));
            }
        }
        let cabeca = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .rounded_full()
                    .bg(v.ac_a(0.10))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone_do_tipo(&ap.tipo), 20.0, v.ac()))
                    .when_some(cor_ponto, |d, c| {
                        d.child(
                            div()
                                .absolute()
                                .right(px(0.0))
                                .bottom(px(0.0))
                                .size(px(12.0))
                                .rounded_full()
                                .bg(c)
                                .border_2()
                                .border_color(hsla(v.p.surface_raised)),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(tipo(div(), t().tipo.headline).truncate().child(ap.nome.clone()))
                    .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(linha)),
            )
            .child(botoes);
        let mut c = Self::cartao_ap(v).flex().flex_col().gap(px(14.0)).child(cabeca);
        if ap.estado == EstadoAparelho::Pendente {
            c = c.child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.fraco())
                    .child(tr!("Confira se o nome é o do seu aparelho antes de permitir. Permitido, ele pode pedir álbuns, controlar o player e receber músicas; dá para tirar cada coisa depois.")),
            );
        }
        if ap.estado != EstadoAparelho::Permitido {
            return c;
        }
        if self.aparelhos.antigos.contains(&ap.id) {
            c = c.child(
                div()
                    .p(px(10.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(com_alfa(AMBAR, 0.12)))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico("circle-alert", 16.0, crate::acesso_ui::tom(AMBAR)))
                    .child(tipo(div(), t().tipo.caption).flex_1().min_w_0().text_color(v.texto()).child(tr!(
                        "Este celular tem uma versão antiga do app: atualize-o para ouvir a coleção inteira sem baixar. O resto continua funcionando."
                    ))),
            );
        }
        if let Some(l) = self.linha_ouvindo(i, ap, v) {
            c = c.child(l);
        }
        // permissões
        let mut fichas = div().flex().flex_wrap().gap(px(6.0));
        for (j, (perm, _, nome)) in PERMISSOES.iter().enumerate() {
            let tem = ap.permissoes.iter().any(|n| n == nome_permissao(*perm));
            fichas = fichas.child(self.ficha_ap(
                format!("ap_perm{i}_{j}"),
                i18n::tr(nome),
                tem,
                v,
                cx,
                a(AcaoAparelhos::Permissao(ap.id.clone(), *perm, !tem)),
            ));
        }
        c = c.child(fichas);
        // o que vai e quanto chegou
        let recebe = ap.permissoes.iter().any(|n| n == nome_permissao(Permission::Receive));
        let s = sync::selecao::Selecao::de(&ap.selecao);
        let mudar = self.botao_ap(
            format!("ap_mudar{i}"),
            "pencil",
            tr!("Mudar"),
            Estilo::Secundario,
            v,
            cx,
            a(AcaoAparelhos::Escolher(ap.id.clone())),
        );
        let and = self.aparelhos.andamento.get(&ap.id).cloned().unwrap_or_default();
        let fracao = if and.musicas == 0 {
            0.0
        } else {
            (and.musicas_no_aparelho as f32 / and.musicas as f32).clamp(0.0, 1.0)
        };
        let chave = format!("ap_barra{i}");
        self.alvo(&chave, "smooth", fracao);
        let k = self.v(&chave, 0.0).clamp(0.0, 1.0);
        let completo = and.musicas > 0 && and.musicas_no_aparelho >= and.musicas;
        let mut detalhe = vec![trf!(
            "{a0} de {a1} no aparelho",
            a0 = formatar_num(and.musicas_no_aparelho as u64),
            a1 = plural(and.musicas, tr!("música"), tr!("músicas"))
        )];
        if and.bytes_escolhidos > 0 {
            detalhe.push(gb(and.bytes_escolhidos / (1024 * 1024)));
        }
        if and.musicas_fora_por_espaco > 0 {
            detalhe.push(trf!(
                "{a0} não couberam no limite",
                a0 = plural(and.musicas_fora_por_espaco, tr!("música"), tr!("músicas"))
            ));
        }
        if and.fora_por_limpeza > 0 {
            detalhe.push(trf!(
                "{a0} saíram pela limpeza",
                a0 = plural(and.fora_por_limpeza, tr!("álbum"), tr!("álbuns"))
            ));
        }
        let mut bloco = div()
            .p(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(ico("send", 16.0, v.tenue()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                tipo(div(), t().tipo.micro)
                                    .text_color(v.tenue())
                                    .child(tr!("BAIXADO NO CELULAR")),
                            )
                            .child(tipo(div(), t().tipo.callout).text_color(v.texto()).child(resumo(&s))),
                    )
                    .child(mudar),
            );
        if recebe {
            bloco = bloco
                .child(
                    div()
                        .h(px(6.0))
                        .w_full()
                        .rounded_full()
                        .bg(hsla(com_alfa(v.p.outline, 0.5)))
                        .child(div().h_full().w(relative(k)).rounded_full().bg(if completo {
                            crate::acesso_ui::tom(VERDE)
                        } else {
                            v.ac()
                        })),
                )
                .child(
                    tipo(div(), t().tipo.caption)
                        .text_color(v.fraco())
                        .child(detalhe.join(" · ")),
                );
        } else {
            bloco = bloco.child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .child(tr!("Sem a permissão de receber músicas: nada vai para este aparelho.")),
            );
        }
        c.child(bloco)
    }

    /// "Ouvindo agora" (R11), ou o que tocou por último no aparelho.
    fn linha_ouvindo(&mut self, i: usize, ap: &Aparelho, v: &V) -> Option<Div> {
        let agora = self.aparelhos.ouvindo.get(&ap.id).cloned();
        let chave = format!("ap_ouvindo{i}");
        self.alvo(&chave, "smooth", if agora.is_some() { 1.0 } else { 0.0 });
        let k = self.v(&chave, 0.0).clamp(0.0, 1.0);
        let (capa, sobre, titulo, sub, cor_sobre) = match &agora {
            Some(o) => {
                let mut sub = vec![o.artistas.clone()];
                sub.push(match o.qualidade {
                    None => tr!("Baixada no celular").to_owned(),
                    Some(q) => match q.bits() {
                        0 => tr!("Qualidade original").to_owned(),
                        b => format!("Opus {} kbps", b / 1000),
                    },
                });
                sub.push(match (o.qualidade, o.caminho.as_str()) {
                    (None, _) | (_, "") => String::new(),
                    (_, "local") => tr!("na rede de casa").to_owned(),
                    (_, "relay") => tr!("pelo relay").to_owned(),
                    _ => tr!("fora de casa, direto").to_owned(),
                });
                sub.retain(|x| !x.is_empty());
                let capa = Some(o.capa.clone()).filter(|x| !x.is_empty());
                (capa, tr!("OUVINDO AGORA"), o.titulo.clone(), sub.join(" · "), v.ac())
            }
            None => {
                let (titulo, artistas, quando) = self.aparelhos.ultimas.get(&ap.id)?.clone();
                let ha = ha_quanto(quando.max(0) as u64);
                (
                    None,
                    tr!("OUVIU POR ÚLTIMO"),
                    titulo,
                    format!("{artistas} · {ha}"),
                    v.tenue(),
                )
            }
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .p(px(8.0))
                .rounded(px(t().raio.medium))
                .bg(v.ac_a(0.08 * k))
                .child(self.capa(capa.as_deref(), 44.0, t().raio.small, v))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(tipo(div(), t().tipo.micro).text_color(cor_sobre).child(sobre))
                        .child(tipo(div(), t().tipo.callout).truncate().child(titulo))
                        .child(
                            tipo(div(), t().tipo.caption)
                                .truncate()
                                .text_color(v.fraco())
                                .child(sub),
                        ),
                ),
        )
    }

    // ------------------------------------------------------------------ diálogo da escolha

    pub(crate) fn dialogo_escolha(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let Some(Dialogo::Escolha(ed)) = self.dialogos.dialogo.as_ref() else {
            return div();
        };
        if ed.saida.is_some() {
            return self.escolha_saida(v, altura, cx);
        }
        let (nome, s, base, conferindo) = (ed.nome.clone(), ed.s.clone(), ed.base.clone(), ed.conferindo);
        let (artistas, playlists) = self.aparelhos.opcoes.clone();
        let sw = self.chave_liga("esc_tudo", s.tudo, true, v);
        let h = self.v("h_esc_tudo", 0.0);
        let tudo = div()
            .id("esc_tudo")
            .p(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(cor_mistura(v, 0.04 * h))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(600.0))
                            .child(tr!("Tudo o que a Esteira preparou")),
                    )
                    .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(tr!(
                        "Tudo o que a Esteira já preparou para o celular. Com limite de espaço, o que estiver marcado abaixo entra primeiro."
                    ))),
            )
            .child(sw)
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_esc_tudo", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&a(AcaoAparelhos::EscTudo(!s.tudo)), w, cx)));
        let s = match self.dialogos.dialogo.as_ref() {
            Some(Dialogo::Escolha(ed)) => ed.s.clone(),
            _ => return div(),
        };
        let titulo = |x: &str| {
            tipo(div(), t().tipo.micro)
                .pt(px(14.0))
                .pb(px(6.0))
                .text_color(v.tenue())
                .child(x.to_owned())
        };
        let mut corpo = div().flex().flex_col().child(tudo);
        let caixa = |id: &'static str| {
            div()
                .id(id)
                .max_h(px(132.0))
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
        };
        if !artistas.is_empty() {
            let mut cx_art = caixa("esc_artistas");
            for (i, x) in artistas.iter().enumerate() {
                let tem = s.artistas.iter().any(|y| y.eq_ignore_ascii_case(x));
                cx_art = cx_art.child(self.ficha_ap(
                    format!("esc_art{i}"),
                    x,
                    tem,
                    v,
                    cx,
                    a(AcaoAparelhos::EscArtista(x.clone())),
                ));
            }
            corpo = corpo
                .child(titulo(if s.tudo {
                    tr!("ARTISTAS PRIMEIRO")
                } else {
                    tr!("ARTISTAS")
                }))
                .child(cx_art);
        }
        // o que foi escolhido a dedo no celular: aparece aqui e sai com um clique (o que se tira nesta edição
        // continua à vista, desmarcado, até salvar)
        let uniao = |de: &[String], agora: &[String]| -> Vec<String> {
            let mut r = de.to_vec();
            r.extend(agora.iter().filter(|x| !de.contains(x)).cloned());
            r
        };
        let albuns = uniao(&base.albuns, &s.albuns);
        if !albuns.is_empty() {
            let mut c = caixa("esc_albuns");
            for (i, x) in albuns.iter().take(FICHAS).enumerate() {
                c = c.child(self.ficha_ap(
                    format!("esc_alb{i}"),
                    x.rsplit('/').next().unwrap_or(x),
                    s.albuns.contains(x),
                    v,
                    cx,
                    a(AcaoAparelhos::EscAlbum(x.clone())),
                ));
            }
            corpo = corpo.child(titulo(tr!("ÁLBUNS"))).child(c);
        }
        let musicas = uniao(&base.musicas, &s.musicas);
        if !musicas.is_empty() {
            let mut c = caixa("esc_musicas");
            for (i, x) in musicas.iter().take(FICHAS).enumerate() {
                let nome = x.rsplit('/').next().unwrap_or(x);
                c = c.child(self.ficha_ap(
                    format!("esc_mus{i}"),
                    &engine::escolha::titulo_do_arquivo(nome).1,
                    s.musicas.contains(x),
                    v,
                    cx,
                    a(AcaoAparelhos::EscMusica(x.clone())),
                ));
            }
            if musicas.len() > FICHAS {
                c = c.child(
                    tipo(div(), t().tipo.caption)
                        .py(px(6.0))
                        .text_color(v.tenue())
                        .child(trf!("e mais {a0}", a0 = musicas.len() - FICHAS)),
                );
            }
            corpo = corpo.child(titulo(tr!("MÚSICAS UMA A UMA"))).child(c);
        }
        if !playlists.is_empty() {
            for (so_musicas, rotulo) in [
                (true, tr!("MÚSICAS DAS PLAYLISTS")),
                (false, tr!("ÁLBUNS INTEIROS DAS PLAYLISTS")),
            ] {
                let (id, pre, marcadas) = if so_musicas {
                    ("esc_playlists_m", "esc_plm", &s.playlists_musicas)
                } else {
                    ("esc_playlists", "esc_pl", &s.playlists)
                };
                let mut c = caixa(id);
                for (i, x) in playlists.iter().enumerate() {
                    let tem = marcadas.iter().any(|y| y.eq_ignore_ascii_case(x));
                    c = c.child(self.ficha_ap(
                        format!("{pre}{i}"),
                        x,
                        tem,
                        v,
                        cx,
                        a(if so_musicas {
                            AcaoAparelhos::EscPlaylistMusicas(x.clone())
                        } else {
                            AcaoAparelhos::EscPlaylist(x.clone())
                        }),
                    ));
                }
                corpo = corpo.child(titulo(rotulo)).child(c);
            }
        }
        let outras = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .child(self.ficha_ap(
                "esc_curtidas".into(),
                tr!("Todas as “Amei”"),
                s.curtidas,
                v,
                cx,
                a(AcaoAparelhos::EscCurtidas),
            ))
            .child(self.ficha_ap(
                "esc_pedidos".into(),
                tr!("O que foi pedido pelo celular"),
                s.pedidos,
                v,
                cx,
                a(AcaoAparelhos::EscPedidos),
            ));
        corpo = corpo.child(titulo(tr!("TAMBÉM"))).child(outras);
        // um número escolhido no celular que não está entre os daqui entra na fila, em vez de virar "Não"
        let quantas = |v: &[u32], n: u32| -> Vec<u32> {
            let mut r = v.to_vec();
            if !r.contains(&n) {
                r.push(n);
                r.sort_unstable();
            }
            r
        };
        let nomes = |v: &[u32]| -> Vec<String> {
            v.iter()
                .map(|n| if *n == 0 { tr!("Não").to_owned() } else { n.to_string() })
                .collect()
        };
        let op = quantas(&MAIS_MUSICAS, s.mais_musicas);
        let n = nomes(&op);
        let mais_musicas = self.segmentos_prontos(
            "esc_mais_musicas",
            &n.into_iter().map(|x| ("", x)).collect::<Vec<_>>(),
            op.iter().position(|&n| n == s.mais_musicas).unwrap_or(0),
            64.0,
            op.iter().map(|&n| a(AcaoAparelhos::EscMaisMusicas(n))).collect(),
            v,
            cx,
        );
        let op = quantas(&MAIS, s.mais_tocadas);
        let n = nomes(&op);
        let mais = self.segmentos_prontos(
            "esc_mais",
            &n.into_iter().map(|x| ("", x)).collect::<Vec<_>>(),
            op.iter().position(|&n| n == s.mais_tocadas).unwrap_or(0),
            64.0,
            op.iter().map(|&n| a(AcaoAparelhos::EscMais(n))).collect(),
            v,
            cx,
        );
        let mut op: Vec<u64> = LIMITES_GB.iter().map(|g| g * 1024).collect();
        if !op.contains(&s.limite_mb) {
            op.push(s.limite_mb);
            op.sort_unstable();
        }
        let n: Vec<String> = op
            .iter()
            .map(|&m| if m == 0 { tr!("Sem").to_owned() } else { gb(m) })
            .collect();
        let limite = self.segmentos_prontos(
            "esc_limite",
            &n.into_iter().map(|x| ("", x)).collect::<Vec<_>>(),
            op.iter().position(|&m| m == s.limite_mb).unwrap_or(0),
            if op.len() > LIMITES_GB.len() { 66.0 } else { 72.0 },
            op.iter().map(|&m| a(AcaoAparelhos::EscLimite(m))).collect(),
            v,
            cx,
        );
        let i_limp = LIMPEZAS.iter().position(|&m| m == s.limpeza_meses).unwrap_or(0);
        let limpeza = self.segmentos(
            "esc_limpeza",
            &[
                ("", tr!("Desligada")),
                ("", tr!("3 meses")),
                ("", tr!("6 meses")),
                ("", tr!("12 meses")),
            ],
            i_limp,
            96.0,
            LIMPEZAS.iter().map(|&m| a(AcaoAparelhos::EscLimpeza(m))).collect(),
            v,
            cx,
        );
        corpo = corpo
            .child(titulo(tr!("MÚSICAS MAIS OUVIDAS")))
            .child(div().flex().child(mais_musicas))
            .child(titulo(tr!("ÁLBUNS MAIS TOCADOS")))
            .child(div().flex().child(mais))
            .child(titulo(tr!("LIMITE DE ESPAÇO NO APARELHO")))
            .child(div().flex().child(limite))
            .child(titulo(tr!("LIMPEZA")))
            .child(div().flex().child(limpeza))
            .child(
                tipo(div(), t().tipo.caption)
                    .pt(px(6.0))
                    .text_color(v.tenue())
                    .child(tr!(
                        "Tira do aparelho o que veio por \"tudo\" e não tocou lá nesse tempo. O escolhido à mão fica."
                    )),
            );
        let vazia = s.vazia();
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(AcaoLista::Fechar),
        );
        let salvar = self.botao_dialogo(
            "dlg_ok",
            if conferindo {
                tr!("Conferindo…")
            } else {
                tr!("Salvar")
            },
            Estilo::Primario,
            v,
            cx,
            a(AcaoAparelhos::EscSalvar),
        );
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(trf!("Baixado em {nome}", nome = nome)))
            .child(
                tipo(div(), t().tipo.body)
                    .pt(px(6.0))
                    .pb(px(12.0))
                    .text_color(v.fraco())
                    .child(tr!("O que fica guardado no celular, para ouvir sem o PC; o resto da coleção toca pela rede. As opções se somam, e dá para mudar também pelo celular. Com limite, entram primeiro as músicas uma a uma, depois o resto escolhido à mão, as mais ouvidas, as “Amei” e, por fim, o que sobrar.")),
            )
            .child(
                div()
                    .id("esc_corpo")
                    .max_h(px((altura - 364.0).max(160.0)))
                    .overflow_y_scroll()
                    .pr(px(6.0))
                    .child(corpo),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .p(px(10.0))
                    .rounded(px(t().raio.medium))
                    .bg(v.ac_a(0.08))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico(if vazia { "circle-alert" } else { "circle-check" }, 16.0, if vazia { crate::acesso_ui::tom(AMBAR) } else { v.ac() }))
                    .child(tipo(div(), t().tipo.callout).flex_1().min_w_0().child(if vazia {
                        tr!("Nada escolhido: nada novo vai para o aparelho (o que já está lá fica).").to_owned()
                    } else {
                        resumo(&s)
                    })),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.0))
                    .child(cancelar)
                    .child(salvar),
            )
    }

    /// O passo antes de gravar quando a escolha tira músicas do aparelho: quantas, quanto espaço e quais.
    fn escolha_saida(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let Some(Dialogo::Escolha(ed)) = self.dialogos.dialogo.as_ref() else {
            return div();
        };
        let (nome, p) = (ed.nome.clone(), ed.saida.clone().unwrap_or_default());
        let quantas = plural(p.sair_musicas, tr!("música"), tr!("músicas"));
        let voltar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Voltar"),
            Estilo::Secundario,
            v,
            cx,
            a(AcaoAparelhos::EscVoltar),
        );
        let tirar = self.botao_dialogo(
            "dlg_tirar",
            &trf!("Tirar {a0} e salvar", a0 = quantas),
            Estilo::Perigo,
            v,
            cx,
            a(AcaoAparelhos::EscConfirmar),
        );
        let mut lista = div()
            .id("esc_saida")
            .max_h(px((altura - 320.0).clamp(120.0, 360.0)))
            .overflow_y_scroll()
            .rounded(px(t().raio.medium))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
            .py(px(6.0));
        for x in &p.sair {
            lista = lista.child(
                div()
                    .px(px(12.0))
                    .py(px(5.0))
                    .child(tipo(div(), t().tipo.callout).truncate().child(x.titulo.clone()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.fraco())
                            .child(x.album.clone()),
                    ),
            );
        }
        if p.sair_musicas > p.sair.len() {
            lista = lista.child(
                tipo(div(), t().tipo.caption)
                    .px(px(12.0))
                    .py(px(6.0))
                    .text_color(v.tenue())
                    .child(trf!("e mais {a0}", a0 = p.sair_musicas - p.sair.len())),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(
                tipo(div(), t().tipo.headline)
                    .child(trf!("Vão sair de {nome}: {a0}", nome = nome, a0 = quantas)),
            )
            .child(
                tipo(div(), t().tipo.body)
                    .pt(px(6.0))
                    .pb(px(12.0))
                    .text_color(v.fraco())
                    .child(tr!(
                        "Elas vieram deste PC e não estão na escolha nova. Continuam no PC, e voltam ao aparelho se você as escolher de novo. O que já era do aparelho não é tocado."
                    )),
            )
            .child(lista)
            .child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.0))
                    .child(voltar)
                    .child(tirar),
            )
    }
}

fn cor_mistura(v: &V, k: f32) -> Hsla {
    hsla(cor::misturar(v.p.surface_raised, v.acento, k))
}
