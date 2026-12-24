//! "Tocando agora" (R2.4): capa, dados e caminho do sinal à esquerda; letra sincronizada ou fila à
//! direita. Também a capa cheia (por cima de tudo) e o menu de contexto das faixas e álbuns.

use std::rc::Rc;
use std::time::{Duration, Instant};

use core_meta::letras::{self, Letra};
use gpui_kit::{HighlightStyle, IntoElement, ParentElement, Render, ScrollEvent, StyledText, uniform_list};

use super::*;
use crate::app::{LetraCarregada, Painel};
use crate::barra_ui::AcaoBarra;
use crate::fila_ui::{AcaoFila, LinhaFila, momento};
use crate::telas::esteira::AlvoEsteira;

/// Tamanho base da letra rica; Configurações → Tocando agora multiplica (`letra_tamanho`).
const LETRA_PX: f32 = 26.0;
const LETRA_LINHA: f32 = 34.0;
const LINHA_FILA: f32 = 56.0;
/// Depois de rolar a letra na mão, ela volta a seguir a música sozinha depois deste tempo.
/// quanto uma palavra leva para acender (esmaecer de entrada)
const ACENDER_MS: u64 = 140;
const PAUSA_MANUAL: Duration = Duration::from_secs(4);

/// O que se arrasta na fila (e a prévia que segue o mouse).
#[derive(Clone)]
pub struct ArrastoFila {
    pub de: usize,
    pub titulo: String,
    pub fundo: Hsla,
    pub texto: Hsla,
}

impl Render for ArrastoFila {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        tipo(div(), t().tipo.callout)
            .px(px(14.0))
            .h(px(36.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded_full()
            .bg(self.fundo)
            .text_color(self.texto)
            .font_weight(peso(600.0))
            .shadow(sombra(4, true))
            .child(ico("grip-vertical", 14.0, self.texto))
            .child(self.titulo.clone())
    }
}

impl Casca {
    pub(crate) fn tela_tocando(&mut self, p: f32, v: &V, largura: f32, altura: f32, cx: &mut Context<Self>) -> Div {
        let Some(a) = self.atual.clone() else {
            let b = self.botao(
                "tocar_tudo_vazio",
                Some("shuffle"),
                tr!("Tocar tudo no aleatório"),
                true,
                v,
                cx,
                Acao::TocarTudo,
            );
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.0))
                .child(Self::entrar(
                    div()
                        .size(px(76.0))
                        .rounded_full()
                        .bg(v.ac_a(0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ico("audio-lines", 32.0, v.ac())),
                    0,
                    p,
                ))
                .child(Self::entrar(
                    tipo(div(), t().tipo.title2).child(tr!("Nada tocando")),
                    1,
                    p,
                ))
                .child(Self::entrar(
                    tipo(div(), t().tipo.body).text_color(v.fraco()).child(tr!(
                        "Escolha algo na coleção, na busca (Ctrl K) ou deixe o app escolher."
                    )),
                    2,
                    p,
                ))
                .child(Self::entrar(div().mt(px(6.0)).child(b), 3, p));
        };
        let util_l = largura - 72.0;
        let util_a = altura - 72.0;
        let esq_l = (util_l * 0.42).clamp(300.0, 520.0);
        let lado = (util_a * 0.56).min(esq_l).clamp(180.0, 420.0);
        let tp = suave(0.15, 1.0, p);

        let b_cheia = self.botao_icone(
            "capa_cheia",
            "maximize-2",
            16.0,
            false,
            tr!("Capa cheia (F11)"),
            v,
            cx,
            Acao::AlternarCapaCheia,
        );
        let b_mini = self.botao_icone(
            "abrir_mini",
            "picture-in-picture-2",
            16.0,
            false,
            tr!("Miniplayer"),
            v,
            cx,
            Acao::AlternarMini,
        );
        // o campo vem delimitado (";Thundercat;"): o primeiro pedaço do split era vazio e o clique não
        // achava o artista (retorno R9, item 7)
        let artista_principal = core_library::delimitado::de_delimitado(&a.artistas)
            .into_iter()
            .find(|n| !n.trim().is_empty())
            .unwrap_or_default();
        let h_art = self.v("h_art_toc", 0.0);
        let artista = tipo(div(), t().tipo.headline)
            .id("toc_artista")
            .text_color(hsla(cor::misturar(v.p.text_muted, v.acento, h_art)))
            .cursor_pointer()
            .truncate()
            .child(artistas(&a.artistas))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_art_toc", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click({
                let n = artista_principal.clone();
                cx.listener(move |me, _, w, cx| me.executar(&Acao::AbrirArtistaDoNome(n.clone()), w, cx))
            });
        let artista = Self::com_esteira(artista, Some(AlvoEsteira::Artista(artista_principal.clone())), cx);
        let id_atual = a.id;
        let cfg_toc = self.motor.config().tocando.clone();
        let h_alb = self.v("h_alb_toc", 0.0);
        let album = tipo(div(), t().tipo.body)
            .id("toc_album")
            .text_color(hsla(cor::misturar(v.p.text_faint, v.acento, h_alb)))
            .cursor_pointer()
            .truncate()
            .child(
                [
                    if cfg_toc.mostrar_album {
                        a.album.clone()
                    } else {
                        String::new()
                    },
                    if cfg_toc.mostrar_ano && a.ano > 0 {
                        a.ano.to_string()
                    } else {
                        String::new()
                    },
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            )
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_alb_toc", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::AbrirAlbumDaFaixa(id_atual), w, cx)));
        let album = Self::com_esteira(album, Some(AlvoEsteira::AlbumDaFaixa(id_atual)), cx);

        let (nota, amada) = self.avaliacao_de(&a.caminho);
        let avaliar = div()
            .mt(px(6.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(self.estrelas_el(
                SharedString::from("toc_estrelas"),
                Rc::new(vec![a.caminho.clone()]),
                nota,
                18.0,
                0.55,
                v,
                cx,
            ))
            .child(self.coracao_el("toc_amei", vec![a.caminho.clone()], amada, 18.0, v, cx));
        let esquerda = div()
            .w(px(esq_l))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(18.0))
            .child(Self::com_esteira(
                div()
                    .id("capa_toc")
                    .botao_a11y(tr!("Capa cheia"))
                    .relative()
                    .w(px(lado))
                    .opacity(if self.voo.is_some() { 0.0 } else { suave(0.0, 0.6, p) })
                    .mt(px(if self.voo.is_some() { 0.0 } else { 16.0 * (1.0 - p) }))
                    .child({
                        let c = self.caixa_capa_toc.clone();
                        canvas(move |b, _, _| c.set(b), |_, _, _, _| {}).absolute().size_full()
                    })
                    .rounded(px(t().raio.large))
                    .shadow(sombra(4, true))
                    .cursor_pointer()
                    .child(self.capa(a.capa.as_deref(), lado, t().raio.large, v))
                    .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::AlternarCapaCheia, w, cx))),
                Some(AlvoEsteira::Faixa(id_atual)),
                cx,
            ))
            .child(
                div()
                    .opacity(tp)
                    .ml(px(16.0 * (1.0 - tp)))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(
                                if self.inst.estado == Estado::Tocando {
                                    tr!("TOCANDO AGORA")
                                } else {
                                    tr!("EM PAUSA")
                                },
                            ))
                            .child(div().flex().gap(px(4.0)).child(b_mini).child(b_cheia)),
                    )
                    .child(Self::com_esteira(
                        tipo(div(), t().tipo.title1)
                            .id("toc_titulo")
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(a.titulo.clone()),
                        Some(AlvoEsteira::Faixa(id_atual)),
                        cx,
                    ))
                    .child(artista)
                    .child(album)
                    .child(avaliar)
                    .child(div().mt(px(14.0)).child(self.caminho_do_sinal(&a, v))),
            );

        // R7.13: o pacote de layout põe a letra e a fila do outro lado, ou as tira
        let lado = crate::layout::atual().painel_tocando;
        if lado == crate::layout::Lado::Oculta {
            return div().size_full().flex().justify_center().child(esquerda);
        }
        let painel = self.painel_direito(v, util_a, cx);
        let painel = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .opacity(suave(0.2, 1.0, p))
            .ml(px(30.0 * (1.0 - p)))
            .child(painel);
        if lado == crate::layout::Lado::Esquerda {
            div().size_full().flex().gap(px(40.0)).child(painel).child(esquerda)
        } else {
            div().size_full().flex().gap(px(40.0)).child(esquerda).child(painel)
        }
    }

    /// Formato, taxa e as etapas do sinal até a placa, em fichas.
    fn caminho_do_sinal(&self, a: &core_store::ParaTocar, v: &V) -> Div {
        let fonte = {
            let bits = if a.bits > 0 {
                format!("{} bits ", a.bits)
            } else {
                String::new()
            };
            let khz = format!("{:.1}", a.taxa as f64 / 1000.0);
            let khz = khz.strip_suffix(".0").unwrap_or(&khz).replace('.', i18n::virgula());
            trf!(
                "{a0} · {bits}{khz} kHz",
                a0 = a.formato.to_uppercase(),
                bits = bits,
                khz = khz
            )
        };
        let caminho = self.inst.saida.as_ref().map(|s| (s.bitperfect, s.caminho.clone()));
        let mut cadeia = div().flex().flex_wrap().items_center().gap(px(6.0));
        if let Some((_, etapas)) = &caminho {
            for (i, e) in etapas.iter().enumerate() {
                if i > 0 {
                    cadeia = cadeia.child(ico("chevron-right", 12.0, v.tenue()));
                }
                let destaque = matches!(
                    e,
                    core_audio::player::Etapa::Fonte { .. } | core_audio::player::Etapa::Saida { .. }
                );
                cadeia = cadeia.child(
                    tipo(div(), t().tipo.caption)
                        .px(px(9.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(if destaque {
                            v.ac_a(0.14)
                        } else {
                            hsla(com_alfa(v.p.surface_raised, 0.8))
                        })
                        .text_color(if destaque { v.texto() } else { v.fraco() })
                        .child(e.rotulo()),
                );
            }
        }
        let selo = caminho.as_ref().map(|(bp, _)| {
            let (cor_s, texto, icone) = if *bp {
                (t().tom_ok, tr!("Bit-perfect"), "shield-check")
            } else {
                (v.p.text_muted, tr!("Com processamento"), "sliders-horizontal")
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(ico(icone, 14.0, hsla(cor_s)))
                .child(tipo(div(), t().tipo.caption).text_color(hsla(cor_s)).child(texto))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .font_features(tnum())
                            .child(fonte),
                    )
                    .children(selo),
            )
            .child(cadeia)
    }

    // ------------------------------------------------------------------ painel da direita

    fn painel_direito(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let seg = self.segmentado_painel(v, cx);
        let (extra, corpo): (Option<AnyElement>, AnyElement) = match self.painel {
            Painel::Letra => {
                let letra = self.letra.as_ref().map(|(_, l)| l.clone());
                let origem = letra.as_ref().and_then(|l| l.as_ref()).map(|l| {
                    let (lt, o) = &**l;
                    let tipo_l = if lt.rica() {
                        tr!("palavra por palavra")
                    } else if lt.sincronizada() {
                        "sincronizada"
                    } else {
                        tr!("sem tempos")
                    };
                    tipo(div(), t().tipo.caption)
                        .text_color(v.tenue())
                        .child(format!("{tipo_l} · {}", o.nome()))
                        .into_any_element()
                });
                (origem, self.vista_letra(letra, v, altura, cx).into_any_element())
            }
            Painel::Fila => {
                let n = self.fila_itens.len();
                let limpar = (n > 0).then(|| {
                    self.botao("fila_limpar", Some("x"), tr!("Limpar"), false, v, cx, Acao::LimparFila)
                        .into_any_element()
                });
                (limpar, self.vista_fila(v, cx).into_any_element())
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(t().raio.large))
            .bg(hsla(com_alfa(v.p.surface, 0.55)))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.45)))
            .overflow_hidden()
            .child(
                div()
                    .h(px(60.0))
                    .flex_none()
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.35)))
                    .child(seg)
                    .children(extra),
            )
            .child(div().flex_1().min_h_0().relative().child(corpo))
    }

    fn segmentado_painel(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        const W: f32 = 96.0;
        let i_atual = if self.painel == Painel::Letra { 0.0 } else { 1.0 };
        self.alvo("seg_painel", "smooth", i_atual);
        let x = self.v("seg_painel", i_atual);
        let mut seg = div()
            .relative()
            .flex()
            .p(px(3.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.surface_raised, 0.8)))
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + W * x))
                    .w(px(W))
                    .h(px(30.0))
                    .rounded(px(t().raio.small + 1.0))
                    .bg(v.sup())
                    .shadow(sombra(2, self.escuro())),
            );
        let n_fila = self.fila_itens.len();
        for (i, (pn, nome, icone)) in [
            (Painel::Letra, tr!("Letra").to_owned(), "mic-vocal"),
            (
                Painel::Fila,
                if n_fila > 0 {
                    trf!("Fila · {a0}", a0 = formatar_num(n_fila as u64))
                } else {
                    tr!("Fila").to_owned()
                },
                "list-music",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let sel = pn == self.painel;
            seg = seg.child(
                tipo(div(), t().tipo.callout)
                    .id(("painel", i))
                    .relative()
                    .min_w(px(W))
                    .h(px(30.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(ico(icone, 14.0, if sel { v.ac() } else { v.tenue() }))
                    .child(nome)
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::Painel(pn), w, cx))),
            );
        }
        seg
    }

    // ------------------------------------------------------------------ letra

    fn vista_letra(&mut self, letra: Option<LetraCarregada>, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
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
            Letra::Sincronizada(linhas) => self.letra_sincronizada(l.clone(), linhas.len(), v, altura, cx),
        }
    }

    fn sem_letra(&self, v: &V) -> Div {
        let caminho = self.atual.as_ref().map(|a| a.caminho.as_str());
        let procurando = self
            .letra_pedida
            .as_ref()
            .is_some_and(|(c, t)| Some(c.as_str()) == caminho && t.elapsed().as_secs() < 25);
        let instrumental = caminho.is_some() && self.letra_instrumental.as_deref() == caminho;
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
        v: &V,
        altura: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let Letra::Sincronizada(linhas) = &l.0 else {
            return div();
        };
        let ms = (self.posicao_agora() * 1000.0) as u64;
        let ativa = letras::linha_em(linhas, ms);
        let manual = self.letra_manual_ate.is_some_and(|t| Instant::now() < t);
        if !manual {
            self.letra_manual_ate = None;
        }
        // seguir a linha ativa: centraliza com mola (as alturas vêm do quadro anterior)
        let caixa = self.rolagem_letra.bounds();
        let alto = f32::from(caixa.size.height).max(altura * 0.6);
        let espaco = alto * 0.42;
        if !manual {
            let alvo_y = match ativa.and_then(|i| self.rolagem_letra.bounds_for_item(i + 1)) {
                Some(b) => {
                    // `bounds_for_item` dá a posição no conteúdo (sem a rolagem)
                    let topo = f32::from(b.origin.y) - f32::from(caixa.origin.y);
                    let max = f32::from(self.rolagem_letra.max_offset().y);
                    (-(topo + f32::from(b.size.height) / 2.0 - alto * 0.42)).clamp(-max, 0.0)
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
            self.rolagem_letra.set_offset(point(px(0.0), px(y)));
        } else if let Some(m) = self.molas.get_mut("letra_y") {
            // ao voltar a seguir, parte de onde a mão deixou
            let off = f32::from(self.rolagem_letra.offset().y);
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
            && self.mini.is_none()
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
            self.agendar_tique(Duration::from_millis(passo), cx);
        }

        let texto = hsla(v.p.text);
        let mut col = div()
            .id("letra")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.rolagem_letra)
            .px(px(28.0))
            .flex()
            .flex_col()
            .child(div().h(px(espaco)).flex_none())
            .on_scroll(cx.listener(|me, _: &ScrollEvent, _, cx| {
                me.letra_manual_ate = Some(Instant::now() + PAUSA_MANUAL);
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
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("hl{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::BuscarPara(inicio), w, cx))),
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
                            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                                me.alvo("h_seguir", "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::SeguirLetra, w, cx))),
                    ),
            );
        }
        raiz
    }

    /// Um redesenho daqui a `passo`, enquanto a letra preenche (sem pedir quadro a 144 Hz quando nada
    /// mais mexe).
    pub(crate) fn agendar_tique(&mut self, passo: Duration, cx: &mut Context<Self>) {
        if self.tique_agendado {
            return;
        }
        self.tique_agendado = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(passo).await;
            let _ = this.update(cx, |me, cx| {
                me.tique_agendado = false;
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ fila

    fn vista_fila(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let n = self.fila_itens.len();
        if n == 0 {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(ico("list-music", 28.0, v.tenue()))
                .child(tipo(div(), t().tipo.headline).child(tr!("A fila está vazia")))
                .child(
                    tipo(div(), t().tipo.callout)
                        .text_color(v.fraco())
                        .child(tr!("Clique com o botão direito numa faixa ou álbum para pôr aqui.")),
                );
        }
        let vv = *v;
        let n_linhas = self.linhas_fila.len();
        let lista = uniform_list(
            "fila",
            n_linhas,
            cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                r.map(|k| match me.linhas_fila.get(k).copied() {
                    Some(LinhaFila::Cabeca { bloco, inicio, n }) => me.cabeca_fila(k, bloco, inicio, n, &vv, cx),
                    Some(LinhaFila::Item(i)) => me.linha_fila(i, &vv, cx),
                    None => div().id(("fila_nada", k)),
                })
                .collect()
            }),
        )
        .track_scroll(&self.rolagem("fila"))
        .size_full()
        .py(px(6.0));
        div().size_full().image_cache(self.capas_lru.clone()).child(lista)
    }

    /// R7.8: o cabeçalho de um bloco: de onde veio, quantas faltam, e embaralhar/repetir/tirar o bloco.
    fn cabeca_fila(
        &mut self,
        k: usize,
        bloco: u32,
        inicio: usize,
        n: usize,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (nome, icone) = self.bloco(bloco);
        let ja_veio = self.linhas_fila[..k]
            .iter()
            .any(|l| matches!(l, LinhaFila::Cabeca { bloco: b, .. } if *b == bloco));
        let quando = match momento(inicio, n, self.fila_pos) {
            "A SEGUIR" if ja_veio => tr_chave!("CONTINUA"),
            m => m,
        };
        let passado = quando == "JÁ TOCOU";
        let repete = self.inst.repetir_bloco == Some(bloco);
        let faltam = self
            .fila_pos
            .map_or(n, |p| (inicio + n).saturating_sub((p + 1).max(inicio)));
        let botao = |id: &'static str,
                     icone: &'static str,
                     dica: &'static str,
                     ativo: bool,
                     acao: AcaoFila,
                     cx: &mut Context<Self>| {
            div()
                .id((id, k))
                .size(px(28.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(ativo, |d| d.bg(v.ac_a(0.16)))
                .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
                .cursor_pointer()
                .child(ico(icone, 14.0, if ativo { v.ac() } else { v.fraco() }))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
                .botao_a11y(dica)
                .on_click(cx.listener(move |me, _, w, cx| {
                    cx.stop_propagation();
                    me.executar(&Acao::Fila(acao.clone()), w, cx);
                }))
        };
        let mut d = div()
            .id(("fila_bloco", k))
            .w_full()
            .h(px(LINHA_FILA))
            .px(px(14.0))
            .pt(px(10.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .opacity(if passado { 0.6 } else { 1.0 })
            .child(ico(
                icone,
                16.0,
                if quando == "TOCANDO DE" { v.ac() } else { v.fraco() },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.micro)
                            .text_color(if quando == "TOCANDO DE" { v.ac() } else { v.tenue() })
                            .child(i18n::tr(quando)),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(650.0))
                            .truncate()
                            .child(nome),
                    ),
            );
        if !passado && faltam > 0 {
            d = d
                .child(
                    tipo(div(), t().tipo.caption)
                        .font_features(tnum())
                        .text_color(v.tenue())
                        .child(formatar_num(faltam as u64)),
                )
                .when(faltam > 1, |d| {
                    d.child(botao(
                        "bloco_emb",
                        "shuffle",
                        tr!("Embaralhar este bloco"),
                        false,
                        AcaoFila::Embaralhar(bloco),
                        cx,
                    ))
                })
                .child(botao(
                    "bloco_rep",
                    "repeat",
                    tr!("Repetir só este bloco"),
                    repete,
                    AcaoFila::Repetir(bloco),
                    cx,
                ))
                .child(botao(
                    "bloco_x",
                    "x",
                    tr!("Tirar o bloco da fila"),
                    false,
                    AcaoFila::Tirar(bloco),
                    cx,
                ));
        }
        // soltar uma faixa no cabeçalho a põe no começo do bloco
        d.drag_over::<ArrastoFila>(move |s, _, _, _| s.bg(hsla(com_alfa([0.5, 0.5, 0.5, 1.0], 0.12))))
            .on_drop(cx.listener(move |me, a: &ArrastoFila, w, cx| {
                let para = if a.de < inicio {
                    inicio.saturating_sub(1)
                } else {
                    inicio
                };
                me.executar(&Acao::MoverNaFila { de: a.de, para }, w, cx);
            }))
    }

    fn linha_fila(&mut self, i: usize, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(it) = self.fila_itens.get(i).cloned() else {
            return div().id(("fila", i));
        };
        let (titulo, artista, capa, dur) = self.rotulo_do_item(&it);
        // o artista leva à página dele (como nas linhas das playlists e da tabela de faixas)
        let ir_artista = self
            .por_id
            .get(&it.id)
            .and_then(|&fi| self.colecao.as_ref()?.faixas.get(fi)?.artistas.first().cloned())
            .map(Acao::AbrirArtistaDoNome);
        let artista_el = (!artista.is_empty()).then(|| {
            self.celula_link(("fila_art", i), artista.clone(), v.fraco(), ir_artista, v, cx)
                .text_size(px(t().tipo.caption.tamanho))
        });
        let atual = self.fila_pos == Some(i);
        let passada = self.fila_pos.is_some_and(|p| i < p);
        let tocando = atual && self.inst.estado == Estado::Tocando;
        let chave = format!("hq{i}");
        let h = self.v(&chave, 0.0);
        let capa_el = self.capa_grade_el(capa.as_deref(), 40.0, t().raio.small, v, cx);
        let num: AnyElement = if tocando {
            ico("audio-lines", 15.0, v.ac()).into_any_element()
        } else if h > 0.5 && !atual {
            ico("play", 14.0, v.texto()).into_any_element()
        } else {
            tipo(div(), t().tipo.caption)
                .font_features(tnum())
                .text_color(if atual { v.ac() } else { v.tenue() })
                .child(formatar_num(i as u64 + 1))
                .into_any_element()
        };
        let remover = div()
            .id(("fila_x", i))
            .size(px(28.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .opacity(revelar(h))
            .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
            .cursor_pointer()
            .child(ico("x", 14.0, v.fraco()))
            .tooltip(|w, cx| Tooltip::new(tr!("Tirar da fila")).build(w, cx))
            .botao_a11y(tr!("Tirar da fila"))
            .on_click(cx.listener(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(&Acao::RemoverDaFila(i), w, cx);
            }));
        let arrasto = ArrastoFila {
            de: i,
            titulo: titulo.clone(),
            fundo: hsla(v.acento),
            texto: V::h(v.sobre_ui),
        };
        div()
            .id(("fila", i))
            .w_full()
            .h(px(LINHA_FILA))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .bg(if atual {
                v.ac_a(0.12 + 0.04 * h)
            } else {
                hsla(com_alfa(v.p.text, 0.05 * h))
            })
            .opacity(if passada { 0.55 + 0.45 * h } else { 1.0 })
            .cursor_pointer()
            .child(
                div()
                    .w(px(14.0))
                    .opacity(0.3 + 0.7 * h)
                    .child(ico("grip-vertical", 14.0, v.tenue())),
            )
            .child(div().w(px(26.0)).flex().justify_center().child(num))
            .child(capa_el)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.callout)
                            .truncate()
                            .font_weight(peso(if atual { 600.0 } else { 500.0 }))
                            .text_color(if atual { v.ac() } else { v.texto() })
                            .child(titulo),
                    )
                    .when_some(artista_el, |d, a| d.child(a)),
            )
            .when(dur > 0, |d| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .font_features(tnum())
                        .text_color(v.tenue())
                        .child(tempo(dur as f64 / 1000.0)),
                )
            })
            .child(remover)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hq{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::IrNaFila(i), w, cx)))
            .on_drag(arrasto, |d, _, _, cx| cx.new(|_| d.clone()))
            .drag_over::<ArrastoFila>(move |s, _, _, _| {
                s.border_t_2().border_color(hsla(com_alfa([0.5, 0.5, 0.5, 1.0], 0.0)))
            })
            .on_drop(cx.listener(move |me, d: &ArrastoFila, w, cx| {
                me.executar(&Acao::MoverNaFila { de: d.de, para: i }, w, cx);
            }))
    }

    /// A capa em voo entre a barra e o "Tocando agora", por cima de tudo, nas posições reais das duas
    /// pontas (lidas do quadro anterior).
    pub(crate) fn voo_vista(&mut self, v: &V) -> Option<AnyElement> {
        let ida = self.voo?;
        let a = self.atual.clone()?;
        let k = self.v("voo", 1.0).clamp(0.0, 1.0);
        let (de, para) = if ida {
            (self.caixa_capa_barra.get(), self.caixa_capa_toc.get())
        } else {
            (self.caixa_capa_toc.get(), self.caixa_capa_barra.get())
        };
        let mix = |x: gpui_kit::Pixels, y: gpui_kit::Pixels| f32::from(x) + (f32::from(y) - f32::from(x)) * k;
        let lado = mix(de.size.width, para.size.width);
        let (r_de, r_para) = if ida {
            (t().raio.small, t().raio.large)
        } else {
            (t().raio.large, t().raio.small)
        };
        let raio = r_de + (r_para - r_de) * k;
        // um leve arco: sobe um pouco no meio do caminho
        let arco = -24.0 * (std::f32::consts::PI * k).sin();
        Some(
            div()
                .absolute()
                .left(px(mix(de.origin.x, para.origin.x)))
                .top(px(mix(de.origin.y, para.origin.y) + arco))
                .rounded(px(raio))
                .shadow(sombra(4, true))
                .child(self.capa(a.capa.as_deref(), lado, raio, v))
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ capa cheia

    pub(crate) fn capa_cheia_vista(
        &mut self,
        v: &V,
        largura: f32,
        altura: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let k = self.v("capa_cheia", 0.0).clamp(0.0, 1.0);
        if k < 0.005 && !self.capa_cheia {
            return None;
        }
        let a = self.atual.clone()?;
        // com os controles à vista, a capa divide a altura com eles; parado o mouse, eles somem e a capa
        // cresce para o espaço que sobrou (mola suave, a mesma que esconde os controles)
        let ui_agora = self.v("cc_ui", 1.0).clamp(0.0, 1.0);
        let base = (altura * 0.50).min(largura * 0.42).max(200.0);
        let grande = (altura * 0.70).min(largura * 0.56).max(base);
        let lado = base + (grande - base) * (1.0 - ui_agora);
        let escala = 0.94 + 0.06 * k;
        let tocando = self.inst.estado == Estado::Tocando;
        // a linha da letra que está sendo cantada, se houver
        let linha_atual = self
            .letra
            .as_ref()
            .and_then(|(_, l)| l.clone())
            .and_then(|l| match &l.0 {
                Letra::Sincronizada(ls) => {
                    let ms = (self.posicao_agora() * 1000.0) as u64;
                    letras::linha_em(ls, ms)
                        .map(|i| ls[i].texto.clone())
                        .filter(|s| !s.is_empty())
                }
                Letra::Simples(_) => None,
            });
        let dur = self.duracao();
        let pos = self.posicao_agora();
        let frac = dur.map_or(0.0, |d| (pos / d).clamp(0.0, 1.0)) as f32;
        let b_ant = self.botao_icone(
            "cc_ant",
            "skip-back",
            22.0,
            false,
            tr!("Anterior"),
            v,
            cx,
            Acao::Anterior,
        );
        let b_prox = self.botao_icone(
            "cc_prox",
            "skip-forward",
            22.0,
            false,
            tr!("Próxima"),
            v,
            cx,
            Acao::Proxima,
        );
        let hp = self.v("h_cc_play", 0.0);
        let b_play = div()
            .id("cc_play")
            .size(px(60.0 + 4.0 * hp))
            .rounded_full()
            .bg(hsla(cor::misturar(v.acento, v.sobre_ui, 0.08 * hp)))
            .shadow(sombra(3, true))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(ico(if tocando { "pause" } else { "play" }, 24.0, V::h(v.sobre_ui)))
            .botao_a11y(if tocando { tr!("Pausar") } else { tr!("Tocar") })
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_cc_play", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(|me, _, w, cx| me.executar(&Acao::TocarPausar, w, cx)));
        let b_fechar = self.botao_icone(
            "cc_fechar",
            "minimize-2",
            18.0,
            false,
            tr!("Sair da capa cheia (Esc)"),
            v,
            cx,
            Acao::AlternarCapaCheia,
        );
        // R7.8: Amei, "+" e os 5 atalhos (Dispositivos, Compartilhar, Letra, Fila, Mais), como no celular
        let b_amei = {
            let c = a.caminho.clone();
            let (_, amada) = self.avaliacao_de(&c);
            Some(self.coracao_el("cc_amei", vec![c], amada, 20.0, v, cx))
        };
        let b_mais = self.botao_icone(
            "cc_mais",
            "circle-plus",
            20.0,
            false,
            tr!("Adicionar à playlist"),
            v,
            cx,
            Acao::Barra(AcaoBarra::Playlist),
        );
        use crate::barra_ui::AtalhoCheio as At;
        let atalhos: Vec<AnyElement> = [
            (
                "cc_disp",
                "monitor-speaker",
                tr!("Dispositivos"),
                AcaoBarra::DaCapaCheia(At::Dispositivos),
            ),
            ("cc_comp", "share-2", tr!("Compartilhar"), AcaoBarra::Compartilhar),
            ("cc_letra", "mic-vocal", tr!("Letra"), AcaoBarra::DaCapaCheia(At::Letra)),
            ("cc_fila", "list-music", tr!("Fila"), AcaoBarra::DaCapaCheia(At::Fila)),
            ("cc_mais2", "ellipsis", tr!("Mais"), AcaoBarra::DaCapaCheia(At::Mais)),
        ]
        .into_iter()
        .map(|(id, icone, rotulo, acao)| {
            div()
                .id(id)
                .size(px(36.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(hsla(com_alfa(v.p.text, 0.10))))
                .cursor_pointer()
                .child(ico(icone, 17.0, v.fraco()))
                .tooltip(move |w, cx| Tooltip::new(rotulo).build(w, cx))
                .botao_a11y(rotulo)
                .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::Barra(acao.clone()), w, cx)))
                .into_any_element()
        })
        .collect();
        // controles e textos somem depois de 3 s sem mexer o mouse (a não ser que a opção peça sempre)
        let sempre = self.motor.config().tocando.controles_sempre;
        let parado = self.capa_cheia_mov.elapsed();
        let mostrar = sempre || parado < Duration::from_secs(3);
        self.alvo("cc_ui", "smooth", if mostrar { 1.0 } else { 0.0 });
        let ui = self.v("cc_ui", 1.0).clamp(0.0, 1.0);
        if !sempre && mostrar && self.capa_cheia {
            self.agendar_tique(
                Duration::from_secs(3).saturating_sub(parado) + Duration::from_millis(20),
                cx,
            );
        }
        let mut fundo = div().absolute().size_full().bg(hsla(v.p.bg));
        if let Some(f) = self.fundo_atual.clone() {
            fundo = fundo.child(img(f).absolute().size_full().object_fit(ObjectFit::Cover).opacity(0.75));
        }
        fundo = fundo.child(div().absolute().size_full().bg(gpui_kit::linear_gradient(
            180.0,
            gpui_kit::linear_color_stop(hsla(com_alfa(v.p.bg, 0.35)), 0.0),
            gpui_kit::linear_color_stop(hsla(com_alfa(v.p.bg, 0.80)), 1.0),
        )));
        Some(
            div()
                .id("capa_cheia")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .opacity(k)
                .occlude()
                .on_mouse_move(cx.listener(|me, _: &MouseMoveEvent, _, cx| {
                    let antes = me.capa_cheia_mov.elapsed() >= Duration::from_secs(3);
                    me.capa_cheia_mov = Instant::now();
                    if antes {
                        cx.notify();
                    }
                }))
                .child(fundo)
                // os atalhos (Dispositivos, Compartilhar, Letra, Fila, Mais) ficam no canto, como ícones
                .child(
                    div()
                        .absolute()
                        .top(px(14.0))
                        .right(px(18.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .opacity(ui)
                        .children(atalhos)
                        .child(
                            div()
                                .w(px(1.0))
                                .h(px(20.0))
                                .mx(px(6.0))
                                .bg(hsla(com_alfa(v.p.text, 0.15))),
                        )
                        .child(b_fechar),
                )
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(22.0))
                        .child(
                            div()
                                .rounded(px(t().raio.large + 4.0))
                                .shadow(sombra(4, true))
                                .child(self.capa(a.capa.as_deref(), lado * escala, t().raio.large + 4.0, v)),
                        )
                        .child(
                            div()
                                .w(px(lado.max(420.0)))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.0))
                                .mt(px(12.0 * (1.0 - k)))
                                .child(
                                    tipo(div(), t().tipo.title1)
                                        .text_center()
                                        .line_clamp(2)
                                        .text_ellipsis()
                                        .child(a.titulo.clone()),
                                )
                                .child(
                                    tipo(div(), t().tipo.headline)
                                        .text_color(v.fraco())
                                        .text_center()
                                        .child(artistas(&a.artistas)),
                                ),
                        )
                        // a linha cantada, só quando há letra sincronizada
                        .when_some(linha_atual, |d, linha| {
                            d.child(
                                div()
                                    .h(px(30.0))
                                    .max_w(px(760.0))
                                    .px(px(24.0))
                                    .text_size(px(20.0))
                                    .line_height(px(30.0))
                                    .font_weight(peso(600.0))
                                    .text_color(hsla(com_alfa(v.p.text, 0.85)))
                                    .truncate()
                                    .child(linha),
                            )
                        })
                        // progresso e controles: somem juntos e devolvem o espaço à capa
                        .child(
                            div()
                                .h(px(118.0 * ui))
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(18.0))
                                .opacity(ui)
                                .child(
                                    div()
                                        .w(px(lado.max(420.0)))
                                        .flex()
                                        .items_center()
                                        .gap(px(12.0))
                                        .child(
                                            tipo(div(), t().tipo.caption)
                                                .font_features(tnum())
                                                .text_color(v.fraco())
                                                .child(tempo(pos)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .h(px(4.0))
                                                .rounded_full()
                                                .bg(hsla(com_alfa(v.p.text, 0.15)))
                                                .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
                                        )
                                        .child(
                                            tipo(div(), t().tipo.caption)
                                                .font_features(tnum())
                                                .text_color(v.fraco())
                                                .child(dur.map_or("–:––".into(), tempo)),
                                        ),
                                )
                                // "+" e Amei nas pontas dos controles, como no celular
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(28.0))
                                        .child(b_mais)
                                        .child(b_ant)
                                        .child(b_play)
                                        .child(b_prox)
                                        .children(b_amei),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ menu de contexto

    pub(crate) fn menu_ctx_vista(
        &mut self,
        v: &V,
        largura: f32,
        altura: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use crate::telas::playlists::AcaoLista;
        let k = self.v("menu_ctx", 0.0).clamp(0.0, 1.0);
        let m = self.menu.clone()?;
        const W: f32 = 304.0;
        const ITEM: f32 = 32.0;
        let caminhos = self.caminhos_de_ids(&m.ids);
        let pagina = self.listas.pagina_menu;
        // retorno R9, item 10: o menu mostra o que se usa sempre; o resto fica em "Mais opções ›"
        let extras_aberto = !pagina && self.listas.menu_extras;
        let kp = if pagina || extras_aberto {
            self.v("menu_pagina", 1.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        // (ícone, rótulo, ação, fecha o menu, separador antes, seta à direita)
        let mut itens: Vec<(&'static str, String, Acao, bool, bool, bool)> = Vec::new();
        if pagina && !self.listas.nova_no_menu {
            itens.push((
                "list-plus",
                tr!("Nova playlist").into(),
                Acao::Lista(AcaoLista::NovaNoMenu),
                false,
                false,
                false,
            ));
        }
        if pagina {
            let mut pls: Vec<(String, String, i64)> = self
                .listas
                .playlists
                .iter()
                .filter(|p| p.regras.is_empty())
                .map(|p| {
                    let pasta = p
                        .pasta
                        .and_then(|x| self.listas.pasta(x))
                        .map(|x| x.nome.clone())
                        .unwrap_or_default();
                    (p.nome.clone(), pasta, p.id)
                })
                .collect();
            pls.sort_by_key(|(n, _, _)| crate::app::dobrar(n));
            for (i, (nome, pasta, id)) in pls.into_iter().enumerate() {
                let rotulo = if pasta.is_empty() {
                    nome
                } else {
                    format!("{nome}  ·  {pasta}")
                };
                itens.push((
                    "list-music",
                    rotulo,
                    Acao::Lista(AcaoLista::AdicionarA {
                        id,
                        caminhos: caminhos.clone(),
                    }),
                    true,
                    i == 0,
                    false,
                ));
            }
        } else {
            itens.push((
                "play",
                tr!("Tocar").into(),
                Acao::TocarIds {
                    ids: m.ids.clone(),
                    inicio: 0,
                    aleatorio: false,
                },
                true,
                false,
                false,
            ));
            // R7.10: a ordem do dicionário (seção 4), a mesma da folha de ações do celular (o Amei é a
            // linha de estrelas e coração lá em cima; "Tocar" fica antes, porque no computador o menu
            // de contexto é o jeito de tocar uma seleção)
            use crate::telas::paginas::AcaoPagina;
            let fis: Vec<usize> = m.ids.iter().filter_map(|id| self.por_id.get(id).copied()).collect();
            let uma = m.ids.len() == 1;
            let item = |icone: &'static str, rotulo: String, acao: Acao| (icone, rotulo, acao, true, false, false);
            let mut extras: Vec<(&'static str, String, Acao, bool, bool, bool)> = Vec::new();
            if !caminhos.is_empty() {
                itens.push((
                    "list-plus",
                    tr!("Adicionar à playlist").into(),
                    Acao::Lista(AcaoLista::PaginaDoMenu(true)),
                    false,
                    true,
                    true,
                ));
            }
            if !fis.is_empty() && fis.len() == m.ids.len() {
                let salvas = self.id_salvos().is_some() && caminhos.iter().all(|c| self.descobrir_salvas.contains(c));
                extras.push(item(
                    if salvas { "bookmark-check" } else { "bookmark" },
                    if salvas {
                        tr!("Salva em Salvos").into()
                    } else {
                        tr!("Salvar").into()
                    },
                    Acao::Pagina(AcaoPagina::Salvar(fis.clone())),
                ));
            }
            itens.push(item(
                "list-start",
                tr!("Tocar a seguir").into(),
                Acao::TocarEmSeguida(m.ids.clone()),
            ));
            itens.push(item(
                "list-end",
                tr!("Adicionar à fila").into(),
                Acao::AdicionarAFila(m.ids.clone()),
            ));
            if !caminhos.is_empty() {
                extras.push(item(
                    "smartphone",
                    tr!("Baixar no celular").into(),
                    Acao::Pagina(AcaoPagina::ParaCelular(caminhos.clone())),
                ));
            }
            if uma && let Some(&fi) = fis.first() {
                extras.push(item(
                    "radio-tower",
                    tr!("Começar rádio").into(),
                    Acao::Pagina(AcaoPagina::Radio(fi)),
                ));
            }
            extras.push(("timer", self.rotulo_dormir(), Acao::MenuDormir, true, false, false));
            if uma && let Some(c) = m.caminho.clone() {
                let oculta = self.oculta(&c);
                extras.push(item(
                    if oculta { "eye" } else { "eye-off" },
                    if oculta {
                        tr!("Mostrar a faixa de novo").into()
                    } else {
                        tr!("Ocultar faixa").into()
                    },
                    Acao::Pagina(AcaoPagina::Ocultar(c.clone())),
                ));
                let texto = match m.artista.as_deref().filter(|a| !a.is_empty()) {
                    Some(a) => format!("{} — {a}", m.titulo),
                    None => m.titulo.clone(),
                };
                extras.push(item("share-2", tr!("Compartilhar").into(), Acao::Copiar(texto)));
                extras.push(item(
                    "text-search",
                    tr!("Procurar uma letra melhor").into(),
                    Acao::LetraMelhor(c.clone()),
                ));
                extras.push((
                    "text-quote",
                    tr!("Procurar a letra de novo").into(),
                    Acao::LetraDeNovo(c.clone()),
                    true,
                    true,
                    false,
                ));
                use crate::telas::procurar::AcaoProcurar;
                let casa = self.motor.plugins();
                if !casa.ativos(engine::plugins::Tipo::Letras).is_empty() {
                    extras.push(item(
                        "plug",
                        tr!("Comparar as letras dos plugins").into(),
                        Acao::Procurar(AcaoProcurar::Letras(c.clone())),
                    ));
                }
                if !casa.ativos(engine::plugins::Tipo::Links).is_empty() {
                    extras.push(item(
                        "link",
                        tr!("Onde mais está").into(),
                        Acao::Procurar(AcaoProcurar::OndeMais(c.clone())),
                    ));
                }
                if self.motor.letra_online(&c).is_some_and(|g| g.achou && !g.instrumental) {
                    extras.push(item(
                        "file-text",
                        tr!("Gravar a letra no arquivo").into(),
                        Acao::LetraNoArquivo(c),
                    ));
                }
            }
            // "Ir para…" some quando já se está na página (o álbum aberto, o artista aberto)
            let album_aberto = match (self.detalhe.as_ref(), self.colecao.as_ref()) {
                (Some(crate::app::Detalhe::Album(ai)), Some(_)) => Some(*ai),
                _ => None,
            };
            let artista_aberto = match (self.detalhe.as_ref(), self.colecao.as_ref()) {
                (Some(crate::app::Detalhe::Artista(t, i)), Some(c)) => c.artistas(*t).get(*i).map(|a| a.nome.clone()),
                _ => None,
            };
            if let Some(id) = m.faixa {
                let mesmo = self
                    .por_id
                    .get(&id)
                    .zip(self.colecao.as_ref())
                    .is_some_and(|(&fi, c)| Some(c.faixas[fi].album_idx) == album_aberto);
                if !mesmo {
                    itens.push(item(
                        "disc-3",
                        tr!("Ir para o álbum").into(),
                        Acao::AbrirAlbumDaFaixa(id),
                    ));
                }
            }
            if let Some(a) = m.artista.clone().filter(|a| !a.is_empty())
                && !artista_aberto.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&a))
            {
                itens.push(item(
                    "user-round",
                    tr!("Ir para o artista").into(),
                    Acao::AbrirArtistaDoNome(a),
                ));
            }
            if uma && let Some(&fi) = fis.first() {
                extras.push(item(
                    "file-music",
                    tr!("Créditos").into(),
                    Acao::Pagina(AcaoPagina::AbrirFaixa(fi)),
                ));
            }
            // o que é só do computador, num grupo à parte
            if !m.posicoes.is_empty() {
                let trocas: Vec<i64> = m
                    .caminho
                    .as_ref()
                    .map(|c| {
                        self.listas
                            .trocas
                            .iter()
                            .filter(|t| t.para == *c)
                            .map(|t| t.id)
                            .collect()
                    })
                    .unwrap_or_default();
                if !trocas.is_empty() {
                    itens.push((
                        "undo-2",
                        tr!("Desfazer a troca").into(),
                        Acao::Lista(AcaoLista::DesfazerTrocas(trocas)),
                        true,
                        true,
                        false,
                    ));
                }
                itens.push((
                    "circle-minus",
                    tr!("Tirar desta playlist").into(),
                    Acao::Lista(AcaoLista::RemoverPosicoes(m.posicoes.clone())),
                    true,
                    true,
                    false,
                ));
            }
            if let Some(c) = m.caminho.clone() {
                extras.push((
                    "folder-search",
                    tr!("Mostrar na pasta").into(),
                    Acao::MostrarNaPasta(c),
                    true,
                    true,
                    false,
                ));
            }
            if !caminhos.is_empty() {
                extras.push(item(
                    "pencil",
                    tr!("Editar informações").into(),
                    Acao::Editor(crate::telas::editor::AcaoEditor::Abrir(caminhos.clone())),
                ));
                extras.push((
                    "scan-search",
                    if uma {
                        tr!("Ver o espectro").to_owned()
                    } else {
                        tr!("Conferir no Verificador").to_owned()
                    },
                    Acao::Verificador(crate::telas::verificador::AcaoVerificador::Abrir(
                        caminhos.iter().map(Into::into).collect(),
                    )),
                    true,
                    m.caminho.is_none(),
                    false,
                ));
            }
            // a esteira sobre a coleção: os álbuns das faixas do menu, sem repetir
            let mut albuns: Vec<usize> = Vec::new();
            if let Some(c) = self.colecao.as_ref() {
                for id in &m.ids {
                    if let Some(&fi) = self.por_id.get(id) {
                        let ai = c.faixas[fi].album_idx;
                        if !albuns.contains(&ai) {
                            albuns.push(ai);
                        }
                    }
                }
            }
            if !albuns.is_empty() {
                let (completar, melhorar) = if albuns.len() == 1 {
                    (
                        tr!("Completar o álbum").to_owned(),
                        tr!("Achar versão melhor").to_owned(),
                    )
                } else {
                    (
                        trf!("Completar os {a0} álbuns", a0 = albuns.len()),
                        trf!("Achar versão melhor dos {a0} álbuns", a0 = albuns.len()),
                    )
                };
                if let [ai] = albuns[..] {
                    extras.push(item(
                        "image-plus",
                        tr!("Trocar capa").into(),
                        Acao::Imagens(crate::telas::imagens::AcaoImagens::Capa(ai)),
                    ));
                }
                // um grupo à parte (com separador), como o da playlist
                extras.push((
                    "download",
                    completar,
                    Acao::CompletarAlbuns(albuns.clone()),
                    true,
                    true,
                    false,
                ));
                extras.push(("sparkles", melhorar, Acao::VersaoMelhor(albuns), true, false, false));
            }
            if let Some(a) = m
                .artista
                .clone()
                .filter(|a| !a.is_empty() && !a.eq_ignore_ascii_case(core_library::colecao::varios_artistas()))
            {
                let rotulo = trf!("Álbuns que faltam de {a}", a = a);
                extras.push(("disc-3", rotulo, Acao::AlbunsQueFaltam(a.clone()), true, false, false));
                extras.push(item(
                    "user-round",
                    tr!("Trocar foto").into(),
                    Acao::Imagens(crate::telas::imagens::AcaoImagens::Foto(a)),
                ));
            }
            if extras_aberto {
                itens = extras;
            } else if !extras.is_empty() {
                itens.push((
                    "ellipsis",
                    tr!("Mais opções").into(),
                    Acao::Lista(AcaoLista::ExtrasDoMenu(true)),
                    false,
                    true,
                    true,
                ));
            }
        }

        // avaliação: a nota comum (0 se diferem) e "amei" se todas são amadas
        let avaliacao = (!pagina && !extras_aberto && !caminhos.is_empty()).then(|| {
            let notas: Vec<(u32, bool)> = caminhos.iter().map(|c| self.avaliacao_de(c)).collect();
            let nota = if notas.iter().all(|x| x.0 == notas[0].0) {
                notas[0].0
            } else {
                0
            };
            let amada = notas.iter().all(|x| x.1);
            (nota, amada)
        });
        let seps = itens.iter().filter(|x| x.4).count() as f32;
        let alto_itens = itens.len() as f32 * alvo(ITEM) + seps * 9.0;
        let max_itens = (altura - 160.0).max(200.0);
        let alto = 44.0
            + alto_itens.min(max_itens)
            + 12.0
            + if avaliacao.is_some() { 46.0 } else { 0.0 }
            + if pagina && self.listas.nova_no_menu { 46.0 } else { 0.0 };
        let x = m.x.min(largura - W - 8.0).max(8.0);
        let y = if m.y + alto > altura - 8.0 {
            (m.y - alto).max(8.0)
        } else {
            m.y
        };
        let cabeca: AnyElement = if pagina || extras_aberto {
            let h = self.v("hm_voltar", 0.0);
            let voltar = if pagina {
                Acao::Lista(AcaoLista::PaginaDoMenu(false))
            } else {
                Acao::Lista(AcaoLista::ExtrasDoMenu(false))
            };
            tipo(div(), t().tipo.callout)
                .id("menu_voltar")
                .h(px(32.0))
                .px(px(6.0))
                .mb(px(4.0))
                .rounded(px(t().raio.small))
                .bg(v.ac_a(0.10 * h))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .font_weight(peso(600.0))
                .child(ico("chevron-left", 16.0, v.fraco()))
                .child(if pagina {
                    tr!("Adicionar à playlist")
                } else {
                    tr!("Mais opções")
                })
                .on_hover(cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("hm_voltar", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(move |me, _, w, cx| {
                    me.executar(&voltar, w, cx);
                }))
                .into_any_element()
        } else {
            tipo(div(), t().tipo.caption)
                .px(px(10.0))
                .pt(px(6.0))
                .pb(px(8.0))
                .text_color(v.tenue())
                .truncate()
                .child(if m.ids.len() > 1 {
                    trf!("{a0} · {a1} faixas", a0 = m.titulo, a1 = m.ids.len())
                } else {
                    m.titulo.clone()
                })
                .into_any_element()
        };
        let mut caixa = div()
            .id("menu_ctx")
            .absolute()
            .left(px(x))
            .top(px(y + 6.0 * (1.0 - k)))
            .w(px(W))
            .p(px(6.0))
            .rounded(px(t().raio.medium + 2.0))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, self.escuro()))
            .opacity(k)
            .flex()
            .flex_col()
            .occlude()
            .child(cabeca);
        if let Some((nota, amada)) = avaliacao {
            let estrelas = self.estrelas_el(
                SharedString::from("menu_estrelas"),
                Rc::new(caminhos.clone()),
                nota,
                16.0,
                1.0,
                v,
                cx,
            );
            let coracao = self.coracao_el("menu_amei", caminhos.clone(), amada, 16.0, v, cx);
            caixa = caixa.child(
                div()
                    .h(px(alvo(40.0)))
                    .mx(px(4.0))
                    .mb(px(6.0))
                    .px(px(6.0))
                    .rounded(px(t().raio.small))
                    .bg(hsla(com_alfa(v.p.text, 0.04)))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(estrelas)
                    .child(coracao),
            );
        }
        // R7.10: a nova playlist se digita aqui dentro (Enter ou "Criar")
        if pagina && self.listas.nova_no_menu {
            let h = self.v("hm_criar", 0.0);
            let vazio = self.nome_lista.read(cx).value().trim().is_empty();
            caixa = caixa.child(
                div()
                    .mx(px(4.0))
                    .mb(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.campo(&self.nome_lista.clone(), None, v)),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .id("menu_criar")
                            .h(px(34.0))
                            .px(px(12.0))
                            .rounded(px(t().raio.small))
                            .flex()
                            .items_center()
                            .font_weight(peso(600.0))
                            .bg(if vazio {
                                hsla(com_alfa(v.p.text, 0.06))
                            } else {
                                hsla(cor::misturar(v.acento, v.p.text, 0.08 * h))
                            })
                            .text_color(if vazio {
                                v.tenue()
                            } else {
                                V::h(cor::sobre_ui(self.acento()))
                            })
                            .cursor_pointer()
                            .child(tr!("Criar"))
                            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                                me.alvo("hm_criar", "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .on_click(
                                cx.listener(|me, _, w, cx| me.executar(&Acao::Lista(AcaoLista::CriarNoMenu), w, cx)),
                            ),
                    ),
            );
        }
        let mut lista = div()
            .id("menu_lista")
            .max_h(px(max_itens))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .opacity(kp)
            .ml(px(if pagina || extras_aberto {
                10.0 * (1.0 - kp)
            } else {
                0.0
            }));
        for (i, (icone, rotulo, acao, fecha, sep, seta)) in itens.into_iter().enumerate() {
            if sep && i > 0 {
                lista = lista.child(
                    div()
                        .h(px(1.0))
                        .my(px(4.0))
                        .flex_none()
                        .bg(hsla(com_alfa(v.p.outline, 0.6))),
                );
            }
            let chave = format!(
                "hm{}{i}",
                if pagina {
                    "p"
                } else if extras_aberto {
                    "x"
                } else {
                    ""
                }
            );
            let h = self.v(&chave, 0.0);
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .id((
                        "menu_item",
                        i + if pagina {
                            1000
                        } else if extras_aberto {
                            2000
                        } else {
                            0
                        },
                    ))
                    .com_papel(Role::MenuItem, rotulo.clone())
                    .h(px(alvo(ITEM)))
                    .flex_none()
                    .px(px(10.0))
                    .rounded(px(t().raio.small))
                    .bg(v.ac_a(0.12 * h))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .child(ico(icone, 15.0, if h > 0.5 { v.ac() } else { v.fraco() }))
                    .child(div().flex_1().min_w_0().truncate().child(rotulo))
                    .when(seta, |d| d.child(ico("chevron-right", 14.0, v.tenue())))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&acao, w, cx);
                        if fecha {
                            me.executar(&Acao::FecharMenu, w, cx);
                        }
                    })),
            );
        }
        caixa = caixa.child(lista);
        Some(
            div()
                .id("menu_fundo")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|me, _, w, cx| me.executar(&Acao::FecharMenu, w, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|me, _, w, cx| me.executar(&Acao::FecharMenu, w, cx)),
                )
                .child(caixa)
                .into_any_element(),
        )
    }
}
