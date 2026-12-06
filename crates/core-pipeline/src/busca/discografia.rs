//! De uma busca pelo artista, um candidato por álbum (pedido de discografia). Porte do
//! `hub/discography.py`, puro e determinístico como o ranqueamento:
//! - só pastas cujo artista bate com a busca (as de outros artistas e coletâneas ficam de fora);
//! - pastas com a discografia inteira ("Discography", "Discografia", mais de 40 faixas) ficam de fora:
//!   cada álbum vira um pedido próprio, com verificação e progresso próprios;
//! - álbuns com o mesmo nome (normalizado; "Deluxe", "Remaster"… e o ano não contam) são o mesmo álbum;
//! - em cada álbum vence: sem perdas > completo (contra a maior pasta do mesmo álbum) > nota;
//! - o que já está na coleção é marcado para pular.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use super::ranqueamento::{Candidato, Confianca};
use crate::texto::tokens;

pub const MAX_ALBUNS: usize = 40;
pub const MAX_FAIXAS_POR_ALBUM: usize = 40;

const EDICAO: &[&str] = &[
    "deluxe",
    "remaster",
    "remastered",
    "expanded",
    "edition",
    "anniversary",
    "bonus",
    "version",
    "ed",
    "edicao",
];

static DISCOGRAFIA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)discograph|discografia|discographie|complete\s+albums|collection\s+box").unwrap()
});

/// O nome do álbum para juntar cópias: sem ano, sem "Deluxe", "Remaster"…
pub fn chave_album(album: &str) -> String {
    tokens(album)
        .into_iter()
        .filter(|t| {
            let ano =
                t.len() == 4 && (t.starts_with("19") || t.starts_with("20")) && t.chars().all(|c| c.is_ascii_digit());
            !ano && !EDICAO.contains(&t.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn artista_bate(consulta: &str, c: &Candidato) -> bool {
    let q: HashSet<String> = tokens(consulta)
        .into_iter()
        .filter(|t| t.chars().count() > 1 || t.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if q.is_empty() {
        return false;
    }
    let palheiro: HashSet<String> = tokens(&format!("{} {}", c.artista, c.fonte.pasta))
        .into_iter()
        .collect();
    q.intersection(&palheiro).count() as f64 / q.len() as f64 >= 0.75
}

/// O melhor candidato de um álbum.
#[derive(Debug, Clone, PartialEq)]
pub struct Escolha {
    pub album: String,
    pub ano: Option<i32>,
    pub candidato: Candidato,
    pub na_colecao: bool,
    /// Faixas desta cópia contra a maior cópia do mesmo álbum (0..1, duas casas).
    pub completude: f64,
}

fn duas_casas(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Um por álbum, em ordem de ano (desconhecidos no fim).
pub fn escolhas(consulta: &str, candidatos: &[Candidato]) -> Vec<Escolha> {
    let mut grupos: Vec<(String, Vec<&Candidato>)> = Vec::new();
    for c in candidatos {
        if c.album.is_empty() || !artista_bate(consulta, c) {
            continue;
        }
        if DISCOGRAFIA.is_match(&c.fonte.pasta) || c.faixas > MAX_FAIXAS_POR_ALBUM {
            continue;
        }
        let chave = chave_album(&c.album);
        if chave.is_empty() {
            continue;
        }
        match grupos.iter_mut().find(|(k, _)| *k == chave) {
            Some((_, v)) => v.push(c),
            None => grupos.push((chave, vec![c])),
        }
    }
    let mut saida = Vec::new();
    for (_, membros) in grupos {
        let maior = membros.iter().map(|m| m.faixas).max().unwrap_or(0).max(1) as f64;
        let ordem = |c: &&Candidato| {
            (
                !c.sem_perdas(),
                -duas_casas(c.faixas as f64 / maior),
                -c.nota,
                c.id.clone(),
            )
        };
        let melhor = *membros
            .iter()
            .min_by(|a, b| {
                let (x, y) = (ordem(a), ordem(b));
                x.0.cmp(&y.0)
                    .then(x.1.total_cmp(&y.1))
                    .then(x.2.total_cmp(&y.2))
                    .then(x.3.cmp(&y.3))
            })
            .expect("grupo nunca vazio");
        let na_colecao = melhor.na_colecao || membros.iter().any(|m| m.na_colecao);
        saida.push(Escolha {
            album: melhor.album.clone(),
            ano: melhor.ano,
            candidato: melhor.clone(),
            na_colecao,
            completude: duas_casas(melhor.faixas as f64 / maior),
        });
    }
    saida.sort_by(|a, b| {
        (a.ano.is_none(), a.ano.unwrap_or(0), chave_album(&a.album)).cmp(&(
            b.ano.is_none(),
            b.ano.unwrap_or(0),
            chave_album(&b.album),
        ))
    });
    saida.truncate(MAX_ALBUNS);
    saida
}

/// Pode baixar sem perguntar (pedido automático): sem perdas, completo e nota boa.
pub fn automatico(e: &Escolha) -> bool {
    let c = &e.candidato;
    e.completude >= 1.0 && c.sem_perdas() && c.nota >= 0.7 && matches!(c.confianca, Confianca::Alta | Confianca::Media)
}

pub fn resumo(achados: usize, pulados: usize) -> String {
    let mut t = if achados > 0 {
        format!("{achados} álbum(ns) pedidos")
    } else {
        "nenhum álbum novo".to_owned()
    };
    if pulados > 0 {
        t.push_str(&format!("; {pulados} já na coleção"));
    }
    t
}

#[cfg(test)]
mod testes {
    use super::super::ranqueamento::testes::{Album, arquivos, resp};
    use super::super::ranqueamento::{Opcoes, ranquear};
    use super::*;

    /// O caso do `test_discografia_vira_um_pedido_por_album` do Python.
    #[test]
    fn um_por_album_em_ordem_de_ano() {
        let base = r"@@share\Musica\Tower Of Power";
        let a = |u: &str, pasta: &str, n: usize, tamanho: u64| {
            resp(
                u,
                arquivos(Album {
                    pasta,
                    n,
                    tamanho,
                    extras: &["rip.log"],
                    ..Default::default()
                }),
            )
        };
        let top = format!("{base}\\(1993) T.O.P");
        let oak = format!("{base}\\(1974) Back to Oakland");
        let oak2 = format!("{base}\\Back To Oakland (Remastered)");
        let tp = format!("{base}\\(1973) Tower of Power");
        let disco = format!("{base}\\Tower of Power - Discography");
        let r = [
            a("a", &top, 5, 30_000_000),
            a("b", &top, 5, 30_000_000),
            a("a", &oak, 4, 20_000_000),
            a("c", &oak2, 2, 10_000_000),
            a("a", &tp, 3, 25_000_000),
            a("d", &disco, 50, 5_000_000),
            a("e", r"@@x\Earth Wind & Fire\(1975) That's the Way", 4, 15_000_000),
        ];
        let c = ranquear("tower of power", &r, &Opcoes::default());
        let e = escolhas("tower of power", &c);
        let albuns: Vec<&str> = e.iter().map(|x| x.album.as_str()).collect();
        assert_eq!(
            albuns,
            ["Tower of Power", "Back to Oakland", "T.O.P"],
            "por ano, sem a pasta-discografia"
        );
        let oakland = e.iter().find(|x| x.album.contains("Oakland")).unwrap();
        assert_eq!(oakland.candidato.faixas, 4, "a cópia completa, não a de 2 faixas");
        assert!(e.iter().all(automatico));
        assert_eq!(resumo(3, 1), "3 álbum(ns) pedidos; 1 já na coleção");
        assert_eq!(resumo(0, 0), "nenhum álbum novo");
    }

    #[test]
    fn chave_sem_edicao_nem_ano() {
        assert_eq!(chave_album("Back To Oakland (Remastered 2004)"), "back to oakland");
        assert_eq!(chave_album("T.O.P (Deluxe Edition)"), "top");
        assert_eq!(chave_album("1999"), "");
    }
}
