//! O feed do Descobrir (R7.5): uma faixa por álbum, as menos ouvidas antes, misturadas por uma semente.
//! É a sua coleção vista como num feed de prévias: o que está esquecido aparece, o que você já ouve muito
//! fica para o fim. Sem serviço de fora.

use std::collections::HashSet;

use crate::colecao::Colecao;

/// Até `n` faixas para o feed; com `genero`, só as que têm esse gênero (sem diferenciar maiúsculas).
/// `pular` são ids que não entram (já vistas, ocultas).
pub fn feed(c: &Colecao, genero: Option<&str>, semente: u64, n: usize, pular: &HashSet<i64>) -> Vec<usize> {
    let g = genero.map(str::to_lowercase);
    let mut candidatas: Vec<(u64, usize)> = c
        .faixas
        .iter()
        .enumerate()
        .filter(|(_, f)| !pular.contains(&f.id) && f.duracao_ms >= 45_000)
        .filter(|(_, f)| {
            g.as_ref()
                .is_none_or(|g| f.generos.iter().any(|x| x.to_lowercase() == *g))
        })
        .map(|(i, f)| {
            // menos tocadas antes: o peso cresce com as vezes; o sorteio desempata dentro da mesma faixa de peso
            let peso = u64::from(f.tocada_vezes.min(20)) << 40;
            (peso | (mistura(f.id as u64 ^ semente) >> 24), i)
        })
        .collect();
    candidatas.sort_unstable();
    let mut albuns = HashSet::new();
    candidatas
        .into_iter()
        .filter(|&(_, i)| albuns.insert(c.faixas[i].album_idx))
        .map(|(_, i)| i)
        .take(n)
        .collect()
}

/// Os gêneros com faixas suficientes para um feed, do maior para o menor.
pub fn generos_do_feed(c: &Colecao, minimo: usize) -> Vec<String> {
    let mut g: Vec<(usize, &str)> = c
        .generos
        .iter()
        .filter(|g| !g.nome.trim().is_empty() && g.faixas.len() >= minimo)
        .map(|g| (g.faixas.len(), g.nome.as_str()))
        .collect();
    g.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    g.into_iter().map(|(_, n)| n.to_owned()).collect()
}

fn mistura(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agrupar::{SEPARADORES_PADRAO, chave_album};
    use crate::delimitado::para_delimitado;
    use core_store::LinhaColecao;

    fn l(id: i64, album: &str, genero: &str, tocadas: u32) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: format!("/m/{album}/{id}.flac"),
            titulo: format!("F{id}"),
            artistas: para_delimitado(&["A"]),
            album: album.into(),
            chave_album: chave_album(album, &["A"]),
            generos: para_delimitado(&[genero]),
            faixa: id as u32,
            duracao_ms: 200_000,
            tocada_vezes: tocadas,
            ..LinhaColecao::default()
        }
    }

    #[test]
    fn um_por_album_menos_ouvidas_antes_e_filtra_genero() {
        let c = Colecao::montar(
            vec![
                l(1, "X", "Rock", 9),
                l(2, "X", "Rock", 0),
                l(3, "Y", "Jazz", 0),
                l(4, "Z", "Rock", 5),
            ],
            SEPARADORES_PADRAO,
            &[],
            &[],
        );
        let ids = |v: Vec<usize>| v.into_iter().map(|i| c.faixas[i].id).collect::<Vec<_>>();
        let tudo = ids(feed(&c, None, 1, 10, &HashSet::new()));
        assert_eq!(tudo.len(), 3, "{tudo:?}");
        assert_eq!(*tudo.last().unwrap(), 4);
        assert!(tudo.contains(&2) && !tudo.contains(&1));
        assert_eq!(ids(feed(&c, Some("rock"), 1, 10, &HashSet::new())), vec![2, 4]);
        assert_eq!(ids(feed(&c, None, 1, 10, &[2, 3].into())), vec![4, 1]);
        assert_eq!(generos_do_feed(&c, 1), vec!["Rock", "Jazz"]);
    }
}
