//! Boas-vindas (R2.7c; Dopamine: tela `welcome`). Abrem na primeira vez, sem pastas na coleção:
//! cinco passos — quem somos, onde está a música, tema e destaque, relatórios, o convite do tutorial — e somem para sempre ao concluir ou
//! pular (Esc). Tudo o que se escolhe aqui também está em Configurações.

use std::time::Duration;

use super::*;
use crate::config_ui::AcaoConfig;

const PASSOS: usize = 5;
/// Segundos (desde que o app abriu) em que a aura das boas-vindas se mexe.
const RESPIRA_S: f32 = 12.0;

/// O fim do caminho, que é o que a pessoa reconhece: um comprido perde o começo, não o nome da pasta.
fn fim_do_caminho(p: &std::path::Path) -> String {
    const CABE: usize = 58;
    let s = p.to_string_lossy();
    let n = s.chars().count();
    if n <= CABE {
        return s.into_owned();
    }
    let fim: String = s.chars().skip(n - CABE).collect();
    // corta numa barra, se sobrar o bastante
    match fim.find(['\\', '/']) {
        Some(i) if i + 1 < fim.len() => format!("…{}", &fim[i..]),
        _ => format!("…{fim}"),
    }
}

impl Casca {
    /// Vai a um passo, ou fecha (`None`) e grava que já foram vistas.
    pub fn passo_boas_vindas(&mut self, passo: Option<usize>) {
        match passo {
            Some(n) => {
                let antes = self.boas_vindas.unwrap_or(0);
                self.direcao = if n >= antes { 1.0 } else { -1.0 };
                self.boas_vindas = Some(n.min(PASSOS - 1));
                self.mola("bv_entra", || crate::mola::Mola::de("smooth", 0.0))
                    .saltar_para(0.0);
                self.alvo("bv_entra", "smooth", 1.0);
            }
            None => {
                let _ = self.motor.mudar_config(|c| c.interface.boas_vindas = true);
                self.guia_convidado();
                self.boas_vindas_fechando = true;
                self.alvo("bv", "smooth", 0.0);
                self.tocar_som(crate::sons::Som::Chegou);
            }
        }
    }

    pub(super) fn tecla_boas_vindas(&mut self, tecla: &str, window: &mut Window, cx: &mut Context<Self>) {
        let passo = self.boas_vindas.unwrap_or(0);
        match tecla {
            "escape" => self.passo_boas_vindas(None),
            "enter" | "right" if passo + 1 < PASSOS => self.passo_boas_vindas(Some(passo + 1)),
            "enter" => self.executar(&Acao::Guia(crate::guia_ui::AcaoGuia::Abrir), window, cx),
            "left" if passo > 0 => self.passo_boas_vindas(Some(passo - 1)),
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn boas_vindas_vista(&mut self, v: &V, largura: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let passo = self.boas_vindas?;
        if !self.boas_vindas_fechando {
            self.alvo("bv", "smooth", 1.0);
        }
        let k = self.v("bv", 0.0).clamp(0.0, 1.0);
        if self.boas_vindas_fechando && k <= 0.01 {
            self.boas_vindas = None;
            self.boas_vindas_fechando = false;
            return None;
        }
        // a aura do fundo respira devagar nos primeiros segundos e depois para onde está: parada, a tela não
        // redesenha (questionário R9, item 5: antes eram 30 quadros/s, 5–9% de CPU, enquanto ficava aberta)
        let t_ = segundos_desde_inicio().min(RESPIRA_S);
        if !self.reduzido && t_ < RESPIRA_S {
            self.agendar_tique(Duration::from_millis(33), cx);
        }
        let ent = self.v("bv_entra", 1.0).clamp(0.0, 1.0);
        let dir = self.direcao;
        let conteudo = match passo {
            0 => self.bv_ola(v, cx),
            1 => self.bv_pastas(v, cx),
            2 => self.bv_visual(v, cx),
            3 => self.bv_relatorio(v, cx),
            _ => self.bv_guia(v, cx),
        };
        // pontos dos passos: o atual se alonga
        let mut pontos = div().flex().items_center().gap(px(6.0));
        for i in 0..PASSOS {
            let kp = format!("bv_ponto{i}");
            self.alvo(&kp, "snappy", if i == passo { 1.0 } else { 0.0 });
            let a = self.v(&kp, 0.0).clamp(0.0, 1.0);
            pontos = pontos.child(
                div()
                    .h(px(6.0))
                    .w(px(6.0 + 16.0 * a))
                    .rounded_full()
                    .bg(hsla(cor::misturar(com_alfa(v.p.text, 0.22), v.acento, a))),
            );
        }
        let (ax, ay) = if self.reduzido {
            (0.0, 0.0)
        } else {
            ((t_ * 0.21).sin() * 60.0, (t_ * 0.17).cos() * 40.0)
        };
        // brilho difuso: só a sombra borrada de um núcleo pequeno, sem borda dura
        let aura = |lado: f32, x: f32, y: f32, cor_: Cor, alfa: f32| {
            let nucleo = lado * 0.3;
            div()
                .absolute()
                .left(px(x - nucleo / 2.0))
                .top(px(y - nucleo / 2.0))
                .size(px(nucleo))
                .rounded_full()
                .shadow(vec![
                    BoxShadow::new(px(0.0), px(0.0), hsla(com_alfa(cor_, alfa)))
                        .blur_radius(px(lado * 0.5))
                        .spread_radius(px(lado * 0.12)),
                ])
        };
        let w = 600.0f32.min(largura - 64.0);
        let cartao = div()
            .id("bv_cartao")
            .w(px(w))
            .p(px(36.0))
            .mt(px(16.0 * (1.0 - k)))
            .opacity(k)
            .rounded(px(t().raio.large))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, self.escuro()))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(pontos)
            .child(div().ml(px(24.0 * (1.0 - ent) * dir)).opacity(ent).child(conteudo));
        Some(
            div()
                .id("bv_fundo")
                .absolute()
                // a barra de título fica de fora: dá para mover, minimizar e fechar a janela
                .top(gpui_kit::component::TITLE_BAR_HEIGHT)
                .left_0()
                .right_0()
                .bottom_0()
                .overflow_hidden()
                .bg(hsla(com_alfa(v.p.bg, k)))
                .child(aura(620.0, largura * 0.28 + ax, 240.0 + ay, v.acento, 0.5 * k))
                .child(aura(
                    520.0,
                    largura * 0.74 - ax,
                    560.0 - ay,
                    cor::misturar(v.acento, v.p.text, 0.3),
                    0.3 * k,
                ))
                .child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(18.0))
                        .child(cartao)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .opacity(0.8 * k)
                                .child(Self::kbd(tr!("Enter"), v))
                                .child(
                                    tipo(div(), t().tipo.caption)
                                        .text_color(v.tenue())
                                        .mr(px(10.0))
                                        .child(tr!("Continuar")),
                                )
                                .child(Self::kbd(tr!("Esc"), v))
                                .child(
                                    tipo(div(), t().tipo.caption)
                                        .text_color(v.tenue())
                                        .child(tr!("pula as boas-vindas")),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn bv_cabeca(icone_n: &'static str, titulo: &str, texto: &str, v: &V) -> Div {
        let pulso = pulso_lento();
        // "marca": o Monograma âmbar (retorno R9, item 25), com a cor fixa da marca, não a do tema
        let marca = icone_n == "marca";
        let ambar: crate::cor::Cor = [0xF2 as f32 / 255.0, 0xA3 as f32 / 255.0, 0x3A as f32 / 255.0, 1.0];
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .size(px(64.0))
                    .rounded(px(t().raio.large))
                    .bg(if marca {
                        hsla(ambar)
                    } else {
                        hsla(com_alfa(v.acento, 0.14))
                    })
                    .border_1()
                    .border_color(hsla(com_alfa(if marca { ambar } else { v.acento }, 0.25 + 0.2 * pulso)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(
                        icone_n,
                        if marca { 44.0 } else { 28.0 },
                        if marca { hsla([0.09, 0.08, 0.1, 1.0]) } else { v.ac() },
                    )),
            )
            .child(tipo(div(), t().tipo.title1).child(titulo.to_owned()))
            .child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(texto.to_owned()))
    }

    fn bv_rodape(
        &mut self,
        voltar: Option<usize>,
        principal: (&'static str, Acao),
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let (rotulo, acao) = principal;
        let mut d = div().flex().items_center().gap(px(10.0)).mt(px(6.0));
        match voltar {
            Some(p) => {
                d = d.child(self.botao(
                    "bv_voltar",
                    Some("arrow-left"),
                    tr!("Voltar"),
                    false,
                    v,
                    cx,
                    Acao::BoasVindas(Some(p)),
                ))
            }
            None => d = d.child(self.botao("bv_pular", None, tr!("Pular"), false, v, cx, Acao::BoasVindas(None))),
        }
        d.child(div().flex_1())
            .child(self.botao("bv_seguir", Some("arrow-right"), rotulo, true, v, cx, acao))
    }

    fn bv_ola(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let pe = self.bv_rodape(None, (tr!("Começar"), Acao::BoasVindas(Some(1))), v, cx);
        // R7.12: o idioma logo na primeira tela (o do sistema já vem escolhido)
        // R8.10: com 25 idiomas, o mesmo menu das configurações (segmentos não cabem)
        let atual = self.motor.config().interface.idioma;
        let idiomas = div().w(px(320.0)).child(self.seletor(
            "bv_idioma_sel",
            crate::config_ui::nome_idioma(&atual),
            Acao::Config(crate::config_ui::AcaoConfig::MenuIdioma),
            v,
            cx,
        ));
        div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(Self::bv_cabeca(
                "marca",
                tr!("Boas-vindas ao Audiophile"),
                tr!(
                    "Um player para a sua coleção: o som sai como está no arquivo, as capas dão a cor e nada \
                 disputa atenção com a música. São poucos passos, e dá para pular."
                ),
                v,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(tr!("IDIOMA")))
                    .child(idiomas),
            )
            .child(pe)
    }

    fn bv_pastas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        // uma pasta só (1.1.1): a da coleção; quem já tinha pastas separadas continua vendo as dele
        let cfg = self.motor.config();
        let pastas = if cfg.biblioteca.colecao.as_os_str().is_empty() {
            cfg.biblioteca.pastas
        } else {
            vec![cfg.biblioteca.colecao]
        };
        let mut lista = div().flex().flex_col().gap(px(8.0));
        if pastas.is_empty() {
            let h = self.v("h_bv_vazia", 0.0);
            lista = lista.child(
                div()
                    .id("bv_vazia")
                    .h(px(84.0))
                    .rounded(px(t().raio.medium))
                    .border_2()
                    .border_dashed()
                    .border_color(hsla(cor::misturar(com_alfa(v.p.outline, 1.0), v.acento, 0.5 * h)))
                    .bg(hsla(com_alfa(v.acento, 0.05 * h)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .child(ico("folder-plus", 20.0, v.ac()))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .child(tr!("Nenhuma pasta ainda. Clique para escolher")),
                    )
                    .on_hover(cx.listener(|me, e: &bool, _, cx| {
                        me.alvo("h_bv_vazia", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        cx.listener(|me, _, w, cx| me.executar(&Acao::Config(AcaoConfig::EscolherColecao), w, cx)),
                    ),
            );
        } else {
            for (i, p) in pastas.iter().enumerate() {
                let entra = self.v(&format!("bv_pasta{i}"), 0.0);
                self.alvo(&format!("bv_pasta{i}"), "smooth", 1.0);
                lista = lista.child(
                    div()
                        .h(px(44.0))
                        .px(px(14.0))
                        .rounded(px(t().raio.medium))
                        .bg(hsla(v.p.surface_raised))
                        .border_1()
                        .border_color(v.borda())
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .opacity(entra.clamp(0.0, 1.0))
                        .ml(px(8.0 * (1.0 - entra.clamp(0.0, 1.0))))
                        .child(ico("folder", 16.0, v.ac()))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(fim_do_caminho(p)),
                        )
                        .child(ico("check", 15.0, hsla(t().tom_ok))),
                );
            }
            lista = lista.child(div().child(self.botao(
                "bv_mais",
                Some("folder-open"),
                tr!("Trocar a pasta"),
                false,
                v,
                cx,
                Acao::Config(AcaoConfig::EscolherColecao),
            )));
        }
        let seguir = if pastas.is_empty() {
            tr!("Pular por agora")
        } else {
            tr!("Continuar")
        };
        let pe = self.bv_rodape(Some(0), (seguir, Acao::BoasVindas(Some(2))), v, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(Self::bv_cabeca(
                "folder-open",
                tr!("Onde está a sua música?"),
                tr!(
                    "Escolha uma pasta só, mesmo vazia. O Audiophile lê a música dela, guarda nela o que você baixar, \
                 já organizado, e a compartilha no Soulseek. Dá para trocar depois em Configurações → Coleção."
                ),
                v,
            ))
            .child(lista)
            .child(pe)
    }

    fn bv_relatorio(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let liga = self.linha_dados("bv_dados", v, cx);
        let pe = self.bv_rodape(Some(2), (tr!("Continuar"), Acao::BoasVindas(Some(4))), v, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(Self::bv_cabeca(
                "megaphone",
                tr!("Um pedido"),
                tr!(
                    "Se o app cair, ele pode me mandar um relatório com os passos até o erro, sem seu nome, suas \
                     senhas, seus arquivos nem o que você digitou. Vem desligado. Se você puder ligar, me ajuda \
                     muito: a maior parte dos problemas nunca chega até mim, porque ninguém tem tempo de escrever."
                ),
                v,
            ))
            .child(
                div()
                    .p(px(4.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(v.p.surface_raised))
                    .child(liga),
            )
            .child(pe)
    }

    fn bv_visual(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let i_tema = ModoTema::TODOS.iter().position(|m| *m == self.modo_tema).unwrap_or(0);
        let opcoes: Vec<(&'static str, &'static str)> = ModoTema::TODOS
            .iter()
            .map(|m| {
                (
                    match m {
                        ModoTema::Claro => "sun",
                        ModoTema::Sistema => "monitor",
                        ModoTema::Preto => "contrast",
                        _ => "moon",
                    },
                    m.nome(),
                )
            })
            .collect();
        let acoes = ModoTema::TODOS.iter().map(|m| Acao::Tema(*m)).collect();
        let temas = self.segmentos("bv_tema", &opcoes, i_tema, 120.0, acoes, v, cx);
        let (bolinhas, nome) = self.bolinhas_destaque(v, cx);
        let rotulo = |s: String| tipo(div(), t().tipo.caption).text_color(v.tenue()).child(s);
        let pe = self.bv_rodape(Some(1), (tr!("Continuar"), Acao::BoasVindas(Some(3))), v, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(Self::bv_cabeca(
                "palette",
                tr!("Do seu jeito"),
                tr!(
                    "Tema e cor de destaque. Com uma música tocando, a cor vem da capa; esta vale quando a \
                 capa não tem cor. Tudo fica em Configurações → Aparência."
                ),
                v,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(rotulo(tr!("TEMA").into()))
                    .child(temas),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(rotulo(trf!("DESTAQUE · {a0}", a0 = nome.to_uppercase())))
                    .child(bolinhas),
            )
            .child(pe)
    }
}

#[cfg(test)]
mod testes {
    use super::fim_do_caminho;

    #[test]
    fn caminho_comprido_mostra_o_fim() {
        let f = |s: &str| fim_do_caminho(std::path::Path::new(s));
        assert_eq!(f("D:\\Música"), "D:\\Música");
        let c = format!("C:\\Users\\Ana\\{}\\Coleção ♫", "pasta\\".repeat(12));
        let r = f(&c);
        assert!(r.starts_with("…\\") && r.ends_with("\\Coleção ♫"), "{r}");
        // um nome só, sem barra no pedaço que cabe
        assert!(f(&"é".repeat(90)).starts_with('…'));
    }
}
