//! Cache de capas com limite (LRU) para as grades da coleção.
//!
//! O cache padrão do GPUI guarda toda imagem já vista até o fim do app: rolar por 1.900 álbuns deixaria
//! ~1.900 texturas na memória. Este guarda as `max` usadas mais recentemente e devolve as outras à GPU
//! (`drop_image`). Uma miniatura de grade tem 256 px: ~256 KB decodificada, então 320 delas são ~80 MB
//! no pior caso, e uma tela cheia usa umas 30.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use gpui_kit::{App, ImageCache, ImageCacheError, ImageCacheItem, RenderImage, Resource, Window};

pub struct CapasLru {
    itens: HashMap<u64, (ImageCacheItem, u64)>,
    relogio: u64,
    max: usize,
}

impl CapasLru {
    pub fn novo(max: usize) -> Self {
        Self {
            itens: HashMap::new(),
            relogio: 0,
            max: max.max(8),
        }
    }

    pub fn len(&self) -> usize {
        self.itens.len()
    }
}

/// Qual chave sai quando o cache passa do limite: a de uso mais antigo.
pub fn mais_antiga<'a>(usos: impl Iterator<Item = (&'a u64, u64)>) -> Option<u64> {
    usos.min_by_key(|(_, uso)| *uso).map(|(k, _)| *k)
}

impl ImageCache for CapasLru {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let mut h = DefaultHasher::new();
        resource.hash(&mut h);
        let chave = h.finish();
        self.relogio += 1;
        let agora = self.relogio;
        if !self.itens.contains_key(&chave) {
            while self.itens.len() >= self.max {
                let Some(velha) = mais_antiga(self.itens.iter().map(|(k, (_, u))| (k, *u))) else {
                    break;
                };
                if let Some((item, _)) = self.itens.remove(&velha)
                    && let Some(Ok(img)) = item.get()
                {
                    cx.drop_image(img, Some(window));
                }
            }
            self.itens.insert(chave, (ImageCacheItem::new(resource, cx), agora));
        }
        let (item, uso) = self.itens.get_mut(&chave)?;
        *uso = agora;
        item.use_image(window)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sai_a_de_uso_mais_antigo() {
        let usos = [(1u64, 30u64), (2, 10), (3, 20)];
        assert_eq!(mais_antiga(usos.iter().map(|(k, u)| (k, *u))), Some(2));
        assert_eq!(mais_antiga(std::iter::empty()), None);
        assert_eq!(CapasLru::novo(2).max, 8, "limite mínimo");
    }
}
