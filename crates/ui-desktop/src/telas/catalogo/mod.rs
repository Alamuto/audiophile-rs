//! O catálogo de fora na tela Buscar: procurar artistas e álbuns que ainda não estão na coleção, guardar para
//! depois, acompanhar artistas e trazer uma música por link.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use core_meta::links;
use core_pipeline::busca::Tipo;
use engine::salvos::{Achados, Album, Artista, Salvos};
use gpui_kit::Context;
use i18n::{tr, trf};

use crate::app::{Acao, Casca};
use crate::telas::slsk::plural;

/// Quanto esperar a pessoa parar de digitar.
const PAUSA: Duration = Duration::from_millis(600);
/// De quanto em quanto tempo ver se há artista para conferir.
const RONDA: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoCatalogo {
    /// Traz a música (ou o álbum) do link.
    Link(String),
    /// Pede uma por uma as músicas de um link de playlist (as que o link mostra).
    PedirPlaylist(String),
    /// Traz o que está escrito na busca (`true`: uma faixa).
    Trazer(String, bool),
    Pedir(Album),
    Guardar(Album),
    Acompanhar(Artista),
    /// Tira uma novidade da lista.
    Dispensar(String),
    TentarDeNovo,
}

#[derive(Default)]
pub struct CatalogoUi {
    pub q: String,
    pub achados: Option<Result<Rc<Achados>, String>>,
    pub salvos: Option<Rc<Salvos>>,
    /// O que já foi pedido daqui (a consulta).
    pub pedidos: HashSet<String>,
    conferido: Option<Instant>,
}

pub fn acao(a: AcaoCatalogo) -> Acao {
    Acao::Catalogo(a)
}

impl Casca {
    pub fn salvos(&mut self) -> Rc<Salvos> {
        self.catalogo_ui
            .salvos
            .get_or_insert_with(|| Rc::new(self.motor.salvos()))
            .clone()
    }

    /// Procura `q` no catálogo quando a pessoa para de digitar. Chamado ao desenhar a aba.
    fn catalogo_procurar(&mut self, q: &str, cx: &mut Context<Self>) {
        if self.catalogo_ui.q == q {
            return;
        }
        q.clone_into(&mut self.catalogo_ui.q);
        self.catalogo_ui.achados = None;
        let (motor, q) = (self.motor.clone(), q.to_owned());
        cx.tarefa(async move |this, cx| {
            cx.background_executor().timer(PAUSA).await;
            let vale = this.update(cx, |me, _| me.catalogo_ui.q == q).unwrap_or(false);
            if !vale {
                return;
            }
            let q2 = q.clone();
            let r = cx
                .background_executor()
                .rodar(async move { motor.procurar_no_catalogo(&q2) })
                .await;
            let _ = this.update(cx, |me, cx| {
                if me.catalogo_ui.q == q {
                    me.catalogo_ui.achados = Some(r.map(Rc::new));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// De hora em hora, vê se algum artista acompanhado tem disco novo (cada um, uma vez por dia).
    pub fn catalogo_ronda(&mut self, cx: &mut Context<Self>) {
        if self.catalogo_ui.conferido.is_some_and(|t| t.elapsed() < RONDA) {
            return;
        }
        self.catalogo_ui.conferido = Some(Instant::now());
        if !self.salvos().artistas.is_empty() {
            self.catalogo_novidades(cx);
        }
    }

    fn catalogo_novidades(&mut self, cx: &mut Context<Self>) {
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let novos: Vec<(String, String)> = cx
                .background_executor()
                .rodar(async move {
                    // as novas entram no começo da lista
                    let n = motor.conferir_novidades();
                    let v = motor.salvos().novidades.into_iter().take(n);
                    v.map(|a| (a.grupo, format!("{} · {}", a.artista, a.titulo))).collect()
                })
                .await;
            let n = novos.len();
            let _ = this.update(cx, |me, cx| {
                me.catalogo_ui.salvos = None;
                if n > 0 {
                    me.notificar_discos(novos);
                    me.avisar(
                        trf!(
                            "{a0} de quem você acompanha: veja em Buscar",
                            a0 = plural(n, tr!("disco novo"), tr!("discos novos"))
                        ),
                        false,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn catalogo_mexer(&mut self, f: impl FnOnce(&mut Salvos)) {
        if let Err(e) = self.motor.mexer_salvos(f) {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
        }
        self.catalogo_ui.salvos = None;
    }

    fn catalogo_pediu(&mut self, titulo: &str) {
        self.avisar(
            trf!("“{titulo}” pedido: a esteira busca e baixa", titulo = titulo),
            false,
        );
    }

    pub fn executar_catalogo(&mut self, a: &AcaoCatalogo, cx: &mut Context<Self>) {
        match a {
            AcaoCatalogo::Link(l) => self.pedir_link(l, cx),
            AcaoCatalogo::PedirPlaylist(l) => self.pedir_playlist(l, 0, cx),
            AcaoCatalogo::Trazer(q, faixa) => {
                let tipo = if *faixa { Tipo::Faixa } else { Tipo::Album };
                if self.esteira_pedir(q.clone(), tipo, true, cx) {
                    self.lembrar_busca(q);
                    self.catalogo_pediu(q);
                }
            }
            AcaoCatalogo::Pedir(al) => {
                if self.esteira_pedir(al.consulta(), Tipo::Album, true, cx) {
                    self.catalogo_ui.pedidos.insert(al.consulta());
                    self.catalogo_pediu(&al.titulo);
                }
            }
            AcaoCatalogo::Guardar(al) => self.catalogo_mexer(|s| {
                if s.tem_album(&al.grupo) {
                    s.albuns.retain(|x| x.grupo != al.grupo);
                } else {
                    s.albuns.insert(0, al.clone());
                }
            }),
            AcaoCatalogo::Acompanhar(ar) => {
                let entra = !self.salvos().tem_artista(&ar.mbid);
                self.catalogo_mexer(|s| {
                    if entra {
                        s.artistas.push(ar.clone());
                    } else {
                        s.artistas.retain(|x| x.mbid != ar.mbid);
                        s.novidades.retain(|x| x.artista != ar.nome);
                    }
                });
                if entra {
                    self.avisar(trf!("Aviso quando sair disco novo de {nome}", nome = ar.nome), false);
                    self.catalogo_novidades(cx);
                }
            }
            AcaoCatalogo::Dispensar(g) => self.catalogo_mexer(|s| s.novidades.retain(|x| &x.grupo != g)),
            AcaoCatalogo::TentarDeNovo => self.catalogo_ui.q.clear(),
        }
        cx.notify();
    }

    /// Pede o que está num link; o que ele é se descobre já dentro do pedido. Uma playlist do Spotify ou do
    /// YouTube é lida antes: se o link pode não mostrar a playlist toda, a pessoa escolhe o que fazer.
    pub fn pedir_link(&mut self, link: &str, cx: &mut Context<Self>) {
        if links::e_playlist_legivel(link) {
            self.ler_playlist_do_link(link, cx);
            return;
        }
        if crate::telas::procurar::e_playlist(link) {
            self.recusar(crate::telas::procurar::aviso_de_playlist());
            return;
        }
        let link = core_meta::links::limpar(link);
        if self.esteira_pedir(link, Tipo::Album, true, cx) {
            self.avisar(tr!("Link recebido: vendo que música é"), false);
            self.ir(crate::app::Tela::Esteira);
        }
    }

    fn ler_playlist_do_link(&mut self, link: &str, cx: &mut Context<Self>) {
        let link = links::limpar(link);
        self.avisar(tr!("Lendo a playlist…"), false);
        cx.tarefa(async move |this, cx| {
            let l = link.clone();
            let r = cx
                .background_executor()
                .rodar(async move { links::ver_playlist(&l) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.depois_de_ler_playlist(link, r, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// O que fazer com a playlist lida do link (separado para a bancada e os testes chamarem sem rede).
    pub fn depois_de_ler_playlist(
        &mut self,
        link: String,
        r: core_meta::http::Res<Option<(links::ListaDoLink, Option<usize>)>>,
        cx: &mut Context<Self>,
    ) {
        match r {
            Err(e) => self.avisar(
                trf!(
                    "Não consegui ler esta playlist: {e}",
                    e = i18n::traduzir(&e.to_string())
                ),
                true,
            ),
            Ok(None) => self.recusar(crate::telas::procurar::aviso_de_playlist()),
            Ok(Some((l, Some(n)))) => {
                let youtube = core_meta::youtube::e_playlist(&link);
                self.abrir_dialogo_simples(crate::dialogos::Dialogo::PlaylistGrande {
                    link,
                    nome: l.titulo,
                    n,
                    youtube,
                });
            }
            Ok(Some((l, None))) => self.pedir_playlist(&link, l.faixas.len(), cx),
        }
    }

    fn pedir_playlist(&mut self, link: &str, n: usize, cx: &mut Context<Self>) {
        if self.esteira_pedir(link.to_owned(), Tipo::Album, true, cx) {
            let texto = if n > 0 {
                trf!("Pedindo as {a0} músicas da playlist", a0 = n)
            } else {
                tr!("Pedindo as músicas da playlist").to_owned()
            };
            self.avisar(texto, false);
            self.ir(crate::app::Tela::Esteira);
        }
    }

    /// Pede o link da área de transferência.
    pub fn colar_link(&mut self, cx: &mut Context<Self>) {
        let t = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        match t.split_whitespace().find(|p| core_pipeline::esteira::e_link(p)) {
            Some(l) => self.pedir_link(l, cx),
            None => self.recusar(tr!("Copie o link de uma música ou de um álbum e tente de novo")),
        }
    }
}
