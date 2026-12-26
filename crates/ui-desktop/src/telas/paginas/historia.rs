//! Retorno R9, item 24: "Sobre o álbum", a história curta do álbum (Wikipédia, achada pelo MusicBrainz
//! e pelo Wikidata). Buscada quando a página do álbum abre, uma vez por álbum; sem fonte, nada aparece.

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::rc::Rc;

use engine::historia::Historia;
use gpui_kit::Context;

use crate::app::Casca;

impl Casca {
    /// A história de um álbum, se já chegou. Pede à rede na primeira vez (fora da interface).
    pub fn historia_do_album(&mut self, artista: &str, album: &str, cx: &mut Context<Self>) -> Option<Rc<Historia>> {
        if artista.trim().is_empty() || album.trim().is_empty() || !self.motor.config().servicos.imagens_de_artistas {
            return None;
        }
        let chave = format!("{artista}\u{1f}{album}");
        if let Some(h) = self.paginas.historias.get(&chave) {
            return h.clone();
        }
        if let Some(h) = engine::historia::guardada(&self.motor, artista, album) {
            let h = Rc::new(h);
            self.paginas.historias.insert(chave, Some(h.clone()));
            return Some(h);
        }
        self.paginas.historias.insert(chave.clone(), None);
        let motor = self.motor.clone();
        let (ar, al) = (artista.to_owned(), album.to_owned());
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { engine::historia::buscar(&motor, &ar, &al) })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(h) => {
                        me.paginas.historias.insert(chave, Some(Rc::new(h)));
                    }
                    Err(e) => {
                        tracing::debug!(erro = %e, "história do álbum");
                        // sem rede: tenta de novo na próxima vez que uma página abrir. Esquecer já aqui fazia o
                        // quadro seguinte pedir outra vez, sem parar, enquanto a página estivesse aberta
                        me.paginas.historias_sem_rede.push(chave);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        None
    }
}
