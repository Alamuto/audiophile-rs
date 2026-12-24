//! A tela da esteira (R4.8): o caminho do que foi baixado até o celular. Acompanhar cada pedido, escolher candidato, ver o laudo
//! (integridade e espectro), aprovar a revisão de metadados e a linha do tempo.

use core_pipeline::busca::{Candidato, Confianca};
use core_pipeline::estados::Estado;
use core_pipeline::esteira::{espera_soulseek, vem_direto};
use core_pipeline::pedidos::Pedido;
use serde_json::Value;

use crate::render::*;
use crate::telas::esteira::{AcaoEsteira, Filtro, candidatos, pronto, revisoes};
use crate::telas::slsk::desenho::{AMBAR, VERDE, VERMELHO, cor_tom};
use crate::telas::slsk::{Tom, bytes, plural, velocidade};
use crate::telas::social::ha_quanto;

fn e(a: AcaoEsteira) -> Acao {
    Acao::Esteira(a)
}

const LARGURA_LISTA: f32 = 340.0;
const ALTURA_LINHA: f32 = 58.0;

/// A cor do estado: verde pronto, vermelho erro, âmbar esperando você, acento trabalhando.
fn tom(e: Estado) -> Option<Tom> {
    match e {
        _ if pronto(e) => Some(Tom::Bom),
        Estado::Erro | Estado::Quarentena => Some(Tom::Ruim),
        Estado::Escolhendo | Estado::SemResultado | Estado::NaWishlist => Some(Tom::Andando),
        Estado::Cancelado => Some(Tom::Neutro),
        _ => None,
    }
}

fn cor_estado(e: Estado, v: &V) -> Hsla {
    tom(e).map_or_else(|| v.ac(), |t| cor_tom(t, v))
}

fn ms_para_s(ms: i64) -> u64 {
    (ms.max(0) / 1000) as u64
}

fn texto_de(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// "FLAC 24/96", "MP3 320".
fn qualidade(c: &Candidato) -> String {
    let mut q = c.formato.clone();
    match (c.bits, c.taxa) {
        (Some(b), Some(t)) if b > 0 && t > 0 => {
            let khz = format!("{:.1}", t as f64 / 1000.0);
            q.push_str(&format!(" {b}/{}", khz.trim_end_matches(".0")));
        }
        _ => {}
    }
    q
}

impl Casca {
    pub(crate) fn tela_esteira(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        self.esteira_ao_mostrar(cx);
        let c = self.motor.config();
        let c = &c.esteira;
        let ligada = self.motor.esteira_ligada();
        let topo = self.topo_esteira(ligada, c.colecao.as_os_str().is_empty(), p, v, cx);
        if c.colecao.as_os_str().is_empty() || !ligada {
            let sem_colecao = c.colecao.as_os_str().is_empty();
            let botao = if sem_colecao {
                self.botao(
                    "est_colecao",
                    Some("folder-open"),
                    tr!("Escolher a pasta da coleção"),
                    true,
                    v,
                    cx,
                    e(AcaoEsteira::EscolherColecao),
                )
            } else {
                self.botao(
                    "est_ligar_v",
                    Some("zap"),
                    tr!("Ligar a esteira"),
                    true,
                    v,
                    cx,
                    e(AcaoEsteira::Ligar(true)),
                )
            };
            let (titulo, texto) = if sem_colecao {
                (
                    tr!("A esteira ainda não tem coleção"),
                    tr!(
                        "Ela procura o que você pede (no site do link, nos seus plugins e no Soulseek) e recebe o que \
                     você baixa. Depois confere se o arquivo está inteiro e se o FLAC é de verdade, completa as \
                     informações e a capa, guarda na coleção e prepara a cópia do celular. Escolha a pasta da coleção \
                     para começar."
                    ),
                )
            } else {
                (
                    tr!("A esteira está desligada"),
                    tr!("Os pedidos ficam guardados. Ligada, ela retoma o que parou e segue sozinha."),
                )
            };
            let ajuda = self.link_ajuda("est_ajuda", crate::telas::guia::Topico::Esteira, v, cx);
            let pe = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.0))
                .child(botao)
                .child(ajuda);
            return div().size_full().flex().flex_col().child(topo).child(Self::entrar(
                Self::vazio_slsk("workflow", titulo, texto, false, Some(pe.into_any_element()), v),
                2,
                p,
            ));
        }
        let filtros = self.filtros_esteira(v, cx);
        let aviso = self.aviso_curadoria(v, cx);
        let compacto = largura < 900.0;
        let lista = self.lista_esteira(compacto, v, cx);
        let k = self.v("est_detalhe", 1.0).clamp(0.0, 1.0);
        let detalhe = self.detalhe_esteira(v, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(topo)
            .when_some(aviso, |d, a| d.child(Self::entrar(a, 2, p)))
            .child(Self::entrar(filtros, 2, p))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pt(px(12.0))
                    .flex()
                    .gap(px(16.0))
                    .opacity(suave(0.15, 0.9, p))
                    .child(lista)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .relative()
                            .top(px(6.0 * (1.0 - k)))
                            .opacity(suave(0.0, 0.8, k))
                            .child(detalhe),
                    ),
            )
    }

    fn topo_esteira(&mut self, ligada: bool, sem_colecao: bool, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let es = &self.esteira;
        let andando = es.contagem(Filtro::Andando);
        let esperando = es.contagem(Filtro::Esperando);
        let sub = if sem_colecao {
            tr!("Tudo o que você pede ou baixa passa por aqui: a Esteira procura, confere, organiza na coleção e prepara a cópia do celular.").to_owned()
        } else if !ligada {
            tr!("Desligada: nada anda até ligar.").to_owned()
        } else if andando + esperando == 0 {
            tr!("Tudo em dia. O que você pedir, colar ou baixar entra aqui sozinho.").to_owned()
        } else {
            let mut partes = Vec::new();
            if andando > 0 {
                partes.push(trf!(
                    "{a0} andando",
                    a0 = plural(andando, tr!("pedido"), tr!("pedidos"))
                ));
            }
            if esperando > 0 {
                partes.push(trf!("{esperando} esperando você", esperando = esperando));
            }
            partes.join(" · ")
        };
        let atual = self.motor.esteira_atual().is_some();
        let (texto, cor_p) = if !ligada {
            (tr!("Desligada"), v.tenue())
        } else if atual {
            (tr!("Trabalhando"), v.ac())
        } else {
            (tr!("Ligada"), crate::acesso_ui::tom(VERDE))
        };
        let colar = ligada.then(|| {
            self.botao(
                "est_colar",
                Some("clipboard-paste"),
                tr!("Colar link"),
                false,
                v,
                cx,
                e(AcaoEsteira::ColarLink),
            )
        });
        let pulso = if atual { pulso_lento() } else { 1.0 };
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
            .child(div().size(px(8.0)).rounded_full().bg(cor_p).opacity(0.5 + 0.5 * pulso))
            .child(div().text_color(v.texto()).child(texto));
        let botao = if ligada {
            self.botao(
                "est_desligar",
                Some("square"),
                tr!("Desligar"),
                false,
                v,
                cx,
                e(AcaoEsteira::Ligar(false)),
            )
        } else if sem_colecao {
            self.botao(
                "est_colecao_topo",
                Some("folder-open"),
                tr!("Escolher coleção"),
                true,
                v,
                cx,
                e(AcaoEsteira::EscolherColecao),
            )
        } else {
            self.botao(
                "est_ligar",
                Some("zap"),
                tr!("Ligar"),
                true,
                v,
                cx,
                e(AcaoEsteira::Ligar(true)),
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
                .child(Self::cabecalho_flex(tr!("Esteira"), &sub, v))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(pilula)
                        .children(colar)
                        .child(botao),
                ),
            0,
            p,
        )
    }

    /// A remoção propagada reteve muita coisa de uma vez: pede confirmação.
    fn aviso_curadoria(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        let r = self.motor.curadoria_ultima()?.remocao?;
        if r.retidos == 0 {
            return None;
        }
        let confirmar = self.botao(
            "est_confirmar_rem",
            Some("trash-2"),
            tr!("Tirar do celular"),
            false,
            v,
            cx,
            e(AcaoEsteira::Curar(true)),
        );
        Some(
            div()
                .mt(px(12.0))
                .p(px(12.0))
                .rounded(px(t().raio.medium))
                .bg(hsla(cor::com_alfa(AMBAR, 0.10)))
                .border_1()
                .border_color(hsla(cor::com_alfa(AMBAR, 0.45)))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(ico("circle-alert", 18.0, crate::acesso_ui::tom(AMBAR)))
                .child(tipo(div(), t().tipo.callout).flex_1().child(trf!(
                    "{a0} da coleção sumiram de uma vez. Confirme para tirar as versões do celular \
                             (vão para a lixeira por 30 dias).",
                    a0 = plural(r.retidos, tr!("arquivo"), tr!("arquivos"))
                )))
                .child(confirmar),
        )
    }

    fn filtros_esteira(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let mut d = div().pt(px(14.0)).flex().items_center().gap(px(8.0));
        for (i, f) in Filtro::TODOS.into_iter().enumerate() {
            let sel = self.esteira.filtro == f;
            let n = self.esteira.contagem(f);
            let chave = format!("h_est_f{i}");
            let h = self.v(&chave, 0.0);
            let k_chave = format!("k_est_f{i}");
            self.alvo(&k_chave, "snappy", if sel { 1.0 } else { 0.0 });
            let k = self.v(&k_chave, if sel { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
            let frente = hsla(cor::misturar(v.p.text_muted, v.acento, k));
            let realce = f == Filtro::Esperando && n > 0;
            d = d.child(
                tipo(div(), t().tipo.callout)
                    .id(("est_f", i))
                    .h(px(32.0))
                    .px(px(12.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.06 * h + 0.16 * k)))
                    .border_1()
                    .border_color(hsla(cor::misturar(v.p.outline, v.acento, 0.6 * k)))
                    .text_color(frente)
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(ico(f.icone(), 14.0, frente))
                    .child(f.nome())
                    .when(n > 0, |d| {
                        d.child(
                            tipo(div(), t().tipo.micro)
                                .px(px(6.0))
                                .h(px(18.0))
                                .flex()
                                .items_center()
                                .rounded_full()
                                .bg(if realce {
                                    hsla(cor::com_alfa(AMBAR, 0.22))
                                } else {
                                    v.ac_a(0.12)
                                })
                                .text_color(if realce { crate::acesso_ui::tom(AMBAR) } else { v.ac() })
                                .child(n.to_string()),
                        )
                    })
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        cx.listener(move |me, _, w, cx| me.executar(&Acao::Esteira(AcaoEsteira::Filtro(f)), w, cx)),
                    ),
            );
        }
        if self.esteira.filtro == Filtro::Esperando && self.esteira.em_espera().len() > 1 {
            for (id, icone, nome, rever) in [
                ("est_rever_todos", "rotate-ccw", tr!("Rever todos"), true),
                ("est_cancelar_todos", "x", tr!("Cancelar todos"), false),
            ] {
                let acao = Acao::Esteira(AcaoEsteira::PerguntarTodos(rever));
                d = d.child(self.botao(id, Some(icone), nome, false, v, cx, acao));
            }
        }
        if let Some(err) = &self.esteira.erro {
            d = d.child(
                tipo(div(), t().tipo.caption)
                    .text_color(crate::acesso_ui::tom(VERMELHO))
                    .child(trf!("Não li os pedidos: {err}", err = err)),
            );
        }
        d
    }

    /// Progresso do download de um pedido pelas transferências do Soulseek: (fração, bytes/s).
    fn progresso_pedido(&self, p: &Pedido) -> Option<(f32, u64)> {
        if vem_direto(p) {
            let f = p.laudo.pointer("/direta/progresso").and_then(Value::as_f64)?;
            return Some((f as f32, 0));
        }
        let dl = p.laudo.get("download")?;
        let usuario = dl.get("usuario")?.as_str()?;
        let caminhos: Vec<&str> = dl
            .get("caminhos")?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let (mut feito, mut total, mut vel) = (0u64, 0u64, 0u64);
        for t in self.slsk.downloads.values() {
            if t.usuario == usuario && caminhos.contains(&t.caminho.as_str()) {
                feito += t.feito;
                total += t.tamanho;
                vel += t.velocidade;
            }
        }
        let total = total.max(dl.get("total").and_then(Value::as_u64).unwrap_or(0));
        (total > 0).then(|| ((feito as f32 / total as f32).clamp(0.0, 1.0), vel))
    }

    fn lista_esteira(&mut self, compacto: bool, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let k = self.v("est_lista", 1.0).clamp(0.0, 1.0);
        let visiveis: Vec<Pedido> = self.esteira.visiveis().into_iter().cloned().collect();
        let sel = self.esteira.sel.clone();
        let atual = self.motor.esteira_atual();
        let mut lista = div()
            .id("est_lista")
            .w(px(if compacto { 280.0 } else { LARGURA_LISTA }))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pr(px(4.0))
            .opacity(suave(0.0, 0.8, k));
        if visiveis.is_empty() {
            let (titulo, texto) = match self.esteira.filtro {
                Filtro::Andando => (
                    tr!("Nada andando"),
                    tr!(
                        "Peça uma música na Busca, cole um link ou baixe no Soulseek: o pedido aparece aqui enquanto anda."
                    ),
                ),
                Filtro::Esperando => (
                    tr!("Nada esperando você"),
                    tr!("Escolhas, quarentenas e erros aparecem aqui."),
                ),
                Filtro::Prontos => (tr!("Nada chegou ainda"), tr!("O que já chegou à coleção aparece aqui.")),
                Filtro::Todos => (
                    tr!("Nada ainda"),
                    tr!("Peça na Busca, cole um link, traga do Spotify ou peça pelo celular."),
                ),
            };
            return lista.child(
                div()
                    .pt(px(40.0))
                    .px(px(16.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(ico(self.esteira.filtro.icone(), 20.0, v.tenue()))
                    .child(tipo(div(), t().tipo.body).font_weight(peso(600.0)).child(titulo))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_center()
                            .text_color(v.fraco())
                            .child(texto),
                    ),
            );
        }
        for (i, p) in visiveis.iter().enumerate() {
            let e_sel = sel.as_deref() == Some(p.id.as_str());
            let chave = format!("h_est_p{i}");
            let h = self.v(&chave, 0.0);
            let cor_p = cor_estado(p.estado, v);
            let trabalhando = atual.as_deref() == Some(p.id.as_str())
                || matches!(p.estado, Estado::Buscando | Estado::Baixando | Estado::Convertendo)
                    && !self.espera_prontos(p.estado);
            let pulso = if trabalhando { pulso_lento() } else { 1.0 };
            let prog = (p.estado == Estado::Baixando)
                .then(|| self.progresso_pedido(p))
                .flatten();
            let mut sub = vec![if self.espera_prontos(p.estado) {
                tr!("Na coleção, sem a cópia convertida").to_owned()
            } else {
                p.estado.rotulo().to_owned()
            }];
            if let Some((f, vel)) = prog {
                sub.push(format!("{:.0}%", f * 100.0));
                if vel > 0 {
                    sub.push(velocidade(vel));
                }
            } else {
                sub.push(ha_quanto(ms_para_s(p.atualizado)));
            }
            let id = p.id.clone();
            let titulo = if p.titulo.is_empty() {
                p.consulta.clone().unwrap_or_else(|| p.id.clone())
            } else {
                p.titulo.clone()
            };
            lista = lista.child(
                div()
                    .id(("est_p", i))
                    .flex_none()
                    .h(px(ALTURA_LINHA))
                    .px(px(12.0))
                    .rounded(px(t().raio.medium))
                    .relative()
                    .cursor_pointer()
                    .bg(if e_sel { v.ac_a(0.12) } else { v.ac_a(0.05 * h) })
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .relative()
                            .size(px(10.0))
                            .flex_none()
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded_full()
                                    .bg(cor_p)
                                    .opacity(0.2 + 0.3 * pulso),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(2.0))
                                    .left(px(2.0))
                                    .size(px(6.0))
                                    .rounded_full()
                                    .bg(cor_p),
                            ),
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
                                    .truncate()
                                    .font_weight(peso(if e_sel { 600.0 } else { 500.0 }))
                                    .child(titulo),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(sub.join(" · ")),
                            ),
                    )
                    .when_some(prog, |d, (f, _)| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(6.0))
                                .left(px(34.0))
                                .right(px(12.0))
                                .h(px(2.0))
                                .rounded_full()
                                .bg(v.ac_a(0.15))
                                .child(div().h_full().w(relative(f)).rounded_full().bg(v.ac())),
                        )
                    })
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&Acao::Esteira(AcaoEsteira::Selecionar(id.clone())), w, cx)
                    })),
            );
        }
        lista
    }

    fn secao_esteira(titulo: &str, icone: &str, v: &V) -> Div {
        div()
            .pt(px(18.0))
            .pb(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(ico(icone, 15.0, v.fraco()))
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.fraco())
                    .font_weight(peso(600.0))
                    .child(titulo.to_uppercase()),
            )
    }

    fn cartao_esteira(v: &V) -> Div {
        div()
            .p(px(14.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
    }

    fn detalhe_esteira(&mut self, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let base = div().id("est_detalhe").size_full().overflow_y_scroll().pr(px(8.0));
        let Some(p) = self.esteira.selecionado().cloned() else {
            return base.child(Self::vazio_slsk(
                "workflow",
                tr!("Escolha um pedido"),
                tr!("O detalhe mostra os candidatos, o download, o laudo e a linha do tempo."),
                false,
                None,
                v,
            ));
        };
        let mut d = base.child(self.cabeca_pedido(&p, v, cx));
        if espera_soulseek(&p) {
            d = d.child(self.espera_soulseek_pedido(&p, v, cx));
        }
        if !p.erro.is_empty() {
            d = d.child(
                div()
                    .mt(px(12.0))
                    .p(px(12.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(com_alfa(VERMELHO, 0.08)))
                    .border_1()
                    .border_color(hsla(com_alfa(VERMELHO, 0.35)))
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .child(ico("circle-x", 16.0, crate::acesso_ui::tom(VERMELHO)))
                    .child(tipo(div(), t().tipo.callout).flex_1().child(p.erro.clone())),
            );
        }
        if matches!(p.estado, Estado::NaFila | Estado::Baixando) {
            d = d.child(self.download_pedido(&p, v));
        }
        let cands = candidatos(&p);
        if !cands.is_empty() {
            d = d.child(self.candidatos_pedido(&p, &cands, v, cx));
        }
        if let Some(l) = Self::laudo_pedido(&p, v) {
            d = d.child(l);
        }
        let revs = revisoes(&p);
        if !revs.is_empty() {
            d = d.child(self.revisao_pedido(&p, &revs, v, cx));
        }
        d.child(self.linha_pedido(v))
    }

    /// Não deu pelos plugins (ou não há plugin) e não há conta do Soulseek: diz isso com todas as letras e leva à
    /// tela da conta. O pedido continua sozinho quando a conta for ligada.
    fn espera_soulseek_pedido(&mut self, p: &Pedido, v: &V, cx: &mut Context<Self>) -> Div {
        let plugins = p.laudo.pointer("/espera_soulseek/plugins").and_then(Value::as_bool) == Some(true);
        let texto = if plugins {
            tr!(
                "Não deu pelos plugins, e o Soulseek não está configurado. Configure a conta e o pedido continua sozinho."
            )
        } else {
            tr!("O Soulseek não está configurado. Configure a conta e o pedido continua sozinho.")
        };
        div()
            .mt(px(12.0))
            .p(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(AMBAR, 0.08)))
            .border_1()
            .border_color(hsla(com_alfa(AMBAR, 0.35)))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .child(ico("clock", 16.0, crate::acesso_ui::tom(AMBAR)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .font_weight(peso(600.0))
                                    .child(tr!("Esperando o Soulseek")),
                            )
                            .child(tipo(div(), t().tipo.callout).w_full().child(texto)),
                    ),
            )
            .child(div().flex().child(self.botao(
                "est_configurar_slsk",
                Some("radio"),
                tr!("Configurar o Soulseek"),
                true,
                v,
                cx,
                e(AcaoEsteira::ConfigurarSoulseek),
            )))
    }

    fn cabeca_pedido(&mut self, p: &Pedido, v: &V, cx: &mut Context<Self>) -> Div {
        let cor_p = cor_estado(p.estado, v);
        let titulo = if p.titulo.is_empty() {
            p.consulta.clone().unwrap_or_else(|| p.id.clone())
        } else {
            p.titulo.clone()
        };
        let mut info = vec![format!("criado {}", ha_quanto(ms_para_s(p.criado)))];
        if !p.origem.is_empty() {
            info.insert(0, format!("de {}", p.origem));
        }
        if p.tentativas > 0 {
            info.push(plural(p.tentativas as usize, tr!("tentativa"), tr!("tentativas")));
        }
        let id = p.id.clone();
        let mut botoes = div().flex().flex_wrap().items_center().gap(px(8.0)).pt(px(12.0));
        let est = p.estado;
        let mut n_botoes = 0;
        if est == Estado::Quarentena {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_aceitar",
                Some("shield-check"),
                tr!("Aceitar mesmo assim"),
                true,
                v,
                cx,
                e(AcaoEsteira::AceitarQuarentena(id.clone())),
            ));
        }
        if matches!(
            est,
            Estado::Erro | Estado::SemResultado | Estado::NaWishlist | Estado::Quarentena | Estado::Escolhendo
        ) {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_tentar",
                Some("rotate-ccw"),
                tr!("Tentar de novo"),
                !matches!(est, Estado::Quarentena | Estado::Escolhendo),
                v,
                cx,
                e(AcaoEsteira::TentarDeNovo(id.clone())),
            ));
        }
        let tem_alternativa = candidatos(p).iter().any(|c| !c.alternativas.is_empty()) || candidatos(p).len() > 1;
        if vem_direto(p) {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_trocar",
                Some("radio"),
                tr!("Usar o Soulseek"),
                false,
                v,
                cx,
                e(AcaoEsteira::TrocarFonte(id.clone())),
            ));
        } else if matches!(est, Estado::NaFila | Estado::Baixando | Estado::Erro) && tem_alternativa {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_trocar",
                Some("repeat"),
                tr!("Trocar fonte"),
                false,
                v,
                cx,
                e(AcaoEsteira::TrocarFonte(id.clone())),
            ));
        }
        if matches!(est, Estado::Escolhendo | Estado::SemResultado) {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_wishlist",
                Some("star-plus"),
                tr!("Para a wishlist"),
                false,
                v,
                cx,
                e(AcaoEsteira::ParaWishlist(id.clone())),
            ));
        }
        if let Some(pasta) = p.pasta_album.clone().filter(|x| x.exists()) {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_pasta",
                Some("folder-open"),
                tr!("Abrir pasta"),
                false,
                v,
                cx,
                e(AcaoEsteira::AbrirPasta(pasta)),
            ));
        }
        if !est.terminal() {
            n_botoes += 1;
            botoes = botoes.child(self.botao(
                "est_cancelar",
                Some("x"),
                tr!("Cancelar"),
                false,
                v,
                cx,
                e(AcaoEsteira::Cancelar(id)),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        tipo(div(), t().tipo.micro)
                            .px(px(8.0))
                            .h(px(22.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .rounded_full()
                            .bg(cor_p.opacity(0.14))
                            .text_color(cor_p)
                            .font_weight(peso(600.0))
                            .child(div().size(px(6.0)).rounded_full().bg(cor_p))
                            .child(est.rotulo()),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .child(info.join(" · ")),
                    ),
            )
            .child(tipo(div(), t().tipo.title2).child(titulo))
            .when_some(p.consulta.clone().filter(|c| *c != p.titulo), |d, c| {
                d.child(
                    tipo(div(), t().tipo.callout)
                        .text_color(v.fraco())
                        .child(trf!("Busca: {c}", c = c)),
                )
            })
            .when(self.espera_prontos(est), |d| {
                d.child(
                    tipo(div(), t().tipo.callout)
                        .text_color(v.fraco())
                        .child(tr!("Já dá para ouvir. A cópia convertida só é feita com uma pasta Para o celular, em Configurações › Esteira.")),
                )
            })
            .when(n_botoes > 0, |d| d.child(botoes))
    }

    /// O pedido já está na coleção e só espera a pasta de prontos, que ninguém escolheu.
    fn espera_prontos(&self, e: Estado) -> bool {
        e == Estado::Convertendo && self.motor.config().esteira.prontos.as_os_str().is_empty()
    }

    fn download_pedido(&self, p: &Pedido, v: &V) -> Div {
        let dl = p.laudo.get("download").cloned().unwrap_or(Value::Null);
        let usuario = texto_de(&dl, "usuario");
        let n = dl.get("caminhos").and_then(Value::as_array).map_or(0, Vec::len);
        let total = dl.get("total").and_then(Value::as_u64).unwrap_or(0);
        let prog = self.progresso_pedido(p);
        let f = prog.map_or(0.0, |x| x.0);
        let mut linha = Vec::new();
        if !usuario.is_empty() {
            linha.push(format!("de {usuario}"));
        }
        if vem_direto(p) {
            linha.push(trf!("vindo de {a0}", a0 = texto_de(&p.laudo["direta"], "fonte")));
        }
        if n > 0 {
            linha.push(plural(n, tr!("arquivo"), tr!("arquivos")));
        }
        if total > 0 {
            linha.push(bytes(total));
        }
        if let Some((_, vel)) = prog.filter(|x| x.1 > 0) {
            linha.push(velocidade(vel));
        }
        let estado = if p.estado == Estado::NaFila {
            tr!("Na fila do outro lado")
        } else {
            tr!("Baixando")
        };
        div().child(Self::secao_esteira(tr!("Download"), "download", v)).child(
            Self::cartao_esteira(v)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(tipo(div(), t().tipo.body).font_weight(peso(600.0)).child(estado))
                        .child(
                            tipo(div(), t().tipo.body)
                                .text_color(v.ac())
                                .child(format!("{:.0}%", f * 100.0)),
                        ),
                )
                .child(
                    div()
                        .h(px(6.0))
                        .rounded_full()
                        .bg(v.ac_a(0.15))
                        .child(div().h_full().w(relative(f)).rounded_full().bg(v.ac())),
                )
                .child(
                    tipo(div(), t().tipo.caption)
                        .text_color(v.fraco())
                        .child(linha.join(" · ")),
                ),
        )
    }

    fn candidatos_pedido(&mut self, p: &Pedido, cands: &[Candidato], v: &V, cx: &mut Context<Self>) -> Div {
        let escolhido = p.candidato.get("id").and_then(Value::as_str).map(str::to_owned);
        let pode_escolher = matches!(p.estado, Estado::Escolhendo | Estado::SemResultado | Estado::Erro);
        let titulo = if pode_escolher {
            trf!("Escolha uma fonte · {a0}", a0 = cands.len())
        } else {
            trf!("Fontes · {a0}", a0 = cands.len())
        };
        let mut lista = div().flex().flex_col().gap(px(6.0));
        for (i, c) in cands.iter().take(30).enumerate() {
            let e_escolhido = escolhido.as_deref() == Some(c.id.as_str());
            let chave = format!("h_est_c{i}");
            let h = self.v(&chave, 0.0);
            let (cor_c, rot_c) = match c.confianca {
                Confianca::Alta => (crate::acesso_ui::tom(VERDE), "alta"),
                Confianca::Media => (crate::acesso_ui::tom(AMBAR), tr!("média")),
                Confianca::Baixa => (v.tenue(), "baixa"),
            };
            let faixas = if c.faixas_esperadas > 0 {
                trf!("{a0}/{a1} faixas", a0 = c.faixas, a1 = c.faixas_esperadas)
            } else {
                plural(c.faixas, tr!("faixa"), tr!("faixas"))
            };
            let mut detalhes = vec![qualidade(c), faixas, format!("{:.0} MB", c.tamanho_mb)];
            detalhes.push(format!(
                "{}{}",
                c.fonte.usuario,
                if c.fonte.vaga_livre { "" } else { " (fila)" }
            ));
            if !c.alternativas.is_empty() {
                detalhes.push(trf!("+{a0} cópias", a0 = c.alternativas.len()));
            }
            let nome = match c.ano {
                Some(a) => format!("{} — {} ({a})", c.artista, c.album),
                None => format!("{} — {}", c.artista, c.album),
            };
            let nome = match nome.strip_prefix(" — ") {
                Some(so_album) => so_album.to_owned(),
                None => nome,
            };
            let avisos = c.avisos.join(" · ");
            let id_p = p.id.clone();
            let id_c = c.id.clone();
            lista = lista.child(
                div()
                    .id(("est_c", i))
                    .p(px(12.0))
                    .rounded(px(t().raio.medium))
                    .bg(if e_escolhido {
                        v.ac_a(0.12)
                    } else {
                        hsla(cor::misturar(v.p.surface_raised, v.acento, 0.05 * h))
                    })
                    .border_1()
                    .border_color(if e_escolhido {
                        v.ac_a(0.5)
                    } else {
                        hsla(com_alfa(v.p.outline, 0.6))
                    })
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        tipo(div(), t().tipo.micro)
                            .w(px(52.0))
                            .flex_none()
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(cor_c.opacity(0.14))
                            .text_color(cor_c)
                            .font_weight(peso(600.0))
                            .child(rot_c),
                    )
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
                                    .gap(px(6.0))
                                    .child(
                                        tipo(div(), t().tipo.body)
                                            .truncate()
                                            .font_weight(peso(500.0))
                                            .child(nome),
                                    )
                                    .when(c.na_colecao, |d| {
                                        d.child(
                                            tipo(div(), t().tipo.micro)
                                                .px(px(6.0))
                                                .rounded_full()
                                                .bg(v.ac_a(0.12))
                                                .text_color(v.ac())
                                                .child(tr!("já tenho")),
                                        )
                                    }),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(detalhes.join(" · ")),
                            )
                            .when(!avisos.is_empty(), |d| {
                                d.child(
                                    tipo(div(), t().tipo.caption)
                                        .truncate()
                                        .text_color(crate::acesso_ui::tom(AMBAR))
                                        .child(avisos),
                                )
                            }),
                    )
                    .when(e_escolhido, |d| d.child(ico("check", 16.0, v.ac())))
                    .when(pode_escolher && !e_escolhido, |d| {
                        d.cursor_pointer()
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .flex_none()
                                    .opacity(0.4 + 0.6 * h)
                                    .text_color(v.ac())
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(ico("download", 14.0, v.ac()))
                                    .child(tr!("Baixar")),
                            )
                            .on_click(cx.listener(move |me, _, w, cx| {
                                me.executar(&Acao::Esteira(AcaoEsteira::Escolher(id_p.clone(), id_c.clone())), w, cx)
                            }))
                    })
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    })),
            );
        }
        div().child(Self::secao_esteira(&titulo, "list-filter", v)).child(lista)
    }

    /// Integridade, espectro (com o desenho do primeiro arquivo suspeito), conversão e letras.
    fn laudo_pedido(p: &Pedido, v: &V) -> Option<Div> {
        let l = &p.laudo;
        let mut linhas: Vec<(&'static str, Hsla, String)> = Vec::new();
        if let Some(i) = l.get("integridade") {
            let ok = i.get("conferidos").and_then(Value::as_u64).unwrap_or(0);
            let ruins = i.get("reprovados").and_then(Value::as_array).map_or(0, Vec::len);
            if ruins > 0 {
                linhas.push((
                    "circle-x",
                    crate::acesso_ui::tom(VERMELHO),
                    trf!(
                        "Integridade: {a0} com defeito",
                        a0 = plural(ruins, tr!("arquivo"), tr!("arquivos"))
                    ),
                ));
            } else {
                linhas.push((
                    "shield-check",
                    crate::acesso_ui::tom(VERDE),
                    trf!("Integridade: {a0} conferidos, nenhum defeito", a0 = ok),
                ));
            }
        }
        let espectro = l.get("espectro");
        if let Some(s) = espectro {
            let veredito = texto_de(s, "veredito");
            let rotulo = texto_de(s, "rotulo");
            let (icone, cor_e) = match veredito.as_str() {
                "ok" => ("audio-waveform", crate::acesso_ui::tom(VERDE)),
                "com_perdas" => ("circle-alert", crate::acesso_ui::tom(VERMELHO)),
                "suspeito" => ("circle-alert", crate::acesso_ui::tom(AMBAR)),
                _ => ("audio-waveform", v.tenue()),
            };
            linhas.push((
                icone,
                cor_e,
                if rotulo.is_empty() {
                    tr!("Espectro: sem sinais de FLAC falso").to_owned()
                } else {
                    trf!("Espectro: {rotulo}", rotulo = rotulo)
                },
            ));
        }
        if let Some(c) = l.get("conversao") {
            let n = c
                .get("convertidos")
                .and_then(Value::as_u64)
                .or_else(|| c.get("ok").and_then(Value::as_u64));
            linhas.push((
                "sparkles",
                v.ac(),
                match n {
                    Some(n) => trf!("Conversão: {a0}", a0 = plural(n as usize, tr!("faixa"), tr!("faixas"))),
                    None => tr!("Convertido para o celular").to_owned(),
                },
            ));
        }
        if let Some(q) = l.get("letras") {
            let n = q.get("gravadas").and_then(Value::as_u64).unwrap_or(0);
            if n > 0 {
                linhas.push((
                    "text-quote",
                    v.ac(),
                    trf!("Letras: {a0}", a0 = plural(n as usize, tr!("faixa"), tr!("faixas"))),
                ));
            }
        }
        if linhas.is_empty() {
            return None;
        }
        let mut cartao = Self::cartao_esteira(v).flex().flex_col().gap(px(8.0));
        for (icone, cor_l, texto) in linhas {
            cartao = cartao.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(ico(icone, 16.0, cor_l))
                    .child(tipo(div(), t().tipo.callout).child(texto)),
            );
        }
        // o espectro do primeiro arquivo julgado: barras de 4 em 4 faixas, com o corte em destaque
        if let Some(a) = espectro
            .and_then(|s| s.get("arquivos"))
            .and_then(Value::as_array)
            .and_then(|v| v.first())
        {
            let niveis: Vec<u8> = a
                .get("niveis")
                .and_then(Value::as_array)
                .map(|n| n.iter().filter_map(Value::as_u64).map(|x| x as u8).collect())
                .unwrap_or_default();
            if !niveis.is_empty() {
                let taxa = a.get("taxa").and_then(Value::as_u64).unwrap_or(44_100) as f32;
                let corte = a.get("corte_hz").and_then(Value::as_u64).map(|c| c as f32);
                let passo = niveis.len().div_ceil(128).max(1);
                let n_barras = niveis.len().div_ceil(passo);
                let mut barras = div().h(px(56.0)).flex().items_end().gap(px(1.0));
                for (j, grupo) in niveis.chunks(passo).enumerate() {
                    let nivel = grupo.iter().map(|x| *x as f32).sum::<f32>() / grupo.len() as f32;
                    let hz = (j as f32 + 0.5) / n_barras as f32 * taxa / 2.0;
                    let acima = corte.is_some_and(|c| hz > c);
                    barras = barras.child(
                        div()
                            .flex_1()
                            .h(px((nivel / 255.0 * 56.0).max(1.0)))
                            .rounded_t(px(1.0))
                            .bg(if acima {
                                hsla(com_alfa(VERMELHO, 0.55))
                            } else {
                                v.ac_a(0.65)
                            }),
                    );
                }
                let nome = texto_de(a, "caminho");
                cartao = cartao.child(
                    div().pt(px(4.0)).flex().flex_col().gap(px(4.0)).child(barras).child(
                        div()
                            .flex()
                            .justify_between()
                            .child(tipo(div(), t().tipo.micro).text_color(v.tenue()).truncate().child(nome))
                            .child(tipo(div(), t().tipo.micro).text_color(v.tenue()).child(match corte {
                                Some(c) => trf!("corte em {a0_f} kHz", a0_f = format!("{:.1}", c / 1000.0)),
                                None => trf!("0–{a0_f} kHz", a0_f = format!("{:.0}", taxa / 2000.0)),
                            })),
                    ),
                );
            }
        }
        Some(
            div()
                .child(Self::secao_esteira(tr!("Laudo"), "shield", v))
                .child(cartao),
        )
    }

    fn revisao_pedido(
        &mut self,
        p: &Pedido,
        revs: &[core_pipeline::metadados::Pendente],
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut lista = div().flex().flex_col().gap(px(6.0));
        for (i, r) in revs.iter().enumerate() {
            let marcada = self.esteira.marcadas.contains(&i);
            let chave = format!("h_est_r{i}");
            let h = self.v(&chave, 0.0);
            let nome = r
                .caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut linhas = div().flex().flex_col().gap(px(2.0));
            for l in r.descrever() {
                linhas = linhas.child(tipo(div(), t().tipo.caption).text_color(v.fraco()).truncate().child(l));
            }
            lista =
                lista.child(
                    div()
                        .id(("est_r", i))
                        .p(px(10.0))
                        .rounded(px(t().raio.medium))
                        .cursor_pointer()
                        .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.05 * h)))
                        .border_1()
                        .border_color(hsla(com_alfa(v.p.outline, 0.6)))
                        .flex()
                        .items_start()
                        .gap(px(10.0))
                        .child(
                            div()
                                .mt(px(2.0))
                                .size(px(18.0))
                                .flex_none()
                                .rounded(px(5.0))
                                .border_1()
                                .border_color(if marcada { v.ac() } else { v.borda() })
                                .bg(if marcada { v.ac() } else { hsla(v.p.surface) })
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(marcada, |d| d.child(ico("check", 12.0, hsla(v.sobre_ui)))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            tipo(div(), t().tipo.callout)
                                                .truncate()
                                                .font_weight(peso(600.0))
                                                .child(nome),
                                        )
                                        .child(tipo(div(), t().tipo.micro).flex_none().text_color(v.tenue()).child(
                                            trf!("{a0_f}% de certeza", a0_f = format!("{:.0}", r.confianca * 100.0)),
                                        )),
                                )
                                .child(linhas),
                        )
                        .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                            me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |me, _, w, cx| {
                            me.executar(&Acao::Esteira(AcaoEsteira::MarcarRevisao(i)), w, cx)
                        })),
                );
        }
        let n = self.esteira.marcadas.len();
        let gravar = self.botao(
            "est_rev_gravar",
            Some("check"),
            trf!("Gravar marcadas ({n})", n = n),
            true,
            v,
            cx,
            e(AcaoEsteira::Revisar(p.id.clone(), true)),
        );
        let gravar = if n == 0 {
            Self::desligado("est_rev_gravar_off", gravar, tr!("Marque ao menos uma")).into_any_element()
        } else {
            gravar.into_any_element()
        };
        let descartar = self.botao(
            "est_rev_descartar",
            Some("x"),
            tr!("Descartar todas"),
            false,
            v,
            cx,
            e(AcaoEsteira::Revisar(p.id.clone(), false)),
        );
        div()
            .child(Self::secao_esteira(
                &trf!("Revisão de metadados · {a0}", a0 = revs.len()),
                "file-pen",
                v,
            ))
            .child(
                tipo(div(), t().tipo.caption)
                    .pb(px(8.0))
                    .text_color(v.fraco())
                    .child(tr!(
                        "A correspondência ficou abaixo de 80%: nada foi gravado. Marque o que está certo."
                    )),
            )
            .child(lista)
            .child(div().pt(px(10.0)).flex().gap(px(8.0)).child(gravar).child(descartar))
    }

    fn linha_pedido(&self, v: &V) -> Div {
        let mut d = div()
            .pb(px(24.0))
            .child(Self::secao_esteira(tr!("Linha do tempo"), "history", v));
        if self.esteira.linha.is_empty() {
            return d.child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .child(if self.esteira.carregando {
                        tr!("Lendo…")
                    } else {
                        tr!("Sem eventos ainda.")
                    }),
            );
        }
        let n = self.esteira.linha.len();
        for (i, ev) in self.esteira.linha.iter().rev().enumerate() {
            let cor_e = cor_estado(ev.para, v);
            let texto = match ev.de {
                Some(de) if de != ev.para => format!("{} → {}", de.rotulo(), ev.para.rotulo()),
                _ => ev.para.rotulo().to_owned(),
            };
            d = d.child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .relative()
                    // o fio que liga um evento ao próximo
                    .when(i + 1 < n, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(16.0))
                                .bottom(px(-2.0))
                                .left(px(4.5))
                                .w(px(1.0))
                                .bg(v.borda()),
                        )
                    })
                    .child(
                        div()
                            .w(px(10.0))
                            .flex_none()
                            .child(div().mt(px(5.0)).size(px(10.0)).rounded_full().bg(cor_e)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pb(px(12.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(tipo(div(), t().tipo.callout).font_weight(peso(500.0)).child(texto))
                                    .child(
                                        tipo(div(), t().tipo.micro)
                                            .flex_none()
                                            .text_color(v.tenue())
                                            .child(ha_quanto(ms_para_s(ev.quando))),
                                    ),
                            )
                            .when(!ev.motivo.is_empty(), |d| {
                                d.child(
                                    tipo(div(), t().tipo.caption)
                                        .text_color(v.fraco())
                                        .child(ev.motivo.clone()),
                                )
                            }),
                    ),
            );
        }
        d
    }
}
