//! As saídas extras em Configurações › Esteira e a lista de "Converter o que falta".

use std::sync::atomic::Ordering;

use engine::saidas::{Fase, Item, Situacao, Tipo};
use gpui_kit::uniform_list;

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::colecao::desenho::{duracao_longa, plural};
use crate::telas::config::desenho::Linha;
use crate::telas::esteira::AcaoEsteira;
use crate::telas::playlists::AcaoLista;
use crate::telas::saidas::AcaoSaida;

/// Quantas saídas cabem na tela.
pub(crate) const MAX: usize = 4;
const ALTURA_ITEM: f32 = 48.0;

/// Os ids de um elemento em cada saída.
macro_rules! ids {
    ($p:literal, $i:expr) => {
        [
            concat!($p, "_0"),
            concat!($p, "_1"),
            concat!($p, "_2"),
            concat!($p, "_3"),
        ][$i]
    };
}

fn ee(a: AcaoEsteira) -> Acao {
    Acao::Esteira(a)
}

fn s(a: AcaoSaida) -> Acao {
    Acao::Saidas(a)
}

fn gb(b: u64) -> String {
    let m = b as f64 / (1024.0 * 1024.0);
    if m >= 1024.0 {
        format!("{:.1} GB", m / 1024.0)
    } else {
        format!("{m:.0} MB")
    }
}

impl Casca {
    /// As linhas da caixa "Saídas extras".
    pub(crate) fn linhas_saidas(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<Linha> {
        let cfg = self.motor.config();
        let cfg = &cfg.esteira;
        let sits = self
            .saidas_ui
            .demo
            .clone()
            .unwrap_or_else(|| self.motor.saidas_situacao());
        let mut linhas = Vec::new();
        for (i, (saida, sit)) in cfg.saidas_extras.iter().zip(sits).take(MAX).enumerate() {
            self.linhas_de_uma_saida(i, saida, &sit, &mut linhas, v, cx);
        }
        if cfg.saidas_extras.len() < MAX {
            linhas.push(self.linha_cfg(
                "cfg_saida_mais",
                "folder-plus",
                tr!("Acrescentar uma saída"),
                tr!("Uma pasta a mais, em outro formato (ex.: tudo também em MP3, que toca em qualquer lugar)"),
                None,
                Some(ee(AcaoEsteira::AdicionarSaida)),
                v,
                cx,
            ));
        }
        linhas
    }

    fn linhas_de_uma_saida(
        &mut self,
        i: usize,
        saida: &engine::config::SaidaExtraCfg,
        sit: &Situacao,
        linhas: &mut Vec<Linha>,
        v: &V,
        cx: &mut Context<Self>,
    ) {
        let formatos = ["mp3", "opus", "m4a", "flac"];
        let i_f = formatos.iter().position(|x| *x == saida.formato).unwrap_or(0);
        let seg = self
            .segmentos(
                ids!("seg_saida", i),
                &[("", "MP3"), ("", "Opus"), ("", "AAC"), ("", "FLAC")],
                i_f,
                56.0,
                formatos.iter().map(|x| ee(AcaoEsteira::FormatoSaida(i, x))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let trocar = self.botao_icone(
            ids!("pasta_saida", i),
            "folder-open",
            14.0,
            false,
            tr!("Trocar a pasta"),
            v,
            cx,
            ee(AcaoEsteira::PastaSaida(i)),
        );
        let tirar = self.botao_icone(
            ids!("tira_saida", i),
            "trash-2",
            14.0,
            false,
            tr!("Tirar esta saída (os arquivos ficam)"),
            v,
            cx,
            ee(AcaoEsteira::RemoverSaida(i)),
        );
        let controles = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(seg)
            .child(trocar)
            .child(tirar)
            .into_any_element();
        linhas.push(self.linha_cfg(
            ids!("cfg_saida", i),
            "folder",
            &trf!("Saída {n}", n = i + 1),
            &saida.pasta.display().to_string(),
            Some(controles),
            None,
            v,
            cx,
        ));
        linhas.push(self.linha_situacao_saida(i, sit, v, cx));

        let seg_q = self.seg_qualidade(
            ids!("q_saida", i),
            &saida.formato,
            &saida.qualidade,
            move |q| ee(AcaoEsteira::QualidadeSaida(i, q)),
            v,
            cx,
        );
        let capas = [0u32, 600, 1000];
        let i_c = capas.iter().position(|c| *c == saida.capa_max).unwrap_or(0);
        let seg_c = self
            .segmentos(
                ids!("capa_saida", i),
                &[("", tr!("Original")), ("", "600"), ("", "1000")],
                i_c,
                64.0,
                capas.iter().map(|c| ee(AcaoEsteira::CapaSaida(i, *c))).collect(),
                v,
                cx,
            )
            .into_any_element();
        let dois = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(seg_q)
            .child(seg_c)
            .into_any_element();
        linhas.push(self.linha_cfg(
            ids!("cfg_saida_q", i),
            "audio-lines",
            tr!("Qualidade e capa"),
            tr!("Capa original guarda a imagem inteira, bom para arquivar"),
            Some(dois),
            None,
            v,
            cx,
        ));
        let id = ids!("liga_saida", i);
        let sw = self.chave_liga(id, saida.ligada, true, v).into_any_element();
        linhas.push(self.linha_cfg(
            id,
            "inbox",
            tr!("Receber os pedidos novos"),
            tr!("Cada pedido que a esteira termina também vai para esta pasta"),
            Some(sw),
            Some(ee(AcaoEsteira::LigarSaida(i))),
            v,
            cx,
        ));
        let id = ids!("emdia_saida", i);
        let sw = self.chave_liga(id, saida.manter_em_dia, true, v).into_any_element();
        linhas.push(self.linha_cfg(
            id,
            "refresh-cw",
            tr!("Manter em dia"),
            tr!(
                "O que você puser direto na coleção também é convertido, sozinho, quando o PC está folgado. O que já falta agora vai pelo botão"
            ),
            Some(sw),
            Some(s(AcaoSaida::EmDia(i))),
            v,
            cx,
        ));
    }

    /// "1.240 de 1.300 · faltam 60", com a última conversão, o erro e os botões do momento.
    fn linha_situacao_saida(&mut self, i: usize, sit: &Situacao, v: &V, cx: &mut Context<Self>) -> Linha {
        let k = sit.chave.clone();
        let mut botoes = div().flex().flex_wrap().items_center().gap(px(6.0));
        let cancelar = |me: &mut Self, cx: &mut Context<Self>| {
            me.botao(
                ids!("saida_cancelar", i),
                Some("x"),
                tr!("Cancelar"),
                false,
                v,
                cx,
                s(AcaoSaida::Cancelar(sit.chave.clone())),
            )
        };
        let (icone, titulo, sub);
        if let Some(p) = sit.problema {
            (icone, titulo, sub) = (
                "circle-alert",
                tr!("Esta pasta não serve").to_owned(),
                p.texto().to_owned(),
            );
        } else if let Some(a) = &sit.andamento {
            let (feitas, total) = (a.feitas.load(Ordering::Relaxed), a.total.load(Ordering::Relaxed));
            let fase = *a.fase.trava();
            icone = "audio-lines";
            if fase == Fase::Conferindo {
                titulo = tr!("Vendo o que falta…").to_owned();
                sub = String::new();
            } else {
                titulo = trf!(
                    "Convertendo {n} de {t}",
                    n = formatar_num((feitas + 1).min(total) as u64),
                    t = formatar_num(total as u64)
                );
                let mut partes = Vec::new();
                if let Some(d) = a.falta() {
                    partes.push(if d.as_secs() < 60 {
                        tr!("falta menos de 1 min").to_owned()
                    } else {
                        trf!("faltam {t}", t = duracao_longa(d.as_millis() as u64))
                    });
                }
                partes.extend(Some(a.atual.trava().clone()).filter(|x| !x.is_empty()));
                sub = partes.join(" · ");
                botoes = botoes.child(
                    div()
                        .w(px(120.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(v.ac_a(0.15))
                        .child(div().h_full().w(relative(a.fracao())).rounded_full().bg(v.ac())),
                );
            }
            // o "manter em dia" se para na chave dele
            if a.tipo != Tipo::EmDia {
                let pausar = self.botao(
                    ids!("saida_pausar", i),
                    Some("pause"),
                    tr!("Pausar"),
                    false,
                    v,
                    cx,
                    s(AcaoSaida::Pausar(k)),
                );
                botoes = botoes.child(pausar).child(cancelar(self, cx));
            }
        } else if sit.na_fila {
            icone = "audio-lines";
            titulo = tr!("Na fila").to_owned();
            sub = tr!("Começa quando a outra saída terminar").to_owned();
            botoes = botoes.child(cancelar(self, cx));
        } else {
            let c = sit.contagem.clone().unwrap_or_default();
            let contando = self.saidas_ui.contando.as_deref() == Some(&k);
            icone = if sit.erro.is_some() {
                "circle-alert"
            } else {
                "list-checks"
            };
            titulo = if sit.contagem.is_none() {
                if sit.erro.is_some() {
                    tr!("Não deu para conferir a pasta").to_owned()
                } else {
                    tr!("Vendo o que falta…").to_owned()
                }
            } else {
                let mut t = trf!(
                    "{n} de {t}",
                    n = formatar_num(c.tem as u64),
                    t = plural(c.total, tr!("faixa"), tr!("faixas"))
                );
                if c.faltam == 1 {
                    t.push_str(tr!(" · falta 1"));
                } else if c.faltam > 1 {
                    t.push_str(&trf!(" · faltam {n}", n = formatar_num(c.faltam as u64)));
                }
                if c.duvidas > 0 {
                    t.push_str(&trf!(" · {n} para você conferir", n = formatar_num(c.duvidas as u64)));
                }
                if c.total > 0 && c.tem == c.total {
                    t.push_str(tr!(" · tudo em dia"));
                }
                t
            };
            let mut partes: Vec<String> = sit.erro.iter().cloned().collect();
            if let Some(u) = sit.ultima {
                partes.push(trf!(
                    "Última conversão {q}: {n}",
                    q = crate::telas::social::ha_quanto(u.max(0) as u64),
                    n = plural(sit.ultima_n, tr!("faixa"), tr!("faixas"))
                ));
            }
            if contando && sit.contagem.is_some() {
                partes.push(tr!("conferindo…").to_owned());
            }
            sub = partes.join(" · ");
            if sit.trabalho.as_ref().is_some_and(|t| t.pausado) {
                let retomar = self.botao(
                    ids!("saida_retomar", i),
                    Some("play"),
                    tr!("Retomar"),
                    true,
                    v,
                    cx,
                    s(AcaoSaida::Retomar(k)),
                );
                botoes = botoes.child(retomar).child(cancelar(self, cx));
            } else {
                if c.refazer > 0 {
                    let refazer = self.botao(
                        ids!("saida_refazer", i),
                        Some("rotate-ccw"),
                        trf!("Refazer {n}…", n = formatar_num(c.refazer as u64)),
                        false,
                        v,
                        cx,
                        s(AcaoSaida::Previa(k.clone(), Tipo::Refazer)),
                    );
                    botoes = botoes.child(refazer);
                }
                if sit.contagem.is_none() || c.faltam + c.duvidas > 0 {
                    let converter = self.botao(
                        ids!("saida_converter", i),
                        Some("sparkles"),
                        tr!("Converter o que falta…"),
                        c.faltam > 0,
                        v,
                        cx,
                        s(AcaoSaida::Previa(k, Tipo::Faltam)),
                    );
                    botoes = botoes.child(converter);
                }
            }
        }
        self.linha_cfg(
            ids!("cfg_saida_s", i),
            icone,
            &titulo,
            &sub,
            Some(botoes.into_any_element()),
            None,
            v,
            cx,
        )
    }

    /// A prévia: quantas, quanto espaço, e a lista para conferir. É a única pergunta do trabalho.
    pub(crate) fn dialogo_saida(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.saidas_ui.previa else { return div() };
        let refazer = p.tipo == Tipo::Refazer;
        let (mut titulo, mut resumo, mut notas) = (String::new(), String::new(), Vec::<(bool, String)>::new());
        let (mut n, mut total, mut duvidas) = (0, 0, 0);
        match &p.plano {
            None => {
                let (l, de) = (p.lidas.0.load(Ordering::Relaxed), p.lidas.1.load(Ordering::Relaxed));
                resumo = if de == 0 {
                    tr!("Comparando a coleção com a pasta…").to_owned()
                } else {
                    trf!(
                        "Lendo as músicas que já estão na pasta: {n} de {t}",
                        n = formatar_num(l as u64),
                        t = formatar_num(de as u64)
                    )
                };
            }
            Some(Err(e)) => notas.push((true, e.clone())),
            Some(Ok(pl)) => {
                let c = pl.contagem();
                duvidas = c.duvidas;
                let bytes = if refazer {
                    n = pl.refazer.len();
                    total = n;
                    pl.refazer.iter().map(|i| i.bytes).sum()
                } else {
                    n = c.faltam;
                    total = pl.itens.len();
                    pl.bytes()
                };
                resumo = trf!(
                    "{f} · cerca de {e}",
                    f = plural(n, tr!("faixa para converter"), tr!("faixas para converter")),
                    e = gb(bytes)
                );
                if let Some(l) = pl.livre {
                    resumo.push_str(&trf!(" · {l} livres no disco", l = gb(l)));
                    if l < bytes + bytes / 10 {
                        notas.push((
                            true,
                            tr!("Pode não caber: a conversão para quando o disco estiver quase cheio, e você retoma depois")
                                .to_owned(),
                        ));
                    }
                }
                if refazer {
                    notas.push((
                        false,
                        tr!("Só entram as que o app gerou com outro formato, qualidade ou capa. Cada uma é trocada quando a nova fica pronta")
                            .to_owned(),
                    ));
                    if pl.mexidas > 0 {
                        notas.push((
                            false,
                            trf!(
                                "Mudaram fora do app e ficam como estão: {n}",
                                n = formatar_num(pl.mexidas as u64)
                            ),
                        ));
                    }
                } else {
                    if pl.reconhecidas > 0 {
                        notas.push((
                            false,
                            trf!(
                                "Já na pasta com outro nome ou em outro lugar, não serão repetidas: {n}",
                                n = formatar_num(pl.reconhecidas as u64)
                            ),
                        ));
                    }
                    if duvidas > 0 {
                        notas.push((
                            true,
                            trf!(
                                "Com uma parecida na pasta: {n}. Sem a sua resposta, não são convertidas",
                                n = formatar_num(duvidas as u64)
                            ),
                        ));
                    }
                }
            }
        }
        titulo.push_str(if refazer {
            tr!("Refazer com a configuração de agora")
        } else {
            tr!("Converter o que falta")
        });
        let pronto = matches!(p.plano, Some(Ok(_)));
        let rolagem = p.rolagem.clone();

        let em_massa = (duvidas > 1 && !refazer).then(|| {
            let ja = self.botao(
                "saida_duv_ja",
                Some("check"),
                trf!("Já tenho as {n}", n = duvidas),
                false,
                v,
                cx,
                s(AcaoSaida::EscolherDuvidas(false)),
            );
            let conv = self.botao(
                "saida_duv_conv",
                Some("sparkles"),
                trf!("Converter as {n}", n = duvidas),
                false,
                v,
                cx,
                s(AcaoSaida::EscolherDuvidas(true)),
            );
            div().mt(px(10.0)).flex().flex_wrap().gap(px(8.0)).child(ja).child(conv)
        });
        let lista = (total > 0).then(|| {
            let vv = *v;
            let h = (total as f32 * ALTURA_ITEM + 12.0).min((altura - 400.0).clamp(150.0, 420.0));
            div()
                .mt(px(14.0))
                .h(px(h))
                .p(px(6.0))
                .rounded(px(t().raio.medium))
                .bg(hsla(v.p.surface_raised))
                .border_1()
                .border_color(v.borda())
                .child(
                    uniform_list(
                        "saida_lista",
                        total,
                        cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                            r.filter_map(|i| {
                                let Some(Ok(pl)) = me.saidas_ui.previa.as_ref()?.plano.as_ref() else {
                                    return None;
                                };
                                let it = if refazer { &pl.refazer } else { &pl.itens }.get(i)?.clone();
                                Some(me.item_saida(i, &it, refazer, &vv, cx))
                            })
                            .collect()
                        }),
                    )
                    .track_scroll(&rolagem)
                    .size_full(),
                )
        });
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            if pronto && n == 0 {
                tr!("Fechar")
            } else {
                tr!("Cancelar")
            },
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(AcaoLista::Fechar),
        );
        let ok = (n > 0).then(|| {
            self.botao_dialogo(
                "dlg_ok",
                &if refazer {
                    trf!("Refazer {n}", n = formatar_num(n as u64))
                } else {
                    trf!("Converter {n}", n = formatar_num(n as u64))
                },
                Estilo::Primario,
                v,
                cx,
                Acao::Lista(AcaoLista::Confirmar),
            )
        });
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(titulo))
            .when(!resumo.is_empty(), |d| {
                d.child(tipo(div(), t().tipo.body).pt(px(6.0)).child(resumo))
            })
            .children(notas.into_iter().map(|(aviso, x)| {
                tipo(div(), t().tipo.callout)
                    .pt(px(4.0))
                    .text_color(if aviso {
                        crate::acesso_ui::tom(t().tom_aviso)
                    } else {
                        v.fraco()
                    })
                    .child(x)
            }))
            .children(em_massa)
            .children(lista)
            .child(
                div()
                    .mt(px(20.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(cancelar)
                    .children(ok),
            )
    }

    fn item_saida(&mut self, i: usize, it: &Item, refazer: bool, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let titulo = if it.artista.is_empty() {
            it.titulo.clone()
        } else {
            format!("{} · {}", it.titulo, it.artista)
        };
        let duvida = !it.parecidas.is_empty();
        let sub = if duvida {
            trf!("Parecida na pasta: {a}", a = it.parecidas.join(", "))
        } else if it.apagada {
            trf!("Apagada da pasta depois de convertida: {a}", a = it.rel)
        } else {
            it.rel.clone()
        };
        let mut linha = div()
            .id(("saida_item", i))
            .w_full()
            .h(px(ALTURA_ITEM))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(tipo(div(), t().tipo.callout).truncate().child(titulo))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(if it.em_duvida() {
                                crate::acesso_ui::tom(t().tom_aviso)
                            } else {
                                v.fraco()
                            })
                            .child(sub),
                    ),
            );
        if refazer {
            return linha;
        }
        for (rotulo, converter) in [(tr!("Já tenho"), false), (tr!("Converter"), true)] {
            let marcada = if converter { it.vai() } else { it.escolha == Some(false) };
            let chave = format!("h_saida_{i}_{converter}");
            let h = self.v(&chave, 0.0);
            linha = linha.child(
                tipo(div(), t().tipo.caption)
                    .id(SharedString::from(format!(
                        "saida_{}-{i}",
                        if converter { "conv" } else { "ja" }
                    )))
                    .com_papel(Role::RadioButton, rotulo)
                    .focavel()
                    .when(marcada, |d| d.aria_toggled(Toggled::True))
                    .flex_none()
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .bg(v.ac_a(if marcada { 0.16 } else { 0.06 * h }))
                    .text_color(if marcada { v.ac() } else { v.fraco() })
                    .cursor_pointer()
                    .child(ico(
                        if marcada { "circle-dot" } else { "circle" },
                        13.0,
                        if marcada { v.ac() } else { v.tenue() },
                    ))
                    .child(rotulo)
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&s(AcaoSaida::Escolher(i, converter)), w, cx);
                    })),
            );
        }
        linha
    }
}
