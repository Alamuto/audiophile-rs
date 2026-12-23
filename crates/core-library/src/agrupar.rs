//! Como a coleção agrupa faixas em álbuns e artistas, com as regras do Dopamine:
//! `AlbumKeyGenerator`, `ArtistsKeyGenerator`, `ArtistSplitter` e `MetadataPatcher`.

use std::collections::HashSet;

use crate::delimitado::{de_delimitado, para_delimitado};
use crate::nomes_com_barra::NOMES_COM_BARRA;

/// Separadores de artista padrão do Dopamine (`artistSplitSeparators = '[feat.][ft.]'`).
pub const SEPARADORES_PADRAO: &[&str] = &["feat.", "ft."];

/// Álbum + artistas do álbum (minúsculos). Sem título de álbum, chave vazia.
pub fn chave_album<S: AsRef<str>>(album: &str, artistas_album: &[S]) -> String {
    if album.trim().is_empty() {
        return String::new();
    }
    let mut itens = vec![album.to_owned()];
    itens.extend(artistas_album.iter().map(|a| a.as_ref().to_lowercase()));
    para_delimitado(&itens)
}

/// Só o título do álbum.
pub fn chave_album2(album: &str) -> String {
    if album.is_empty() {
        return String::new();
    }
    para_delimitado(&[album])
}

/// A pasta do arquivo.
pub fn chave_album3(pasta: &str) -> String {
    if pasta.is_empty() {
        return String::new();
    }
    para_delimitado(&[pasta])
}

/// Artistas separados (feat., ft.), minúsculos, sem repetição, a partir do campo delimitado.
pub fn chave_artistas(artistas: &str, separadores: &[&str], excecoes: &[&str]) -> String {
    if artistas.trim().is_empty() {
        return String::new();
    }
    let individuais: Vec<String> = separar_artistas(&de_delimitado(artistas), separadores, excecoes)
        .into_iter()
        .map(|a| a.to_lowercase())
        .filter(|a| !a.is_empty())
        .collect();
    para_delimitado(&individuais)
}

/// Os índices da versão em minúsculas valem para o próprio texto? `to_lowercase` muda o tamanho de alguns
/// caracteres, e dois deles podem se compensar no total (`İ` cresce, `ẞ` encolhe): confere um por um.
fn mesmos_indices(s: &str) -> bool {
    s.chars()
        .all(|c| c.to_lowercase().map(char::len_utf8).sum::<usize>() == c.len_utf8())
}

fn contem_sem_caixa(s: &str, parte: &str) -> bool {
    s.to_lowercase().contains(&parte.to_lowercase())
}

/// Troca toda ocorrência de `alvo` (sem diferenciar maiúsculas) por `por`.
fn trocar_sem_caixa(s: &str, alvo: &str, por: &str) -> String {
    if alvo.is_empty() {
        return s.to_owned();
    }
    let (sl, al) = (s.to_lowercase(), alvo.to_lowercase());
    // to_lowercase pode mudar o tamanho em bytes; nesse caso raro, sem troca parcial
    if !mesmos_indices(s) || al.len() != alvo.len() {
        return s.replace(alvo, por);
    }
    let mut res = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(p) = sl[i..].find(&al) {
        res.push_str(&s[i..i + p]);
        res.push_str(por);
        i += p + al.len();
    }
    res.push_str(&s[i..]);
    res
}

/// Divide por " separador " (com espaço dos dois lados, sem diferenciar maiúsculas).
fn dividir_por(s: &str, separadores: &[&str]) -> Vec<String> {
    let sl = s.to_lowercase();
    let mesmos_bytes = mesmos_indices(s);
    let alvos: Vec<String> = separadores.iter().map(|x| format!(" {} ", x.to_lowercase())).collect();
    let mut partes = Vec::new();
    let mut ini = 0;
    let mut i = 0;
    while i < s.len() {
        let achou = if mesmos_bytes {
            alvos.iter().find(|a| sl[i..].starts_with(a.as_str()))
        } else {
            None
        };
        match achou {
            Some(a) => {
                partes.push(s[ini..i].trim().to_owned());
                i += a.len();
                ini = i;
            }
            None => {
                i += s[i..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    partes.push(s[ini..].trim().to_owned());
    partes
}

const MARCA: &str = "¨";

/// `ArtistSplitter.splitArtists`: exceções primeiro (ficam inteiras), depois os separadores.
pub fn separar_artistas<S: AsRef<str>>(artistas: &[S], separadores: &[&str], excecoes: &[&str]) -> Vec<String> {
    let mut res = Vec::new();
    let mut vistos = HashSet::new();
    for a in artistas {
        let a = a.as_ref();
        let pedacos: Vec<String> = if separadores.is_empty() {
            vec![a.to_owned()]
        } else {
            let mut pedacos = Vec::new();
            let mut resto = a.to_owned();
            for e in excecoes {
                if contem_sem_caixa(&resto, e) {
                    pedacos.push((*e).to_owned());
                    resto = trocar_sem_caixa(&resto, e, MARCA);
                }
            }
            pedacos.extend(dividir_por(&resto, separadores));
            pedacos.retain(|p| p != MARCA);
            pedacos
        };
        for p in pedacos {
            if vistos.insert(p.to_lowercase()) {
                res.push(p);
            }
        }
    }
    res
}

/// Nomes que a coleção mostra serem de um artista só: o que aparece inteiro como artista do álbum e,
/// à parte, cada campo de artista inteiro (para saber se as partes de "A, B" existem sozinhas).
#[derive(Debug, Default)]
pub struct ArtistasConhecidos {
    de_album: HashSet<String>,
    inteiros: HashSet<String>,
}

impl ArtistasConhecidos {
    pub fn novo<S: AsRef<str>>(de_album: impl IntoIterator<Item = S>, inteiros: impl IntoIterator<Item = S>) -> Self {
        let n = |s: S| s.as_ref().trim().to_lowercase();
        Self {
            de_album: de_album.into_iter().map(n).filter(|s| !s.is_empty()).collect(),
            inteiros: inteiros.into_iter().map(n).filter(|s| !s.is_empty()).collect(),
        }
    }
}

/// Separador só de pontuação (";", "/", "&"): ambíguo, porque há banda com ele no nome
/// ("Simon & Garfunkel"). Os com letras ("feat.", "ft.") sempre separam.
fn separador_ambiguo(s: &str) -> bool {
    !s.chars().any(char::is_alphanumeric)
}

/// Como `separar_artistas`, mas os separadores de pontuação só separam quando a coleção mostra que há
/// mais de um artista: o nome inteiro não é artista de álbum e ao menos uma das partes aparece sozinha
/// como artista em outra faixa. "Simon & Garfunkel" fica inteiro; "Metallica & Aerosmith" (com os
/// dois na coleção) separa.
pub fn separar_artistas_na_colecao<S: AsRef<str>>(
    artistas: &[S],
    separadores: &[&str],
    excecoes: &[&str],
    conhecidos: &ArtistasConhecidos,
) -> Vec<String> {
    let (ambiguos, fortes): (Vec<&str>, Vec<&str>) = separadores.iter().partition(|s| separador_ambiguo(s));
    let mut res = Vec::new();
    let mut vistos = HashSet::new();
    for p in separar_artistas(artistas, &fortes, excecoes) {
        let partes = separar_artistas(std::slice::from_ref(&p), &ambiguos, excecoes);
        let manter = partes.len() > 1
            && (conhecidos.de_album.contains(&p.to_lowercase())
                || !partes.iter().any(|q| conhecidos.inteiros.contains(&q.to_lowercase())));
        let saida = if manter { vec![p] } else { partes };
        for q in saida {
            if vistos.insert(q.to_lowercase()) {
                res.push(q);
            }
        }
    }
    res
}

/// `MetadataPatcher.joinUnsplittableMetadata`: se um leitor de tags separou "AC/DC" em "AC" e "DC",
/// junta de volta os nomes da lista.
pub fn juntar_nomes_com_barra<S: AsRef<str>>(valores: &[S]) -> Vec<String> {
    let v: Vec<&str> = valores.iter().map(AsRef::as_ref).collect();
    if v.len() <= 1 {
        return v.into_iter().map(str::to_owned).collect();
    }
    let lista: HashSet<String> = NOMES_COM_BARRA.iter().map(|n| n.to_lowercase()).collect();
    let mut achados = Vec::new();
    for ini in 0..v.len() {
        for fim in ini + 1..v.len() {
            let junto = v[ini..=fim].join("/");
            if lista.contains(&junto.to_lowercase()) {
                achados.push(junto);
            }
        }
    }
    let tirar: HashSet<&str> = achados.iter().flat_map(|a| a.split('/')).collect();
    let mut res: Vec<String> = v
        .into_iter()
        .filter(|x| !tirar.contains(x))
        .map(str::to_owned)
        .collect();
    res.extend(achados);
    res
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn minusculas_de_outro_tamanho_nao_derrubam() {
        // `İ` cresce um byte e `ẞ` encolhe um: o total fica igual e os índices não
        assert_eq!(trocar_sem_caixa("İé AC/DCẞ", "ac/dc", "x"), "İé AC/DCẞ");
        assert_eq!(dividir_por("İ日 & Bẞ", &["&"]).concat(), "İ日 & Bẞ");
        assert_eq!(dividir_por("Ana E Bia", &["e"]), ["Ana", "Bia"]);
    }

    // album-key-generator.spec.ts
    #[test]
    fn chaves_de_album() {
        let artistas = ["Artist 1", "Artist 2"];
        for vazio in ["", " ", "    "] {
            assert_eq!(chave_album(vazio, &artistas), "");
        }
        assert_eq!(chave_album::<&str>("The album title", &[]), ";The album title;");
        assert_eq!(
            chave_album("The album title", &["Album artist 1"]),
            ";The album title;;album artist 1;"
        );
        assert_eq!(
            chave_album("The album title", &["Album artist 1", "Album artist 2"]),
            ";The album title;;album artist 1;;album artist 2;"
        );
        assert_eq!(chave_album2("X"), ";X;");
        assert_eq!(chave_album2(""), "");
        assert_eq!(chave_album3("D:\\m\\X"), ";D:\\m\\X;");
    }

    // artist-key-generator.spec.ts (com o separador real no lugar do dublê)
    #[test]
    fn chaves_de_artistas() {
        assert_eq!(chave_artistas("", SEPARADORES_PADRAO, &[]), "");
        assert_eq!(
            chave_artistas(";Metallica;Aerosmith;", SEPARADORES_PADRAO, &[]),
            ";metallica;;aerosmith;"
        );
        assert_eq!(
            chave_artistas(";Metallica;Aerosmith;Nightwish", SEPARADORES_PADRAO, &[]),
            ";metallica;;aerosmith;;nightwish;"
        );
        assert_eq!(
            chave_artistas(";Metallica;metaLLica;", SEPARADORES_PADRAO, &[]),
            ";metallica;"
        );
        assert_eq!(
            chave_artistas(";Jay-Z feat. Rihanna & Kanye West;", SEPARADORES_PADRAO, &[]),
            ";jay-z;;rihanna & kanye west;"
        );
    }

    const ARTISTAS: &[&str] = &[
        "Artist1",
        "artist1",
        "Artist2",
        "Artist1 ft. Artist2 feat. Artist3",
        "artist1 FT. artist2 & Artist3",
        "Artist2 ft. Artist3 & Artist4",
        "artist4",
        "Artist3 & Artist5",
        "Artist5 | Artist6",
        "Artist6 | Artist7",
        "",
        "Artist2ft.Artist3& Artist4",
        " Artist9   ft.  Artist10   ",
    ];

    fn ordenado(mut v: Vec<String>) -> Vec<String> {
        v.sort();
        v
    }

    // artist-splitter.spec.ts
    #[test]
    fn pontuacao_so_separa_quando_ha_mais_de_um_artista() {
        let seps = ["feat.", "ft.", "&", ";"];
        // dupla com "&" no nome, ninguém mais na coleção com "Simon" ou "Garfunkel" sozinhos
        let c = ArtistasConhecidos::novo(["Metallica"], ["Simon & Garfunkel", "Metallica", "Aerosmith"]);
        assert_eq!(
            separar_artistas_na_colecao(&["Simon & Garfunkel"], &seps, &[], &c),
            ["Simon & Garfunkel"]
        );
        // dois artistas que existem sozinhos na coleção
        assert_eq!(
            separar_artistas_na_colecao(&["Metallica & Aerosmith"], &seps, &[], &c),
            ["Metallica", "Aerosmith"]
        );
        // "feat." separa sempre; a dupla continua inteira
        assert_eq!(
            separar_artistas_na_colecao(&["Simon & Garfunkel feat. Fulano"], &seps, &[], &c),
            ["Simon & Garfunkel", "Fulano"]
        );
        // o nome inteiro é artista de álbum: fica inteiro mesmo com uma parte conhecida
        let c2 = ArtistasConhecidos::novo(["Crosby & Nash"], ["Crosby & Nash", "Crosby"]);
        assert_eq!(
            separar_artistas_na_colecao(&["Crosby & Nash"], &seps, &[], &c2),
            ["Crosby & Nash"]
        );
    }

    #[test]
    fn separa_com_pipe_e_excecoes() {
        let r = separar_artistas(
            ARTISTAS,
            &["ft.", "feat.", "&", "|"],
            &["Artist2 & Artist3", "Artist6 | Artist7"],
        );
        let esperado = [
            "Artist1",
            "Artist2",
            "Artist3",
            "Artist2 & Artist3",
            "Artist4",
            "Artist5",
            "Artist6",
            "Artist6 | Artist7",
            "",
            "Artist2ft.Artist3& Artist4",
            "Artist9",
            "Artist10",
        ];
        assert_eq!(ordenado(r), ordenado(esperado.iter().map(|s| s.to_string()).collect()));
    }

    #[test]
    fn separa_sem_pipe() {
        let r = separar_artistas(ARTISTAS, &["ft.", "feat.", "&"], &["Artist6 | Artist7"]);
        assert_eq!(r.len(), 11, "{r:?}");
        for e in [
            "Artist1",
            "Artist2",
            "Artist3",
            "Artist4",
            "Artist5",
            "Artist5 | Artist6",
            "Artist6 | Artist7",
            "",
            "Artist2ft.Artist3& Artist4",
        ] {
            assert!(r.contains(&e.to_string()), "falta {e:?} em {r:?}");
        }
    }

    #[test]
    fn sem_separadores_so_tira_repetidos() {
        let r = separar_artistas(ARTISTAS, &[], &[]);
        assert_eq!(r.len(), 12, "{r:?}");
        assert!(r.contains(&"Artist1 ft. Artist2 feat. Artist3".to_string()));
    }

    // metadata-patcher.spec.ts
    #[test]
    fn junta_nomes_com_barra() {
        assert!(juntar_nomes_com_barra::<&str>(&[]).is_empty());
        assert_eq!(juntar_nomes_com_barra(&["Artist 1"]), ["Artist 1"]);
        assert_eq!(
            juntar_nomes_com_barra(&["Artist 1", "Artist 2", "Artist 3"]),
            ["Artist 1", "Artist 2", "Artist 3"]
        );
        let mut entrada = vec!["Artist 1".to_string()];
        entrada.extend(NOMES_COM_BARRA.iter().flat_map(|n| n.split('/').map(str::to_owned)));
        entrada.push("Artist 2".into());
        let r = juntar_nomes_com_barra(&entrada);
        for n in NOMES_COM_BARRA.iter().chain(&["Artist 1", "Artist 2"]) {
            assert!(r.contains(&n.to_string()), "falta {n:?}");
        }
        // caixa diferente também junta, mantendo a caixa do arquivo
        assert!(juntar_nomes_com_barra(&["ac", "dc"]).contains(&"ac/dc".to_string()));
    }
}
