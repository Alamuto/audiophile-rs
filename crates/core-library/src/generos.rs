//! Normalização de gêneros com o mesmo mapa do Dopamine e do hub atual (princípio P8).
//!
//! O mapa é `contracts/genre-map.json` (fonte única). As regras, as do `genre-normalizer.ts`:
//! - valores com vários gêneros se separam por `;`, `,` ou `|`;
//! - subgênero vira o principal ("Indie Rock" → "Alternative"); nome traduzido vira o inglês;
//! - combinações conhecidas viram vários ("Pop/Rock" → "Pop", "Rock");
//! - valores vazios de sentido ("Vocal", "Unknown"…) caem, a menos que sejam os únicos;
//! - desconhecidos ficam como estão; no máximo 3 por faixa, sem repetição.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;

const MAPA_JSON: &str = include_str!("../../../contracts/genre-map.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MapaBruto {
    maximum_genres_per_track: usize,
    main_genres: serde_json::Map<String, serde_json::Value>,
    combined_genres: HashMap<String, Vec<String>>,
    filler_genres: Vec<String>,
}

struct Mapa {
    limite: usize,
    principais: HashSet<String>,
    busca: HashMap<String, Vec<String>>,
    vazios: HashSet<String>,
}

static MAPA: LazyLock<Mapa> = LazyLock::new(|| {
    let bruto: MapaBruto = serde_json::from_str(MAPA_JSON).expect("contracts/genre-map.json válido");
    let mut busca = HashMap::new();
    let mut principais = HashSet::new();
    // a ordem do JSON importa pouco aqui: subgêneros não se repetem entre principais
    for (principal, subs) in &bruto.main_genres {
        principais.insert(principal.clone());
        busca.insert(principal.to_lowercase(), vec![principal.clone()]);
        for s in subs.as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
            busca.insert(s.to_owned(), vec![principal.clone()]);
        }
    }
    for (g, ps) in bruto.combined_genres {
        busca.insert(g, ps);
    }
    Mapa {
        limite: bruto.maximum_genres_per_track,
        principais,
        busca,
        vazios: bruto.filler_genres.into_iter().collect(),
    }
});

fn separar<S: AsRef<str>>(generos: &[S]) -> Vec<&str> {
    generos
        .iter()
        .flat_map(|g| g.as_ref().split([';', ',', '|']))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect()
}

pub fn normalizar<S: AsRef<str>>(generos: &[S]) -> Vec<String> {
    let m = &*MAPA;
    let valores = separar(generos);
    let mut res: Vec<String> = Vec::new();
    for v in &valores {
        let chave = v.to_lowercase();
        if m.vazios.contains(&chave) {
            continue;
        }
        match m.busca.get(&chave) {
            Some(ps) => res.extend(ps.iter().cloned()),
            None => res.push((*v).to_owned()),
        }
    }
    if res.is_empty() {
        // só valores vazios de sentido: fica o primeiro
        return valores.first().map(|v| vec![(*v).to_owned()]).unwrap_or_default();
    }
    let mut vistos = HashSet::new();
    res.retain(|g| vistos.insert(g.clone()));
    res.truncate(m.limite);
    res
}

/// Só os gêneros principais (os 26 do mapa), na ordem em que aparecem.
pub fn principais<S: AsRef<str>>(generos: &[S]) -> Vec<String> {
    normalizar(generos)
        .into_iter()
        .filter(|g| MAPA.principais.contains(g))
        .collect()
}

pub fn ja_normalizado<S: AsRef<str>>(generos: &[S]) -> bool {
    let atual: Vec<&str> = generos.iter().map(AsRef::as_ref).collect();
    normalizar(generos) == atual
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Deserialize)]
    struct Caso {
        /// `null` no contrato (o TS aceita `undefined`) vira lista vazia aqui
        #[serde(default, deserialize_with = "nulo_vazio")]
        input: Vec<String>,
        normalize: Vec<String>,
        main: Vec<String>,
    }

    fn nulo_vazio<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
        Ok(Option::<Vec<String>>::deserialize(d)?.unwrap_or_default())
    }

    #[derive(Deserialize)]
    struct Casos {
        cases: Vec<Caso>,
    }

    /// A mesma suíte que o Dopamine (Jest) e o hub (Python) rodam.
    #[test]
    fn todos_os_casos_do_contrato() {
        let c: Casos = serde_json::from_str(include_str!("../../../contracts/examples/genres/cases.json")).unwrap();
        assert!(c.cases.len() > 300, "suíte encolheu: {}", c.cases.len());
        let mut falhas = Vec::new();
        for caso in &c.cases {
            let n = normalizar(&caso.input);
            let p = principais(&caso.input);
            if n != caso.normalize || p != caso.main {
                falhas.push(format!(
                    "{:?} → {n:?} / {p:?}; esperado {:?} / {:?}",
                    caso.input, caso.normalize, caso.main
                ));
            }
        }
        assert!(
            falhas.is_empty(),
            "{} de {} casos falharam:\n{}",
            falhas.len(),
            c.cases.len(),
            falhas.join("\n")
        );
    }

    #[test]
    fn exemplos_do_plano() {
        assert_eq!(
            normalizar(&["Indie Rock", "Rock", "Alternative Rock"]),
            ["Alternative", "Rock"]
        );
        assert_eq!(normalizar(&["Pop/Rock"]), ["Pop", "Rock"]);
        assert_eq!(normalizar(&["Pop", "Vocal"]), ["Pop"]);
        assert_eq!(normalizar(&["Instrumental"]), ["Instrumental"]);
        assert!(ja_normalizado(&["Alternative", "Rock"]));
        assert!(!ja_normalizado(&["Indie Rock"]));
        assert!(normalizar::<&str>(&[]).is_empty());
    }
}
