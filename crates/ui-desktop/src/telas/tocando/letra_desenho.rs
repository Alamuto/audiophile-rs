//! O painel da letra: a lista que acompanha a música, linha a linha e palavra a palavra.

use crate::registro_ui::Ouvir as _;
use crate::render::*;
use crate::telas::tocando::letra::LetraCarregada;
use core_meta::letras::{self, Letra};
use gpui_kit::{HighlightStyle, IntoElement, ParentElement, ScrollEvent, StyledText};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Tamanho base da letra rica; Configurações → Tocando agora multiplica (`letra_tamanho`).
const LETRA_PX: f32 = 26.0;
const LETRA_LINHA: f32 = 34.0;

/// Depois de rolar a letra na mão, ela volta a seguir a música sozinha depois deste tempo.
const PAUSA_MANUAL: Duration = Duration::from_secs(4);
/// Quanto uma palavra leva para acender (esmaecer de entrada).
const ACENDER_MS: u64 = 140;

impl Casca {
    pub(crate) fn vista_letra(&mut self, letra: Option<LetraCarregada>, ds: &mut Desenho, altura: f32) -> Div {
        let v = ds.v;
        let Some(carregada) = letra else {
            return self.sem_letra(v);
        };
        let Some(l) = carregada else {
            // lendo (ou sem letra: a leitura termina em milissegundos, então o vazio aparece logo)
            return self.sem_letra(v);
        };
        match &l.0 {
            Letra::Simples(linhas) => {
                let mut col = div()
                    .id("letra_simples")
                    .size_full()
                    .overflow_y_scroll()
                    .px(px(28.0))
                    .py(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0));
                for s in linhas {
                    col = col.child(
                        tipo(div(), t().tipo.body)
                            .text_size(px(18.0))
                            .line_height(px(28.0))
                            .text_color(if s.trim().is_empty() { v.tenue() } else { v.texto() })
                            .child(if s.trim().is_empty() { " ".to_owned() } else { s.clone() }),
                    );
                }
                div().size_full().child(col)
            }
            Letra::Sincronizada(linhas) => self.letra_sincronizada(l.clone(), linhas.len(), ds, altura),
        }
    }

    fn sem_letra(&self, v: &V) -> Div {
        let caminho = self.atual.as_ref().map(|a| a.caminho.as_str());
        let procurando = self
            .letra
            .pedida
            .as_ref()
            .is_some_and(|(c, t)| Some(c.as_str()) == caminho && t.elapsed().as_secs() < 25);
        let instrumental = caminho.is_some() && self.letra.instrumental.as_deref() == caminho;
        let (icone, titulo, texto) = if procurando {
            (
                "loader-circle",
                tr!("Procurando a letra…"),
                tr!("Perguntando ao LRCLIB, um acervo aberto de letras sincronizadas."),
            )
        } else if instrumental {
            ("audio-lines", tr!("Instrumental"), tr!("Esta faixa não tem letra."))
        } else {
            (
                "text-quote",
                tr!("Sem letra para esta faixa"),
                if self.motor.config().servicos.baixar_letras {
                    tr!(
                        "O LRCLIB não tem esta. Procure nos seus plugins (Você › Plugins, aba Letras) ou ponha um .lrc com o mesmo nome ao lado da música."
                    )
                } else {
                    tr!("Ponha um arquivo .lrc com o mesmo nome ao lado da música e ela aparece aqui, sincronizada.")
                },
            )
        };
        let giro = if procurando {
            crate::render::segundos_desde_inicio() * std::f32::consts::TAU * 0.9
        } else {
            0.0
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .px(px(32.0))
            .child(
                div()
                    .size(px(60.0))
                    .rounded_full()
                    .bg(v.ac_a(0.10))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        ico(icone, 24.0, v.ac())
                            .with_transformation(gpui_kit::Transformation::rotate(gpui_kit::radians(giro))),
                    ),
            )
            .child(tipo(div(), t().tipo.headline).child(titulo))
            .child(
                tipo(div(), t().tipo.callout)
                    .text_color(v.fraco())
                    .text_center()
                    .child(texto),
            )
    }

    fn letra_sincronizada(
        &mut self,
        l: Rc<(Letra, core_meta::letras::Origem)>,
        n: usize,
        ds: &mut Desenho,
        altura: f32,
    ) -> Div {
        let v = ds.v;
        let Letra::Sincronizada(linhas) = &l.0 else {
            return div();
        };
        let ms = (self.posicao_agora() * 1000.0) as u64;
        let ativa = letras::linha_em(linhas, ms);
        let manual = self.letra.manual_ate.is_some_and(|t| Instant::now() < t);
        if !manual {
            self.letra.manual_ate = None;
        }
        // seguir a linha ativa: centraliza com mola (as alturas vêm do quadro anterior)
        let caixa = self.letra.rolagem.bounds();
        let alto = f32::from(caixa.size.height).max(altura * 0.6);
        let espaco = alto * 0.42;
        if !manual {
            let alvo_y = match ativa.and_then(|i| self.letra.rolagem.bounds_for_item(i + 1)) {
                Some(b) => {
                    // `bounds_for_item` dá a posição no conteúdo (sem a rolagem)
                    let topo = f32::from(b.origin.y) - f32::from(caixa.origin.y);
                    let max = f32::from(self.letra.rolagem.max_offset().y);
                    // a linha mais alta que o espaço encosta em cima: o começo dela nunca sai da vista
                    let h = f32::from(b.size.height);
                    let meio = (h / 2.0).min(alto * 0.42 - 8.0);
                    // e, se não cabe nem assim, o painel desce com as palavras cantadas
                    let sobra = (h + 16.0 - alto).max(0.0);
                    let desce = if sobra > 0.0 {
                        sobra * ativa.map_or(0.0, |i| letras::progresso_da_linha(linhas, i, ms))
                    } else {
                        0.0
                    };
                    (-(topo + meio - alto * 0.42 + desce)).clamp(-max, 0.0)
                }
                None => 0.0,
            };
            // pixels inteiros e só quando muda de verdade: as caixas oscilam em frações a cada
            // quadro e a mola nunca repousaria (e pediria quadros sem parar)
            let alvo_y = alvo_y.round();
            if self.molas.get("letra_y").is_none_or(|m| (m.alvo - alvo_y).abs() >= 1.0) {
                self.alvo("letra_y", "smooth", alvo_y);
            }
            let y = self.v("letra_y", alvo_y);
            self.letra.rolagem.set_offset(point(px(0.0), px(y)));
        } else if let Some(m) = self.molas.get_mut("letra_y") {
            // ao voltar a seguir, parte de onde a mão deixou
            let off = f32::from(self.letra.rolagem.offset().y);
            m.pos = off;
            m.vel = 0.0;
            m.ir(off);
        }
        // palavras da linha cantada: cada uma acende inteira no seu instante, com um esmaecer curto
        let cfg_toc = self.motor.config().tocando.clone();
        let escala = cfg_toc.letra_tamanho.clamp(0.7, 1.6);
        // palavra por palavra (padrão) ou a linha inteira acesa de uma vez
        let palavras = if cfg_toc.letra_palavra {
            ativa.map(|i| letras::palavras_da_linha(linhas, i)).unwrap_or_default()
        } else {
            ativa
                .and_then(|i| linhas.get(i))
                .map(|l| vec![(0..l.texto.len(), l.inicio_ms)])
                .unwrap_or_default()
        };
        // com o mini aberto a principal está minimizada: ninguém vê a letra acender
        if self.inst.estado == Estado::Tocando
            && self.mini.janela.is_none()
            && let Some(i) = ativa
        {
            // redesenha durante o esmaecer da palavra que acabou de acender e, depois, na hora da
            // próxima (o player já manda a posição a 10 Hz); entre 16 e 250 ms
            let esmaecendo = palavras.iter().any(|(_, t)| *t <= ms && ms < t + ACENDER_MS);
            let proxima = palavras
                .iter()
                .map(|(_, t)| *t)
                .chain(linhas.get(i + 1).map(|l| l.inicio_ms))
                .find(|t| *t > ms);
            let passo = if esmaecendo {
                16
            } else {
                proxima.map_or(250, |t| (t - ms).clamp(16, 250))
            };
            self.agendar_tique(Duration::from_millis(passo), ds.cx);
        }

        let texto = hsla(v.p.text);
        let mut col = div()
            .id("letra")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.letra.rolagem)
            .px(px(28.0))
            .flex()
            .flex_col()
            .child(div().h(px(espaco)).flex_none())
            .on_scroll(ds.cx.ouvir(|me, _: &ScrollEvent, _, cx| {
                me.letra.manual_ate = Some(Instant::now() + PAUSA_MANUAL);
                cx.notify();
            }));
        for (i, ln) in linhas.iter().enumerate() {
            let e_ativa = ativa == Some(i);
            let dist = ativa.map_or(i + 1, |a| a.abs_diff(i));
            let passada = ativa.is_some_and(|a| i < a);
            let alfa = if e_ativa {
                1.0
            } else if passada {
                0.28
            } else {
                match dist {
                    1 => 0.55,
                    2 => 0.42,
                    _ => 0.32,
                }
            };
            let inicio = ln.inicio_ms as f64 / 1000.0;
            let chave = format!("hl{i}");
            let h = self.v(&chave, 0.0);
            let conteudo: AnyElement = if ln.texto.is_empty() {
                // trecho instrumental: três pontos que acendem com o tempo
                let prog = if e_ativa {
                    letras::progresso_da_linha(linhas, i, ms)
                } else {
                    0.0
                };
                let mut pts = div().flex().gap(px(8.0)).h(px(LETRA_LINHA * escala)).items_center();
                for k in 0..3 {
                    let acesa = ((prog * 3.0) - k as f32).clamp(0.0, 1.0);
                    pts = pts.child(div().size(px(9.0 + 3.0 * acesa)).rounded_full().bg(hsla(com_alfa(
                        v.p.text,
                        if e_ativa { 0.25 + 0.75 * acesa } else { alfa * 0.6 },
                    ))));
                }
                pts.into_any_element()
            } else if e_ativa {
                let base = com_alfa(v.p.text, 0.42);
                // as palavras já cantadas por inteiro num trecho só; a mais recente esmaece até acender
                let mut realces = Vec::new();
                let mut fim_cheio = 0;
                for (r, t) in &palavras {
                    if *t > ms {
                        break;
                    }
                    let k = ((ms - t) as f32 / ACENDER_MS as f32).clamp(0.0, 1.0);
                    if k >= 1.0 {
                        fim_cheio = r.end;
                    } else {
                        let k = 1.0 - (1.0 - k).powi(3);
                        realces.push((
                            r.clone(),
                            HighlightStyle {
                                color: Some(hsla(cor::misturar(base, v.p.text, k))),
                                ..Default::default()
                            },
                        ));
                    }
                }
                if fim_cheio > 0 {
                    realces.insert(
                        0,
                        (
                            0..fim_cheio,
                            HighlightStyle {
                                color: Some(texto),
                                ..Default::default()
                            },
                        ),
                    );
                }
                div()
                    .text_color(hsla(base))
                    .child(StyledText::new(ln.texto.clone()).with_highlights(realces))
                    .into_any_element()
            } else {
                div()
                    .text_color(hsla(com_alfa(v.p.text, (alfa + 0.25 * h).min(1.0))))
                    .child(ln.texto.clone())
                    .into_any_element()
            };
            col = col.child(
                div()
                    .id(("linha", i))
                    .flex_none()
                    .py(px(7.0))
                    .px(px(10.0))
                    .ml(px(-10.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(com_alfa(v.p.text, 0.04 * h)))
                    .text_size(px(LETRA_PX * escala))
                    .line_height(px(LETRA_LINHA * escala))
                    .font_weight(peso(600.0))
                    .cursor_pointer()
                    .child(conteudo)
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("hl{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        ds.cx
                            .ouvir(move |me, _, w, cx| me.executar(&Acao::BuscarPara(inicio), w, cx)),
                    ),
            );
        }
        col = col.child(div().h(px(espaco)).flex_none());
        let _ = n;

        // bordas que somem (o painel é translúcido: o degradê vai da cor do painel ao transparente)
        let cor_painel = cor::misturar(v.p.bg, v.p.surface, 0.55);
        let borda = |de_cima: bool| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(56.0))
                .when(de_cima, |d| d.top_0())
                .when(!de_cima, |d| d.bottom_0())
                .bg(gpui_kit::linear_gradient(
                    if de_cima { 180.0 } else { 0.0 },
                    gpui_kit::linear_color_stop(hsla(com_alfa(cor_painel, 0.85)), 0.0),
                    gpui_kit::linear_color_stop(hsla(com_alfa(cor_painel, 0.0)), 1.0),
                ))
        };
        let mut raiz = div()
            .size_full()
            .relative()
            .child(col)
            .child(borda(true))
            .child(borda(false));
        if manual {
            let hv = self.v("h_seguir", 0.0);
            raiz = raiz.child(
                div()
                    .absolute()
                    .bottom(px(18.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        tipo(div(), t().tipo.callout)
                            .id("seguir_letra")
                            // o clique não atravessa para a linha de trás (que buscaria o trecho dela)
                            .occlude()
                            .h(px(34.0))
                            .px(px(14.0))
                            .rounded_full()
                            .bg(hsla(cor::misturar(v.acento, v.sobre_ui, 0.08 * hv)))
                            .text_color(V::h(v.sobre_ui))
                            .font_weight(peso(600.0))
                            .shadow(sombra(3, true))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .child(ico("locate-fixed", 14.0, V::h(v.sobre_ui)))
                            .child(tr!("Voltar à linha atual"))
                            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                                me.alvo("h_seguir", "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .on_click(ds.cx.ouvir(|me, _, w, cx| me.executar(&Acao::SeguirLetra, w, cx))),
                    ),
            );
        }
        raiz
    }
}
