//! O menu de contexto de faixas, álbuns e artistas: abre em qualquer tela, um de cada vez.

use crate::app::Casca;

/// Menu de contexto (clique direito) sobre faixas e álbuns.
#[derive(Debug, Clone)]
pub struct MenuCtx {
    pub titulo: String,
    pub ids: Vec<i64>,
    /// a faixa de referência (para "ir para o álbum" e "mostrar na pasta")
    pub faixa: Option<i64>,
    pub artista: Option<String>,
    pub caminho: Option<String>,
    /// linhas da playlist aberta a que o menu se refere ("Tirar desta playlist")
    pub posicoes: Vec<usize>,
    pub x: f32,
    pub y: f32,
}

impl Casca {
    /// Abre o menu de contexto de uma faixa da coleção no ponto (x, y) da janela.
    pub fn menu_da_faixa(&mut self, fi: usize, ids: Vec<i64>, x: f32, y: f32) {
        let Some(f) = self.colecao.as_ref().and_then(|c| c.faixas.get(fi)) else {
            return;
        };
        let artista = f.artistas.first().cloned();
        let ids = if ids.is_empty() { vec![f.id] } else { ids };
        self.menu = Some(MenuCtx {
            titulo: f.titulo_ou_arquivo().to_owned(),
            ids,
            faixa: Some(f.id),
            artista,
            caminho: Some(f.caminho.clone()),
            posicoes: Vec::new(),
            x,
            y,
        });
        self.listas.pagina_menu = false;
        self.listas.menu_extras = false;
        self.alvo("menu_ctx", "snappy", 1.0);
    }

    /// Menu de contexto de um conjunto de faixas (artista, gênero, pasta).
    pub fn menu_de_faixas(&mut self, titulo: String, faixas: &[usize], artista: Option<String>, x: f32, y: f32) {
        let Some(c) = &self.colecao else { return };
        if faixas.is_empty() {
            return;
        }
        let ids: Vec<i64> = faixas.iter().map(|&i| c.faixas[i].id).collect();
        self.menu = Some(MenuCtx {
            titulo,
            ids,
            faixa: None,
            artista,
            caminho: None,
            posicoes: Vec::new(),
            x,
            y,
        });
        self.listas.pagina_menu = false;
        self.listas.menu_extras = false;
        self.alvo("menu_ctx", "snappy", 1.0);
    }

    /// Menu de contexto de um álbum.
    pub fn menu_do_album(&mut self, ai: usize, x: f32, y: f32) {
        let Some(c) = &self.colecao else { return };
        let a = &c.albuns[ai];
        let ids: Vec<i64> = a.faixas.iter().map(|&i| c.faixas[i].id).collect();
        let primeira = a.faixas.first().map(|&i| &c.faixas[i]);
        self.menu = Some(MenuCtx {
            titulo: a.titulo.clone(),
            ids,
            faixa: primeira.map(|f| f.id),
            artista: Some(a.artista.clone()),
            caminho: primeira.map(|f| f.caminho.clone()),
            posicoes: Vec::new(),
            x,
            y,
        });
        self.listas.pagina_menu = false;
        self.listas.menu_extras = false;
        self.alvo("menu_ctx", "snappy", 1.0);
    }

    pub(crate) fn fechar_menu(&mut self) {
        self.listas.pagina_menu = false;
        self.listas.menu_extras = false;
        self.listas.nova_no_menu = false;
        if self.menu.is_some() {
            self.menu = None;
            self.alvo("menu_ctx", "snappy", 0.0);
        }
    }
}

impl Casca {
    pub(crate) fn fechar_menu_ctx(&mut self) {
        self.menu = None;
        self.listas.pagina_menu = false;
        self.listas.menu_extras = false;
        self.listas.nova_no_menu = false;
        self.alvo("menu_ctx", "snappy", 0.0);
    }
}
