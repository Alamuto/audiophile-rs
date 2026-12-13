//! A página do artista (R7.7): os lançamentos separados em Álbuns, Singles e EPs, Coletâneas e
//! Participações; as suas mais tocadas dele; e o Destaque. Usado pelo PC e pelo celular.
//!
//! O tipo do lançamento vem do número de faixas e da duração (a etiqueta de tipo do MusicBrainz ainda
//! não é guardada na coleção): até 3 faixas é single, até 6 (e menos de 30 min) é EP; "Vários
//! artistas" ou palavras de coletânea no título ("Greatest Hits", "Best of"...) fazem uma coletânea.

use crate::colecao::{Colecao, varios_artistas};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lancamento {
    Album,
    SingleEp,
    Coletanea,
}

/// Palavras que, no título, marcam uma coletânea.
const COLETANEA: [&str; 12] = [
    "greatest hits",
    "best of",
    "the best",
    "essential",
    "anthology",
    "collection",
    "coletanea",
    "coletânea",
    "grandes sucessos",
    "o melhor de",
    "gold",
    "hits",
];

pub fn lancamento(c: &Colecao, album: usize) -> Lancamento {
    let a = &c.albuns[album];
    // o título só com letras e números, entre espaços, para achar palavras inteiras
    let t: String = a
        .titulo
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect();
    let t = format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "));
    let palavra = |p: &str| t.contains(&format!(" {p} "));
    if a.artista == varios_artistas() || COLETANEA.iter().any(|p| palavra(p)) {
        return Lancamento::Coletanea;
    }
    let n = a.faixas.len();
    if n <= 3 || (n <= 6 && a.duracao_ms < 30 * 60 * 1000) {
        Lancamento::SingleEp
    } else {
        Lancamento::Album
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaginaArtista {
    /// do mais novo para o mais antigo, em cada grupo
    pub albuns: Vec<usize>,
    pub singles: Vec<usize>,
    pub coletaneas: Vec<usize>,
    /// álbuns de outros em que ele aparece numa faixa
    pub participacoes: Vec<usize>,
    /// faixas dele que você mais tocou (só as tocadas)
    pub mais_tocadas: Vec<usize>,
    /// o álbum dele que você mais toca, ou o último que chegou
    pub destaque: Option<usize>,
}

fn mesmo(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// Monta a página de um artista pelo nome.
pub fn pagina(c: &Colecao, nome: &str, n_tocadas: usize) -> PaginaArtista {
    let mut p = PaginaArtista::default();
    let do_artista = |ai: usize| {
        let a = &c.albuns[ai];
        mesmo(&a.artista, nome)
            || a.faixas
                .iter()
                .any(|&f| c.faixas[f].artistas_album.iter().any(|x| mesmo(x, nome)))
    };
    let mut seus = Vec::new();
    let mut outros = Vec::new();
    for (ai, a) in c.albuns.iter().enumerate() {
        let aparece = a
            .faixas
            .iter()
            .any(|&f| c.faixas[f].artistas.iter().any(|x| mesmo(x, nome)));
        if do_artista(ai) {
            seus.push(ai);
        } else if aparece {
            outros.push(ai);
        }
    }
    let novo =
        |v: &mut Vec<usize>| v.sort_by_key(|&a| (std::cmp::Reverse(c.albuns[a].ano), c.albuns[a].titulo.clone()));
    for ai in seus {
        match lancamento(c, ai) {
            Lancamento::Album => p.albuns.push(ai),
            Lancamento::SingleEp => p.singles.push(ai),
            Lancamento::Coletanea => p.coletaneas.push(ai),
        }
    }
    novo(&mut p.albuns);
    novo(&mut p.singles);
    novo(&mut p.coletaneas);
    novo(&mut outros);
    p.participacoes = outros;

    let mut fx: Vec<usize> = (0..c.faixas.len())
        .filter(|&i| c.faixas[i].tocada_vezes > 0 && c.faixas[i].artistas.iter().any(|x| mesmo(x, nome)))
        .collect();
    fx.sort_by_key(|&i| {
        (
            std::cmp::Reverse(c.faixas[i].tocada_vezes),
            std::cmp::Reverse(c.faixas[i].tocada_em),
        )
    });
    fx.truncate(n_tocadas);
    p.mais_tocadas = fx;

    let todos: Vec<usize> = p
        .albuns
        .iter()
        .chain(&p.singles)
        .chain(&p.coletaneas)
        .copied()
        .collect();
    p.destaque = todos
        .iter()
        .copied()
        .filter(|&a| c.albuns[a].tocadas > 0)
        .max_by_key(|&a| (c.albuns[a].tocadas, c.albuns[a].tocado_em))
        .or_else(|| todos.iter().copied().max_by_key(|&a| c.albuns[a].adicionado));
    p
}

/// A ordem de tocar o artista: as suas mais tocadas primeiro, depois o resto (álbuns do mais novo ao
/// mais antigo, na ordem do disco), sem repetir.
pub fn ordem_de_tocar(c: &Colecao, p: &PaginaArtista, nome: &str) -> Vec<usize> {
    let mut vistos = std::collections::HashSet::new();
    let mut l = Vec::new();
    for &f in &p.mais_tocadas {
        if vistos.insert(f) {
            l.push(f);
        }
    }
    for &a in p
        .albuns
        .iter()
        .chain(&p.singles)
        .chain(&p.coletaneas)
        .chain(&p.participacoes)
    {
        for &f in &c.albuns[a].faixas {
            let dele = c.faixas[f].artistas.iter().any(|x| mesmo(x, nome)) || !p.participacoes.contains(&a);
            if dele && vistos.insert(f) {
                l.push(f);
            }
        }
    }
    l
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::agrupar::{SEPARADORES_PADRAO, chave_album};
    use crate::delimitado::para_delimitado;
    use core_store::LinhaColecao;

    fn l(id: i64, artistas: &[&str], album: &str, album_artista: &str, ano: u32, vezes: u32) -> LinhaColecao {
        LinhaColecao {
            id,
            caminho: format!("/m/{album}/{id}.flac"),
            titulo: format!("f{id}"),
            artistas: para_delimitado(artistas),
            artistas_album: para_delimitado(&[album_artista]),
            album: album.into(),
            chave_album: chave_album(album, &[album_artista]),
            ano,
            faixa: id as u32,
            duracao_ms: 240_000,
            tocada_vezes: vezes,
            tocada_em: i64::from(vezes),
            ..LinhaColecao::default()
        }
    }

    fn colecao() -> Colecao {
        let mut v = Vec::new();
        // um álbum de 8 faixas, um single de 2, uma coletânea, e uma participação num álbum de outro
        for i in 0..8 {
            v.push(l(i, &["Ana"], "Disco Grande", "Ana", 2010, if i == 3 { 9 } else { 0 }));
        }
        for i in 8..10 {
            v.push(l(i, &["Ana"], "Compacto", "Ana", 2015, 0));
        }
        for i in 10..18 {
            v.push(l(
                i,
                &["Ana"],
                "Greatest Hits",
                "Ana",
                2020,
                if i == 10 { 2 } else { 0 },
            ));
        }
        for i in 18..26 {
            let a: &[&str] = if i == 20 { &["Beto", "Ana"] } else { &["Beto"] };
            v.push(l(i, a, "Do Beto", "Beto", 2012, 0));
        }
        Colecao::montar(v, SEPARADORES_PADRAO, &[], &[])
    }

    #[test]
    fn separa_os_lancamentos_e_acha_participacoes() {
        let c = colecao();
        let p = pagina(&c, "Ana", 5);
        let titulo = |a: usize| c.albuns[a].titulo.as_str();
        assert_eq!(
            p.albuns.iter().map(|&a| titulo(a)).collect::<Vec<_>>(),
            ["Disco Grande"]
        );
        assert_eq!(p.singles.iter().map(|&a| titulo(a)).collect::<Vec<_>>(), ["Compacto"]);
        assert_eq!(
            p.coletaneas.iter().map(|&a| titulo(a)).collect::<Vec<_>>(),
            ["Greatest Hits"]
        );
        assert_eq!(
            p.participacoes.iter().map(|&a| titulo(a)).collect::<Vec<_>>(),
            ["Do Beto"]
        );
        // as mais tocadas: a de 9 vezes antes da de 2
        assert_eq!(
            p.mais_tocadas.iter().map(|&f| c.faixas[f].id).collect::<Vec<_>>(),
            [3, 10]
        );
        assert_eq!(p.destaque.map(titulo), Some("Disco Grande"));
    }

    #[test]
    fn tocar_comeca_pelas_mais_tocadas_e_pega_so_a_participacao() {
        let c = colecao();
        let p = pagina(&c, "Ana", 5);
        let ids: Vec<i64> = ordem_de_tocar(&c, &p, "Ana").iter().map(|&f| c.faixas[f].id).collect();
        assert_eq!(&ids[..2], &[3, 10]);
        // do álbum do Beto só entra a faixa 20
        assert!(ids.contains(&20) && !ids.contains(&19));
        assert_eq!(ids.len(), 19);
    }
}
