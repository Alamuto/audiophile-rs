//! Dados e metadados: as tags da faixa (título, artista, álbum, ano, número, gênero, capa) contra o que os plugins
//! de metadados respondem, campo a campo. Nada é gravado aqui: o aceite (por campo, por faixa ou tudo) passa pelo
//! editor de informações (`core_pipeline::metadados::editor`), que grava numa cópia e troca de lugar.

use std::collections::BTreeMap;

use core_pipeline::metadados::editor::Campo;
use serde::{Deserialize, Serialize};

/// Um campo que a verificação compara.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CampoV {
    Titulo,
    Artista,
    Album,
    Ano,
    Numero,
    Genero,
    Capa,
}

impl CampoV {
    pub const TODOS: [CampoV; 7] = [
        CampoV::Titulo,
        CampoV::Artista,
        CampoV::Album,
        CampoV::Ano,
        CampoV::Numero,
        CampoV::Genero,
        CampoV::Capa,
    ];

    /// O campo do editor (a capa vai à parte).
    pub fn do_editor(self) -> Option<Campo> {
        Some(match self {
            CampoV::Titulo => Campo::Titulo,
            CampoV::Artista => Campo::Artista,
            CampoV::Album => Campo::Album,
            CampoV::Ano => Campo::Data,
            CampoV::Numero => Campo::Faixa,
            CampoV::Genero => Campo::Genero,
            CampoV::Capa => return None,
        })
    }

    pub fn nome(self) -> &'static str {
        match self {
            CampoV::Titulo => i18n::tr!("Título"),
            CampoV::Artista => i18n::tr!("Artista"),
            CampoV::Album => i18n::tr!("Álbum"),
            CampoV::Ano => i18n::tr!("Ano"),
            CampoV::Numero => i18n::tr!("Número"),
            CampoV::Genero => i18n::tr!("Gênero"),
            CampoV::Capa => i18n::tr!("Capa"),
        }
    }
}

/// O que um plugin de metadados disse de uma faixa.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DadosDePlugin {
    pub plugin: String,
    pub campos: BTreeMap<Campo, String>,
    pub capa: Option<Vec<u8>>,
}

/// Uma diferença.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diferenca {
    pub campo: CampoV,
    pub agora: String,
    pub sugerido: String,
    pub plugin: String,
}

fn ano(s: &str) -> Option<u32> {
    let d: String = s.trim().chars().take_while(char::is_ascii_digit).collect();
    (d.len() == 4).then(|| d.parse().ok()).flatten()
}

fn numero(s: &str) -> Option<u32> {
    let d: String = s.trim().chars().take_while(char::is_ascii_digit).collect();
    d.parse().ok().filter(|n| *n > 0)
}

/// Os gêneros como conjunto ("Rock; Pop" = "pop;rock").
fn generos(s: &str) -> Vec<String> {
    let mut v: Vec<String> = s
        .split([';', ',', '/'])
        .map(|g| g.trim().to_lowercase())
        .filter(|g| !g.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// O plugin diz outra coisa? Vazio do plugin não é diferença; ano vale pelo ano, número pelo número, gênero pelo
/// conjunto; o resto, pelo texto (maiúscula e acento contam: é o que se conserta).
pub fn difere(campo: CampoV, agora: &str, plugin: &str) -> bool {
    let (a, p) = (agora.trim(), plugin.trim());
    if p.is_empty() {
        return false;
    }
    match campo {
        CampoV::Ano => match (ano(a), ano(p)) {
            (_, None) => false,
            (Some(x), Some(y)) => x != y,
            (None, Some(_)) => true,
        },
        CampoV::Numero => match (numero(a), numero(p)) {
            (_, None) => false,
            (x, y) => x != y,
        },
        CampoV::Genero => generos(a) != generos(p),
        CampoV::Capa => false,
        _ => a != p,
    }
}

/// O tamanho de uma capa para mostrar ("48 KB").
pub fn tamanho(b: usize) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", b.div_ceil(1024))
    }
}

/// A capa sugerida vale? A faixa não tem, ou a do plugin é bem maior (outra resolução).
pub fn capa_vale(agora: Option<usize>, plugin: usize) -> bool {
    plugin >= 1024 && agora.is_none_or(|a| plugin > a.saturating_mul(2))
}

/// As diferenças entre as tags de agora e as respostas, na ordem dos plugins: o primeiro que responde um
/// campo é o que vale para ele.
pub fn comparar(
    agora: &BTreeMap<Campo, String>,
    capa_agora: Option<usize>,
    respostas: &[DadosDePlugin],
) -> Vec<Diferenca> {
    let mut v: Vec<Diferenca> = Vec::new();
    for campo in CampoV::TODOS {
        if campo == CampoV::Capa {
            if let Some((r, c)) = respostas.iter().find_map(|r| r.capa.as_ref().map(|c| (r, c)))
                && capa_vale(capa_agora, c.len())
            {
                v.push(Diferenca {
                    campo,
                    agora: capa_agora.map(tamanho).unwrap_or_default(),
                    sugerido: tamanho(c.len()),
                    plugin: r.plugin.clone(),
                });
            }
            continue;
        }
        let Some(ed) = campo.do_editor() else { continue };
        let atual = agora.get(&ed).map(String::as_str).unwrap_or_default();
        let Some((r, p)) = respostas.iter().find_map(|r| {
            r.campos
                .get(&ed)
                .filter(|p| !p.trim().is_empty())
                .map(|p| (r, p.trim().to_owned()))
        }) else {
            continue;
        };
        if difere(campo, atual, &p) {
            v.push(Diferenca {
                campo,
                agora: atual.trim().to_owned(),
                sugerido: p,
                plugin: r.plugin.clone(),
            });
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tags(v: &[(Campo, &str)]) -> BTreeMap<Campo, String> {
        v.iter().map(|(c, s)| (*c, (*s).to_owned())).collect()
    }

    #[test]
    fn diferencas_campo_a_campo() {
        let agora = tags(&[
            (Campo::Titulo, "clocks"),
            (Campo::Artista, "Coldplay"),
            (Campo::Album, "A Rush of Blood"),
            (Campo::Data, "2002"),
            (Campo::Faixa, "05"),
            (Campo::Genero, "Rock; Pop"),
        ]);
        let p1 = DadosDePlugin {
            plugin: "um".into(),
            campos: tags(&[
                (Campo::Titulo, "Clocks"),
                (Campo::Artista, ""),
                (Campo::Data, "2002-08-26"),
                (Campo::Faixa, "5/11"),
                (Campo::Genero, "pop;rock"),
            ]),
            capa: Some(vec![0; 60_000]),
        };
        let p2 = DadosDePlugin {
            plugin: "dois".into(),
            campos: tags(&[
                (Campo::Titulo, "Outro"),
                (Campo::Album, "A Rush of Blood to the Head"),
                (Campo::Artista, "Coldplay"),
            ]),
            capa: None,
        };
        let d = comparar(&agora, Some(20_000), &[p1, p2]);
        let quais: Vec<CampoV> = d.iter().map(|x| x.campo).collect();
        assert_eq!(quais, vec![CampoV::Titulo, CampoV::Album, CampoV::Capa]);
        assert_eq!(d[0].sugerido, "Clocks");
        assert_eq!(d[0].plugin, "um", "o primeiro plugin vale");
        assert_eq!(d[1].plugin, "dois");
        assert_eq!(d[2].agora, "20 KB");
    }

    #[test]
    fn ano_numero_genero_e_capa() {
        assert!(!difere(CampoV::Ano, "2002", "2002-08-26"));
        assert!(difere(CampoV::Ano, "2003", "2002"));
        assert!(difere(CampoV::Ano, "", "2002"));
        assert!(!difere(CampoV::Ano, "2002", "sem data"));
        assert!(!difere(CampoV::Numero, "05", "5/11"));
        assert!(difere(CampoV::Numero, "4", "5"));
        assert!(!difere(CampoV::Genero, "Rock; Pop", "pop/rock"));
        assert!(difere(CampoV::Genero, "Rock", "Jazz"));
        assert!(!difere(CampoV::Titulo, "Clocks", " "));
        assert!(capa_vale(None, 30_000));
        assert!(!capa_vale(Some(30_000), 40_000));
        assert!(capa_vale(Some(30_000), 90_000));
        assert!(!capa_vale(None, 100), "um ícone não é capa");
    }
}
