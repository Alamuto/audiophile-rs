//! As telas da coleção (R2.3): álbuns, artistas, gêneros, faixas e pastas, com os detalhes de álbum,
//! artista e gênero por cima. Listas longas são virtuais (`uniform_list`): só o que aparece é
//! desenhado, e as capas das grades vêm de miniaturas de 256 px num cache com limite.

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::rc::Rc;
use std::time::Instant;

use core_library::colecao::{ColunaFaixa, OrdemAlbum, TipoArtista, nome_da_pasta};
use gpui_kit::{ClickEvent, ScrollStrategy, uniform_list};

use crate::app::Detalhe;
use crate::render::*;

pub(crate) const VAO: f32 = 22.0;
/// Colunas que a lista de faixas sabe mostrar: (chave na config, coluna, rótulo, largura fixa ou
/// flexível, alinhada à direita). O título está sempre lá.
pub const COLUNAS: [(&str, ColunaFaixa, &str, Option<f32>, bool); 8] = [
    ("artista", ColunaFaixa::Artista, tr_chave!("Artista"), None, false),
    ("album", ColunaFaixa::Album, tr_chave!("Álbum"), None, false),
    ("ano", ColunaFaixa::Ano, tr_chave!("Ano"), Some(44.0), false),
    (
        "qualidade",
        ColunaFaixa::Qualidade,
        tr_chave!("Qualidade"),
        Some(104.0),
        false,
    ),
    ("nota", ColunaFaixa::Nota, tr_chave!("Estrelas"), Some(98.0), false),
    ("tocadas", ColunaFaixa::Tocadas, tr_chave!("Tocadas"), Some(62.0), true),
    (
        "adicionada",
        ColunaFaixa::Adicionada,
        tr_chave!("Adicionada"),
        Some(84.0),
        false,
    ),
    ("duracao", ColunaFaixa::Duracao, tr_chave!("Duração"), Some(64.0), true),
];
const LINHA_COMPACTA: f32 = 32.0;
/// Sem lugar para todas, saem nesta ordem; por último o artista desce para baixo do título.
const COLUNAS_SAEM: [&str; 8] = [
    "qualidade",
    "nota",
    "adicionada",
    "tocadas",
    "ano",
    "album",
    "artista",
    "duracao",
];
/// O mínimo que uma coluna de texto precisa para dizer alguma coisa.
const COLUNA_MIN: f32 = 130.0;

/// Das colunas escolhidas, as que cabem em `largura` (na ordem da tabela). Com espaço, todas.
fn colunas_que_cabem(escolhidas: &[String], largura: f32, compacta: bool) -> Vec<(&'static str, ColunaFaixa)> {
    let mut v: Vec<_> = COLUNAS.iter().filter(|c| escolhidas.iter().any(|k| k == c.0)).collect();
    let precisa = |v: &[&(&'static str, ColunaFaixa, &str, Option<f32>, bool)]| {
        // as margens da linha, o número, a capa, o título e um vão antes de cada coluna
        let fixo = 24.0 + 28.0 + if compacta { 0.0 } else { 36.0 + 14.0 } + 14.0 + COLUNA_MIN;
        fixo + v.iter().map(|c| c.3.unwrap_or(COLUNA_MIN) + 14.0).sum::<f32>()
    };
    for sai in COLUNAS_SAEM {
        if precisa(&v) <= largura {
            break;
        }
        v.retain(|c| c.0 != sai);
    }
    v.into_iter().map(|c| (c.0, c.1)).collect()
}

/// Data curta (dd/mm/aaaa) de um instante em segundos desde 1970, no fuso UTC.
pub fn data_curta(segundos: i64) -> String {
    if segundos <= 0 {
        return "–".into();
    }
    // Howard Hinnant, "civil_from_days"
    let z = segundos.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{d:02}/{m:02}/{y}")
}
/// Altura do texto embaixo da capa (título + artista).
const TEXTO_CARTAO: f32 = 54.0;
const LINHA_FAIXA: f32 = 44.0;
const LINHA_ARTISTA: f32 = 64.0;
const ALTURA_GENERO: f32 = 104.0;

fn pulso() -> f32 {
    use std::sync::OnceLock;
    static T0: OnceLock<Instant> = OnceLock::new();
    let t = T0.get_or_init(Instant::now).elapsed().as_secs_f32();
    0.5 + 0.5 * (t * 3.2).sin()
}

/// Cor estável de um nome (avatar de artista, ladrilho de gênero): matiz do hash, em OKLCH.
pub(crate) fn cor_do_nome(nome: &str, l: f32, c: f32) -> Cor {
    cor_do_nome_girada(nome, l, c, 0.0)
}

/// Igual a [`cor_do_nome`], com a matiz girada `graus`: os degradês ficam numa família só.
pub(crate) fn cor_do_nome_girada(nome: &str, l: f32, c: f32, graus: f32) -> Cor {
    let mut h: u32 = 2_166_136_261;
    for b in nome.to_lowercase().bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
    }
    let ang = ((h % 360) as f32 + graus) * std::f32::consts::PI / 180.0;
    cor::de_oklab([l, c * ang.cos(), c * ang.sin()], 1.0)
}

/// Rótulo do topo da página do artista, do tipo e do país no MusicBrainz ("GRUPO · REINO UNIDO").
pub(crate) fn tipo_de_artista_mb(tipo_mb: &str, pais: &str) -> String {
    let t = match tipo_mb {
        "Person" => tr!("ARTISTA"),
        "Group" => tr!("GRUPO"),
        "Orchestra" => tr!("ORQUESTRA"),
        "Choir" => tr!("CORO"),
        "Character" => tr!("PERSONAGEM"),
        _ => tr!("ARTISTA"),
    };
    let p = match pais {
        "BR" => tr!("BRASIL"),
        "PT" => tr!("PORTUGAL"),
        "US" => tr!("ESTADOS UNIDOS"),
        "GB" => tr!("REINO UNIDO"),
        "IE" => tr!("IRLANDA"),
        "CA" => tr!("CANADÁ"),
        "AU" => tr!("AUSTRÁLIA"),
        "NZ" => tr!("NOVA ZELÂNDIA"),
        "FR" => tr!("FRANÇA"),
        "DE" => tr!("ALEMANHA"),
        "IT" => tr!("ITÁLIA"),
        "ES" => tr!("ESPANHA"),
        "NL" => tr!("PAÍSES BAIXOS"),
        "BE" => tr!("BÉLGICA"),
        "SE" => tr!("SUÉCIA"),
        "NO" => tr!("NORUEGA"),
        "DK" => tr!("DINAMARCA"),
        "FI" => tr!("FINLÂNDIA"),
        "IS" => tr!("ISLÂNDIA"),
        "JP" => tr!("JAPÃO"),
        "KR" => tr!("COREIA DO SUL"),
        "CU" => tr!("CUBA"),
        "AR" => tr!("ARGENTINA"),
        "MX" => tr!("MÉXICO"),
        "CL" => tr!("CHILE"),
        "CO" => tr!("COLÔMBIA"),
        "JM" => tr!("JAMAICA"),
        "AT" => tr!("ÁUSTRIA"),
        "CH" => tr!("SUÍÇA"),
        "PL" => tr!("POLÔNIA"),
        "RU" => tr!("RÚSSIA"),
        "ZA" => tr!("ÁFRICA DO SUL"),
        "NG" => tr!("NIGÉRIA"),
        "IN" => tr!("ÍNDIA"),
        _ => "",
    };
    if p.is_empty() {
        t.to_owned()
    } else {
        format!("{t} · {p}")
    }
}

fn iniciais(nome: &str) -> String {
    let v: Vec<char> = nome
        .split_whitespace()
        .filter_map(|p| p.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect();
    if v.is_empty() {
        "?".into()
    } else {
        v.into_iter().flat_map(char::to_uppercase).collect()
    }
}

pub(crate) fn duracao_longa(ms: u64) -> String {
    let min = ms / 60_000;
    if min >= 60 {
        trf!("{a0} h {a1} min", a0 = min / 60, a1 = min % 60)
    } else {
        format!("{min} min")
    }
}

pub(crate) fn plural(n: usize, um: &str, varios: &str) -> String {
    format!("{} {}", formatar_num(n as u64), if n == 1 { um } else { varios })
}

impl Casca {
    /// Entrada das telas da coleção.
    pub(crate) fn tela_colecao(&mut self, tl: Tela, p: f32, ds: &mut Desenho, largura: f32, altura: f32) -> Div {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return self.esqueleto(tl, p, v, largura);
        };
        if c.faixas.is_empty() {
            return self.colecao_vazia(tl, p, ds);
        }
        let largura_util = largura - 74.0;
        if let Some(d) = self.detalhe {
            let pd = self.v("detalhe", 1.0).clamp(0.0, 1.0);
            let corpo = match d {
                Detalhe::Album(a) => self.detalhe_album(a, ds, largura_util),
                Detalhe::Artista(tp, a) => self.detalhe_artista(tp, a, ds, largura_util),
                Detalhe::Genero(g) => self.detalhe_genero(g, ds, largura_util),
                Detalhe::Faixa(f) => self.detalhe_faixa(f, ds, largura_util),
            };
            return div()
                .size_full()
                .relative()
                .left(px(20.0 * (1.0 - pd)))
                .opacity(suave(0.0, 0.8, pd))
                .child(corpo);
        }
        let _ = altura;
        match tl {
            Tela::Albuns => self.tela_albuns(p, ds, largura_util),
            Tela::Artistas => self.tela_artistas(p, ds),
            Tela::Generos => self.tela_generos(p, ds, largura_util),
            Tela::Faixas => self.tela_faixas(p, ds, largura_util),
            _ => {
                self.colecao_ui.largura_tabela = largura_util;
                self.tela_pastas(p, ds)
            }
        }
    }

    // ------------------------------------------------------------------ peças comuns

    fn campo_filtro(&self, v: &V) -> Div {
        div()
            .w(px(260.0))
            .h(px(alvo(36.0)))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(ico("list-filter", 15.0, v.tenue()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Entrada::nova(&self.colecao_ui.filtro, v).limpavel()),
            )
    }

    /// Título, subtítulo e os controles da direita.
    fn topo(&self, titulo: &str, sub: String, controles: Vec<AnyElement>, p: f32, v: &V) -> Div {
        if self.pagina_baixa {
            // numa linha só com os controles, para a lista ter mais que uma linha à vista
            let cabeca = div()
                .flex_1()
                .min_w(px(110.0))
                .flex()
                .flex_col()
                .child(tipo(div(), t().tipo.title2).truncate().child(titulo.to_owned()))
                .when(!sub.is_empty(), |d| {
                    d.child(
                        tipo(div(), t().tipo.caption)
                            .truncate()
                            .text_color(v.fraco())
                            .child(sub.clone()),
                    )
                });
            return Self::entrar(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .pb(px(10.0))
                    .child(cabeca)
                    .children(controles),
                0,
                p,
            );
        }
        Self::entrar(
            div()
                .flex()
                .items_end()
                .justify_between()
                .flex_wrap()
                .gap(px(16.0))
                .pb(px(20.0))
                .child(Self::cabecalho_flex(titulo, &sub, v))
                .child(div().flex().items_center().gap(px(10.0)).children(controles)),
            0,
            p,
        )
    }

    fn segmentado<T: Copy + PartialEq + 'static>(
        &mut self,
        id: &'static str,
        opcoes: &[(T, &'static str)],
        atual: T,
        acao: impl Fn(T) -> Acao + 'static,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        const W: f32 = 92.0;
        let i_atual = opcoes.iter().position(|(o, _)| *o == atual).unwrap_or(0) as f32;
        let mola = format!("seg_{id}");
        self.alvo(&mola, "smooth", i_atual);
        let x = self.v(&mola, i_atual);
        let acao = Rc::new(acao);
        let mut seg = div()
            .relative()
            .flex()
            .p(px(3.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + W * x))
                    .w(px(W))
                    .h(px(alvo(28.0)))
                    .rounded(px(t().raio.small + 1.0))
                    .bg(v.sup())
                    .shadow(sombra(2, self.escuro())),
            );
        for (i, (o, nome)) in opcoes.iter().enumerate() {
            let sel = *o == atual;
            let o = *o;
            let acao = acao.clone();
            seg = seg.child(
                tipo(div(), t().tipo.callout)
                    .id((id, i))
                    .relative()
                    .flex_none()
                    .w(px(W))
                    .h(px(alvo(28.0)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 500.0 }))
                    .child(*nome)
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| me.executar(&acao(o), w, cx))),
            );
        }
        seg
    }

    /// Lista vazia por causa do filtro.
    fn sem_resultado(&mut self, q: &str, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let limpar = self.botao(
            "limpar_filtro",
            Some("circle-x"),
            tr!("Limpar filtro"),
            false,
            ds,
            Acao::LimparFiltro,
        );
        let buscar = self.botao(
            "buscar_tudo",
            Some("search"),
            tr!("Buscar em tudo"),
            false,
            ds,
            Acao::AbrirPaleta,
        );
        div()
            .pt(px(64.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(64.0))
                    .rounded_full()
                    .bg(v.ac_a(0.10))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico("search", 26.0, v.ac())),
            )
            .child(tipo(div(), t().tipo.headline).child(trf!("Nada com “{q}”", q = q)))
            .child(
                tipo(div(), t().tipo.body)
                    .text_color(v.fraco())
                    .child(tr!("O filtro olha título, artista e álbum, sem acento.")),
            )
            .child(div().mt(px(4.0)).flex().gap(px(10.0)).child(limpar).child(buscar))
    }

    pub(crate) fn colecao_vazia(&mut self, tl: Tela, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let b = self.botao(
            "vazia_config",
            Some("folder-open"),
            tr!("Escolher pastas"),
            true,
            ds,
            Acao::Ir(Tela::Config),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(Self::entrar(Self::cabecalho(tl.nome(), "", v), 0, p))
            .child(Self::entrar(
                div()
                    .mt(px(48.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .size(px(72.0))
                            .rounded_full()
                            .bg(v.ac_a(0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico(tl.icone(), 30.0, v.ac())),
                    )
                    .child(tipo(div(), t().tipo.headline).child(tr!("Sua coleção está vazia")))
                    .child(
                        tipo(div(), t().tipo.body)
                            .text_color(v.fraco())
                            .child(tr!("Diga onde está a sua música e ela aparece aqui, já organizada.")),
                    )
                    .child(div().mt(px(6.0)).child(b)),
                1,
                p,
            ))
    }

    /// Enquanto a coleção monta: cartões que pulsam no lugar dos de verdade.
    pub(crate) fn esqueleto(&self, tl: Tela, p: f32, v: &V, largura: f32) -> Div {
        let a = 0.35 + 0.35 * pulso();
        let base = hsla(com_alfa(v.p.text, 0.06 + 0.04 * a));
        let cols = (((largura - 74.0) + VAO) / (self.cartao_min() + VAO)).floor().max(2.0) as usize;
        let w = ((largura - 74.0) - VAO * (cols as f32 - 1.0)) / cols as f32;
        let mut grade = div().flex().flex_wrap().gap(px(VAO));
        for i in 0..cols * 2 {
            grade = grade.child(Self::entrar(
                div()
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(div().size(px(w)).rounded(px(t().raio.card)).bg(base))
                    .child(div().w(px(w * 0.7)).h(px(12.0)).rounded(px(4.0)).bg(base))
                    .child(div().w(px(w * 0.45)).h(px(10.0)).rounded(px(4.0)).bg(base)),
                i + 1,
                p,
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(Self::entrar(
                Self::cabecalho(tl.nome(), tr!("Montando a coleção…"), v),
                0,
                p,
            ))
            .child(grade)
    }

    fn capa_pulsando(lado: f32, raio: f32, v: &V) -> AnyElement {
        let a = 0.35 + 0.35 * pulso();
        div()
            .size(px(lado))
            .rounded(px(raio))
            .bg(hsla(com_alfa(v.p.text, 0.05 + 0.05 * a)))
            .into_any_element()
    }

    /// Capa de grade: miniatura de 256 px pelo cache com limite; esqueleto enquanto não fica pronta.
    pub(crate) fn capa_grade_el(&mut self, hash: Option<&str>, lado: f32, raio: f32, ds: &mut Desenho) -> AnyElement {
        let v = ds.v;
        let Some(h) = hash else {
            return div()
                .size(px(lado))
                .rounded(px(raio))
                .bg(hsla(v.p.surface_raised))
                .border_1()
                .border_color(hsla(com_alfa(v.p.outline, 0.5)))
                .flex()
                .items_center()
                .justify_center()
                .child(ico("disc-3", lado * 0.36, v.tenue()))
                .into_any_element();
        };
        match self.capa_grade(h, ds.cx) {
            Some(caminho) => {
                let vv = *v;
                // o quadro recorta: com `Cover` o GPUI pinta a imagem inteira, e uma capa que não é
                // quadrada (DVD, foto) vazava por cima do título
                div()
                    .size(px(lado))
                    .flex_none()
                    .rounded(px(raio))
                    .overflow_hidden()
                    .child(
                        img(caminho)
                            .size_full()
                            .rounded(px(raio))
                            .object_fit(ObjectFit::Cover)
                            .with_loading(move || Self::capa_pulsando(lado, raio, &vv)),
                    )
                    .into_any_element()
            }
            None => Self::capa_pulsando(lado, raio, v),
        }
    }

    // ------------------------------------------------------------------ álbuns

    fn botao_ordem(&mut self, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let h = self.v("h_ordem", 0.0);
        let aberto = self.colecao_ui.menu_ordem;
        tipo(div(), t().tipo.callout)
            .id("ordem")
            .h(px(36.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(cor::misturar(
                v.p.surface_raised,
                v.acento,
                0.06 * h + if aberto { 0.08 } else { 0.0 },
            )))
            .border_1()
            .border_color(if aberto { v.ac_a(0.6) } else { v.borda() })
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .child(ico("arrow-up-down", 15.0, v.fraco()))
            .child(self.colecao_ui.ordem_albuns.nome())
            .child(ico(if aberto { "chevron-up" } else { "chevron-down" }, 14.0, v.tenue()))
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_ordem", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(|me, _, w, cx| me.executar(&Acao::AlternarMenuOrdem, w, cx)))
    }

    /// O menu de ordem, por cima da grade (cresce do botão).
    fn menu_ordem_vista(&mut self, ds: &mut Desenho) -> Option<AnyElement> {
        let v = ds.v;
        let m = self.v("menu_ordem", 0.0);
        if m < 0.01 && !self.colecao_ui.menu_ordem {
            return None;
        }
        let atual = self.colecao_ui.ordem_albuns;
        let mut lista = div()
            .id("menu_ordem")
            .absolute()
            .top(px(62.0 - 8.0 * (1.0 - m)))
            .right(px(0.0))
            .w(px(232.0))
            .p(px(6.0))
            .rounded(px(t().raio.medium + 2.0))
            .bg(hsla(v.p.surface_overlay))
            .border_1()
            .border_color(v.borda())
            .shadow(sombra(4, self.escuro()))
            .opacity(m.clamp(0.0, 1.0))
            .flex()
            .flex_col()
            .occlude();
        for (i, o) in OrdemAlbum::TODAS.into_iter().enumerate() {
            let sel = o == atual;
            let chave = format!("h_ord{i}");
            let h = self.v(&chave, 0.0);
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .id(("ord", i))
                    .h(px(34.0))
                    .px(px(10.0))
                    .rounded(px(t().raio.small))
                    .bg(v.ac_a(0.10 * h))
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .text_color(if sel { v.texto() } else { v.fraco() })
                    .font_weight(peso(if sel { 600.0 } else { 450.0 }))
                    .child(o.nome())
                    .when(sel, |d| d.child(ico("check", 15.0, v.ac())))
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(
                        ds.cx
                            .ouvir(move |me, _, w, cx| me.executar(&Acao::OrdemAlbuns(o), w, cx)),
                    ),
            );
        }
        Some(lista.into_any_element())
    }

    fn tela_albuns(&mut self, p: f32, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        let lista = self.vista_albuns();
        let total = self.colecao.as_ref().map_or(0, |c| c.albuns.len());
        let q = self.filtro_de(Tela::Albuns);
        let sub = if q.is_empty() {
            plural(total, tr!("álbum"), tr!("álbuns"))
        } else {
            format!(
                "{} de {}",
                formatar_num(lista.len() as u64),
                plural(total, tr!("álbum"), tr!("álbuns"))
            )
        };
        let controles = vec![
            self.campo_filtro(v).into_any_element(),
            self.botao_ordem(ds).into_any_element(),
        ];
        let topo = self.topo(tr!("Álbuns"), sub, controles, p, v);
        let menu = self.menu_ordem_vista(ds);
        let corpo = if lista.is_empty() {
            self.sem_resultado(&q, ds).into_any_element()
        } else {
            // a barra tem o lugar dela, ao lado dos cartões
            let largura = largura - crate::acesso_ui::trilho();
            let cols = ((largura + VAO) / (self.cartao_min() + VAO)).floor().max(2.0) as usize;
            self.colecao_ui.colunas.insert(Tela::Albuns, cols);
            let w = (largura - VAO * (cols as f32 - 1.0)) / cols as f32;
            let linhas = lista.len().div_ceil(cols);
            let vv = *v;
            let cur = self.cursor_de(Tela::Albuns);
            let acc = v.ac();
            uniform_list(
                "grade_albuns",
                linhas,
                ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|l| {
                        let mut linha = div().w_full().flex().gap(px(VAO)).pb(px(VAO));
                        for i in l * cols..((l + 1) * cols).min(lista.len()) {
                            linha = linha.child(
                                me.cartao_album(lista[i], w, &mut Desenho { v: &vv, cx })
                                    .when(cur == Some(i), |d| {
                                        d.rounded(px(t().raio.card + 4.0)).border_2().border_color(acc)
                                    }),
                            );
                        }
                        linha
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("albuns"))
            .size_full()
            .opacity(suave(0.15, 0.9, p))
            .into_any_element()
        };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(topo)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .image_cache(self.capas_lru.clone())
                    .child(corpo),
            )
            .children(menu)
    }

    /// Cartão de álbum: sobe e ganha sombra no hover; o botão de tocar aparece sobre a capa.
    pub(crate) fn cartao_album(&mut self, ai: usize, w: f32, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let el = self.cartao_album_base(ai, w, ds);
        let Some(c) = self.colecao.clone() else { return el };
        let a = &c.albuns[ai];
        let caminhos = a.faixas.iter().map(|&i| c.faixas[i].caminho.clone()).collect();
        self.arrastavel(el, caminhos, a.titulo.clone(), v)
    }

    fn cartao_album_base(&mut self, ai: usize, w: f32, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div().id(("alb", ai));
        };
        let a = &c.albuns[ai];
        let chave = format!("ha{ai}");
        let h = self.v(&chave, 0.0);
        let tocando = self
            .atual
            .as_ref()
            .is_some_and(|f| a.faixas.iter().any(|&i| c.faixas[i].id == f.id));
        let raio = t().raio.card;
        let capa = self.capa_grade_el(a.capa.as_deref(), w, raio, ds);
        let a_vista = revelar(h);
        let chave_play = format!("hp{ai}");
        let hp = self.v(&chave_play, 0.0);
        let play = div()
            .id(("play_alb", ai))
            .absolute()
            .right(px(10.0))
            .bottom(px(10.0 - 6.0 * (1.0 - a_vista)))
            .size(px(44.0 + 4.0 * hp))
            .rounded_full()
            .bg(hsla(cor::misturar(v.acento, v.sobre_ui, 0.08 * hp)))
            .shadow(vec![
                BoxShadow::new(px(0.0), px(4.0), hsla([0.0, 0.0, 0.0, 0.35])).blur_radius(px(12.0)),
            ])
            .opacity(a_vista)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .aria_label(trf!("Tocar {a0}", a0 = a.titulo))
            .child(ico("play", 18.0, V::h(v.sobre_ui)))
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hp{ai}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                cx.stop_propagation();
                me.executar(
                    &Acao::TocarAlbum {
                        album: ai,
                        aleatorio: false,
                    },
                    w,
                    cx,
                );
            }));
        let sub = if a.ano > 0 {
            format!("{} · {}", a.artista, a.ano)
        } else {
            a.artista.clone()
        };
        div()
            .id(("alb", ai))
            .w(px(w))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .top(px(-4.0 * h))
                    .rounded(px(raio))
                    .shadow(sombra(if h > 0.3 { 3 } else { 1 }, self.escuro()))
                    .child(capa)
                    .child(play)
                    .when(tocando, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(10.0))
                                .top(px(10.0))
                                .px(px(8.0))
                                .h(px(24.0))
                                .rounded_full()
                                .bg(v.ac())
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(ico("audio-lines", 13.0, V::h(v.sobre_ui))),
                        )
                    }),
            )
            .child(
                div()
                    .h(px(TEXTO_CARTAO - 8.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(600.0))
                            .text_color(if tocando { v.ac() } else { v.texto() })
                            .truncate()
                            .child(a.titulo.clone()),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.fraco())
                            .truncate()
                            .child(sub),
                    ),
            )
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("ha{ai}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                ds.cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    me.menu_do_album(ai, f32::from(e.position.x), f32::from(e.position.y));
                    cx.notify();
                }),
            )
            .on_click(
                ds.cx
                    .ouvir(move |me, _, w, cx| me.executar(&Acao::AbrirAlbum(ai), w, cx)),
            )
    }

    /// Grade de álbuns sem virtualizar (detalhes de artista e gênero, poucos itens).
    pub(crate) fn grade_simples(&mut self, albuns: &[usize], largura: f32, ds: &mut Desenho) -> Div {
        let cols = ((largura + VAO) / (self.cartao_min() + VAO)).floor().max(2.0) as usize;
        let w = (largura - VAO * (cols as f32 - 1.0)) / cols as f32;
        let mut g = div().flex().flex_wrap().gap(px(VAO));
        for &a in albuns {
            g = g.child(self.cartao_album(a, w, ds));
        }
        g.image_cache(self.capas_lru.clone())
    }

    // ------------------------------------------------------------------ detalhe de álbum

    pub(crate) fn botao_voltar(&mut self, rotulo: &str, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let h = self.v("h_voltar", 0.0);
        tipo(div(), t().tipo.callout)
            .id("voltar")
            .h(px(32.0))
            .pl(px(6.0))
            .pr(px(12.0))
            .rounded_full()
            .bg(v.ac_a(0.08 * h))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .text_color(v.fraco())
            .child(
                div()
                    .relative()
                    .left(px(-2.0 * h))
                    .child(ico("chevron-left", 18.0, v.fraco())),
            )
            .child(rotulo.to_owned())
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_voltar", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(|me, _, w, cx| me.executar(&Acao::Voltar, w, cx)))
    }

    pub(crate) fn selo(texto: impl Into<SharedString>, destaque: bool, v: &V) -> Div {
        tipo(div(), t().tipo.micro)
            .px(px(8.0))
            .h(px(22.0))
            .rounded_full()
            .flex()
            .items_center()
            .font_features(tnum())
            .when(destaque, |d| d.bg(v.ac_a(0.16)).text_color(v.ac()))
            .when(!destaque, |d| {
                d.bg(hsla(com_alfa(v.p.text, 0.07))).text_color(v.fraco())
            })
            .child(texto.into())
    }

    fn detalhe_album(&mut self, ai: usize, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div();
        };
        let Some(a) = c.albuns.get(ai) else {
            return div();
        };
        let voltar = self.botao_voltar(self.tela.nome(), ds);
        let tocar = self.botao(
            "alb_tocar",
            Some("play"),
            tr!("Tocar"),
            true,
            ds,
            Acao::TocarAlbum {
                album: ai,
                aleatorio: false,
            },
        );
        let aleat = self.botao(
            "alb_aleat",
            Some("shuffle"),
            tr!("Aleatório"),
            false,
            ds,
            Acao::TocarAlbum {
                album: ai,
                aleatorio: true,
            },
        );
        let artista_idx = c
            .artistas(TipoArtista::Album)
            .iter()
            .position(|x| x.nome.eq_ignore_ascii_case(&a.artista));
        let h_art = self.v("h_art", 0.0);
        let artista = tipo(div(), t().tipo.headline)
            .id("alb_artista")
            .text_color(cor_mix(v.p.text_muted, v.acento, h_art))
            .child(a.artista.clone())
            // "Vários artistas" não tem página: é só texto
            .when_some(artista_idx, |d, i| {
                d.cursor_pointer()
                    .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                        me.alvo("h_art", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.tela = Tela::Artistas;
                        me.alvo("indicador", "smooth", Tela::Artistas.ordem() as f32);
                        me.executar(&Acao::AbrirArtista(TipoArtista::Album, i), w, cx);
                    }))
            });
        let artista = Self::com_esteira(
            artista,
            Some(crate::telas::esteira::AlvoEsteira::Artista(a.artista.clone())),
            ds.cx,
        );
        let mut meta = vec![];
        if a.ano > 0 {
            meta.push(a.ano.to_string());
        }
        meta.push(plural(a.faixas.len(), tr!("faixa"), tr!("faixas")));
        meta.push(duracao_longa(a.duracao_ms));
        let fundo = a.capa.as_deref().and_then(|h| self.fundo_de(h, ds.cx));
        let ids: Rc<Vec<i64>> = Rc::new(a.faixas.iter().map(|&i| c.faixas[i].id).collect());

        let mut faixas = div().flex().flex_col().mt(px(28.0));
        let mut disco_atual = u32::MAX;
        for (pos, &fi) in a.faixas.iter().enumerate() {
            let f = &c.faixas[fi];
            if a.discos > 1 && f.disco != disco_atual {
                disco_atual = f.disco;
                faixas = faixas.child(
                    tipo(div(), t().tipo.micro)
                        .pt(px(if pos == 0 { 0.0 } else { 18.0 }))
                        .pb(px(6.0))
                        .px(px(12.0))
                        .text_color(v.tenue())
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(ico("disc-3", 13.0, v.tenue()))
                        .child(trf!("DISCO {a0}", a0 = f.disco.max(1))),
                );
            }
            let mostrar_artista = f.artistas_texto() != a.artista;
            faixas = faixas.child(self.linha_faixa_album(fi, pos, ids.clone(), mostrar_artista, ds));
        }

        // R7.7: duas colunas quando cabe (a lista à esquerda; capa, título, gêneros e ações à direita)
        let duas = largura >= 940.0;
        let rotulo = if a.titulo == core_library::colecao::album_desconhecido() {
            tr!("FAIXAS SEM ÁLBUM")
        } else {
            match core_library::artista::lancamento(&c, ai) {
                core_library::artista::Lancamento::Album => tr!("ÁLBUM"),
                core_library::artista::Lancamento::SingleEp => tr!("SINGLE OU EP"),
                core_library::artista::Lancamento::Coletanea => tr!("COLETÂNEA"),
            }
        };
        let mut generos: Vec<String> = Vec::new();
        for &fi in &a.faixas {
            for g in &c.faixas[fi].generos {
                if !generos.iter().any(|x| x.eq_ignore_ascii_case(g)) {
                    generos.push(g.clone());
                }
            }
        }
        let mut fichas = div().flex().flex_wrap().gap(px(8.0));
        for (k, g) in generos.iter().take(6).enumerate() {
            let gi = c.generos.iter().position(|x| x.nome.eq_ignore_ascii_case(g));
            let hk = format!("h_alb_g{k}");
            let h = self.v(&hk, 0.0);
            fichas = fichas.child(
                tipo(div(), t().tipo.caption)
                    .id(("alb_g", k))
                    .h(px(26.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .bg(hsla(com_alfa(cor_do_nome(g, 0.6, 0.12), 0.22 + 0.18 * h)))
                    .text_color(v.texto())
                    .when(gi.is_some(), |d| d.cursor_pointer())
                    .child(g.clone())
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        if let Some(gi) = gi {
                            me.executar(&Acao::AbrirGenero(gi), w, cx);
                        }
                    })),
            );
        }
        let info_meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                tipo(div(), t().tipo.callout)
                    .max_w_full()
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(meta.join(" · ")),
            )
            .when(!a.qualidade.is_empty(), |d| {
                d.child(Self::selo(a.qualidade.clone(), false, v))
            })
            .when(a.hi_res, |d| d.child(Self::selo(tr!("Hi-Res"), true, v)));
        let botoes = div().flex().flex_wrap().gap(px(10.0)).child(tocar).child(aleat);
        let painel_sel = self.painel_selecao(ai, ds);
        let sobre = self.sobre_album(&a.artista, &a.titulo, ds);

        let mut raiz = div().size_full().relative();
        if let Some(f) = fundo {
            raiz = raiz.child(self.fundo_foto(f, v));
        }
        if duas {
            let lado = 300.0;
            let direita = div()
                .id("alb_dir")
                .w(px(lado))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .pt(px(50.0))
                .child(Self::com_esteira(
                    Self::com_trocar(
                        div()
                            .id("alb_capa")
                            .rounded(px(t().raio.large))
                            .shadow(sombra(4, self.escuro()))
                            .child(self.capa(a.capa.as_deref(), lado, t().raio.large, v)),
                        "alb_capa_g",
                        tr!("Trocar capa"),
                        crate::telas::imagens::AcaoImagens::Capa(ai),
                        ds,
                    ),
                    Some(crate::telas::esteira::AlvoEsteira::Album(ai)),
                    ds.cx,
                ))
                .child(tipo(div(), t().tipo.micro).mt(px(8.0)).text_color(v.ac()).child(rotulo))
                .child(Self::com_esteira(
                    tipo(div(), t().tipo.title1)
                        .id("alb_titulo")
                        .w_full()
                        .flex_none()
                        .child(a.titulo.clone()),
                    Some(crate::telas::esteira::AlvoEsteira::Album(ai)),
                    ds.cx,
                ))
                .child(artista)
                .child(info_meta)
                .when(!generos.is_empty(), |d| d.child(fichas))
                .child(botoes.mt(px(6.0)))
                .when_some(painel_sel, |d, p| d.child(p))
                .child(div().h(px(24.0)));
            let esquerda = div()
                .id("det_album")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(div().pb(px(4.0)).child(voltar))
                .child(faixas.mt(px(10.0)))
                .children(sobre)
                .child(div().h(px(24.0)));
            return raiz.child(div().size_full().flex().gap(px(32.0)).child(esquerda).child(direita));
        }

        let cabeca = div()
            .flex()
            .items_end()
            .gap(px(28.0))
            .child(Self::com_esteira(
                Self::com_trocar(
                    div()
                        .id("alb_capa2")
                        .rounded(px(t().raio.large))
                        .shadow(sombra(4, self.escuro()))
                        .child(self.capa(a.capa.as_deref(), 224.0, t().raio.large, v)),
                    "alb_capa2_g",
                    tr!("Trocar capa"),
                    crate::telas::imagens::AcaoImagens::Capa(ai),
                    ds,
                ),
                Some(crate::telas::esteira::AlvoEsteira::Album(ai)),
                ds.cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(rotulo))
                    .child(Self::com_esteira(
                        tipo(div(), t().tipo.display)
                            .id("alb_titulo2")
                            .line_clamp(3)
                            .text_ellipsis()
                            .child(a.titulo.clone()),
                        Some(crate::telas::esteira::AlvoEsteira::Album(ai)),
                        ds.cx,
                    ))
                    .child(artista)
                    .child(info_meta.mt(px(4.0)))
                    .when(!generos.is_empty(), |d| d.child(fichas))
                    .child(botoes.mt(px(14.0))),
            );
        raiz.child(
            div()
                .id("det_album")
                .relative()
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(div().pb(px(18.0)).child(voltar))
                .child(cabeca)
                .when_some(painel_sel, |d, p| d.child(p.mt(px(18.0))))
                .child(faixas)
                .children(sobre)
                .child(div().h(px(24.0))),
        )
    }

    /// Retorno R9, item 24: o cartão "Sobre o álbum" (só quando há história; o link abre a fonte).
    fn sobre_album(&mut self, artista: &str, album: &str, ds: &mut Desenho) -> Option<Div> {
        let v = ds.v;
        let h = self.historia_do_album(artista, album, ds.cx)?;
        if h.texto.trim().is_empty() {
            return None;
        }
        let url = h.url.clone();
        let fonte = if h.idioma.is_empty() {
            "Wikipedia".to_owned()
        } else {
            format!("Wikipedia ({})", h.idioma)
        };
        Some(
            div()
                .mt(px(28.0))
                .max_w(px(760.0))
                .p(px(18.0))
                .rounded(px(t().raio.large))
                .bg(hsla(com_alfa(v.p.text, 0.04)))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    tipo(div(), t().tipo.headline)
                        .font_weight(peso(650.0))
                        .child(tr!("Sobre o álbum")),
                )
                .child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(h.texto.clone()))
                .child(
                    tipo(div(), t().tipo.caption)
                        .id("alb_sobre_fonte")
                        .text_color(v.tenue())
                        .cursor_pointer()
                        .hover(|s| s.text_color(v.ac()))
                        .child(trf!("Fonte: {a0} · abrir", a0 = fonte))
                        .on_click(ds.cx.ouvir(move |_, _, _, cx| cx.open_url(&url))),
                ),
        )
    }

    fn linha_faixa_album(
        &mut self,
        fi: usize,
        pos: usize,
        ids: Rc<Vec<i64>>,
        mostrar_artista: bool,
        ds: &mut Desenho,
    ) -> Stateful<Div> {
        let v = ds.v;
        let el = self.linha_faixa_album_base(fi, pos, ids, mostrar_artista, ds);
        let Some(c) = self.colecao.clone() else { return el };
        let f = &c.faixas[fi];
        self.arrastavel(el, vec![f.caminho.clone()], f.titulo_ou_arquivo().to_owned(), v)
    }

    fn linha_faixa_album_base(
        &mut self,
        fi: usize,
        pos: usize,
        ids: Rc<Vec<i64>>,
        mostrar_artista: bool,
        ds: &mut Desenho,
    ) -> Stateful<Div> {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div().id(("fa", fi));
        };
        let f = &c.faixas[fi];
        let esta_tocando = self.atual.as_ref().is_some_and(|a| a.id == f.id);
        let tocando = self.inst.estado == Estado::Tocando;
        let chave = format!("hf{fi}");
        let h = self.v(&chave, 0.0);
        // R7.7: seleção múltipla e faixas escondidas
        let sel = self.colecao_ui.sel.len() > 1 && self.colecao_ui.sel.contains(&fi);
        let oculta = self.oculta(&f.caminho);
        let ids_num = ids.clone();
        let num: AnyElement = if esta_tocando && tocando {
            ico("audio-lines", 16.0, v.ac()).into_any_element()
        } else if h > 0.5 {
            ico("play", 15.0, v.texto()).into_any_element()
        } else {
            tipo(div(), t().tipo.callout)
                .font_features(tnum())
                .text_color(if esta_tocando { v.ac() } else { v.tenue() })
                .child(if f.numero > 0 {
                    f.numero.to_string()
                } else {
                    "–".into()
                })
                .into_any_element()
        };
        div()
            .id(("fa", fi))
            .h(px(LINHA_FAIXA + 4.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(if sel {
                v.ac_a(0.18 + 0.04 * h)
            } else if esta_tocando {
                v.ac_a(0.10 + 0.04 * h)
            } else {
                hsla(com_alfa(v.p.text, 0.05 * h))
            })
            .when(oculta, |d| d.opacity(0.45))
            .flex()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer()
            .child(
                // o número (que vira ▶) toca com um clique; o resto da linha seleciona
                div()
                    .id(("fa_num", fi))
                    .w(px(28.0))
                    .flex()
                    .justify_center()
                    .botao_a11y(tr!("Tocar"))
                    .child(num)
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        cx.stop_propagation();
                        me.executar(
                            &Acao::TocarIds {
                                ids: ids_num.to_vec(),
                                inicio: pos,
                                aleatorio: false,
                            },
                            w,
                            cx,
                        );
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.body)
                            .font_weight(peso(if esta_tocando { 600.0 } else { 450.0 }))
                            .text_color(if esta_tocando { v.ac() } else { v.texto() })
                            .truncate()
                            .child(f.titulo_ou_arquivo().to_owned()),
                    )
                    .when(mostrar_artista, |d| {
                        d.child(
                            tipo(div(), t().tipo.caption)
                                .text_color(v.fraco())
                                .truncate()
                                .child(f.artistas_texto()),
                        )
                    }),
            )
            .when(oculta, |d| d.child(ico("eye-off", 14.0, v.tenue())))
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .font_features(tnum())
                    .child(f.qualidade()),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .w(px(52.0))
                    .flex()
                    .justify_end()
                    .font_features(tnum())
                    .text_color(v.fraco())
                    .child(tempo(f.duracao_ms as f64 / 1000.0)),
            )
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hf{fi}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                ds.cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
                    if me.colecao_ui.sel.len() > 1 && me.colecao_ui.sel.contains(&fi) {
                        let sel = me.selecao_do_album(fi);
                        me.menu_de_faixas(tr!("Seleção").to_owned(), &sel, None, x, y);
                    } else {
                        me.menu_da_faixa(fi, Vec::new(), x, y);
                    }
                    cx.notify();
                }),
            )
            .on_click(ds.cx.ouvir(move |me, e: &ClickEvent, w, cx| {
                // um clique seleciona (Ctrl soma, Shift estende); dois cliques tocam
                let m = e.modifiers();
                if e.click_count() >= 2 && !m.control && !m.shift {
                    me.executar(
                        &Acao::TocarIds {
                            ids: ids.to_vec(),
                            inicio: pos,
                            aleatorio: false,
                        },
                        w,
                        cx,
                    );
                    return;
                }
                me.executar(
                    &Acao::Pagina(crate::telas::paginas::AcaoPagina::Selecionar {
                        fi,
                        ctrl: m.control || m.platform,
                        shift: m.shift,
                    }),
                    w,
                    cx,
                );
            }))
    }

    /// Fundo desfocado de uma capa (gerado uma vez em segundo plano, como o do "tocando agora").
    pub(crate) fn fundo_de(&mut self, hash: &str, cx: &mut Context<Self>) -> Option<std::path::PathBuf> {
        if let Some(d) = self.derivados.get(hash) {
            return d.fundo.clone();
        }
        let f = crate::capa::fundo(&self.dir_capas, hash);
        if f.exists() {
            return Some(f);
        }
        let chave = format!("fundo:{hash}");
        if self.colecao_ui.grades.contains_key(&chave) {
            return None;
        }
        self.colecao_ui.grades.insert(chave, None);
        let dir = self.dir_capas.clone();
        let h = hash.to_owned();
        let croma = t().croma_min;
        cx.tarefa(async move |this, cx| {
            let h2 = h.clone();
            let d = cx
                .background_executor()
                .rodar(async move { crate::capa::derivar(&dir, &h2, croma) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.derivados.insert(h, d);
                cx.notify();
            });
        })
        .detach();
        None
    }

    // ------------------------------------------------------------------ artistas

    pub(crate) fn avatar(nome: &str, lado: f32) -> Div {
        let fundo = cor_do_nome_girada(nome, 0.56, 0.10, 20.0);
        let topo = cor_do_nome(nome, 0.70, 0.12);
        div()
            .size(px(lado))
            .flex_none()
            .rounded_full()
            .bg(gpui_kit::linear_gradient(
                135.0,
                gpui_kit::linear_color_stop(hsla(topo), 0.0),
                gpui_kit::linear_color_stop(hsla(fundo), 1.0),
            ))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(lado * 0.36))
            .font_weight(peso(600.0))
            .text_color(hsla(cor::sobre(fundo)))
            .child(if nome.is_empty() { "?".into() } else { iniciais(nome) })
    }

    /// Avatar com a foto baixada (miniatura quadrada), ou as iniciais enquanto não há.
    pub(crate) fn avatar_de(&mut self, nome: &str, lado: f32) -> AnyElement {
        let mini = self
            .foto_do_artista(nome)
            .map(|f| core_library::capas::miniatura_foto(&f))
            .filter(|f| self.existe_cache(f));
        match mini {
            Some(f) => {
                let n = nome.to_owned();
                div()
                    .size(px(lado))
                    .flex_none()
                    .rounded_full()
                    .overflow_hidden()
                    .child(
                        img(f)
                            .size_full()
                            .rounded_full()
                            .object_fit(ObjectFit::Cover)
                            .with_loading(move || Self::avatar(&n, lado).into_any_element()),
                    )
                    .into_any_element()
            }
            None => Self::avatar(nome, lado).into_any_element(),
        }
    }

    /// A foto inteira (para o topo da página do artista).
    pub(crate) fn avatar_grande(&mut self, nome: &str, lado: f32) -> AnyElement {
        // a miniatura quadrada (a foto inteira mantém a proporção dela e vira oval)
        let foto = self.foto_do_artista(nome);
        let quadrada = foto
            .as_ref()
            .map(|f| core_library::capas::miniatura_foto(f))
            .filter(|f| self.existe_cache(f));
        match quadrada {
            Some(f) => {
                let n = nome.to_owned();
                div()
                    .size(px(lado))
                    .flex_none()
                    .rounded_full()
                    .overflow_hidden()
                    .child(
                        img(f)
                            .size_full()
                            .rounded_full()
                            .object_fit(ObjectFit::Cover)
                            .with_loading(move || Self::avatar(&n, lado).into_any_element()),
                    )
                    .into_any_element()
            }
            None => Self::avatar(nome, lado).into_any_element(),
        }
    }

    /// `Path::exists` lembrado (a tela pergunta a cada quadro).
    fn existe_cache(&mut self, p: &std::path::Path) -> bool {
        if let Some(&e) = self.existe.get(p) {
            return e;
        }
        let e = p.exists();
        self.existe.insert(p.to_path_buf(), e);
        e
    }

    /// Resumo da Wikipédia, com "Ler mais" e os créditos (texto e foto com a fonte).
    pub(crate) fn bio_artista(&mut self, i: &core_store::servicos::ArtistaInfo, largura: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let fechado = 4.0 * 26.0;
        // altura do texto inteiro, estimada pela largura média dos caracteres no corpo
        let por_linha = ((largura.min(760.0) - 8.0) / 7.9).max(20.0);
        let linhas: f32 = i
            .bio
            .split('\n')
            .map(|p| (p.chars().count() as f32 / por_linha).ceil().max(1.0))
            .sum();
        let inteiro = linhas * 26.0 + 6.0;
        let cabe = inteiro <= fechado + 4.0;
        let k = self.v("bio_aberta", 0.0).clamp(0.0, 1.2);
        let altura = if cabe {
            inteiro
        } else {
            fechado + (inteiro - fechado) * k
        };
        let aberta = self.molas.get("bio_aberta").is_some_and(|m| m.alvo > 0.5);
        let mut texto = div().relative().max_w(px(760.0)).h(px(altura)).overflow_hidden().child(
            tipo(div(), t().tipo.body)
                .line_height(px(26.0))
                .text_color(v.fraco())
                .child(i.bio.clone()),
        );
        if !cabe && k < 0.98 {
            texto = texto.child(div().absolute().bottom_0().left_0().right_0().h(px(40.0)).bg(
                gpui_kit::linear_gradient(
                    180.0,
                    gpui_kit::linear_color_stop(hsla(com_alfa(v.p.surface, 0.0)), 0.0),
                    gpui_kit::linear_color_stop(hsla(v.p.surface), 1.0),
                ),
            ));
        }
        let mut creditos = div().flex().flex_wrap().items_center().gap(px(14.0)).mt(px(10.0));
        if !cabe {
            creditos = creditos.child(self.link_texto(
                "bio_mais",
                if aberta { tr!("Mostrar menos") } else { tr!("Ler mais") },
                None,
                ds,
            ));
        }
        if !i.bio_url.is_empty() {
            let fonte = if i.bio_idioma == "en" {
                tr!("Wikipédia (em inglês)")
            } else {
                tr!("Wikipédia")
            };
            creditos = creditos.child(self.link_texto("bio_wiki", fonte, Some(i.bio_url.clone()), ds));
        }
        if !i.imagem_credito.is_empty() {
            let url = format!(
                "https://commons.wikimedia.org/wiki/File:{}",
                core_meta::wikidata::codificar(&i.imagem_credito.replace(' ', "_"))
            );
            creditos = creditos.child(self.link_texto("bio_foto", tr!("Foto: Wikimedia Commons"), Some(url), ds));
        }
        if !i.mbid.is_empty() {
            let url = format!("https://musicbrainz.org/artist/{}", i.mbid);
            creditos = creditos.child(self.link_texto("bio_mb", tr!("MusicBrainz"), Some(url), ds));
        }
        div().mt(px(28.0)).flex().flex_col().child(texto).child(creditos)
    }

    /// Texto clicável discreto: abre um endereço (com a seta ↗) ou alterna o resumo.
    fn link_texto(&mut self, id: &'static str, rotulo: &str, url: Option<String>, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let chave = format!("h_{id}");
        let h = self.v(&chave, 0.0);
        let externo = url.is_some();
        tipo(div(), t().tipo.caption)
            .id(id)
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .text_color(hsla(cor::misturar(
                if externo { v.p.text_muted } else { v.acento },
                v.acento,
                0.7 * h,
            )))
            .child(rotulo.to_owned())
            .when(externo, |d| d.child(ico("arrow-up-right", 11.0, v.tenue())))
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("h_{id}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(move |me, _, _, cx| {
                match &url {
                    Some(u) => cx.open_url(u),
                    None => {
                        let aberta = me.molas.get("bio_aberta").is_some_and(|m| m.alvo > 0.5);
                        me.mola("bio_aberta", || crate::mola::Mola::de("smooth", 0.0));
                        me.alvo("bio_aberta", "smooth", if aberta { 0.0 } else { 1.0 });
                    }
                }
                cx.notify();
            }))
    }

    fn tela_artistas(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let tipo_a = self.colecao_ui.tipo_artista;
        let lista = self.vista_artistas();
        let total = self.colecao.as_ref().map_or(0, |c| c.artistas(tipo_a).len());
        let q = self.filtro_de(Tela::Artistas);
        let sub = if q.is_empty() {
            plural(total, tr!("artista"), tr!("artistas"))
        } else {
            format!(
                "{} de {}",
                formatar_num(lista.len() as u64),
                plural(total, tr!("artista"), tr!("artistas"))
            )
        };
        let seg = self.segmentado(
            "tipo_artista",
            &[
                (TipoArtista::Faixa, tr!("Da faixa")),
                (TipoArtista::Album, tr!("Do álbum")),
                (TipoArtista::Todos, tr!("Todos")),
            ],
            tipo_a,
            Acao::MostrarArtistas,
            ds,
        );
        let controles = vec![self.campo_filtro(v).into_any_element(), seg.into_any_element()];
        let topo = self.topo(tr!("Artistas"), sub, controles, p, v);
        let corpo = if lista.is_empty() {
            self.sem_resultado(&q, ds).into_any_element()
        } else {
            let vv = *v;
            let cur = self.cursor_de(Tela::Artistas);
            let acc = v.ac();
            uniform_list(
                "lista_artistas",
                lista.len(),
                ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| {
                        me.linha_artista(tipo_a, lista[i], &mut Desenho { v: &vv, cx })
                            .border_1()
                            .border_color(if cur == Some(i) {
                                acc
                            } else {
                                gpui_kit::transparent_black()
                            })
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("artistas"))
            .size_full()
            .opacity(suave(0.15, 0.9, p))
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(topo)
            .child(div().flex_1().min_h_0().child(corpo))
    }

    fn linha_artista(&mut self, tipo_a: TipoArtista, ai: usize, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div().id(("art", ai));
        };
        let a = &c.artistas(tipo_a)[ai];
        let nome = if a.nome.is_empty() {
            core_library::colecao::artista_desconhecido().to_owned()
        } else {
            a.nome.clone()
        };
        let chave = format!("hr{ai}");
        let h = self.v(&chave, 0.0);
        div()
            .id(("art", ai))
            .w_full()
            .h(px(LINHA_ARTISTA))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.05 * h)))
            .flex()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer()
            .child(self.avatar_de(&a.nome, 44.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.body)
                            .font_weight(peso(600.0))
                            .truncate()
                            .child(nome),
                    )
                    .child(tipo(div(), t().tipo.caption).text_color(v.fraco()).child(format!(
                        "{} · {}",
                        plural(a.albuns.len(), tr!("álbum"), tr!("álbuns")),
                        plural(a.faixas.len(), tr!("faixa"), tr!("faixas"))
                    ))),
            )
            .child(
                div()
                    .relative()
                    .left(px(-6.0 * (1.0 - h)))
                    .opacity(h)
                    .child(ico("chevron-right", 18.0, v.tenue())),
            )
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hr{ai}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .ouvir(move |me, _, w, cx| me.executar(&Acao::AbrirArtista(tipo_a, ai), w, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                ds.cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    if let Some(c) = me.colecao.clone() {
                        let a = &c.artistas(tipo_a)[ai];
                        me.menu_de_faixas(
                            a.nome.clone(),
                            &a.faixas,
                            Some(a.nome.clone()),
                            f32::from(e.position.x),
                            f32::from(e.position.y),
                        );
                        cx.notify();
                    }
                }),
            )
    }

    // ------------------------------------------------------------------ gêneros

    fn tela_generos(&mut self, p: f32, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        let lista = self.vista_generos();
        let total = self.colecao.as_ref().map_or(0, |c| c.generos.len());
        let q = self.filtro_de(Tela::Generos);
        let sub = if q.is_empty() {
            plural(total, tr!("gênero"), tr!("gêneros"))
        } else {
            format!(
                "{} de {}",
                formatar_num(lista.len() as u64),
                plural(total, tr!("gênero"), tr!("gêneros"))
            )
        };
        let controles = vec![self.campo_filtro(v).into_any_element()];
        let topo = self.topo(tr!("Gêneros"), sub, controles, p, v);
        let corpo = if lista.is_empty() {
            self.sem_resultado(&q, ds).into_any_element()
        } else {
            let cols = ((largura + 16.0) / (200.0 + 16.0)).floor().max(2.0) as usize;
            self.colecao_ui.colunas.insert(Tela::Generos, cols);
            let cur = self.cursor_de(Tela::Generos);
            let acc = hsla(v.p.text);
            let w = (largura - 16.0 * (cols as f32 - 1.0)) / cols as f32;
            let linhas = lista.len().div_ceil(cols);
            let vv = *v;
            uniform_list(
                "grade_generos",
                linhas,
                ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|l| {
                        let mut linha = div().w_full().flex().gap(px(16.0)).pb(px(16.0));
                        for i in l * cols..((l + 1) * cols).min(lista.len()) {
                            linha = linha.child(me.ladrilho_genero(
                                lista[i],
                                w,
                                (cur == Some(i)).then_some(acc),
                                &mut Desenho { v: &vv, cx },
                            ));
                        }
                        linha
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("generos"))
            .size_full()
            .opacity(suave(0.15, 0.9, p))
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(topo)
            .child(div().flex_1().min_h_0().child(corpo))
    }

    fn ladrilho_genero(&mut self, gi: usize, w: f32, cursor: Option<Hsla>, ds: &mut Desenho) -> Stateful<Div> {
        let Some(c) = self.colecao.clone() else {
            return div().id(("gen", gi));
        };
        let g = &c.generos[gi];
        let nome = if g.nome.is_empty() {
            core_library::colecao::genero_desconhecido().to_owned()
        } else {
            g.nome.clone()
        };
        let chave = format!("hg{gi}");
        let h = self.v(&chave, 0.0);
        let a = cor_do_nome(&nome, 0.52, 0.11);
        let b = cor_do_nome_girada(&nome, 0.42, 0.10, 35.0);
        let texto = cor::sobre(a);
        // só o desenho sobe: se a área do mouse subisse junto, na beirada de baixo ele sairia dela, o cartão desceria
        // e tudo recomeçaria a cada quadro
        let cartao = div()
            .relative()
            .top(px(-3.0 * h))
            .size_full()
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .overflow_hidden()
            .bg(gpui_kit::linear_gradient(
                135.0,
                gpui_kit::linear_color_stop(hsla(cor::misturar(a, [1.0, 1.0, 1.0, 1.0], 0.08 * h)), 0.0),
                gpui_kit::linear_color_stop(hsla(b), 1.0),
            ))
            .shadow(sombra(if h > 0.3 { 3 } else { 1 }, self.escuro()))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                tipo(div(), t().tipo.headline)
                    .text_color(hsla(texto))
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(nome),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(hsla(com_alfa(texto, 0.8)))
                    .child(format!(
                        "{} · {}",
                        plural(g.albuns.len(), tr!("álbum"), tr!("álbuns")),
                        plural(g.faixas.len(), tr!("faixa"), tr!("faixas"))
                    )),
            )
            .when_some(cursor, |d, c| d.border_2().border_color(c));
        div()
            .id(("gen", gi))
            .w(px(w))
            .rounded(px(t().raio.card))
            .h(px(ALTURA_GENERO))
            .cursor_pointer()
            .child(cartao)
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hg{gi}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .ouvir(move |me, _, w, cx| me.executar(&Acao::AbrirGenero(gi), w, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                ds.cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    if let Some(c) = me.colecao.clone() {
                        let g = &c.generos[gi];
                        me.menu_de_faixas(
                            g.nome.clone(),
                            &g.faixas,
                            None,
                            f32::from(e.position.x),
                            f32::from(e.position.y),
                        );
                        cx.notify();
                    }
                }),
            )
    }

    fn detalhe_genero(&mut self, gi: usize, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div();
        };
        let Some(g) = c.generos.get(gi) else {
            return div();
        };
        let nome = if g.nome.is_empty() {
            core_library::colecao::genero_desconhecido().to_owned()
        } else {
            g.nome.clone()
        };
        let voltar = self.botao_voltar(Tela::Generos.nome(), ds);
        let ids: Vec<i64> = g.faixas.iter().map(|&i| c.faixas[i].id).collect();
        let tocar = self.botao(
            "gen_tocar",
            Some("play"),
            tr!("Tocar"),
            true,
            ds,
            Acao::TocarIds {
                ids: ids.clone(),
                inicio: 0,
                aleatorio: false,
            },
        );
        let aleat = self.botao(
            "gen_aleat",
            Some("shuffle"),
            tr!("Aleatório"),
            false,
            ds,
            Acao::TocarIds {
                ids,
                inicio: 0,
                aleatorio: true,
            },
        );
        let mut albuns = g.albuns.clone();
        c.ordenar_albuns(&mut albuns, OrdemAlbum::Artista);
        let grade = self.grade_simples(&albuns, largura, ds);
        let a = cor_do_nome(&nome, 0.52, 0.11);
        div().size_full().child(
            div()
                .id("det_genero")
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(div().pb(px(18.0)).child(voltar))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(div().size(px(12.0)).rounded_full().bg(hsla(a)))
                                .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(tr!("GÊNERO"))),
                        )
                        .child(tipo(div(), t().tipo.display).child(nome))
                        .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(format!(
                            "{} · {}",
                            plural(g.albuns.len(), tr!("álbum"), tr!("álbuns")),
                            plural(g.faixas.len(), tr!("faixa"), tr!("faixas"))
                        )))
                        .child(
                            div()
                                .mt(px(12.0))
                                .flex()
                                .flex_wrap()
                                .gap(px(10.0))
                                .child(tocar)
                                .child(aleat),
                        ),
                )
                .child(
                    tipo(div(), t().tipo.title2)
                        .mt(px(32.0))
                        .mb(px(16.0))
                        .child(tr!("Álbuns")),
                )
                .child(grade)
                .child(div().h(px(24.0))),
        )
    }

    // ------------------------------------------------------------------ faixas

    fn cabecalho_coluna(
        &mut self,
        col: ColunaFaixa,
        rotulo: &'static str,
        largura: Option<f32>,
        direita: bool,
        ds: &mut Desenho,
    ) -> Stateful<Div> {
        let v = ds.v;
        let ativa = self.colecao_ui.coluna_faixas == col;
        let chave = format!("hcol{}", col.chave());
        let h = self.v(&chave, 0.0);
        let seta = if self.colecao_ui.faixas_desc {
            "arrow-down"
        } else {
            "arrow-up"
        };
        let mut d = tipo(div(), t().tipo.micro)
            .id(("col", col as usize))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .text_color(if ativa {
                v.texto()
            } else {
                cor_mix(v.p.text_faint, v.p.text, 0.6 * h)
            })
            .child(div().min_w_0().truncate().child(rotulo.to_uppercase()))
            .when(ativa, |d| d.child(ico(seta, 12.0, v.ac()).flex_none()));
        d = match largura {
            Some(w) => d.w(px(w)).flex_none(),
            None => d.flex_1().min_w_0(),
        };
        if direita {
            d = d.justify_end();
        }
        d.on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
            me.alvo(&format!("hcol{}", col.chave()), "snappy", if *e { 1.0 } else { 0.0 });
            cx.notify();
        }))
        .on_click(
            ds.cx
                .ouvir(move |me, _, w, cx| me.executar(&Acao::OrdenarFaixas(col), w, cx)),
        )
    }

    pub(crate) fn tela_faixas(&mut self, p: f32, ds: &mut Desenho, largura: f32) -> Div {
        let v = ds.v;
        self.colecao_ui.largura_tabela = largura;
        let lista = self.vista_faixas();
        let total = self.colecao.as_ref().map_or(0, |c| c.faixas.len());
        let q = self.filtro_de(Tela::Faixas);
        let dur: u64 = self
            .colecao
            .as_ref()
            .map_or(0, |c| lista.iter().map(|&i| c.faixas[i].duracao_ms).sum());
        let filtrada = !q.is_empty() || self.colecao_ui.facetas.ativas() > 0;
        let sub = if !filtrada && lista.len() == total {
            format!(
                "{} · {}",
                plural(total, tr!("faixa"), tr!("faixas")),
                duracao_longa(dur)
            )
        } else if !filtrada {
            trf!(
                "{a0} · {a1} repetidas escondidas · {a2}",
                a0 = plural(lista.len(), tr!("faixa"), tr!("faixas")),
                a1 = formatar_num((total - lista.len()) as u64),
                a2 = duracao_longa(dur)
            )
        } else {
            trf!(
                "{a0} de {a1} · {a2}",
                a0 = formatar_num(lista.len() as u64),
                a1 = plural(total, tr!("faixa"), tr!("faixas")),
                a2 = duracao_longa(dur)
            )
        };
        let n_sel = self.colecao_ui.sel.len();
        let sub = if n_sel > 1 {
            trf!(
                "{a0} selecionadas · botão direito age em todas · Esc limpa",
                a0 = formatar_num(n_sel as u64)
            )
        } else {
            sub
        };
        let ids: Rc<Vec<i64>> = Rc::new(
            self.colecao
                .as_ref()
                .map(|c| lista.iter().map(|&i| c.faixas[i].id).collect())
                .unwrap_or_default(),
        );
        let tocar = self.botao(
            "fx_tocar",
            Some("shuffle"),
            tr!("Aleatório"),
            false,
            ds,
            Acao::TocarIds {
                ids: ids.to_vec(),
                inicio: 0,
                aleatorio: true,
            },
        );
        let tocar = if ids.is_empty() {
            Self::desligado("fx_tocar_off", tocar, tr!("Nenhuma faixa com esse filtro")).into_any_element()
        } else {
            tocar.into_any_element()
        };
        let controles = vec![self.campo_filtro(v).into_any_element(), tocar];
        let topo = self.topo(tr!("Faixas"), sub, controles, p, v);
        let pilulas = Self::entrar(self.pilulas_facetas(ds).pb(px(12.0)), 1, p);
        let vista_cfg = self.motor.config();
        let vista_cfg = &vista_cfg.vista;
        let compacta = vista_cfg.faixas_compactas;
        let cabem = colunas_que_cabem(&vista_cfg.colunas_faixas, largura, compacta);
        let visiveis: Vec<_> = COLUNAS
            .iter()
            .copied()
            .filter(|c| cabem.iter().any(|k| k.0 == c.0))
            .collect();
        let cab = div()
            .h(px(32.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .border_b_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.6)))
            .child(div().w(px(28.0)))
            .when(!compacta, |d| d.child(div().w(px(36.0))))
            .child(self.cabecalho_coluna(ColunaFaixa::Titulo, tr!("Título"), None, false, ds));
        let mut cab = cab;
        for &(_, col, rotulo, largura, direita) in &visiveis {
            cab = cab.child(self.cabecalho_coluna(col, i18n::tr(rotulo), largura, direita, ds));
        }
        let cab = div().id("cab_faixas").child(cab).on_mouse_down(
            MouseButton::Right,
            ds.cx.ouvir(|me, e: &MouseDownEvent, _, cx| {
                me.menu_colunas(f32::from(e.position.x), f32::from(e.position.y));
                cx.notify();
            }),
        );
        let corpo = if lista.is_empty() {
            self.sem_resultado(&q, ds).into_any_element()
        } else {
            let vv = *v;
            let lista2 = lista.clone();
            let cur = self.cursor_de(Tela::Faixas);
            let acc = v.ac();
            uniform_list(
                "tabela_faixas",
                lista.len(),
                ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.map(|i| {
                        me.linha_tabela(lista2[i], i, ids.clone(), &mut Desenho { v: &vv, cx })
                            .border_1()
                            .border_color(if cur == Some(i) {
                                acc
                            } else {
                                gpui_kit::transparent_black()
                            })
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("faixas"))
            // o cabeçalho das colunas fica fora da lista: a barra encosta por fora para as colunas não andarem
            .barra_por_fora()
            .size_full()
            .opacity(suave(0.15, 0.9, p))
            .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(topo)
            .child(pilulas)
            .child(Self::entrar(div().child(cab), 1, p))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .pt(px(4.0))
                    .image_cache(self.capas_lru.clone())
                    .child(corpo),
            )
    }

    fn linha_tabela(&mut self, fi: usize, pos: usize, ids: Rc<Vec<i64>>, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let el = self.linha_tabela_base(fi, pos, ids, ds);
        let Some(c) = self.colecao.clone() else { return el };
        let (caminhos, rotulo) = if self.colecao_ui.sel.len() > 1 && self.colecao_ui.sel.contains(&fi) {
            // na ordem da lista, não na do conjunto
            let ordem = self.vista_faixas();
            let v_: Vec<String> = ordem
                .iter()
                .filter(|i| self.colecao_ui.sel.contains(i))
                .map(|&i| c.faixas[i].caminho.clone())
                .collect();
            let n = v_.len();
            (v_, plural(n, tr!("faixa"), tr!("faixas")))
        } else {
            let f = &c.faixas[fi];
            (vec![f.caminho.clone()], f.titulo_ou_arquivo().to_owned())
        };
        self.arrastavel(el, caminhos, rotulo, v)
    }

    fn linha_tabela_base(&mut self, fi: usize, pos: usize, ids: Rc<Vec<i64>>, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div().id(("tf", fi));
        };
        let f = &c.faixas[fi];
        let al = &c.albuns[f.album_idx];
        let esta = self.atual.as_ref().is_some_and(|a| a.id == f.id);
        let selecionada = self.colecao_ui.sel.len() > 1 && self.colecao_ui.sel.contains(&fi);
        let tocando = esta && self.inst.estado == Estado::Tocando;
        let chave = format!("ht{fi}");
        let h = self.v(&chave, 0.0);
        let vista_cfg = self.motor.config();
        let vista_cfg = &vista_cfg.vista;
        let compacta = vista_cfg.faixas_compactas;
        let cabem = colunas_que_cabem(&vista_cfg.colunas_faixas, self.colecao_ui.largura_tabela, compacta);
        // o artista que não coube como coluna vai para baixo do título
        let artista_embaixo = !compacta
            && vista_cfg.colunas_faixas.iter().any(|k| k == "artista")
            && !cabem.iter().any(|c| c.0 == "artista");
        let capa = (!compacta).then(|| self.capa_grade_el(f.capa.as_deref(), 36.0, t().raio.small, ds));
        let estrelas = self
            .estrelas_el(
                SharedString::from(format!("tf_est{fi}")),
                Rc::new(vec![f.caminho.clone()]),
                f.nota,
                13.0,
                0.35 * revelar(h),
                ds,
            )
            .w(px(98.0));
        let mut estrelas = Some(estrelas);
        let num: AnyElement = if tocando {
            ico("audio-lines", 15.0, v.ac()).into_any_element()
        } else if h > 0.5 {
            ico("play", 14.0, v.texto()).into_any_element()
        } else {
            tipo(div(), t().tipo.caption)
                .font_features(tnum())
                .text_color(if esta { v.ac() } else { v.fraco() })
                .child(formatar_num(pos as u64 + 1))
                .into_any_element()
        };
        div()
            .id(("tf", fi))
            .w_full()
            .h(px(if compacta { alvo(LINHA_COMPACTA) } else { LINHA_FAIXA }))
            .px(px(12.0))
            .rounded(px(t().raio.small + 2.0))
            .bg(if selecionada {
                v.ac_a(0.20 + 0.05 * h)
            } else if esta {
                v.ac_a(0.10 + 0.04 * h)
            } else {
                hsla(com_alfa(v.p.text, 0.05 * h))
            })
            .flex()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer()
            .child({
                let ids = ids.clone();
                div()
                    .id(("tf_num", fi))
                    .w(px(28.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .botao_a11y(tr!("Tocar"))
                    .child(num)
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        cx.stop_propagation();
                        me.executar(
                            &Acao::TocarIds {
                                ids: ids.to_vec(),
                                inicio: pos,
                                aleatorio: false,
                            },
                            w,
                            cx,
                        );
                    }))
            })
            .when_some(capa, |d, c| d.child(c))
            .child({
                let titulo = tipo(div(), t().tipo.callout)
                    .min_w_0()
                    .truncate()
                    .font_weight(peso(if esta { 600.0 } else { 500.0 }))
                    .text_color(if esta { v.ac() } else { v.texto() })
                    .child(f.titulo_ou_arquivo().to_owned());
                if artista_embaixo {
                    div().flex_1().min_w_0().flex().flex_col().child(titulo).child(
                        tipo(div(), t().tipo.caption)
                            .min_w_0()
                            .truncate()
                            .text_color(v.fraco())
                            .child(f.artistas_texto()),
                    )
                } else {
                    titulo.flex_1()
                }
            })
            .children(COLUNAS.iter().filter(|c| cabem.iter().any(|k| k.0 == c.0)).map(
                |&(chave, _, _, largura, direita)| -> AnyElement {
                    let fixo = |s: String| {
                        let d = tipo(div(), t().tipo.caption)
                            .w(px(largura.unwrap_or(64.0)))
                            .flex_none()
                            .font_features(tnum())
                            .text_color(v.fraco())
                            .truncate();
                        if direita {
                            d.flex().justify_end().child(s)
                        } else {
                            d.child(s)
                        }
                    };
                    match chave {
                        "artista" => self
                            .celula_link(
                                ("tf_art", pos),
                                f.artistas_texto(),
                                v.fraco(),
                                f.artistas.first().map(|a| Acao::AbrirArtistaDoNome(a.clone())),
                                ds,
                            )
                            .into_any_element(),
                        "album" => self
                            .celula_link(
                                ("tf_alb", pos),
                                al.titulo.clone(),
                                v.fraco(),
                                Some(Acao::AbrirAlbum(f.album_idx)),
                                ds,
                            )
                            .into_any_element(),
                        "ano" => fixo(if f.ano > 0 { f.ano.to_string() } else { "–".into() }).into_any_element(),
                        "qualidade" => fixo(f.qualidade()).into_any_element(),
                        "nota" => estrelas
                            .take()
                            .map_or_else(|| div().into_any_element(), IntoElement::into_any_element),
                        "tocadas" => fixo(formatar_num(u64::from(f.tocada_vezes))).into_any_element(),
                        "adicionada" => fixo(data_curta(f.adicionada_em)).into_any_element(),
                        _ => tipo(div(), t().tipo.callout)
                            .w(px(64.0))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .font_features(tnum())
                            .text_color(v.fraco())
                            .child(tempo(f.duracao_ms as f64 / 1000.0))
                            .into_any_element(),
                    }
                },
            ))
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("ht{fi}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                ds.cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
                    if me.colecao_ui.sel.len() > 1 && me.colecao_ui.sel.contains(&fi) {
                        // na ordem da lista
                        let ordem = me.vista_faixas();
                        let sel: Vec<usize> = ordem
                            .iter()
                            .copied()
                            .filter(|i| me.colecao_ui.sel.contains(i))
                            .collect();
                        let titulo = tr!("Seleção").to_string();
                        me.menu_de_faixas(titulo, &sel, None, x, y);
                    } else {
                        me.menu_da_faixa(fi, Vec::new(), x, y);
                    }
                    cx.notify();
                }),
            )
            .on_click(ds.cx.ouvir(move |me, e: &ClickEvent, w, cx| {
                // Ctrl soma ou tira da seleção, Shift estende desde a última clicada
                let m = e.modifiers();
                if m.control || m.platform {
                    if !me.colecao_ui.sel.remove(&fi) {
                        me.colecao_ui.sel.insert(fi);
                    }
                    me.colecao_ui.ancora = Some(pos);
                    cx.notify();
                    return;
                }
                if m.shift {
                    let ordem = me.vista_faixas();
                    let a = me.colecao_ui.ancora.unwrap_or(pos).min(ordem.len().saturating_sub(1));
                    let (de, ate) = (a.min(pos), a.max(pos));
                    me.colecao_ui.sel = ordem[de..=ate].iter().copied().collect();
                    cx.notify();
                    return;
                }
                me.colecao_ui.sel.clear();
                me.colecao_ui.sel.insert(fi);
                me.colecao_ui.ancora = Some(pos);
                cx.notify();
                // na linha, dois cliques tocam (um clique no número, que vira ▶ no hover, também)
                if e.click_count() >= 2 {
                    me.executar(
                        &Acao::TocarIds {
                            ids: ids.to_vec(),
                            inicio: pos,
                            aleatorio: false,
                        },
                        w,
                        cx,
                    );
                }
            }))
    }

    // ------------------------------------------------------------------ pastas

    fn tela_pastas(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let Some(c) = self.colecao.clone() else {
            return div();
        };
        let atual = self.colecao_ui.pasta_atual.clone();
        // entradas: pastas (caminho, total) e depois faixas (índice)
        let (pastas, faixas): (Vec<(String, usize)>, Vec<usize>) = match &atual {
            None => (
                c.pastas.raizes.iter().map(|r| (r.clone(), c.pastas.total(r))).collect(),
                Vec::new(),
            ),
            Some(d) => (c.pastas.filhas(d), c.pastas.faixas(d).to_vec()),
        };
        let titulo = atual.as_deref().map_or(tr!("Pastas"), nome_da_pasta).to_owned();
        let sub = match &atual {
            None => plural(pastas.len(), tr!("pasta vigiada"), tr!("pastas vigiadas")),
            Some(d) => format!(
                "{} · {}",
                plural(pastas.len(), tr!("pasta"), tr!("pastas")),
                plural(c.pastas.total(d), tr!("faixa"), tr!("faixas"))
            ),
        };
        let mut controles = Vec::new();
        if let Some(d) = &atual {
            let ids: Vec<i64> = c.pastas.faixas_abaixo(d).iter().map(|&i| c.faixas[i].id).collect();
            controles.push(
                self.botao(
                    "pasta_tocar",
                    Some("play"),
                    tr!("Tocar pasta"),
                    true,
                    ds,
                    Acao::TocarIds {
                        ids,
                        inicio: 0,
                        aleatorio: false,
                    },
                )
                .into_any_element(),
            );
        }
        let topo = self.topo(&titulo, sub, controles, p, v);
        // trilha: Pastas › raiz › … › atual
        let mut trilha = div().flex().items_center().gap(px(4.0)).pb(px(14.0)).flex_wrap();
        if let Some(d) = &atual {
            let raiz = c
                .pastas
                .raizes
                .iter()
                .filter(|r| std::path::Path::new(d).starts_with(std::path::Path::new(r.as_str())))
                .max_by_key(|r| r.len())
                .cloned();
            let mut passos: Vec<String> = Vec::new();
            let mut x = Some(std::path::Path::new(d));
            while let Some(pp) = x {
                passos.push(pp.to_string_lossy().to_string());
                if raiz.as_deref() == Some(&*pp.to_string_lossy()) {
                    break;
                }
                x = pp.parent();
            }
            passos.reverse();
            trilha = trilha.child(self.passo_trilha(tr!("Pastas").into(), None, false, 0, ds));
            let n = passos.len();
            for (i, s) in passos.into_iter().enumerate() {
                let nome = if i == 0 {
                    s.clone()
                } else {
                    nome_da_pasta(&s).to_owned()
                };
                trilha = trilha
                    .child(ico("chevron-right", 13.0, v.tenue()))
                    .child(self.passo_trilha(nome, Some(s), i + 1 == n, i + 1, ds));
            }
        }
        let n_pastas = pastas.len();
        let total = n_pastas + faixas.len();
        let ids: Rc<Vec<i64>> = Rc::new(faixas.iter().map(|&i| c.faixas[i].id).collect());
        let pastas = Rc::new(pastas);
        let faixas = Rc::new(faixas);
        let vv = *v;
        let cur = self.cursor_de(Tela::Pastas);
        let acc = v.ac();
        let corpo = uniform_list(
            "lista_pastas",
            total,
            ds.cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                r.map(|i| {
                    let el = if i < n_pastas {
                        let (d, n) = pastas[i].clone();
                        me.linha_pasta(i, d, n, &mut Desenho { v: &vv, cx })
                    } else {
                        let k = i - n_pastas;
                        me.linha_tabela(faixas[k], k, ids.clone(), &mut Desenho { v: &vv, cx })
                    };
                    el.border_1().border_color(if cur == Some(i) {
                        acc
                    } else {
                        gpui_kit::transparent_black()
                    })
                })
                .collect()
            }),
        )
        .track_scroll(&self.rolagem("pastas"))
        .size_full()
        .opacity(suave(0.15, 0.9, p));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(topo)
            .when(atual.is_some(), |d| d.child(trilha))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .image_cache(self.capas_lru.clone())
                    .child(corpo),
            )
    }

    fn passo_trilha(
        &mut self,
        nome: String,
        destino: Option<String>,
        ultimo: bool,
        i: usize,
        ds: &mut Desenho,
    ) -> Stateful<Div> {
        let v = ds.v;
        let chave = format!("htr{i}");
        let h = self.v(&chave, 0.0);
        tipo(div(), t().tipo.caption)
            .id(("trilha", i))
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(t().raio.small))
            .bg(v.ac_a(if ultimo { 0.0 } else { 0.08 * h }))
            .text_color(if ultimo { v.texto() } else { v.fraco() })
            .font_weight(peso(if ultimo { 600.0 } else { 450.0 }))
            // a pasta de agora é só o nome; as de cima são botões
            .when(!ultimo, |d| {
                d.cursor_pointer()
                    .botao_a11y(nome.clone())
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&format!("htr{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                        me.executar(&Acao::AbrirPasta(destino.clone()), w, cx);
                    }))
            })
            .child(nome)
    }

    fn linha_pasta(&mut self, i: usize, dir: String, n: usize, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let chave = format!("hpa{i}");
        let h = self.v(&chave, 0.0);
        let raiz = self.colecao_ui.pasta_atual.is_none();
        let nome = if raiz {
            dir.clone()
        } else {
            nome_da_pasta(&dir).to_owned()
        };
        div()
            .id(("pasta", i))
            .w_full()
            .h(px(LINHA_FAIXA + 8.0))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.05 * h)))
            .flex()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer()
            .child(
                div()
                    .size(px(36.0))
                    .rounded(px(t().raio.small + 2.0))
                    .bg(v.ac_a(0.10 + 0.06 * h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(if raiz { "hard-drive" } else { "folder" }, 17.0, v.ac())),
            )
            .child(
                tipo(div(), t().tipo.body)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(peso(550.0))
                    .child(nome),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.fraco())
                    .font_features(tnum())
                    .child(plural(n, tr!("faixa"), tr!("faixas"))),
            )
            .child(
                div()
                    .relative()
                    .left(px(-6.0 * (1.0 - h)))
                    .opacity(0.3 + 0.7 * h)
                    .child(ico("chevron-right", 18.0, v.tenue())),
            )
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&format!("hpa{i}"), "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click({
                let dir = dir.clone();
                ds.cx
                    .ouvir(move |me, _, w, cx| me.executar(&Acao::AbrirPasta(Some(dir.clone())), w, cx))
            })
            .on_mouse_down(
                MouseButton::Right,
                ds.cx.ouvir(move |me, e: &MouseDownEvent, _, cx| {
                    if let Some(c) = me.colecao.clone() {
                        // tudo que está dentro da pasta, em qualquer nível, na ordem dos caminhos
                        let prefixo = format!("{}{}", dir.trim_end_matches(['\\', '/']), std::path::MAIN_SEPARATOR);
                        let mut fx: Vec<usize> = (0..c.faixas.len())
                            .filter(|&i| c.faixas[i].caminho.starts_with(&prefixo))
                            .collect();
                        fx.sort_by(|&a, &b| c.faixas[a].caminho.cmp(&c.faixas[b].caminho));
                        let nome = nome_da_pasta(&dir).to_owned();
                        me.menu_de_faixas(nome, &fx, None, f32::from(e.position.x), f32::from(e.position.y));
                        cx.notify();
                    }
                }),
            )
    }

    /// Para o roteiro de medida: rola a grade de álbuns até a linha `l`.
    pub(crate) fn rolar_albuns(&mut self, item: usize) {
        self.rolagem("albuns").scroll_to_item(item, ScrollStrategy::Top);
    }
}

fn cor_mix(a: Cor, b: Cor, t: f32) -> Hsla {
    hsla(cor::misturar(a, b, t.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_colunas_saem_na_ordem_e_so_quando_falta_lugar() {
        let todas: Vec<String> = COLUNAS.iter().map(|c| c.0.to_owned()).collect();
        let nomes = |l: f32| -> Vec<&str> { colunas_que_cabem(&todas, l, false).iter().map(|c| c.0).collect() };
        assert_eq!(
            nomes(1600.0),
            COLUNAS.map(|c| c.0),
            "com espaço, todas e na ordem da tabela"
        );
        let media = nomes(800.0);
        assert!(!media.contains(&"qualidade") && media.contains(&"artista"), "{media:?}");
        assert_eq!(nomes(420.0), ["duracao"], "o artista já desceu para baixo do título");
        assert!(nomes(100.0).is_empty(), "o título nunca sai");
        // o que a pessoa não escolheu não aparece
        assert_eq!(colunas_que_cabem(&["ano".to_owned()], 1600.0, true).len(), 1);
    }
}
