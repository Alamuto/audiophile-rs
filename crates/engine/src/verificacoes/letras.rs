//! Letras ruins ou inexistentes: a faixa sem letra ou com letra não sincronizada procura uma sincronizada nos
//! plugins de letra. Instrumental puro está "ok", nunca "falta letra": pelos metadados (gênero, título), pela
//! resposta dos plugins ou pela marca que a pessoa pôs à mão.

use core_model::texto::tokens;

/// Gêneros que dizem que a faixa não tem voz.
const GENEROS_SEM_VOZ: &[&str] = &[
    "instrumental",
    "instrumentais",
    "soundtrack instrumental",
    "ambient",
    "drone",
    "classical",
    "classica",
    "classico",
    "orchestral",
    "orquestral",
    "chamber music",
    "baroque",
    "barroco",
    "post rock instrumental",
    "lofi instrumental",
    "piano solo",
    "white noise",
    "ruido branco",
    "sound effects",
];

/// Pelos metadados: o gênero ou o título diz instrumental.
pub fn instrumental_pelos_metadados(titulo: &str, generos: &[String]) -> bool {
    let g = generos.iter().any(|g| {
        let t = tokens(g).join(" ");
        GENEROS_SEM_VOZ.contains(&t.as_str()) || tokens(g).iter().any(|x| x == "instrumental")
    });
    let t = tokens(titulo);
    g || t.iter().any(|x| x == "instrumental") && !t.iter().any(|x| x == "vocal" || x == "vocals")
}

/// A resposta de um plugin de letra diz instrumental? (`[instrumental]`, `instrumental`, `[Instrumental]` sozinho
/// no arquivo, ou a marca do LRC `[au:instrumental]`.)
pub fn resposta_instrumental(texto: &str) -> bool {
    let t: String = texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            // tira as marcas de tempo do começo: "[00:00.00]Instrumental"
            let mut l = l;
            while let Some(r) = l.strip_prefix('[').and_then(|r| r.split_once(']')) {
                if r.0.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    l = r.1.trim();
                } else {
                    break;
                }
            }
            l.to_lowercase()
        })
        .collect::<Vec<_>>()
        .join(" ");
    matches!(
        t.trim_matches(|c: char| !c.is_alphanumeric() && c != ':'),
        "instrumental" | "au:instrumental" | "instrumental track" | "♪ instrumental ♪" | "this track is instrumental"
    ) || t.trim() == "[instrumental]"
}

/// O estado da letra de uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situacao {
    /// tem sincronizada (ou um `.lrc` que a pessoa pôs, que vence sempre)
    Boa,
    /// instrumental: está ok
    Instrumental,
    /// só simples
    NaoSincronizada,
    Falta,
}

/// `grau`: 2 sincronizada, 1 simples, 0 nada. `lrc_ao_lado`: a pessoa pôs um `.lrc`; `instrumental`: a faixa
/// já se sabe instrumental (metadados, marca, plugin).
pub fn situacao(grau: u8, lrc_ao_lado: bool, instrumental: bool) -> Situacao {
    if grau >= 2 || lrc_ao_lado {
        Situacao::Boa
    } else if instrumental {
        Situacao::Instrumental
    } else if grau == 1 {
        Situacao::NaoSincronizada
    } else {
        Situacao::Falta
    }
}

/// O que os plugins responderam, na ordem deles.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resposta {
    pub plugin: String,
    pub texto: String,
}

/// A escolha: a primeira com o tempo das palavras; senão, a primeira sincronizada; sem nenhuma e a faixa sem letra, a primeira simples; ou "instrumental"
/// se algum plugin disse isso e nenhum trouxe letra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Escolha {
    Sincronizada(Resposta),
    Simples(Resposta),
    Instrumental(String),
}

pub fn escolher(respostas: &[Resposta], grau_atual: u8) -> Option<Escolha> {
    // 2 com o tempo das palavras, 1 por linha
    let grau =
        |t: &str| core_meta::letras::interpretar(t).map_or(0, |l| u8::from(l.sincronizada()) + u8::from(l.rica()));
    let com = |g: u8| {
        respostas
            .iter()
            .find(|r| !resposta_instrumental(&r.texto) && grau(&r.texto) == g)
    };
    if let Some(r) = com(2).or_else(|| com(1)) {
        return Some(Escolha::Sincronizada(r.clone()));
    }
    let simples = respostas
        .iter()
        .find(|r| !resposta_instrumental(&r.texto) && !r.texto.trim().is_empty());
    match simples {
        Some(r) if grau_atual == 0 => Some(Escolha::Simples(r.clone())),
        Some(_) => None,
        None => respostas
            .iter()
            .find(|r| resposta_instrumental(&r.texto))
            .map(|r| Escolha::Instrumental(r.plugin.clone())),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn r(p: &str, t: &str) -> Resposta {
        Resposta {
            plugin: p.into(),
            texto: t.into(),
        }
    }

    #[test]
    fn instrumental_pelos_metadados_e_pela_resposta() {
        assert!(instrumental_pelos_metadados("Faixa", &["Instrumental".into()]));
        assert!(instrumental_pelos_metadados("Faixa", &["Ambient".into()]));
        assert!(instrumental_pelos_metadados(
            "Faixa",
            &["Post-Rock; Instrumental Rock".into()]
        ));
        assert!(instrumental_pelos_metadados("Clocks (Instrumental)", &["Rock".into()]));
        assert!(!instrumental_pelos_metadados(
            "Clocks (Instrumental Vocal Mix)",
            &["Rock".into()]
        ));
        assert!(!instrumental_pelos_metadados("Clocks", &["Rock".into(), "Pop".into()]));
        assert!(resposta_instrumental("[instrumental]"));
        assert!(resposta_instrumental("Instrumental\n"));
        assert!(resposta_instrumental("[00:00.00]Instrumental"));
        assert!(resposta_instrumental("[au:instrumental]"));
        assert!(!resposta_instrumental("A letra fala de um instrumental bonito"));
        assert!(!resposta_instrumental("[00:01.00]oi\n[00:02.00]tchau"));
    }

    #[test]
    fn instrumental_e_ok_nunca_falta() {
        assert_eq!(situacao(0, false, true), Situacao::Instrumental);
        assert_eq!(situacao(1, false, true), Situacao::Instrumental);
        assert_eq!(situacao(0, false, false), Situacao::Falta);
        assert_eq!(situacao(1, false, false), Situacao::NaoSincronizada);
        assert_eq!(situacao(2, false, false), Situacao::Boa);
        assert_eq!(situacao(0, true, false), Situacao::Boa, "o .lrc da pessoa vence");
    }

    #[test]
    fn escolhe_sincronizada_simples_ou_instrumental() {
        let s = r("a", "[00:01.00]oi\n[00:02.00]tchau");
        let p = r("b", "oi\ntchau");
        let i = r("c", "[instrumental]");
        assert_eq!(
            escolher(&[p.clone(), s.clone()], 1),
            Some(Escolha::Sincronizada(s.clone()))
        );
        let rica = r("d", "[00:01.00]<00:01.00>oi <00:01.50>você\n[00:02.00]tchau");
        assert_eq!(
            escolher(&[s.clone(), rica.clone()], 1),
            Some(Escolha::Sincronizada(rica)),
            "a palavra por palavra ganha da por linha"
        );
        assert_eq!(escolher(&[p.clone(), i.clone()], 0), Some(Escolha::Simples(p.clone())));
        assert_eq!(
            escolher(std::slice::from_ref(&p), 1),
            None,
            "simples por simples não troca"
        );
        assert_eq!(
            escolher(std::slice::from_ref(&i), 0),
            Some(Escolha::Instrumental("c".into()))
        );
        assert_eq!(escolher(&[], 0), None);
    }
}
