//! As estatísticas do que tocou, contadas sobre a tabela `historico`. O PC e o celular usam a mesma conta.
//!
//! Só entra o que tem data. As contagens que o celular manda ao PC (`aparelho_tocadas`) são acumuladas e
//! sem data, então não cabem num período e ficam de fora.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::params;

use crate::{Banco, Reproducao, Res};

/// Quantas reproduções, no máximo, entram na conta (as mais novas).
const MAX_REPRODUCOES: i64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contagem {
    pub nome: String,
    /// Faixa: o caminho (ou, sem arquivo aqui, o título e os artistas). Álbum: o nome do álbum. Artista: o nome.
    pub chave: String,
    pub vezes: u32,
    pub ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estatisticas {
    pub reproducoes: u32,
    pub ms: u64,
    pub faixas_distintas: u32,
    pub artistas: Vec<Contagem>,
    pub albuns: Vec<Contagem>,
    pub faixas: Vec<Contagem>,
    /// Na hora local.
    pub por_hora: [u32; 24],
    /// Domingo primeiro.
    pub por_dia: [u32; 7],
    /// Maior sequência de dias seguidos com música.
    pub dias_seguidos: u32,
    /// A reprodução mais antiga do período (0 sem nenhuma).
    pub primeira: i64,
}

/// Ranking por chave, do mais tocado; empate pelo tempo ouvido.
fn ranking(m: HashMap<String, (String, u32, u64)>, n: usize) -> Vec<Contagem> {
    let mut v: Vec<Contagem> = m
        .into_iter()
        .map(|(chave, (nome, vezes, ms))| Contagem { nome, chave, vezes, ms })
        .collect();
    v.sort_by(|a, b| b.vezes.cmp(&a.vezes).then(b.ms.cmp(&a.ms)).then(a.nome.cmp(&b.nome)));
    v.truncate(n);
    v
}

/// Conta `historico` (da mais nova para a mais velha).
///
/// `colecao` dá os artistas de cada caminho, já separados do jeito certo ("Black Country, New Road" é um
/// só). Para faixa fora da coleção vale o texto do histórico: `;A;B;` no PC; "A, B" no celular, cortado só
/// quando cada parte é um artista que a coleção conhece. `fuso` dá, para um instante (segundos Unix),
/// quantos segundos a hora local está à frente do UTC. `limite` é o tamanho de cada ranking.
pub fn contar<'a>(
    historico: &[Reproducao],
    colecao: impl Iterator<Item = (&'a str, &'a [String])>,
    fuso: impl Fn(i64) -> i64,
    limite: usize,
) -> Estatisticas {
    let por_caminho: HashMap<&str, &[String]> = colecao.collect();
    let nomes: HashSet<String> = por_caminho
        .values()
        .flat_map(|a| a.iter().map(|a| a.to_lowercase()))
        .collect();
    let (mut artistas, mut albuns, mut faixas) = (HashMap::new(), HashMap::new(), HashMap::new());
    let (mut por_hora, mut por_dia) = ([0u32; 24], [0u32; 7]);
    let mut dias = BTreeSet::new();
    let (mut total, mut ms, mut primeira) = (0u32, 0u64, 0i64);
    for r in historico {
        total += 1;
        ms += r.tocado_ms;
        primeira = if primeira == 0 {
            r.quando
        } else {
            primeira.min(r.quando)
        };
        let local = r.quando + fuso(r.quando);
        let dia = local.div_euclid(86_400);
        dias.insert(dia);
        por_hora[(local.rem_euclid(86_400) / 3600) as usize] += 1;
        // 1/1/1970 foi uma quinta-feira (4, com domingo = 0)
        por_dia[((dia + 4).rem_euclid(7)) as usize] += 1;
        let somar = |m: &mut HashMap<String, (String, u32, u64)>, chave: &str, nome: &str| {
            let e = m.entry(chave.to_owned()).or_insert_with(|| (nome.to_owned(), 0, 0));
            e.1 += 1;
            e.2 += r.tocado_ms;
        };
        let titulo = if r.titulo.is_empty() { &r.caminho } else { &r.titulo };
        if r.caminho.is_empty() {
            // do Spotify, sem arquivo aqui
            somar(&mut faixas, &format!("{}\n{}", r.titulo, r.artistas), titulo);
        } else {
            somar(&mut faixas, &r.caminho, titulo);
        }
        if !r.album.is_empty() {
            somar(&mut albuns, &r.album, &r.album);
        }
        let da_faixa: Vec<&str> = match por_caminho.get(r.caminho.as_str()) {
            Some(v) => v.iter().map(String::as_str).collect(),
            None if r.artistas.starts_with(';') => r.artistas.split(';').map(str::trim).collect(),
            None => {
                let partes: Vec<&str> = r
                    .artistas
                    .split(", ")
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                    .collect();
                if partes.len() > 1 && partes.iter().all(|p| nomes.contains(&p.to_lowercase())) {
                    partes
                } else {
                    vec![r.artistas.trim()]
                }
            }
        };
        for a in da_faixa.into_iter().filter(|a| !a.is_empty()) {
            somar(&mut artistas, a, a);
        }
    }
    // a maior sequência de dias seguidos
    let (mut melhor, mut atual, mut antes) = (0u32, 0u32, None);
    for &d in &dias {
        atual = if antes == Some(d - 1) { atual + 1 } else { 1 };
        melhor = melhor.max(atual);
        antes = Some(d);
    }
    Estatisticas {
        reproducoes: total,
        ms,
        faixas_distintas: faixas.len() as u32,
        artistas: ranking(artistas, limite),
        albuns: ranking(albuns, limite),
        faixas: ranking(faixas, limite),
        por_hora,
        por_dia,
        dias_seguidos: melhor,
        primeira,
    }
}

impl Banco {
    /// Os hashes das capas de alguma faixa, álbum ou artista.
    pub fn capas_em_uso(&self) -> Res<std::collections::HashSet<String>> {
        let mut st = self.conn.prepare(
            "SELECT capa FROM faixas WHERE capa IS NOT NULL
                 UNION SELECT escolhida FROM capas_album UNION SELECT online FROM capas_album
                 UNION SELECT mini FROM fotos_artista",
        )?;
        let v = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// As reproduções de `desde` em diante (0 = todas), da mais nova para a mais velha, para [`contar`].
    pub fn historico_para_contar(&self, desde: i64) -> Res<Vec<Reproducao>> {
        let mut st = self.conn.prepare(
            "SELECT faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho
             FROM historico WHERE quando >= ?1 ORDER BY quando DESC, id DESC LIMIT ?2",
        )?;
        let v = st
            .query_map(params![desde, MAX_REPRODUCOES], Reproducao::da_linha)?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const DIA: i64 = 86_400;
    /// Domingo, 4/1/1970, 0h UTC.
    const DOMINGO: i64 = 3 * DIA;

    fn r(caminho: &str, artistas: &str, quando: i64) -> Reproducao {
        Reproducao {
            faixa_id: None,
            caminho: caminho.into(),
            titulo: format!("T{caminho}"),
            artistas: artistas.into(),
            album: "Disco".into(),
            duracao_ms: 180_000,
            quando,
            tocado_ms: 90_000,
            aparelho: "desktop".into(),
        }
    }

    fn conta(h: &[Reproducao], fuso: i64) -> Estatisticas {
        contar(h, std::iter::empty(), |_| fuso, 10)
    }

    #[test]
    fn vazio() {
        let e = conta(&[], 0);
        assert_eq!((e.reproducoes, e.ms, e.dias_seguidos, e.primeira), (0, 0, 0, 0));
        assert!(e.faixas.is_empty() && e.artistas.is_empty() && e.albuns.is_empty());
        assert_eq!(e.por_hora.iter().sum::<u32>(), 0);
    }

    #[test]
    fn periodo_inclui_o_primeiro_segundo() {
        let b = Banco::em_memoria().unwrap();
        for q in [100, 200, 300] {
            b.registrar_reproducao(&r("a", "X", q)).unwrap();
        }
        let n = |desde| b.historico_para_contar(desde).unwrap().len();
        assert_eq!((n(0), n(200), n(201), n(301)), (3, 2, 1, 0));
        assert_eq!(b.historico_para_contar(0).unwrap()[0].quando, 300);
    }

    #[test]
    fn fuso_muda_a_hora_e_o_dia() {
        // domingo, 1h30 UTC: em Brasília ainda é sábado, 22h30
        let h = [r("a", "X", DOMINGO + 5400)];
        let utc = conta(&h, 0);
        assert_eq!((utc.por_hora[1], utc.por_dia[0]), (1, 1));
        let br = conta(&h, -3 * 3600);
        assert_eq!((br.por_hora[22], br.por_dia[6]), (1, 1));
        // o fuso é o de cada instante (horário de verão)
        let h = [r("a", "X", DOMINGO), r("a", "X", DOMINGO + DIA)];
        let e = contar(&h, std::iter::empty(), |q| if q > DOMINGO { 3600 } else { 0 }, 10);
        assert_eq!((e.por_hora[0], e.por_hora[1]), (1, 1));
    }

    #[test]
    fn dias_seguidos_pega_a_maior_sequencia() {
        let dia = |n: i64| r("a", "X", DOMINGO + n * DIA + 60);
        // 0, 1, 2 (duas vezes no 1) e depois 5, 6
        let h = [dia(6), dia(5), dia(2), dia(1), dia(1), dia(0)];
        assert_eq!(conta(&h, 0).dias_seguidos, 3);
        assert_eq!(conta(&h[..1], 0).dias_seguidos, 1);
        // 23h e 1h UTC são dois dias; três horas antes, um só
        let h = [r("a", "X", DOMINGO + 3600), r("a", "X", DOMINGO - 3600)];
        assert_eq!(conta(&h, 0).dias_seguidos, 2);
        assert_eq!(conta(&h, -3 * 3600).dias_seguidos, 1);
    }

    #[test]
    fn artistas_da_colecao_do_pc_e_do_celular() {
        let nc = vec!["Black Country, New Road".to_owned()];
        let (a, b) = (vec!["A".to_owned()], vec!["B".to_owned()]);
        let col = [("1", nc.as_slice()), ("2", a.as_slice()), ("3", b.as_slice())];
        let h = [
            r("1", "Black Country, New Road", 5),
            // fora da coleção: só separa o que ela conhece
            r("fora1", "A, B", 4),
            r("fora2", "Tyler, The Creator", 3),
            // como o PC guarda
            r("fora3", ";A;Novo;", 2),
        ];
        let e = contar(&h, col.into_iter(), |_| 0, 10);
        let v = |n: &str| e.artistas.iter().find(|x| x.chave == n).map(|x| x.vezes);
        assert_eq!((v("A"), v("B"), v("Novo")), (Some(2), Some(1), Some(1)));
        assert_eq!(v("Black Country, New Road"), Some(1));
        assert_eq!(v("Tyler, The Creator"), Some(1));
        assert_eq!(e.artistas.len(), 5);
    }

    #[test]
    fn ranking_ordem_limite_e_faixas_sem_arquivo() {
        let sem = |t: &str, q| Reproducao {
            titulo: t.into(),
            ..r("", "X", q)
        };
        let h = [
            r("a", "X", 5),
            r("a", "X", 4),
            sem("Um", 3),
            sem("Dois", 2),
            r("b", "X", 1),
        ];
        let e = contar(&h, std::iter::empty(), |_| 0, 2);
        assert_eq!((e.reproducoes, e.faixas_distintas, e.primeira), (5, 4, 1));
        assert_eq!(e.faixas.len(), 2);
        assert_eq!(
            (e.faixas[0].chave.as_str(), e.faixas[0].vezes, e.faixas[0].ms),
            ("a", 2, 180_000)
        );
        assert_eq!((e.albuns[0].vezes, e.ms), (5, 450_000));
    }
}
