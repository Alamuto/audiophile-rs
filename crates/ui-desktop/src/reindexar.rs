//! A coleção foi relida: o que estava aberto por posição passa a apontar para a mesma coisa na nova.
//!
//! As abas, o "voltar", as abas fechadas e a seleção guardam posições em `Colecao`. Uma varredura que acha
//! música (ou capa) refaz a coleção em outra ordem, e a aba aberta passava a mostrar outro álbum.

use std::collections::HashMap;

use core_library::colecao::{Colecao, TipoArtista};

use crate::abas::{Abas, Lugar};
use crate::app::Detalhe;

/// Da coleção velha para a nova.
pub struct Mapa<'a> {
    velha: &'a Colecao,
    nova: &'a Colecao,
    /// id da faixa → posição na nova
    por_id: &'a HashMap<i64, usize>,
}

impl<'a> Mapa<'a> {
    pub fn novo(velha: &'a Colecao, nova: &'a Colecao, por_id: &'a HashMap<i64, usize>) -> Self {
        Mapa { velha, nova, por_id }
    }

    pub fn faixa(&self, i: usize) -> Option<usize> {
        self.por_id.get(&self.velha.faixas.get(i)?.id).copied()
    }

    /// Pela chave do álbum; se ela mudou (etiqueta corrigida), o álbum onde as faixas dele estão agora.
    fn album(&self, i: usize) -> Option<usize> {
        let a = self.velha.albuns.get(i)?;
        self.nova.albuns.iter().position(|b| b.chave == a.chave).or_else(|| {
            a.faixas
                .iter()
                .find_map(|f| self.faixa(*f))
                .map(|f| self.nova.faixas[f].album_idx)
        })
    }

    fn artista(&self, t: TipoArtista, i: usize) -> Option<usize> {
        let a = self.velha.artistas(t).get(i)?;
        self.nova.artistas(t).iter().position(|b| b.nome == a.nome)
    }

    fn genero(&self, i: usize) -> Option<usize> {
        let g = self.velha.generos.get(i)?;
        self.nova.generos.iter().position(|b| b.nome == g.nome)
    }

    /// O mesmo detalhe na coleção nova; `None` se o que ele mostrava saiu da coleção.
    pub fn detalhe(&self, d: Detalhe) -> Option<Detalhe> {
        match d {
            Detalhe::Album(i) => self.album(i).map(Detalhe::Album),
            Detalhe::Artista(t, i) => self.artista(t, i).map(|i| Detalhe::Artista(t, i)),
            Detalhe::Genero(i) => self.genero(i).map(Detalhe::Genero),
            Detalhe::Faixa(i) => self.faixa(i).map(Detalhe::Faixa),
        }
    }

    /// O que saiu da coleção deixa a aba na lista por baixo do detalhe.
    fn lugar(&self, l: &mut Lugar) {
        l.detalhe = l.detalhe.and_then(|d| self.detalhe(d));
    }

    pub fn abas(&self, abas: &mut Abas) {
        for a in abas.lista.iter_mut().chain(&mut abas.fechadas) {
            self.lugar(&mut a.lugar);
            // um "voltar" para o que não existe mais não leva a lugar nenhum
            a.atras.retain_mut(|l| {
                let tinha = l.detalhe.is_some();
                self.lugar(l);
                l.detalhe.is_some() || !tinha
            });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::app::Tela;
    use core_store::LinhaColecao;

    fn linha(id: i64, artista: &str, album: &str, genero: &str) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: format!("D:/m/{artista}/{album}/{id}.flac"),
            titulo: format!("Faixa {id}"),
            artistas: artista.into(),
            artistas_album: artista.into(),
            album: album.into(),
            chave_album: format!("{artista}|{album}"),
            generos: genero.into(),
            formato: "FLAC".into(),
            ..Default::default()
        }
    }

    fn colecao(l: Vec<LinhaColecao>) -> (Colecao, HashMap<i64, usize>) {
        let c = Colecao::montar(l, &[], &[], &["D:/m".into()]);
        let por_id = c.faixas.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
        (c, por_id)
    }

    fn em(d: Detalhe) -> Lugar {
        Lugar {
            tela: Tela::Albuns,
            detalhe: Some(d),
            playlist: None,
        }
    }

    /// O nome do que o detalhe mostra, para comparar antes e depois.
    fn nome(c: &Colecao, d: Detalhe) -> String {
        match d {
            Detalhe::Album(i) => c.albuns[i].titulo.clone(),
            Detalhe::Artista(t, i) => c.artistas(t)[i].nome.clone(),
            Detalhe::Genero(i) => c.generos[i].nome.clone(),
            Detalhe::Faixa(i) => c.faixas[i].titulo.clone(),
        }
    }

    #[test]
    fn a_aba_aberta_continua_no_mesmo_album_quando_chega_musica() {
        let velhas = vec![
            linha(10, "Mina", "Tintarella", "Pop"),
            linha(20, "Zé", "Zunido", "Samba"),
        ];
        let (velha, _) = colecao(velhas.clone());
        // a varredura achou música que entra antes, em todas as listas
        let mut novas = vec![linha(30, "Abba", "Arrival", "Disco"), linha(31, "Beto", "Baile", "Axé")];
        novas.extend(velhas);
        let (nova, por_id) = colecao(novas);

        let i_de = |c: &Colecao, n: &str| c.albuns.iter().position(|a| a.titulo == n).unwrap();
        let i = i_de(&velha, "Zunido");
        assert_ne!(i, i_de(&nova, "Zunido"), "a amostra precisa mudar a posição");

        let t = TipoArtista::Faixa;
        let todos = [
            Detalhe::Album(i),
            Detalhe::Artista(t, velha.artistas(t).iter().position(|a| a.nome == "Zé").unwrap()),
            Detalhe::Genero(velha.generos.iter().position(|g| g.nome == "Samba").unwrap()),
            Detalhe::Faixa(velha.faixas.iter().position(|f| f.id == 20).unwrap()),
        ];
        let mut abas = Abas::default();
        for d in todos {
            abas.abrir(em(d));
        }
        abas.lista[0].atras = vec![Lugar::de(Tela::Inicio), em(todos[0])];
        let fechada = abas.lista.last().unwrap().clone();
        abas.fechadas.push(fechada);
        let antes: Vec<_> = abas
            .lista
            .iter()
            .filter_map(|a| a.lugar.detalhe)
            .map(|d| nome(&velha, d))
            .collect();

        Mapa::novo(&velha, &nova, &por_id).abas(&mut abas);

        let depois: Vec<_> = abas
            .lista
            .iter()
            .filter_map(|a| a.lugar.detalhe)
            .map(|d| nome(&nova, d))
            .collect();
        assert_eq!(antes, depois);
        assert_eq!(antes.len(), 4);
        assert_eq!(nome(&nova, abas.lista[0].atras[1].detalhe.unwrap()), "Zunido");
        assert_eq!(nome(&nova, abas.fechadas[0].lugar.detalhe.unwrap()), "Faixa 20");
    }

    #[test]
    fn o_que_saiu_fecha_e_o_album_renomeado_e_achado_pelas_faixas() {
        let (velha, _) = colecao(vec![linha(1, "A", "Um", "x"), linha(2, "B", "Dois", "x")]);
        let (nova, por_id) = colecao(vec![linha(2, "B", "Dois (corrigido)", "x")]);
        let m = Mapa::novo(&velha, &nova, &por_id);
        let i = |n: &str| velha.albuns.iter().position(|a| a.titulo == n).unwrap();
        assert_eq!(m.detalhe(Detalhe::Album(i("Dois"))), Some(Detalhe::Album(0)));
        assert_eq!(m.detalhe(Detalhe::Album(i("Um"))), None);

        let mut abas = Abas::default();
        abas.abrir(em(Detalhe::Album(i("Um"))));
        abas.lista[3].atras = vec![em(Detalhe::Album(i("Um"))), Lugar::de(Tela::Albuns)];
        m.abas(&mut abas);
        assert_eq!(abas.lista[3].lugar, Lugar::de(Tela::Albuns));
        assert_eq!(abas.lista[3].atras, [Lugar::de(Tela::Albuns)]);
    }
}
