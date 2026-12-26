//! A tela "Trazer do Spotify": os passos no Exportify, a prévia única e o andamento, com as dúvidas para conferir.
//! A mesma tela traz uma playlist do YouTube: o começo é o campo do link, e o resto é igual.

use crate::registro_ui::Ouvir as _;
use std::sync::atomic::Ordering;
use std::time::Duration;

use engine::spotify::{
    ALBUNS, Baixar, CURTIDAS, Fonte, HISTORICO, ItemSpotify, LIMITES, Linha as LinhaSpotify, Ritmo, SituacaoSpotify,
};

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::colecao::desenho::plural;
use crate::telas::playlists::desenho::LINHA_PLAYLIST;
use crate::telas::slsk::bytes;
use crate::telas::slsk::desenho::AMBAR;
use crate::telas::spotify::{AcaoSpotify, Fase, botoes_do_exportify};

/// Largura da coluna.
const LARGURA: f32 = 720.0;
/// Passo das animações contínuas (a espera e a leitura).
const TIQUE: Duration = Duration::from_millis(50);

fn s(a: AcaoSpotify) -> Acao {
    Acao::Spotify(a)
}

fn num(n: usize) -> String {
    formatar_num(n as u64)
}

/// O que a linha da prévia é: ícone e nome.
fn nome_da_linha(l: &LinhaSpotify) -> (&'static str, String) {
    match l.chave.as_str() {
        CURTIDAS => ("heart", tr!("Músicas curtidas → Amei").to_owned()),
        ALBUNS => ("disc-3", tr!("Álbuns salvos → Lista de desejos").to_owned()),
        _ => ("list-music", l.nome.clone()),
    }
}

fn frase_do_ritmo(r: Ritmo, andando: usize) -> (&'static str, &'static str) {
    match r {
        Ritmo::Vazia if andando > 0 => ("download", tr!("Baixando as últimas")),
        Ritmo::Vazia => ("circle-check", tr!("Nada esperando para baixar")),
        Ritmo::Pausada => ("pause", tr!("Downloads do Spotify em pausa")),
        Ritmo::SemEsteira => (
            "circle-alert",
            tr!("A Esteira está desligada: é ela que baixa as músicas"),
        ),
        Ritmo::SemConexao => ("radio", tr!("Esperando a conexão com o Soulseek")),
        Ritmo::SemEspaco => (
            "circle-alert",
            tr!("Pouco espaço no disco: libere um pouco para continuar"),
        ),
        Ritmo::Amanha => ("history", tr!("O limite de hoje acabou. Amanhã continua sozinho.")),
        Ritmo::Andando => ("download", tr!("Baixando aos poucos, as curtidas primeiro")),
    }
}

/// "Artista · Álbum · 3:42", sem o que faltar.
fn descrever(artista: &str, album: &str, ms: u64) -> String {
    let mut p: Vec<String> = [artista, album]
        .iter()
        .filter(|x| !x.is_empty())
        .map(|x| (*x).to_owned())
        .collect();
    if ms > 0 {
        p.push(tempo(ms as f64 / 1000.0));
    }
    p.join(" · ")
}

/// Título e explicação, um em cima do outro.
fn par(titulo: String, sub: &str, v: &V) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(tipo(div(), t().tipo.body).font_weight(peso(560.0)).child(titulo))
        .when(!sub.is_empty(), |d| {
            d.child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .child(sub.to_owned()),
            )
        })
}

/// O que uma linha da prévia mostra.
struct LinhaPrevia<'a> {
    chave: &'a str,
    icone: &'static str,
    nome: &'a str,
    sub: String,
    total: usize,
}

impl Casca {
    pub(crate) fn tela_spotify(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        self.spotify_ao_mostrar(ds.cx);
        let fase = self.spotify.fase();
        let youtube = self.spotify.youtube && fase != Fase::Andamento;
        let topo = Self::cabecalho(
            if youtube {
                tr!("Trazer do YouTube")
            } else {
                tr!("Trazer do Spotify")
            },
            match fase {
                Fase::Inicio | Fase::Lendo if youtube => tr!(
                    "Uma playlist do YouTube ou do YouTube Music vem para cá. O que você já tem entra na hora, e \
                     o resto vem pela Esteira."
                ),
                Fase::Inicio | Fase::Lendo => {
                    tr!("Suas curtidas, playlists e álbuns salvos vêm para cá. O que você já tem entra na hora.")
                }
                Fase::Previa => tr!("Confira o que vem. Nada muda antes de você confirmar."),
                Fase::Andamento => tr!("As playlists se completam sozinhas conforme as músicas chegam."),
            },
            v,
        );
        let k = self.v("spotify_fase", 1.0).clamp(0.0, 1.0);
        let corpo = match fase {
            _ if self.spotify.quadro.is_none() => div(),
            Fase::Inicio if youtube => self.youtube_passos(p, ds),
            Fase::Inicio => self.spotify_passos(p, ds),
            Fase::Lendo => self.spotify_lendo(ds),
            Fase::Previa => self.spotify_previa_vista(p, ds),
            Fase::Andamento => self.spotify_andamento_vista(p, ds),
        };
        // o botão da prévia fica à vista, com qualquer número de playlists
        let pe = (fase == Fase::Previa).then(|| self.spotify_previa_pe(ds));
        let rola = div()
            .id("spotify_rola")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.spotify.rolagem)
            .child(
                div()
                    .w_full()
                    .max_w(px(LARGURA))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .pb(px(48.0))
                    .child(Self::entrar(topo, 0, p))
                    .child(corpo.opacity(suave(0.0, 0.9, k)).mt(px(10.0 * (1.0 - k)))),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(rola)
            .children(pe.map(|x| x.opacity(suave(0.2, 0.9, k))))
    }

    fn cartao_spotify_caixa(v: &V) -> Div {
        div()
            .p(px(20.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
    }

    /// Botão pequeno com id dinâmico.
    fn pilula_spotify(
        &mut self,
        chave: String,
        icone: &'static str,
        nome: &str,
        acao: AcaoSpotify,
        ds: &mut Desenho,
    ) -> Stateful<Div> {
        let v = ds.v;
        let hk = format!("h_{chave}");
        let h = self.v(&hk, 0.0);
        tipo(div(), t().tipo.caption)
            .id(SharedString::from(chave))
            .h(px(28.0))
            .px(px(11.0))
            .rounded_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .font_weight(peso(600.0))
            .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.10 * h)))
            .border_1()
            .border_color(hsla(cor::misturar(v.p.outline, v.acento, 0.5 * h)))
            .child(ico(icone, 13.0, if h > 0.5 { v.ac() } else { v.fraco() }))
            .botao_a11y(nome.to_owned())
            .child(nome.to_owned())
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(move |me, _, w, cx| me.executar(&s(acao.clone()), w, cx)))
    }

    // ------------------------------------------------------------------ os passos

    fn spotify_passos(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let (comecar, exportar) = botoes_do_exportify(i18n::atual());
        let abrir = self.botao(
            "sp_exportify",
            Some("external-link"),
            tr!("Abrir o Exportify"),
            true,
            ds,
            s(AcaoSpotify::Exportify),
        );
        let passo = |n: usize, titulo: &str, texto: String, extra: Option<AnyElement>| {
            div()
                .flex()
                .gap(px(14.0))
                .child(
                    tipo(div(), t().tipo.callout)
                        .size(px(28.0))
                        .flex_none()
                        .rounded_full()
                        .bg(v.ac_a(0.14))
                        .text_color(v.ac())
                        .font_weight(peso(700.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(n.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pt(px(3.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            tipo(div(), t().tipo.body)
                                .font_weight(peso(600.0))
                                .child(titulo.to_owned()),
                        )
                        .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(texto))
                        .when_some(extra, |d, e| d.child(div().pt(px(8.0)).flex().child(e))),
                )
        };
        // a espera respira devagar, para a pessoa ver que a tela está olhando
        let pulso = if self.aparencia.reduzido {
            1.0
        } else {
            self.agendar_tique(TIQUE, ds.cx);
            pulso_lento()
        };
        let espera = tipo(div(), t().tipo.callout)
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_color(v.ac())
            .child(div().size(px(8.0)).rounded_full().bg(v.ac_a(0.35 + 0.65 * pulso)))
            .child(tr!("Esperando o arquivo na pasta Downloads…"));
        let passos = Self::cartao_spotify_caixa(v)
            .gap(px(22.0))
            .child(passo(
                1,
                tr!("Abra o Exportify no navegador"),
                tr!(
                    "É um site gratuito de outras pessoas, de código aberto. Você entra pela página do próprio \
                     Spotify, e o Audiophile não vê a sua senha."
                )
                .to_owned(),
                Some(abrir.into_any_element()),
            ))
            .child(passo(
                2,
                tr!("Exporte tudo"),
                trf!(
                    "Clique em “{a0}”, entre com o Spotify e depois clique em “{a1}”. Com muitas playlists, pode \
                     levar alguns minutos.",
                    a0 = comecar,
                    a1 = exportar
                ),
                None,
            ))
            .child(passo(
                3,
                tr!("Volte para cá"),
                tr!("O arquivo é reconhecido sozinho assim que o download termina.").to_owned(),
                Some(espera.into_any_element()),
            ));

        let escolher = self.botao(
            "sp_escolher",
            Some("folder-open"),
            tr!("Escolher arquivo"),
            false,
            ds,
            s(AcaoSpotify::Escolher),
        );
        let soltar = div()
            .id("sp_soltar")
            .px(px(20.0))
            .py(px(18.0))
            .rounded(px(t().raio.card))
            .border_1()
            .border_dashed()
            .border_color(hsla(v.p.outline))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(ico("upload", 20.0, v.fraco()))
            .child(par(
                tr!("Já tem o arquivo? Solte aqui").into(),
                tr!("Serve o .zip ou um .csv do Exportify, e o .zip que o próprio Spotify manda"),
                v,
            ))
            .child(escolher)
            .drag_over::<gpui_kit::ExternalPaths>({
                let acento = v.acento;
                move |d, _, _, _| d.border_color(hsla(acento)).bg(hsla(com_alfa(acento, 0.08)))
            })
            .on_drop(ds.cx.ouvir(|me, p: &gpui_kit::ExternalPaths, w, cx| {
                if let Some(a) = p.paths().first() {
                    me.executar(&s(AcaoSpotify::Ler(a.clone())), w, cx);
                }
            }));
        let erro = self.erro_spotify();

        let pedir = self.botao(
            "sp_dados",
            Some("external-link"),
            tr!("Pedir ao Spotify"),
            false,
            ds,
            s(AcaoSpotify::DadosDaConta),
        );
        let historico = div()
            .px(px(20.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(ico("history", 20.0, v.fraco()))
            .child(par(
                tr!("Quer também o que você já ouviu?").into(),
                tr!(
                    "É opcional. Peça o histórico ao Spotify: ele chega por e-mail em alguns dias, e você solta o \
                     .zip aqui."
                ),
                v,
            ))
            .child(pedir);
        let voltar = self.voltar_ao_andamento(ds);
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .children(voltar.map(|b| div().flex().child(b)))
            .children(erro)
            .child(Self::entrar(passos, 1, p))
            .child(Self::entrar(div().child(soltar), 2, p))
            .child(Self::entrar(historico, 3, p))
    }

    /// O erro da última leitura, em vermelho.
    fn erro_spotify(&self) -> Option<Div> {
        self.spotify.erro.clone().map(|e| {
            let c = crate::acesso_ui::tom(t().tom_erro);
            tipo(div(), t().tipo.callout)
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(t().raio.medium))
                .bg(hsla(com_alfa(t().tom_erro, 0.10)))
                .text_color(c)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(ico("circle-alert", 15.0, c))
                .child(div().flex_1().min_w_0().child(e))
        })
    }

    /// Só quando já trouxe alguma coisa antes.
    fn voltar_ao_andamento(&mut self, ds: &mut Desenho) -> Option<Stateful<Div>> {
        (self.spotify.outro && self.spotify.trouxe()).then(|| {
            self.botao(
                "sp_voltar",
                Some("arrow-left"),
                tr!("Voltar ao andamento"),
                false,
                ds,
                s(AcaoSpotify::Cancelar),
            )
        })
    }

    /// O link de playlist da aba Plugins trouxe o máximo que ele mostra. Pedir só essas, ou trazer a playlist
    /// inteira pela tela de trazer (o Enter).
    pub(crate) fn dialogo_playlist_grande(
        &mut self,
        link: &str,
        nome: &str,
        n: usize,
        youtube: bool,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        use crate::telas::catalogo::AcaoCatalogo;
        let titulo = trf!("Esta playlist pode ter mais de {a0} músicas", a0 = num(n));
        let texto = if youtube {
            trf!(
                "Por aqui, só as {a0} primeiras de “{a1}” viram pedidos. Para ter a playlist inteira, traga do \
                 YouTube: ela é criada aqui e se completa conforme as músicas chegam.",
                a0 = num(n),
                a1 = nome
            )
        } else {
            trf!(
                "O link do Spotify mostra só as {a0} primeiras de “{a1}”. Para ter a playlist inteira, traga do \
                 Spotify pelo Exportify: ela é criada aqui com todas as músicas.",
                a0 = num(n),
                a1 = nome
            )
        };
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            ds,
            Acao::Lista(crate::telas::playlists::AcaoLista::Fechar),
        );
        let so = trf!("Pedir só as {a0}", a0 = num(n));
        let so = self.botao_dialogo(
            "dlg_so",
            &so,
            Estilo::Secundario,
            ds,
            Acao::Catalogo(AcaoCatalogo::PedirPlaylist(link.to_owned())),
        );
        let trazer = self.botao_dialogo(
            "dlg_ok",
            if youtube {
                tr!("Trazer do YouTube")
            } else {
                tr!("Trazer do Spotify")
            },
            Estilo::Primario,
            ds,
            Acao::Lista(crate::telas::playlists::AcaoLista::Confirmar),
        );
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(
                        div()
                            .size(px(44.0))
                            .flex_none()
                            .rounded_full()
                            .bg(v.ac_a(0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico("list-music", 20.0, v.ac())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(tipo(div(), t().tipo.headline).child(titulo))
                            .child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(texto)),
                    ),
            )
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .flex_wrap()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(cancelar)
                    .child(so)
                    .child(trazer),
            )
    }

    /// O começo do YouTube: o campo do link e o que acontece com ele.
    fn youtube_passos(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let campo = self.campo(&self.spotify.link_youtube.clone(), None, v);
        let ler = self.botao(
            "yt_ler",
            Some("arrow-right"),
            tr!("Ler a playlist"),
            true,
            ds,
            s(AcaoSpotify::LerYouTube),
        );
        let link = Self::cartao_spotify_caixa(v)
            .gap(px(14.0))
            .child(par(
                tr!("Cole o link da playlist").into(),
                tr!("Ela precisa ser pública ou não listada. Serve o link do YouTube e o do YouTube Music. Para trazer várias, cole todos os links juntos."),
                v,
            ))
            .child(div().flex().items_center().gap(px(10.0)).child(campo).child(ler));
        let como = |icone: &'static str, titulo: &str, texto: &str| {
            div()
                .flex()
                .gap(px(14.0))
                .child(div().pt(px(2.0)).child(ico(icone, 18.0, v.fraco())))
                .child(par(titulo.into(), texto, v))
        };
        let explica = div()
            .px(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(como(
                "list-music",
                tr!("Só a lista de músicas"),
                tr!(
                    "O Audiophile lê os nomes da playlist e nunca baixa o áudio do YouTube. O que faltar é pedido \
                     pela Esteira, como qualquer pedido."
                ),
            ))
            .child(como(
                "scan-search",
                tr!("Títulos de vídeo são bagunçados"),
                tr!(
                    "O artista e a música saem do título de cada vídeo. Quando não dá para ter certeza, a música \
                     vai para você conferir antes de entrar."
                ),
            ))
            .child(como(
                "refresh-cw",
                tr!("Trazer de novo atualiza"),
                tr!("A mesma playlist trazida outra vez ganha só as músicas novas, sem repetir nada."),
            ));
        let voltar = self.voltar_ao_andamento(ds);
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .children(voltar.map(|b| div().flex().child(b)))
            .children(self.erro_spotify())
            .child(Self::entrar(link, 1, p))
            .child(Self::entrar(explica, 2, p))
    }

    fn spotify_lendo(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let (feitos, total) = self
            .spotify
            .lendo
            .as_ref()
            .map_or((0, 0), |x| (x.0.load(Ordering::Relaxed), x.1.load(Ordering::Relaxed)));
        self.agendar_tique(TIQUE, ds.cx);
        let youtube = self.spotify.youtube;
        let texto = if total > 0 {
            trf!(
                "Comparando com a sua coleção: {a0} de {a1} faixas",
                a0 = num(feitos),
                a1 = num(total)
            )
        } else if youtube {
            tr!("Lendo a lista de músicas da playlist").to_owned()
        } else {
            tr!("Abrindo o arquivo").to_owned()
        };
        let parar = self.botao(
            "sp_parar",
            Some("x"),
            tr!("Cancelar"),
            false,
            ds,
            s(AcaoSpotify::Cancelar),
        );
        let texto = match self.spotify.links_total {
            n if youtube && n > 1 => format!(
                "{} · {texto}",
                trf!("Playlist {a0} de {a1}", a0 = n - self.spotify.links.len(), a1 = n)
            ),
            _ => texto,
        };
        Self::cartao_spotify_caixa(v).pb(px(56.0)).child(Self::vazio_slsk(
            "",
            if youtube {
                tr!("Lendo a playlist do YouTube")
            } else {
                tr!("Lendo o que veio do Spotify")
            },
            &texto,
            true,
            Some(parar.into_any_element()),
            v,
        ))
    }

    // ------------------------------------------------------------------ a prévia

    fn numero_spotify(valor: String, rotulo: &str, sub: Option<(String, Hsla)>, v: &V) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .p(px(14.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(tipo(div(), t().tipo.title2).font_features(tnum()).child(valor))
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.fraco())
                    .child(rotulo.to_owned()),
            )
            .children(sub.map(|(x, c)| tipo(div(), t().tipo.caption).text_color(c).child(x)))
    }

    /// Uma linha da prévia, marcada ou não.
    fn linha_previa(&mut self, n: usize, l: LinhaPrevia, ds: &mut Desenho) -> Stateful<Div> {
        let LinhaPrevia {
            chave,
            icone,
            nome,
            sub,
            total,
        } = l;
        let v = ds.v;
        let k0 = if self.spotify.trazer.contains(chave) { 1.0 } else { 0.0 };
        let (hk, mk) = (format!("h_sp_l{n}"), format!("k_sp_l{n}"));
        let h = self.v(&hk, 0.0);
        self.alvo(&mk, "snappy", k0);
        let k = self.v(&mk, k0).clamp(0.0, 1.0);
        let acao = s(AcaoSpotify::Linha(chave.to_owned()));
        div()
            .id(("sp_linha", n))
            .flex_none()
            .px(px(12.0))
            .py(px(9.0))
            .rounded(px(t().raio.medium))
            .bg(hsla(com_alfa(v.p.text, 0.045 * h)))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .child(
                div()
                    .size(px(20.0))
                    .flex_none()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(hsla(cor::misturar(v.p.text_faint, v.acento, k)))
                    .bg(v.ac_a(k))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().opacity(k).child(ico("check", 13.0, V::h(v.sobre)))),
            )
            .child(ico(icone, 16.0, v.fraco()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        tipo(div(), t().tipo.body)
                            .font_weight(peso(560.0))
                            .truncate()
                            .child(nome.to_owned()),
                    )
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .truncate()
                            .child(sub),
                    ),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_none()
                    .font_features(tnum())
                    .text_color(v.fraco())
                    .child(num(total)),
            )
            .botao_a11y(nome.to_owned())
            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(ds.cx.ouvir(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    fn limites_spotify(&mut self, id: &'static str, atual: usize, ds: &mut Desenho) -> Div {
        const NOMES: [(&str, &str); 4] = [("", "50"), ("", "100"), ("", "200"), ("", "500")];
        let i = LIMITES.iter().position(|x| *x == atual).unwrap_or(1);
        let acoes = LIMITES.iter().map(|x| s(AcaoSpotify::Limite(*x))).collect();
        self.segmentos(id, &NOMES, i, 60.0, acoes, ds)
    }

    fn linha_ajuste(titulo: String, sub: &str, controle: impl IntoElement, v: &V) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(par(titulo, sub, v))
            .child(div().flex_none().child(controle))
    }

    fn spotify_previa_vista(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let Some(pr) = self.spotify.previa.clone() else {
            return div();
        };
        let c = self.spotify.conta;
        let mut numeros =
            div()
                .flex()
                .gap(px(10.0))
                .child(Self::numero_spotify(num(c.tem), tr!("já na coleção"), None, v));
        if c.conferir > 0 {
            numeros = numeros.child(Self::numero_spotify(num(c.conferir), tr!("para conferir"), None, v));
        }
        let livre = pr.livre.map(|l| {
            let tom = if l > c.bytes {
                v.tenue()
            } else {
                crate::acesso_ui::tom(AMBAR)
            };
            (trf!("{a0} livres no disco", a0 = bytes(l)), tom)
        });
        let espaco = if c.bytes == 0 {
            "0".into()
        } else {
            format!("≈ {}", bytes(c.bytes))
        };
        let numeros = numeros
            .child(Self::numero_spotify(num(c.falta), tr!("faltam"), None, v))
            .child(Self::numero_spotify(espaco, tr!("para baixar"), livre, v));

        let mut lista = div().flex().flex_col();
        let mut playlists = 0;
        for (n, l) in pr.linhas.iter().enumerate() {
            let (icone, nome) = nome_da_linha(l);
            playlists += usize::from(l.chave != CURTIDAS && l.chave != ALBUNS);
            let mut partes = vec![trf!("{a0} na coleção", a0 = num(l.tem))];
            if l.conferir > 0 {
                partes.push(trf!("{a0} para conferir", a0 = num(l.conferir)));
            }
            if l.falta == 1 {
                partes.push(tr!("falta 1").to_owned());
            } else if l.falta > 0 {
                partes.push(trf!("faltam {a0}", a0 = num(l.falta)));
            }
            if l.apagada {
                partes.push(tr!("você apagou esta playlist aqui").to_owned());
            }
            lista = lista.child(self.linha_previa(
                n,
                LinhaPrevia {
                    chave: &l.chave,
                    icone,
                    nome: &nome,
                    sub: partes.join(" · "),
                    total: l.itens.len(),
                },
                ds,
            ));
        }
        if pr.ouvidas() > 0 {
            lista = lista.child(self.linha_previa(
                pr.linhas.len(),
                LinhaPrevia {
                    chave: HISTORICO,
                    icone: "history",
                    nome: tr!("O que você já ouviu → Histórico"),
                    sub: tr!("Entra marcado como vindo do Spotify e não vai para o Last.fm").to_owned(),
                    total: pr.ouvidas(),
                },
                ds,
            ));
        }
        let sem_nome = pr.fonte == Fonte::Exportify && playlists > 0;
        let youtube = pr.fonte == Fonte::YouTube;
        let lista = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(Self::cartao_spotify_caixa(v).p(px(8.0)).child(lista))
            .when(sem_nome, |d| {
                d.child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(tr!(
                    "O Exportify troca o nome das playlists por minúsculas. Depois você pode renomear."
                )))
            })
            .when(youtube, |d| {
                d.child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(tr!(
                    "Os nomes saíram do título de cada vídeo. O que ficou em dúvida você confere depois, no andamento."
                )))
            });

        let (escolhas, opcoes): (&[Baixar], &[(&'static str, &'static str)]) = if youtube {
            (
                &[Baixar::Tudo, Baixar::Nada],
                &[("", tr!("Tudo")), ("", tr!("Nada agora"))],
            )
        } else {
            (
                &[Baixar::Tudo, Baixar::SoCurtidas, Baixar::Nada],
                &[("", tr!("Tudo")), ("", tr!("Só as curtidas")), ("", tr!("Nada agora"))],
            )
        };
        let i = escolhas.iter().position(|x| *x == self.spotify.baixar).unwrap_or(0);
        let acoes = escolhas.iter().map(|x| s(AcaoSpotify::Baixar(*x))).collect();
        let quais = self.segmentos("sp_baixar", opcoes, i, 140.0, acoes, ds);
        let sub_dias = match c.baixar.div_ceil(self.spotify.limite.max(1)) {
            0 => String::new(),
            1 => tr!("Tudo cabe num dia só").to_owned(),
            n => trf!("Leva cerca de {a0} dias. Dá para pausar quando quiser.", a0 = num(n)),
        };
        let limites = self.limites_spotify("sp_limite", self.spotify.limite, ds);
        let mut ajustes = Self::cartao_spotify_caixa(v).gap(px(16.0)).child(Self::linha_ajuste(
            tr!("Baixar o que falta").into(),
            if youtube {
                tr!("Pela Esteira, na ordem da playlist")
            } else {
                tr!("Pela Esteira, com as curtidas primeiro")
            },
            quais,
            v,
        ));
        if c.baixar > 0 {
            ajustes = ajustes.child(Self::linha_ajuste(tr!("Músicas por dia").into(), &sub_dias, limites, v));
        }

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(Self::entrar(numeros, 1, p))
            .child(Self::entrar(ajustes, 2, p))
            .child(Self::entrar(lista, 3, p))
    }

    fn spotify_previa_pe(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let ocupado = self.spotify.aplicando;
        let cancelar = self.botao(
            "sp_cancelar",
            None,
            tr!("Cancelar"),
            false,
            ds,
            s(AcaoSpotify::Cancelar),
        );
        let trazer = self.botao(
            "sp_trazer",
            Some("check"),
            if ocupado {
                tr!("Um instante…")
            } else {
                tr!("Trazer para o Audiophile")
            },
            true,
            ds,
            s(AcaoSpotify::Aplicar),
        );
        let trazer = if self.spotify.trazer.is_empty() {
            Self::desligado("sp_trazer_off", trazer, tr!("Marque pelo menos uma linha")).into_any_element()
        } else {
            trazer.opacity(if ocupado { 0.5 } else { 1.0 }).into_any_element()
        };
        div()
            .flex_none()
            .w_full()
            .max_w(px(LARGURA))
            .pt(px(12.0))
            .border_t_1()
            .border_color(v.borda())
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(px(10.0))
            .child(cancelar)
            .child(trazer)
    }

    // ------------------------------------------------------------------ o andamento

    fn spotify_andamento_vista(&mut self, p: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let Some(q) = &self.spotify.quadro else {
            return div();
        };
        let (a, fila, ritmo) = (q.andamento, q.fila, q.ritmo);
        let duvidas = q.conferir.clone();
        self.alvo("sp_barra", "smooth", a.tem as f32 / a.total.max(1) as f32);
        let k = self.v("sp_barra", 0.0).clamp(0.0, 1.0);
        let (icone, frase) = frase_do_ritmo(ritmo, a.andando);
        let atencao = matches!(ritmo, Ritmo::SemEsteira | Ritmo::SemEspaco);

        let mut contas = Vec::new();
        if a.na_fila > 0 {
            contas.push(trf!("{a0} na fila", a0 = num(a.na_fila)));
        }
        if a.andando > 0 {
            contas.push(trf!("{a0} baixando", a0 = num(a.andando)));
        }
        if a.desejos > 0 {
            contas.push(trf!("{a0} na lista de desejos", a0 = num(a.desejos)));
        }
        if a.hoje > 0 {
            contas.push(trf!("{a0} pedidas hoje", a0 = num(a.hoje)));
        }
        // o ritmo das buscas: devagar de propósito, e quanto tempo isso dá
        let vez = self.motor.soulseek_vez().unwrap_or_default();
        let buscas = a.buscas_na_fila + a.buscando;
        let paradas = vez.pausada || self.slsk.buscas_paradas;
        let ritmo_buscas = (buscas > 0 && ritmo != Ritmo::SemEsteira).then(|| {
            if paradas {
                return tr!("Buscas pausadas: o Soulseek parou de responder às suas buscas. Sigo sozinho quando uma busca sua voltar a achar algo.").to_owned();
            }
            let min = (if vez.intervalo_s == 0 { engine::rede::INTERVALO_PADRAO_S } else { vez.intervalo_s })
                .div_ceil(60);
            let tempo = engine::rede::tempo_das_buscas(buscas, vez.intervalo_s);
            trf!(
                "Uma busca a cada {n} min, devagar de propósito para a sua conta do Soulseek não ser bloqueada: {tempo} para o resto.",
                n = min,
                tempo = texto_duracao(tempo)
            )
        });
        let situacao = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico(
                        icone,
                        15.0,
                        if atencao { crate::acesso_ui::tom(AMBAR) } else { v.ac() },
                    ))
                    .child(frase),
            )
            .when(!contas.is_empty(), |d| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .pl(px(23.0))
                        .text_color(v.tenue())
                        .child(contas.join(" · ")),
                )
            })
            .when_some(ritmo_buscas, |d, r| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .pl(px(23.0))
                        .text_color(if paradas {
                            crate::acesso_ui::tom(AMBAR)
                        } else {
                            v.tenue()
                        })
                        .child(r),
                )
            });
        let mut cartao = Self::cartao_spotify_caixa(v)
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .child(tipo(div(), t().tipo.title2).font_features(tnum()).child(num(a.tem)))
                    .child(
                        tipo(div(), t().tipo.body)
                            .text_color(v.fraco())
                            .child(trf!("de {a0} já na coleção", a0 = num(a.total))),
                    ),
            )
            .child(
                div()
                    .h(px(8.0))
                    .w_full()
                    .rounded_full()
                    .bg(hsla(com_alfa(v.p.text, 0.08)))
                    .child(div().h_full().w(gpui_kit::relative(k)).rounded_full().bg(v.ac())),
            )
            .child(situacao);
        if ritmo == Ritmo::SemEsteira {
            let b = self.botao(
                "sp_ligar",
                Some("workflow"),
                tr!("Ligar a Esteira"),
                true,
                ds,
                s(AcaoSpotify::ConfigEsteira),
            );
            cartao = cartao.child(div().flex().child(b));
        } else if a.na_fila > 0 {
            let limites = self.limites_spotify("sp_limite2", fila.limite, ds);
            let (ic, nome) = if fila.pausada {
                ("play", tr!("Continuar"))
            } else {
                ("pause", tr!("Pausar"))
            };
            let pausar = self.botao(
                "sp_pausar",
                Some(ic),
                nome,
                fila.pausada,
                ds,
                s(AcaoSpotify::Pausar(!fila.pausada)),
            );
            let dias = a.na_fila.div_ceil(fila.limite.max(1));
            let sub = if dias > 1 {
                trf!("Faltam cerca de {a0} dias", a0 = num(dias))
            } else {
                String::new()
            };
            cartao = cartao
                .child(Self::linha_ajuste(tr!("Músicas por dia").into(), &sub, limites, v))
                .child(div().flex().child(pausar));
        }

        // o que pede a pessoa
        let mut avisos: Vec<Div> = Vec::new();
        if a.escolher > 0 {
            let b = self.botao(
                "sp_esteira",
                Some("workflow"),
                tr!("Abrir a Esteira"),
                false,
                ds,
                Acao::Ir(Tela::Esteira),
            );
            avisos.push(Self::linha_ajuste(
                trf!("Esperando a sua escolha: {a0}", a0 = num(a.escolher)),
                tr!("A Esteira achou mais de uma versão"),
                b,
                v,
            ));
        }
        if a.nao_achados > 0 {
            let b = self.botao(
                "sp_denovo",
                Some("refresh-cw"),
                tr!("Tentar de novo"),
                false,
                ds,
                s(AcaoSpotify::TentarDeNovo),
            );
            avisos.push(Self::linha_ajuste(
                trf!("Não achadas: {a0}", a0 = num(a.nao_achados)),
                tr!("No Soulseek muda quem está ligado: eu tento de novo sozinho daqui a uma semana"),
                b,
                v,
            ));
        }
        let avisos = (!avisos.is_empty()).then(|| Self::cartao_spotify_caixa(v).gap(px(16.0)).children(avisos));

        let conferir = (!duvidas.is_empty()).then(|| {
            let mut lista = Self::cartao_spotify_caixa(v).p(px(8.0));
            for i in &duvidas {
                lista = lista.child(self.duvida_spotify(i, ds));
            }
            let massa = (a.conferir > 1).then(|| {
                let d = div().flex().flex_none().flex_wrap().gap(px(8.0));
                if self.spotify.decidindo {
                    return d.child(Self::girando(18.0, v));
                }
                d.child(self.botao(
                    "sp_todas_baixar",
                    Some("download"),
                    tr!("Baixar todas"),
                    false,
                    ds,
                    s(AcaoSpotify::DecidirTodas(false)),
                ))
                .child(self.botao(
                    "sp_todas_sugeridas",
                    Some("check"),
                    tr!("Ficar com as sugeridas"),
                    false,
                    ds,
                    s(AcaoSpotify::DecidirTodas(true)),
                ))
            });
            let restam = a.conferir.saturating_sub(duvidas.len());
            let mais = (restam > 0).then(|| {
                tipo(div(), t().tipo.caption)
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_color(v.tenue())
                    .child(trf!("Mais {a0} aparecem conforme você responde", a0 = num(restam)))
            });
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(tipo(div(), t().tipo.headline).child(trf!("Para conferir: {a0}", a0 = num(a.conferir))))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .text_color(v.fraco())
                                .child(tr!("Parecem as mesmas, mas não deu para ter certeza. Qual é a certa?")),
                        ),
                )
                .children(massa)
                .child(lista.children(mais))
        });
        let ver = self.botao(
            "sp_playlists",
            Some("library"),
            tr!("Ver as playlists"),
            false,
            ds,
            Acao::Ir(Tela::Playlists),
        );
        let outro = self.botao(
            "sp_outro",
            Some("refresh-cw"),
            tr!("Trazer outro arquivo"),
            false,
            ds,
            s(AcaoSpotify::OutroArquivo),
        );
        let youtube = self.botao(
            "sp_youtube",
            Some("link"),
            tr!("Trazer do YouTube"),
            false,
            ds,
            s(AcaoSpotify::AbrirYouTube(None)),
        );
        let pe = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .child(ver)
                    .child(outro)
                    .child(youtube),
            )
            .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(tr!(
                "Trazer de novo só acrescenta o que é novo. O que você mudou aqui fica."
            )));
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(Self::entrar(cartao, 1, p))
            .children(avisos.map(|x| Self::entrar(x, 2, p)))
            // o que espera a pessoa vem antes do que ela pode fazer depois
            .children(conferir.map(|x| Self::entrar(x, 3, p)))
            .child(Self::entrar(pe, 4, p))
    }

    /// Uma dúvida: a faixa do Spotify, as parecidas da coleção e as respostas.
    fn duvida_spotify(&mut self, i: &ItemSpotify, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let col = self.colecao.clone();
        let id = i.id;
        let resposta = |caminho, baixar| AcaoSpotify::Decidir { id, caminho, baixar };
        let nenhuma = self.pilula_spotify(
            format!("sp_baixa{id}"),
            "download",
            tr!("Nenhuma, baixar"),
            resposta(None, true),
            ds,
        );
        let fora = self.pilula_spotify(
            format!("sp_fora{id}"),
            "x",
            tr!("Deixar de fora"),
            resposta(None, false),
            ds,
        );
        let mut d = div().p(px(12.0)).flex().flex_col().gap(px(8.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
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
                                .child(i.titulo.clone()),
                        )
                        .child(
                            tipo(div(), t().tipo.caption)
                                .text_color(v.fraco())
                                .truncate()
                                .child(descrever(&i.artistas.join(", "), &i.album, i.duracao_ms)),
                        ),
                )
                .child(nenhuma)
                .child(fora),
        );
        for (n, cam) in i.candidatos.iter().enumerate() {
            let f = col
                .as_ref()
                .and_then(|c| c.indice_do_caminho(cam).map(|fi| (c, &c.faixas[fi])));
            let (titulo, sub) = match f {
                Some((c, f)) => (
                    f.titulo_ou_arquivo().to_owned(),
                    descrever(&f.artistas_texto(), &c.albuns[f.album_idx].titulo, f.duracao_ms),
                ),
                None => (cam.clone(), String::new()),
            };
            let esta = self.pilula_spotify(
                format!("sp_e{id}_{n}"),
                "check",
                tr!("É esta"),
                resposta(Some(cam.clone()), false),
                ds,
            );
            d = d.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(t().raio.medium))
                    .bg(hsla(v.p.surface_raised))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(ico("disc-3", 15.0, v.fraco()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(tipo(div(), t().tipo.callout).truncate().child(titulo))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .text_color(v.tenue())
                                    .truncate()
                                    .child(sub),
                            ),
                    )
                    .child(esta),
            );
        }
        d
    }

    // ------------------------------------------------------------------ fora da tela

    /// Uma faixa do Spotify que a playlist ainda espera: apagada, sem ações.
    pub(crate) fn linha_que_falta(&mut self, n: usize, i: &ItemSpotify, ds: &mut Desenho) -> Stateful<Div> {
        let v = ds.v;
        let capa = self.capa_grade_el(None, 36.0, t().raio.small, ds);
        let estado = if i.situacao == SituacaoSpotify::Conferir {
            tr!("Para conferir")
        } else if !i.pedido.is_empty() {
            tr!("Pedida")
        } else if i.baixar {
            tr!("Na fila")
        } else {
            tr!("Falta")
        };
        let dur = if i.duracao_ms > 0 {
            tempo(i.duracao_ms as f64 / 1000.0)
        } else {
            String::new()
        };
        div()
            .id(("pl_falta", n))
            .w_full()
            .h(px(LINHA_PLAYLIST))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .opacity(0.55)
            .child(div().w(px(14.0)))
            .child(
                div()
                    .w(px(28.0))
                    .flex()
                    .justify_center()
                    .child(ico("download", 14.0, v.fraco())),
            )
            .child(capa)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(tipo(div(), t().tipo.body).truncate().child(i.titulo.clone()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.fraco())
                            .truncate()
                            .child(i.artistas.join(", ")),
                    ),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .text_color(v.fraco())
                    .truncate()
                    .child(i.album.clone()),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .w(px(98.0))
                    .text_color(v.fraco())
                    .truncate()
                    .child(estado),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .w(px(56.0))
                    .flex()
                    .justify_end()
                    .font_features(tnum())
                    .text_color(v.fraco())
                    .child(dur),
            )
            .child(div().w(px(28.0)))
    }

    /// O selo no topo da playlist; leva ao andamento.
    pub(crate) fn selo_que_faltam(&mut self, n: usize, ds: &mut Desenho) -> Stateful<Div> {
        let texto = trf!("Esperando {a0} do Spotify", a0 = plural(n, tr!("faixa"), tr!("faixas")));
        self.pilula_spotify("pl_do_spotify".into(), "download", &texto, AcaoSpotify::Abrir, ds)
    }
}

/// "cerca de 3 horas", "cerca de 4 dias": o tempo que as buscas que faltam levam.
fn texto_duracao(d: std::time::Duration) -> String {
    let horas = d.as_secs().div_ceil(3600);
    if horas <= 1 {
        tr!("menos de uma hora").to_owned()
    } else if horas < 48 {
        trf!("cerca de {n} horas", n = horas)
    } else {
        trf!("cerca de {n} dias", n = horas.div_ceil(24))
    }
}
