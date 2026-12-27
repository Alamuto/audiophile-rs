//! A tela Verificador: a coleção conferida, ou os arquivos que a pessoa soltar, com o espectro inteiro e o que
//! fazer com quem não passou.

use crate::registro_ui::Ouvir as _;
use core_pipeline::espectrograma::Espectrograma;

use crate::render::*;
use crate::telas::plugins::desenho::etiqueta;
use crate::telas::slsk::Laudinho;
use crate::telas::verificador::{AcaoVerificador, Filtro, Item, Modo};
use engine::conferencia::Registro;
use gpui_kit::uniform_list;

/// Altura do espectro desenhado.
const ALTO: f32 = 300.0;
/// Largura da coluna dos kHz.
const EIXO: f32 = 52.0;
/// Altura de uma linha da lista.
const LINHA: f32 = 44.0;
/// O que a tela gasta fora da lista com um arquivo aberto, e o mínimo da lista.
const FORA: f32 = 690.0;
const LISTA_MIN: f32 = LINHA * 5.0;
const TIQUE: std::time::Duration = std::time::Duration::from_millis(50);

fn a(x: AcaoVerificador) -> Acao {
    Acao::Verificador(x)
}

fn tom_do(l: &Laudinho, v: &V) -> Cor {
    match l.selo().3 {
        0 => t().tom_ok,
        1 => t().tom_aviso,
        2 => t().tom_erro,
        _ => v.p.text_muted,
    }
}

/// As linhas do eixo dos kHz que cabem até `nyquist`.
fn marcas_khz(nyquist: f32) -> Vec<f32> {
    let passo = if nyquist > 60_000.0 {
        20_000.0
    } else if nyquist > 30_000.0 {
        10_000.0
    } else {
        5_000.0
    };
    (0..)
        .map(|i| i as f32 * passo)
        .take_while(|f| *f <= nyquist * 0.97)
        .collect()
}

impl Casca {
    pub(crate) fn tela_verificador(&mut self, p: f32, ds: &mut Desenho, altura: f32) -> Div {
        let v = ds.v;
        let modo = self.verificador.modo;
        let modos = self.segmentos(
            "verif_modo",
            &[
                ("library", tr_chave!("Minha coleção")),
                ("folder-open", tr_chave!("Arquivos")),
            ],
            usize::from(modo == Modo::Arquivos),
            120.0,
            vec![
                a(AcaoVerificador::Modo(Modo::Colecao)),
                a(AcaoVerificador::Modo(Modo::Arquivos)),
            ],
            ds,
        );
        let topo = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(Self::cabecalho_flex(
                tr!("Verificador"),
                tr!("Veja se as músicas são sem perdas de verdade. Conferir não altera nada."),
                v,
            ))
            .child(modos);
        let mut corpo = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .pb(px(48.0))
            .child(Self::entrar(topo, 0, p));
        if modo == Modo::Colecao {
            corpo = corpo.child(Self::entrar(self.verificador_colecao(ds), 1, p));
        } else {
            corpo = corpo.child(Self::entrar(self.verificador_arquivos(ds), 1, p));
        }
        if !self.verificador.lista().is_empty() {
            corpo = corpo
                .child(Self::entrar(self.verificador_lista(altura, ds), 2, p))
                // com uma pasta, a lista fica em cima: abrir outro arquivo não esconde o lugar dela
                .children(self.verificador_aberto(ds).map(|d| Self::entrar(d, 3, p)));
        }
        let acento = v.acento;
        div().size_full().child(
            div()
                .id("verif_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.verificador.rolagem)
                .child(corpo)
                .drag_over::<gpui_kit::ExternalPaths>(move |d, _, _, _| d.bg(hsla(com_alfa(acento, 0.05))))
                .on_drop(ds.cx.ouvir(|me, p: &gpui_kit::ExternalPaths, w, cx| {
                    me.executar(&a(AcaoVerificador::Abrir(p.paths().to_vec())), w, cx);
                })),
        )
    }

    /// Os botões dos arquivos soltos (ou a área para soltar).
    fn verificador_arquivos(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let vazio = self.verificador.itens.is_empty();
        let escolher = self.botao(
            "verif_escolher",
            Some("folder-open"),
            tr!("Escolher arquivos"),
            vazio,
            ds,
            a(AcaoVerificador::Escolher),
        );
        let pasta = self.botao(
            "verif_pasta_toda",
            Some("folder-search"),
            tr!("Escolher pasta"),
            false,
            ds,
            a(AcaoVerificador::EscolherPasta),
        );
        let mut botoes = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .when(self.verificador.procurando > 0, |d| d.child(Self::girando(16.0, v)))
            .child(pasta)
            .child(escolher);
        if vazio {
            return div().child(self.verificador_vazio(botoes.into_any_element(), v));
        }
        let limpar = self.botao(
            "verif_limpar",
            Some("x"),
            tr!("Limpar"),
            false,
            ds,
            a(AcaoVerificador::Limpar),
        );
        botoes = botoes.child(limpar);
        botoes
    }

    /// Quanto da coleção já foi conferido, com o botão de conferir, continuar ou parar.
    pub(crate) fn verificador_situacao(&self) -> (String, String) {
        let r = self.verificador.resumo.unwrap_or_default();
        let anda = self.motor.conferencia_andamento();
        let (feitas, total) = (i18n::milhar(r.conferidas as u64), i18n::milhar(r.total as u64));
        let mut conta = trf!("{a0} de {a1} conferidas", a0 = feitas, a1 = total);
        if r.com_problema > 0 {
            conta = format!("{conta} · {}", trf!("{n} com problema", n = r.com_problema));
        }
        if self.verificador.resumo.is_none() {
            (
                tr!("Sua coleção").to_owned(),
                tr!("Contando o que já foi conferido…").to_owned(),
            )
        } else if r.total == 0 {
            (
                tr!("Sua coleção").to_owned(),
                tr!("Não há músicas sem perda na coleção para conferir").to_owned(),
            )
        } else if let Some(an) = anda {
            if let Some(f) = an.falta().filter(|_| !an.sozinha) {
                conta = format!("{conta} · {}", crate::telas::slsk::restante(f.as_secs()));
            }
            (tr!("Conferindo…").to_owned(), conta)
        } else if r.conferidas == 0 {
            (
                tr!("Conferir se é sem perda de verdade").to_owned(),
                tr!("Olha o espectro de cada FLAC, WAV ou AIFF da coleção atrás de MP3 convertido. Dá para parar e continuar depois").to_owned(),
            )
        } else if r.conferidas < r.total {
            (
                tr!("Conferência parada").to_owned(),
                format!(
                    "{conta} · {}",
                    trf!("por conferir: {n}", n = i18n::milhar((r.total - r.conferidas) as u64))
                ),
            )
        } else {
            (
                tr!("Coleção conferida").to_owned(),
                if r.com_problema == 0 {
                    format!("{conta} · {}", tr!("nenhum problema"))
                } else {
                    conta
                },
            )
        }
    }

    fn verificador_colecao(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let r = self.verificador.resumo.unwrap_or_default();
        let (titulo, sub) = self.verificador_situacao();
        // as novas, sozinhas, não tomam o botão de conferir tudo
        let anda = self.motor.conferencia_andamento().is_some_and(|x| !x.sozinha) || self.motor.conferencia_esperando();
        let botao = if anda {
            Some(("pause", tr!("Parar"), false, AcaoVerificador::PararColecao))
        } else if r.conferidas < r.total {
            let rotulo = if r.conferidas == 0 {
                tr!("Conferir")
            } else {
                tr!("Continuar")
            };
            Some(("play", rotulo, r.com_problema == 0, AcaoVerificador::ConferirColecao))
        } else {
            None
        };
        let botao =
            botao.map(|(i, rotulo, forte, acao)| self.botao("verif_colecao", Some(i), rotulo, forte, ds, a(acao)));
        let barra = (r.total > 0 && r.conferidas < r.total).then(|| {
            div().h(px(4.0)).w_full().rounded_full().bg(v.ac_a(0.14)).child(
                div()
                    .h_full()
                    .w(relative(r.conferidas as f32 / r.total as f32))
                    .rounded_full()
                    .bg(v.ac()),
            )
        });
        let sozinho = self.motor.config().biblioteca.conferir_novas;
        let sw = self.chave_liga("verif_novas", sozinho, true, v).into_any_element();
        let novas = self.linha_cfg(
            Rotulo::novo(
                "verif_novas",
                "refresh-cw",
                tr!("Conferir as novas sozinho"),
                tr!("O que entrar na coleção daqui em diante é conferido quando o PC está folgado"),
            ),
            Some(sw),
            Some(a(AcaoVerificador::Novas)),
            ds,
        );
        Self::cartao_verificador(v)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(tipo(div(), t().tipo.headline).child(titulo))
                            .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(sub)),
                    )
                    .children(botao),
            )
            .children(barra)
            .child(novas.el)
    }

    fn verificador_vazio(&mut self, botao: AnyElement, v: &V) -> Div {
        div()
            .w_full()
            .min_h(px(360.0))
            .rounded(px(t().raio.large))
            .border_1()
            .border_dashed()
            .border_color(hsla(v.p.outline))
            .child(Self::vazio_slsk(
                "scan-search",
                tr!("Solte músicas ou uma pasta aqui"),
                tr!(
                    "Um MP3 convertido para FLAC perde os agudos, e isso aparece no espectro como um corte reto no \
                     alto. O Verificador desenha a faixa inteira e diz o que achou."
                ),
                false,
                Some(botao),
                v,
            ))
    }

    fn cartao_verificador(v: &V) -> Div {
        div()
            .p(px(20.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .gap(px(14.0))
    }

    // ------------------------------------------------------------------ o arquivo aberto

    fn verificador_aberto(&mut self, ds: &mut Desenho) -> Option<Div> {
        let v = ds.v;
        let item = self.verificador.lista().get(self.verificador.aberto()?)?.clone();
        let pasta = item
            .caminho
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mostrar = self.mini_botao(
            ("verif_pasta", 0),
            "folder-search",
            tr!("Mostrar na pasta"),
            false,
            ds,
            Acao::MostrarNaPasta(item.caminho.to_string_lossy().into_owned()),
        );
        let mut selos = div().flex().flex_wrap().items_center().gap(px(8.0));
        let mut explica = tr!("Lendo o arquivo inteiro…").to_owned();
        if let Some(r) = &item.resultado {
            let l = Laudinho::do_registro(r);
            let sem_perda = core_pipeline::espectro::sem_perdas(&item.caminho);
            if sem_perda {
                selos = selos.child(etiqueta(&l.selo().1, tom_do(&l, v)));
                explica = l.selo().2;
            } else {
                selos = selos.child(etiqueta(tr!("Com perdas"), v.p.text_muted));
                explica = tr!("Este formato já é com perdas: o corte nos agudos é normal nele.").to_owned();
            }
            selos = selos.children(Self::selo_integridade(r));
            for x in Self::detalhes_do_laudo(r) {
                selos = selos.child(etiqueta(&x, v.p.text_muted));
            }
            if let Some(n) = Self::nota_do_laudo(r) {
                explica = format!("{explica}. {n}");
            }
            if let Some(x) = r.integridade.as_ref().filter(|x| !x.ok && !x.problema.is_empty()) {
                explica = format!("{explica}. {}", x.problema);
            }
            if r.bom {
                explica = format!("{explica}. {}", tr!("Você disse que está bom: não avisa de novo"));
            }
        } else {
            selos = selos.child(Self::girando(16.0, v));
        }
        let titulo = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.headline).truncate().child(item.nome()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .truncate()
                            .child(pasta),
                    ),
            )
            .child(mostrar);
        let corte = item.resultado.as_ref().and_then(|r| r.espectro.as_ref()?.corte_hz);
        let acoes = self.verificador_acoes(&item, ds);
        Some(
            Self::cartao_verificador(v)
                .child(titulo)
                .child(selos)
                .child(self.verificador_espectro(corte, ds))
                .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(explica))
                .child(acoes),
        )
    }

    /// O que dá para fazer com o arquivo aberto. Pedir outra versão só faz sentido para quem não passou.
    fn verificador_acoes(&mut self, item: &Item, ds: &mut Desenho) -> Div {
        let p = item.caminho.clone();
        let mut linha = div().flex().flex_wrap().gap(px(8.0));
        let (icone, rotulo) = match self.trecho.de(&p) {
            None => ("play", tr!("Ouvir um trecho").to_owned()),
            Some(crate::trecho_ui::NoAr { falta: None, .. }) => ("square", tr!("Parar").to_owned()),
            Some(crate::trecho_ui::NoAr { falta: Some(s), .. }) => {
                ("square", format!("{} · −{}", tr!("Parar"), tempo(s)))
            }
        };
        let ouvir = self.botao(
            "verif_ouvir",
            Some(icone),
            rotulo,
            false,
            ds,
            a(AcaoVerificador::Ouvir(p.clone())),
        );
        linha = linha.child(ouvir);
        let Some(r) = item.resultado.as_ref().filter(|r| r.ruim()) else {
            return linha;
        };
        let falso = r.falso() || r.danificado();
        linha = if self.verificador.pedidos.contains(&p) {
            linha.child(self.botao(
                "verif_melhorar",
                Some("check"),
                tr!("Pedido: ver na Esteira"),
                false,
                ds,
                Acao::Ir(Tela::Esteira),
            ))
        } else {
            linha.child(self.botao(
                "verif_melhorar",
                Some("sparkles"),
                tr!("Pedir versão melhor"),
                falso && !r.bom,
                ds,
                a(AcaoVerificador::Melhorar(vec![p.clone()])),
            ))
        };
        let buscar = self.botao(
            "verif_buscar",
            Some("search"),
            tr!("Buscar à mão"),
            false,
            ds,
            a(AcaoVerificador::Buscar(p.clone())),
        );
        let (icone, rotulo) = if r.bom {
            ("undo-2", tr!("Voltar a avisar"))
        } else {
            ("check", tr!("Está bom, não avisar de novo"))
        };
        let bom = self.botao(
            "verif_bom",
            Some(icone),
            rotulo,
            false,
            ds,
            a(AcaoVerificador::Bom(vec![p], !r.bom)),
        );
        linha.child(buscar).child(bom)
    }

    /// `None`: ainda não foi lido até o fim.
    fn selo_integridade(r: &Registro) -> Option<Div> {
        let x = r.integridade.as_ref()?;
        Some(if !x.ok {
            etiqueta(tr!("Arquivo danificado"), t().tom_erro)
        } else if x.sem_verificar {
            etiqueta(tr!("Integridade não conferida"), t().tom_aviso)
        } else {
            etiqueta(tr!("Arquivo íntegro"), t().tom_ok)
        })
    }

    fn detalhes_do_laudo(r: &Registro) -> Vec<String> {
        let Some(e) = r.espectro.as_ref() else {
            return Vec::new();
        };
        let khz = |hz: u32| format!("{} kHz", f64::from(hz) / 1000.0);
        [
            e.bits.map(|b| format!("{b} bits")),
            e.taxa.map(khz),
            e.corte_hz
                .map(|c| trf!("corte em {a0_f} kHz", a0_f = format!("{:.1}", f64::from(c) / 1000.0))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Bits que o arquivo diz ter e não usa.
    fn nota_do_laudo(r: &Registro) -> Option<String> {
        let e = r.espectro.as_ref()?;
        let (b, u) = (e.bits?, e.bits_usados?);
        (b > 16 && u > 0 && u <= 16).then(|| trf!("Diz ter {b} bits, mas só usa {u}", b = b, u = u))
    }

    fn verificador_espectro(&mut self, corte: Option<u32>, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let imagem = self.verificador_imagem();
        let k = self.v("verif_img", 1.0).clamp(0.0, 1.0);
        let dados = self.verificador.desenho.as_ref().map(|d| d.dados.clone());
        let caixa = div()
            .h(px(ALTO))
            .w_full()
            .rounded(px(t().raio.medium))
            .overflow_hidden()
            .bg(hsla(v.p.surface));
        match (dados, imagem) {
            (Some(Ok(e)), Some(i)) => Self::espectro_com_eixos(&e, i, corte, k, v),
            (Some(Err(e)), _) => {
                let motivo = trf!("Não deu para desenhar o espectro: {e}", e = i18n::traduzir(&e));
                div().child(
                    caixa
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(10.0))
                        .px(px(16.0))
                        .child(ico("circle-alert", 18.0, crate::acesso_ui::tom(t().tom_erro)))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .min_w_0()
                                .text_color(v.fraco())
                                .child(motivo),
                        ),
                )
            }
            _ => {
                // o brilho corre pela área enquanto o arquivo é lido
                let pulso = if self.aparencia.reduzido {
                    0.5
                } else {
                    self.agendar_tique(TIQUE, ds.cx);
                    pulso_lento()
                };
                div().child(
                    caixa
                        .bg(v.ac_a(0.04 + 0.06 * pulso))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(10.0))
                        .child(ico("audio-waveform", 18.0, v.ac_a(0.4 + 0.6 * pulso)))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .text_color(v.fraco())
                                .child(tr!("Desenhando o espectro…")),
                        ),
                )
            }
        }
    }

    fn espectro_com_eixos(e: &Espectrograma, i: Arc<gpui_kit::RenderImage>, corte: Option<u32>, k: f32, v: &V) -> Div {
        let nyquist = e.taxa as f32 / 2.0;
        let y = |hz: f32| ALTO * (1.0 - hz / nyquist);
        let mut eixo = div().relative().w(px(EIXO)).h(px(ALTO)).flex_none();
        let mut quadro = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(ALTO))
            .rounded(px(t().raio.medium))
            .overflow_hidden()
            .child(img(i).size_full().object_fit(ObjectFit::Fill).opacity(k));
        for hz in marcas_khz(nyquist) {
            eixo = eixo.child(
                tipo(div(), t().tipo.micro)
                    .absolute()
                    .right(px(8.0))
                    .top(px((y(hz) - 7.0).clamp(0.0, ALTO - 14.0)))
                    .text_color(v.tenue())
                    .child(format!("{} kHz", hz / 1000.0)),
            );
            if hz > 0.0 {
                quadro = quadro.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(y(hz)))
                        .h(px(1.0))
                        .bg(hsla(com_alfa(v.p.text, 0.08))),
                );
            }
        }
        if let Some(c) = corte.map(|c| c as f32).filter(|c| *c < nyquist) {
            let tom = hsla(t().tom_erro);
            quadro = quadro
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(y(c)))
                        .h(px(2.0))
                        .w(relative(k))
                        .bg(tom),
                )
                .child(
                    tipo(div(), t().tipo.micro)
                        .absolute()
                        .right(px(8.0))
                        .top(px((y(c) - 22.0).max(4.0)))
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(tom)
                        .text_color(hsla(cor::sobre(t().tom_erro)))
                        .font_weight(peso(600.0))
                        .opacity(k)
                        .child(trf!("corte em {a0_f} kHz", a0_f = format!("{:.1}", c / 1000.0))),
                );
        }
        let tempos = (0..5).map(|n| {
            tipo(div(), t().tipo.micro)
                .text_color(v.tenue())
                .child(tempo(e.duracao * f64::from(n) / 4.0))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().flex().child(eixo).child(quadro))
            .child(div().pl(px(EIXO)).flex().justify_between().children(tempos))
    }

    // ------------------------------------------------------------------ a lista

    fn verificador_lista(&mut self, altura: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let soltos = self.verificador.modo == Modo::Arquivos;
        let (feitos, total) = (self.verificador.feitos(), self.verificador.itens.len());
        let andando = soltos && feitos < total;
        let mut lista = div()
            .w_full()
            .p(px(6.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)));
        let visiveis = self.verificador.visiveis();
        if visiveis.is_empty() {
            let nada = match self.verificador.filtro() {
                Filtro::Problema if andando => tr!("Nenhum problema até agora"),
                Filtro::Todos | Filtro::Problema => tr!("Nenhum arquivo com problema"),
                Filtro::Falsos => tr!("Nenhum FLAC falso"),
                Filtro::Suspeitos => tr!("Nenhum suspeito"),
                Filtro::Bons => tr!("Nenhum arquivo marcado como bom"),
            };
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .p(px(18.0))
                    .text_color(v.fraco())
                    .child(nada),
            );
        } else {
            let alto = (visiveis.len() as f32 * LINHA).min((altura - FORA).max(LISTA_MIN));
            let vv = *v;
            let linhas = uniform_list(
                "verif_lista",
                visiveis.len(),
                ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.filter_map(|n| {
                        let i = visiveis[n];
                        let item = me.verificador.lista().get(i)?.clone();
                        Some(me.verificador_linha(i, &item, &mut Desenho { v: &vv, cx }))
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("verificador"))
            .size_full();
            lista = lista.child(div().h(px(alto)).child(linhas));
        }
        let filtros = self.verificador_filtros(ds);
        let massa = self.verificador_massa(ds);
        let parar = (andando && total > 1).then(|| {
            let (icone, rotulo, acao) = if self.verificador.parado {
                ("play", tr!("Continuar"), AcaoVerificador::Continuar)
            } else {
                ("pause", tr!("Parar"), AcaoVerificador::Parar)
            };
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(tipo(div(), t().tipo.callout).flex_1().text_color(v.fraco()).child(trf!(
                    "{a0} de {a1} conferidos",
                    a0 = feitos,
                    a1 = total
                )))
                .child(self.botao("verif_parar", Some(icone), rotulo, false, ds, a(acao)))
        });
        let barra = (andando && total > 1).then(|| {
            div().h(px(4.0)).w_full().rounded_full().bg(v.ac_a(0.14)).child(
                div()
                    .h_full()
                    .w(relative(feitos as f32 / total as f32))
                    .rounded_full()
                    .bg(v.ac()),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .children(parar)
            .children(barra)
            .child(filtros)
            .child(massa)
            .child(lista)
    }

    /// Um botão redondo por filtro, com a conta; os que não têm nada não aparecem.
    fn verificador_filtros(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let atual = self.verificador.filtro();
        let mut linha = div().flex().flex_wrap().items_center().gap(px(8.0));
        let todos = [
            (Filtro::Todos, "verif_f_todos", tr!("Todos")),
            (Filtro::Problema, "verif_f_prob", tr!("Com problema")),
            (Filtro::Falsos, "verif_f_falsos", tr!("FLAC falso")),
            (Filtro::Suspeitos, "verif_f_susp", tr!("Suspeitos")),
            (Filtro::Bons, "verif_f_bons", tr!("Marcados como bons")),
        ];
        for (f, id, rotulo) in todos {
            let n = self.verificador.quantos(f);
            // na coleção a lista só tem quem não passou: "Todos" enganaria
            let cabe = if f == Filtro::Todos {
                self.verificador.modo == Modo::Arquivos
            } else {
                n > 0
            };
            if !cabe && f != atual {
                continue;
            }
            let marcada = f == atual;
            let chave = format!("h_{id}");
            let h = self.v(&chave, 0.0);
            linha = linha.child(
                tipo(div(), t().tipo.caption)
                    .id(id)
                    .com_papel(Role::RadioButton, rotulo)
                    .focavel()
                    .when(marcada, |d| d.aria_toggled(Toggled::True))
                    .flex_none()
                    .h(px(30.0))
                    .px(px(12.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .bg(v.ac_a(if marcada { 0.16 } else { 0.05 + 0.06 * h }))
                    .text_color(if marcada { v.ac() } else { v.fraco() })
                    .cursor_pointer()
                    .child(format!("{rotulo} · {}", i18n::milhar(n as u64)))
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        ds.cx
                            .ouvir(move |me, _, w, cx| me.executar(&a(AcaoVerificador::Filtrar(f)), w, cx)),
                    ),
            );
        }
        linha
    }

    /// Em massa: o destaque é só para FLAC falso; suspeito não é certeza, e o destaque dele é olhar o espectro.
    fn verificador_massa(&mut self, ds: &mut Desenho) -> Div {
        let mut linha = div().flex().flex_wrap().items_center().gap(px(8.0));
        let falsos = self.verificador.falsos_a_pedir();
        let marcados = self.verificador.marcados_a_pedir();
        let suspeitos = self.verificador.quantos(Filtro::Suspeitos);
        if !marcados.is_empty() {
            let n = marcados.len();
            linha = linha
                .child(self.botao(
                    "verif_pedir_marcados",
                    Some("sparkles"),
                    trf!("Pedir versão melhor dos marcados ({n})", n = n),
                    true,
                    ds,
                    a(AcaoVerificador::Melhorar(marcados.clone())),
                ))
                .child(self.botao(
                    "verif_bom_marcados",
                    Some("check"),
                    tr!("Estão bons, não avisar de novo"),
                    false,
                    ds,
                    a(AcaoVerificador::Bom(marcados, true)),
                ));
        } else {
            if !falsos.is_empty() {
                linha = linha.child(self.botao(
                    "verif_pedir_falsos",
                    Some("sparkles"),
                    trf!("Pedir versão melhor dos FLAC falsos ({n})", n = falsos.len()),
                    true,
                    ds,
                    a(AcaoVerificador::Melhorar(falsos.clone())),
                ));
            }
            if suspeitos > 0 {
                linha = linha.child(self.botao(
                    "verif_ver_suspeitos",
                    Some("audio-waveform"),
                    tr!("Ver o espectro dos suspeitos"),
                    falsos.is_empty(),
                    ds,
                    a(AcaoVerificador::VerSuspeitos),
                ));
            }
        }
        let visiveis = self.verificador.visiveis();
        if !visiveis.is_empty() {
            let todos = visiveis.iter().all(|i| {
                self.verificador
                    .marcados
                    .contains(&self.verificador.lista()[*i].caminho)
            });
            let rotulo = if todos {
                tr!("Desmarcar todos")
            } else {
                tr!("Marcar todos")
            };
            linha = linha
                .child(self.botao(
                    "verif_marcar_todos",
                    Some("list-checks"),
                    rotulo,
                    false,
                    ds,
                    a(AcaoVerificador::MarcarTodos),
                ))
                .child(self.botao(
                    "verif_copiar",
                    Some("copy"),
                    tr!("Copiar a lista"),
                    false,
                    ds,
                    a(AcaoVerificador::Copiar),
                ));
        }
        linha
    }

    fn verificador_linha(&mut self, i: usize, item: &Item, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let sel = self.verificador.aberto() == Some(i);
        let soltos = self.verificador.modo == Modo::Arquivos;
        let marcado = self.verificador.marcados.contains(&item.caminho);
        let hk = format!("h_verif{i}");
        let h = self.v(&hk, 0.0);
        let sem_perda = core_pipeline::espectro::sem_perdas(&item.caminho);
        let (simbolo, texto) = match &item.resultado {
            None if self.verificador.conferindo.as_ref() == Some(&item.caminho) => {
                (Self::girando(16.0, v).into_any_element(), tr!("Conferindo…").to_owned())
            }
            None => (
                ico("clock", 16.0, v.tenue()).into_any_element(),
                tr!("Na fila").to_owned(),
            ),
            Some(r) if r.danificado() => (
                ico("shield-x", 16.0, crate::acesso_ui::tom(t().tom_erro)).into_any_element(),
                tr!("Arquivo danificado").to_owned(),
            ),
            Some(_) if !sem_perda => (
                ico("music", 16.0, v.fraco()).into_any_element(),
                tr!("Com perdas").to_owned(),
            ),
            Some(r) => {
                let l = Laudinho::do_registro(r);
                let (icone, rotulo, ..) = l.selo();
                let rotulo = if self.verificador.pedidos.contains(&item.caminho) {
                    format!("{rotulo} · {}", tr!("pedido"))
                } else if r.bom {
                    format!("{rotulo} · {}", tr!("está bom para você"))
                } else {
                    rotulo
                };
                (ico(icone, 16.0, hsla(tom_do(&l, v))).into_any_element(), rotulo)
            }
        };
        let pasta = item
            .caminho
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // da lista dos soltos se tira; da coleção, o caminho é "Está bom" ou pedir outra versão
        let tirar = soltos.then(|| {
            self.mini_botao(
                ("verif_tirar", i),
                "x",
                tr!("Tirar da lista"),
                false,
                ds,
                a(AcaoVerificador::Tirar(i)),
            )
            // registro-direto: só não deixa o clique passar para o que está embaixo
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        });
        let caixa = self
            .mini_botao(
                ("verif_marca", i),
                if marcado { "circle-check" } else { "circle" },
                if marcado { tr!("Desmarcar") } else { tr!("Marcar") },
                marcado,
                ds,
                a(AcaoVerificador::Marcar(item.caminho.clone())),
            )
            // registro-direto: só não deixa o clique passar para o que está embaixo
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        div()
            .id(("verif_linha", i))
            .w_full()
            .h(px(LINHA))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .bg(if sel {
                v.ac_a(0.12)
            } else {
                hsla(com_alfa(v.p.text, 0.045 * h))
            })
            .botao_a11y(item.nome())
            .child(caixa)
            .child(simbolo)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(tipo(div(), t().tipo.callout).min_w_0().truncate().child(item.nome()))
                    // "01 Intro" há em muitos discos: a pasta diz de qual
                    .child(
                        tipo(div(), t().tipo.caption)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(v.tenue())
                            .child(pasta),
                    ),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .flex_none()
                    .text_color(v.tenue())
                    .child(texto),
            )
            .children(tirar)
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .ouvir(move |me, _, w, cx| me.executar(&a(AcaoVerificador::Ver(i)), w, cx)),
            )
    }
}

#[cfg(test)]
mod testes {
    use super::marcas_khz;

    #[test]
    fn o_eixo_tem_poucas_marcas_em_qualquer_amostragem() {
        assert_eq!(marcas_khz(22_050.0), [0.0, 5_000.0, 10_000.0, 15_000.0, 20_000.0]);
        for n in [24_000.0, 48_000.0, 96_000.0, 192_000.0] {
            assert!((4..=10).contains(&marcas_khz(n).len()), "{n}");
        }
    }
}
