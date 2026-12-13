//! O que vai para cada aparelho (R5.4): tudo, ou artistas, álbuns, playlists e as mais tocadas; um limite
//! de espaço; e a limpeza do que não toca no aparelho há meses (desligada por padrão).
//!
//! A escolha é sempre por **álbum inteiro** (a pasta dos prontos), como na sincronização: uma playlist leva
//! os álbuns das faixas dela. Com limite de espaço, entra primeiro o que foi escolhido à mão (álbuns,
//! artistas, playlists), depois as mais tocadas, depois o resto (com "tudo"), cada grupo do mais tocado
//! para o menos; o que não cabe fica de fora e é contado.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// A escolha guardada de um aparelho (`aparelhos.selecao`). Campos que faltam valem o padrão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selecao {
    /// Tudo dos prontos (o comportamento do Syncthing). Com `false`, só o escolhido abaixo.
    pub tudo: bool,
    /// Artistas: a pasta de primeiro nível dos prontos (sem diferença de maiúsculas).
    pub artistas: Vec<String>,
    /// Álbuns: a pasta relativa aos prontos, com `/`.
    pub albuns: Vec<String>,
    /// Playlists: o nome em `Playlists/` (sem a extensão).
    pub playlists: Vec<String>,
    /// Os N álbuns mais tocados (no PC e neste aparelho). 0: nenhum.
    pub mais_tocadas: u32,
    /// Limite de espaço em MB. 0: sem limite.
    pub limite_mb: u64,
    /// Tira o que não toca no aparelho há N meses (só o que veio por "tudo"). 0: desligada.
    pub limpeza_meses: u32,
}

impl Default for Selecao {
    fn default() -> Self {
        Selecao {
            tudo: true,
            artistas: Vec::new(),
            albuns: Vec::new(),
            playlists: Vec::new(),
            mais_tocadas: 0,
            limite_mb: 0,
            limpeza_meses: 0,
        }
    }
}

impl Selecao {
    /// Lê o JSON guardado (nulo ou inválido: o padrão, tudo).
    pub fn de(v: &serde_json::Value) -> Selecao {
        if v.is_null() {
            return Selecao::default();
        }
        serde_json::from_value(v.clone()).unwrap_or_default()
    }

    pub fn para_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    /// Limpa nomes vazios e repetidos e confere os limites. Erro com a mensagem para o aparelho.
    pub fn validar(mut self) -> Result<Selecao, String> {
        let limpar = |v: &mut Vec<String>| {
            let mut vistos = HashSet::new();
            v.retain(|x| {
                let x = x.trim();
                !x.is_empty() && !x.contains("..") && vistos.insert(x.to_lowercase())
            });
            for x in v.iter_mut() {
                *x = x.trim().trim_matches('/').replace('\\', "/");
            }
        };
        limpar(&mut self.artistas);
        limpar(&mut self.albuns);
        limpar(&mut self.playlists);
        if self.artistas.len() + self.albuns.len() + self.playlists.len() > 5000 {
            return Err("escolha grande demais".into());
        }
        if self.mais_tocadas > 5000 || self.limpeza_meses > 120 {
            return Err("número fora do intervalo".into());
        }
        Ok(self)
    }

    /// Nada escolhido: o aparelho não recebe nada.
    pub fn vazia(&self) -> bool {
        !self.tudo
            && self.artistas.is_empty()
            && self.albuns.is_empty()
            && self.playlists.is_empty()
            && self.mais_tocadas == 0
    }
}

/// O que a escolha precisa saber, por pasta de álbum (relativa aos prontos).
#[derive(Debug, Clone, Default)]
pub struct Contexto {
    /// Vezes tocadas (PC + este aparelho).
    pub vezes: HashMap<String, u64>,
    /// Última vez tocada **neste aparelho** (segundos).
    pub ultima_no_aparelho: HashMap<String, i64>,
    /// Quando chegou a este aparelho (segundos; o arquivo mais antigo).
    pub chegou: HashMap<String, i64>,
    /// Playlist (nome, sem diferença de maiúsculas) → pastas de álbum das faixas dela.
    pub playlists: HashMap<String, HashSet<String>>,
    pub agora: i64,
}

/// O resultado: as pastas que vão e quantas ficaram de fora e por quê.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Escolha {
    pub vao: HashSet<String>,
    pub fora_por_espaco: usize,
    pub fora_por_limpeza: usize,
}

fn artista_de(pasta: &str) -> String {
    pasta.split('/').next().unwrap_or("").to_lowercase()
}

/// Escolhe entre os álbuns (pasta, bytes) dos prontos.
pub fn escolher(albuns: &[(String, u64)], s: &Selecao, cx: &Contexto) -> Escolha {
    let artistas: HashSet<String> = s.artistas.iter().map(|a| a.to_lowercase()).collect();
    let albuns_sel: HashSet<String> = s.albuns.iter().map(|a| a.to_lowercase()).collect();
    let de_playlists: HashSet<String> = s
        .playlists
        .iter()
        .filter_map(|p| cx.playlists.get(&p.to_lowercase()))
        .flatten()
        .map(|p| p.to_lowercase())
        .collect();
    let vezes = |p: &str| cx.vezes.get(p).copied().unwrap_or(0);
    // as mais tocadas: as N pastas com mais vezes (pelo menos uma)
    let mut por_vezes: Vec<&(String, u64)> = albuns.iter().filter(|(p, _)| vezes(p) > 0).collect();
    por_vezes.sort_by(|a, b| vezes(&b.0).cmp(&vezes(&a.0)).then(a.0.cmp(&b.0)));
    let mais: HashSet<&str> = por_vezes
        .iter()
        .take(s.mais_tocadas as usize)
        .map(|(p, _)| p.as_str())
        .collect();
    let limite_limpeza = (s.limpeza_meses > 0).then(|| cx.agora - i64::from(s.limpeza_meses) * 30 * 86_400);

    // prioridade: 0 à mão, 1 mais tocadas, 2 tudo
    let mut candidatos: Vec<(u8, &str, u64)> = Vec::new();
    let mut fora_por_limpeza = 0;
    for (pasta, bytes) in albuns {
        let p = pasta.to_lowercase();
        let prioridade =
            if albuns_sel.contains(&p) || artistas.contains(&artista_de(pasta)) || de_playlists.contains(&p) {
                0
            } else if mais.contains(pasta.as_str()) {
                1
            } else if s.tudo {
                // a limpeza só tira o que veio por "tudo", está no aparelho há mais que o prazo e não tocou
                // nele desde então
                if let Some(lim) = limite_limpeza {
                    let chegou = cx.chegou.get(pasta).copied();
                    let tocou = cx.ultima_no_aparelho.get(pasta).copied().unwrap_or(0);
                    if chegou.is_some_and(|c| c < lim) && tocou < lim {
                        fora_por_limpeza += 1;
                        continue;
                    }
                }
                2
            } else {
                continue;
            };
        candidatos.push((prioridade, pasta, *bytes));
    }
    candidatos.sort_by(|a, b| a.0.cmp(&b.0).then(vezes(b.1).cmp(&vezes(a.1))).then(a.1.cmp(b.1)));
    let limite = s.limite_mb.saturating_mul(1024 * 1024);
    let mut usado = 0u64;
    let mut e = Escolha {
        fora_por_limpeza,
        ..Default::default()
    };
    for (_, pasta, bytes) in candidatos {
        if limite > 0 && usado + bytes > limite {
            e.fora_por_espaco += 1;
            continue;
        }
        usado += bytes;
        e.vao.insert(pasta.to_owned());
    }
    e
}

/// As pastas de álbum das faixas de uma playlist `.m3u`/`.m3u8` dos prontos (caminhos relativos à pasta
/// `Playlists/`, como a ponte grava, ou aos prontos).
pub fn pastas_da_playlist(texto: &str) -> HashSet<String> {
    texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let l = l.replace('\\', "/");
            let l = l.trim_start_matches("../").trim_start_matches("./");
            l.rsplit_once('/').map(|(pasta, _)| pasta.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn albuns() -> Vec<(String, u64)> {
        [
            ("Massive Attack/Mezzanine", 80),
            ("Massive Attack/Blue Lines", 60),
            ("Portishead/Dummy", 50),
            ("Tim Maia/Racional", 40),
            ("Clube da Esquina/Clube da Esquina 2", 90),
        ]
        .into_iter()
        .map(|(p, b)| (p.to_owned(), b * MB))
        .collect()
    }

    fn vao(e: &Escolha) -> Vec<&str> {
        let mut v: Vec<&str> = e.vao.iter().map(String::as_str).collect();
        v.sort();
        v
    }

    #[test]
    fn padrao_e_tudo() {
        let e = escolher(&albuns(), &Selecao::default(), &Contexto::default());
        assert_eq!(e.vao.len(), 5);
        assert_eq!(Selecao::de(&serde_json::Value::Null), Selecao::default());
        assert_eq!(Selecao::de(&serde_json::json!({"limite_mb": 5})).limite_mb, 5);
        assert!(Selecao::de(&serde_json::json!({"limite_mb": 5})).tudo);
    }

    #[test]
    fn artista_album_playlist_e_mais_tocadas() {
        let mut cx = Contexto::default();
        cx.playlists.insert(
            "estrada".into(),
            pastas_da_playlist("#EXTM3U\n../Portishead/Dummy/01 Mysterons.opus\n"),
        );
        cx.vezes.insert("Tim Maia/Racional".into(), 9);
        cx.vezes.insert("Clube da Esquina/Clube da Esquina 2".into(), 3);
        let s = Selecao {
            tudo: false,
            artistas: vec!["massive attack".into()],
            playlists: vec!["Estrada".into()],
            mais_tocadas: 1,
            ..Default::default()
        };
        let e = escolher(&albuns(), &s, &cx);
        assert_eq!(
            vao(&e),
            [
                "Massive Attack/Blue Lines",
                "Massive Attack/Mezzanine",
                "Portishead/Dummy",
                "Tim Maia/Racional"
            ]
        );
        let s = Selecao {
            tudo: false,
            albuns: vec!["Portishead/Dummy/".into()],
            ..Default::default()
        }
        .validar()
        .unwrap();
        assert_eq!(vao(&escolher(&albuns(), &s, &cx)), ["Portishead/Dummy"]);
        let nada = Selecao {
            tudo: false,
            ..Default::default()
        };
        assert!(nada.vazia() && escolher(&albuns(), &nada, &cx).vao.is_empty());
    }

    #[test]
    fn limite_de_espaco_por_prioridade() {
        let mut cx = Contexto::default();
        cx.vezes.insert("Tim Maia/Racional".into(), 9);
        let s = Selecao {
            albuns: vec!["Clube da Esquina/Clube da Esquina 2".into()],
            mais_tocadas: 1,
            limite_mb: 200,
            ..Default::default()
        };
        // à mão (90) + mais tocada (40) + do resto, em ordem: Blue Lines (60) cabe, o resto não
        let e = escolher(&albuns(), &s, &cx);
        assert_eq!(
            vao(&e),
            [
                "Clube da Esquina/Clube da Esquina 2",
                "Massive Attack/Blue Lines",
                "Tim Maia/Racional"
            ]
        );
        assert_eq!(e.fora_por_espaco, 2);
    }

    #[test]
    fn limpeza_so_do_que_veio_por_tudo_e_nao_toca() {
        let dia = 86_400;
        let mut cx = Contexto {
            agora: 400 * dia,
            ..Default::default()
        };
        for (p, _) in albuns() {
            cx.chegou.insert(p, 10 * dia);
        }
        cx.ultima_no_aparelho.insert("Portishead/Dummy".into(), 390 * dia);
        cx.chegou.insert("Tim Maia/Racional".into(), 380 * dia); // chegou há pouco
        let s = Selecao {
            albuns: vec!["Massive Attack/Mezzanine".into()],
            limpeza_meses: 3,
            ..Default::default()
        };
        let e = escolher(&albuns(), &s, &cx);
        assert_eq!(
            vao(&e),
            ["Massive Attack/Mezzanine", "Portishead/Dummy", "Tim Maia/Racional"]
        );
        assert_eq!(e.fora_por_limpeza, 2);
        // desligada: nada sai
        let e = escolher(&albuns(), &Selecao::default(), &cx);
        assert_eq!((e.vao.len(), e.fora_por_limpeza), (5, 0));
    }

    #[test]
    fn validar_limpa_e_recusa() {
        let s = Selecao {
            artistas: vec![" A ".into(), "a".into(), "".into(), "../x".into()],
            ..Default::default()
        }
        .validar()
        .unwrap();
        assert_eq!(s.artistas, ["A"]);
        assert!(
            Selecao {
                limpeza_meses: 999,
                ..Default::default()
            }
            .validar()
            .is_err()
        );
    }
}
