//! Faixas parecidas, só com o que a biblioteca já sabe (R7.3 Rádio, R7.7 "Parecidas"): mesmo artista,
//! gêneros em comum e época próxima, com um pouco de sorte para não repetir sempre a mesma ordem. Sem
//! IA e sem serviço de fora: o que não está nas tags não entra.

use std::collections::{HashMap, HashSet};

use crate::colecao::{Colecao, Faixa};

/// O que a escolha deve evitar.
#[derive(Debug, Default, Clone)]
pub struct Evitar {
    /// faixas já tocadas ou já na fila (ids)
    pub ids: HashSet<i64>,
    /// artistas marcados com "Não curti" nesta rádio (minúsculos)
    pub artistas: HashSet<String>,
}

fn minusculo(s: &str) -> String {
    s.to_lowercase()
}

fn pontos(base: &Faixa, f: &Faixa, evitar: &Evitar) -> f32 {
    let artistas_base: HashSet<String> = base
        .artistas
        .iter()
        .chain(&base.artistas_album)
        .map(|a| minusculo(a))
        .collect();
    let artistas_f: HashSet<String> = f
        .artistas
        .iter()
        .chain(&f.artistas_album)
        .map(|a| minusculo(a))
        .collect();
    let mut p = 0.0;
    if artistas_base.intersection(&artistas_f).next().is_some() {
        p += 3.0;
    }
    let generos_base: HashSet<String> = base.generos.iter().map(|g| minusculo(g)).collect();
    let comuns = f
        .generos
        .iter()
        .filter(|g| generos_base.contains(&minusculo(g)))
        .count();
    p += 2.0 * comuns.min(2) as f32;
    if base.ano > 0 && f.ano > 0 {
        let d = base.ano.abs_diff(f.ano);
        if d <= 3 {
            p += 1.5;
        } else if d <= 8 {
            p += 0.75;
        }
    }
    if p <= 0.0 {
        return 0.0;
    }
    if f.amada {
        p += 0.5;
    }
    if f.nota >= 4 {
        p += 0.5;
    }
    if artistas_f.iter().any(|a| evitar.artistas.contains(a)) {
        p -= 5.0;
    }
    p
}

/// Até `n` faixas parecidas com `base` (índice em `colecao.faixas`), da mais parecida para a menos,
/// variando os artistas: no máximo um quinto (e pelo menos 2) de um mesmo artista e 2 de um mesmo álbum.
/// `semente` muda o sorteio que desempata (a mesma semente dá a mesma lista).
pub fn parecidas(colecao: &Colecao, base: usize, n: usize, semente: u64, evitar: &Evitar) -> Vec<usize> {
    let Some(b) = colecao.faixas.get(base) else {
        return Vec::new();
    };
    let mut sorte = semente ^ 0x9e37_79b9_7f4a_7c15;
    let mut sortear = move || {
        // xorshift64*
        sorte ^= sorte >> 12;
        sorte ^= sorte << 25;
        sorte ^= sorte >> 27;
        (sorte.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32 / (1u64 << 24) as f32
    };
    let mesma = |f: &Faixa| minusculo(&f.titulo) == minusculo(&b.titulo) && f.artistas == b.artistas;
    let mut notas: Vec<(f32, usize)> = colecao
        .faixas
        .iter()
        .enumerate()
        .filter(|(i, f)| *i != base && !evitar.ids.contains(&f.id) && !mesma(f))
        .filter_map(|(i, f)| {
            let p = pontos(b, f, evitar);
            (p > 0.0).then(|| (p + 1.5 * sortear(), i))
        })
        .collect();
    notas.sort_by(|a, b| b.0.total_cmp(&a.0));
    let teto_artista = (n / 5).max(2);
    let (mut por_artista, mut por_album) = (HashMap::<String, usize>::new(), HashMap::<usize, usize>::new());
    let mut vistas = HashSet::new();
    let mut saida = Vec::with_capacity(n);
    for (_, i) in notas {
        if saida.len() >= n {
            break;
        }
        let f = &colecao.faixas[i];
        let artista = minusculo(f.artistas.first().map_or("", String::as_str));
        let chave = (minusculo(&f.titulo), artista.clone());
        if !vistas.insert(chave) {
            continue; // a mesma música em outro álbum (coletânea, remaster)
        }
        let na = por_artista.entry(artista).or_default();
        let nb = por_album.entry(f.album_idx).or_default();
        if *na >= teto_artista || *nb >= 2 {
            continue;
        }
        *na += 1;
        *nb += 1;
        saida.push(i);
    }
    saida
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agrupar::{SEPARADORES_PADRAO, chave_album};
    use crate::delimitado::para_delimitado;
    use core_store::LinhaColecao;

    fn l(id: i64, titulo: &str, artista: &str, album: &str, genero: &str, ano: u32) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: format!("/m/{artista}/{album}/{id}.flac"),
            titulo: titulo.into(),
            artistas: para_delimitado(&[artista]),
            album: album.into(),
            chave_album: chave_album(album, &[artista]),
            generos: para_delimitado(&[genero]),
            ano,
            faixa: id as u32,
            duracao_ms: 200_000,
            ..LinhaColecao::default()
        }
    }

    #[test]
    fn escolhe_por_artista_genero_e_epoca_e_varia() {
        let mut linhas = vec![
            l(1, "Base", "A", "A1", "Rock", 1997),
            l(2, "Mesmo artista", "A", "A1", "Rock", 1997),
            l(3, "Mesmo artista 2", "A", "A2", "Rock", 1999),
            l(4, "Gênero e época", "B", "B1", "Rock", 1996),
            l(5, "Nada a ver", "C", "C1", "Forró", 1960),
            l(6, "Base", "A", "Coletânea", "Rock", 2005),
        ];
        for i in 0..10 {
            linhas.push(l(100 + i, &format!("A extra {i}"), "A", "A3", "Rock", 1997));
        }
        let c = Colecao::montar(linhas, SEPARADORES_PADRAO, &[], &[]);
        let base = c.faixas.iter().position(|f| f.id == 1).unwrap();
        let r = parecidas(&c, base, 10, 7, &Evitar::default());
        let ids: Vec<i64> = r.iter().map(|&i| c.faixas[i].id).collect();
        assert!(!ids.contains(&1) && !ids.contains(&5) && !ids.contains(&6), "{ids:?}");
        assert!(ids.contains(&4));
        // no máximo 2 do mesmo artista (10/5) e 2 do mesmo álbum
        assert_eq!(
            ids.iter()
                .filter(|&&i| c.faixas.iter().find(|f| f.id == i).unwrap().artistas[0] == "A")
                .count(),
            2
        );
        assert_eq!(r, parecidas(&c, base, 10, 7, &Evitar::default()));
        // "Não curti" empurra o artista para fora
        let ev = Evitar {
            artistas: ["b".to_owned()].into(),
            ..Evitar::default()
        };
        let ids2: Vec<i64> = parecidas(&c, base, 10, 7, &ev)
            .iter()
            .map(|&i| c.faixas[i].id)
            .collect();
        assert!(!ids2.contains(&4));
    }
}
