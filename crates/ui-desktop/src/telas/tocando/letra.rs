//! A letra da faixa que toca: ler (ao lado, tags, banco), pedir e acompanhar.

use crate::app::Casca;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use core_meta::letras::{Letra, Origem};
use gpui_kit::Context;
use gpui_kit::ScrollHandle;
use std::rc::Rc;
use std::time::Instant;

/// A letra da faixa que toca: o texto, a rolagem e o pedido em andamento.
#[derive(Default)]
pub struct LetraUi {
    /// caminho da faixa a que a letra pertence, e a letra (se houver)
    pub atual: Option<(String, LetraCarregada)>,
    pub rolagem: ScrollHandle,
    /// rolou a letra na mão: para de seguir até este instante
    pub manual_ate: Option<Instant>,
    /// letra pedida ao LRCLIB para esta faixa (a tela diz "procurando")
    pub pedida: Option<(String, std::time::Instant)>,
    /// o LRCLIB disse que esta faixa é instrumental
    pub instrumental: Option<String>,
}

/// A letra da faixa atual: `None` enquanto lê ou quando não há.
pub type LetraCarregada = Option<Rc<(Letra, Origem)>>;

impl Casca {
    /// Lê a letra da faixa atual fora da linha da interface (`.lrc` ao lado, depois as tags).
    pub fn carregar_letra(&mut self, cx: &mut Context<Self>) {
        let Some(caminho) = self.atual.as_ref().map(|a| a.caminho.clone()) else {
            self.letra.atual = None;
            return;
        };
        if self.letra.atual.as_ref().is_some_and(|(c, _)| *c == caminho) {
            return;
        }
        self.letra.atual = Some((caminho.clone(), None));
        self.letra.manual_ate = None;
        self.letra
            .rolagem
            .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(0.0)));
        if let Some(m) = self.molas.get_mut("letra_y") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(0.0);
        }
        cx.tarefa(async move |this, cx| {
            let c2 = caminho.clone();
            let lida = cx
                .background_executor()
                .rodar(async move { core_meta::letras::ler(std::path::Path::new(&c2)) })
                .await;
            let _ = this.update(cx, |me, cx| {
                if me.letra.atual.as_ref().is_some_and(|(c, _)| *c == caminho) {
                    // a simples das tags perde para uma sincronizada guardada (o `.lrc` ao lado vence tudo)
                    let lida = match lida {
                        Some((l, core_meta::letras::Origem::Tags)) if !l.sincronizada() => {
                            match me.letra_do_banco_ou_pedir(&caminho) {
                                Some(g) if g.0.sincronizada() => Some(g),
                                _ => Some((l, core_meta::letras::Origem::Tags)),
                            }
                        }
                        // nem no arquivo nem ao lado: a baixada, ou um pedido ao LRCLIB
                        lida => lida.or_else(|| me.letra_do_banco_ou_pedir(&caminho)),
                    };
                    let lida = lida.map(|(l, o)| (me.palavras_ou_pedir(&caminho, l), o));
                    me.letra.atual = Some((caminho, lida.map(Rc::new)));
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Casca {
    /// Letra que não está no arquivo nem ao lado: a baixada (do banco), ou um pedido ao LRCLIB.
    /// Devolve o que achou no banco; se pediu, marca `letra_pedida`.
    pub fn letra_do_banco_ou_pedir(
        &mut self,
        caminho: &str,
    ) -> Option<(core_meta::letras::Letra, core_meta::letras::Origem)> {
        use core_meta::letras::{Letra, Origem, interpretar};
        if let Some(g) = self.motor.letra_online(caminho) {
            if g.achou {
                if let Some(l) = g.sincronizada.as_deref().and_then(interpretar) {
                    return Some((l, Origem::Lrclib));
                }
                if let Some(t) = g.simples {
                    return Some((Letra::Simples(t.lines().map(str::to_owned).collect()), Origem::Lrclib));
                }
                if g.instrumental {
                    self.letra.instrumental = Some(caminho.to_owned());
                }
                return None;
            }
            // já tentou há pouco e não tinha
            let trinta_dias = 30 * 24 * 3600;
            if g.quando > crate::telas::playlists::agora_s() - trinta_dias {
                return None;
            }
        }
        if !self.motor.config().servicos.baixar_letras {
            return None;
        }
        let a = self.atual.as_ref().filter(|a| a.caminho == caminho)?;
        if a.titulo.is_empty() || a.artistas.trim_matches(';').is_empty() {
            return None;
        }
        self.motor.pedir(engine::fundo::Pedido::Letra(para_procurar(a)));
        self.letra.pedida = Some((caminho.to_owned(), std::time::Instant::now()));
        None
    }

    /// A letra por linha com o tempo das palavras que o app guardou, ou um pedido dele ao LRCLIB: a letra já aparece, e
    /// as palavras entram quando chegarem.
    fn palavras_ou_pedir(&self, caminho: &str, mut l: Letra) -> Letra {
        if l.sincronizada()
            && !l.rica()
            && !self.motor.com_palavras(caminho, &mut l)
            && self.motor.palavras_devidas(caminho)
            && let Some(a) = self.atual.as_ref().filter(|a| a.caminho == caminho)
            && !a.titulo.is_empty()
            && !a.artistas.trim_matches(';').is_empty()
        {
            self.motor.pedir(engine::fundo::Pedido::Palavras(para_procurar(a)));
        }
        l
    }
}

/// O que a procura precisa saber da faixa que toca.
fn para_procurar(a: &core_store::ParaTocar) -> core_store::servicos::FaixaSemLetra {
    core_store::servicos::FaixaSemLetra {
        caminho: a.caminho.clone(),
        titulo: a.titulo.clone(),
        artistas: a.artistas.clone(),
        album: a.album.clone(),
        duracao_ms: a.duracao_ms,
    }
}
