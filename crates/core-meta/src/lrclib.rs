//! Letras do LRCLIB (lrclib.net): aberto, sem chave, com letras sincronizadas feitas pela comunidade.
//!
//! Primeiro a busca exata (artista, título, álbum, duração); se não achar, a busca livre, escolhendo o
//! resultado de duração mais próxima (até 3 s de diferença, para não trazer a letra de outra versão).
//!
//! A gravação se escolhe assim, sem olhar se há tempo por palavra. Depois, o tempo das palavras pode vir de outro
//! resultado, mas só se for da mesma faixa e as linhas tiverem o mesmo texto na mesma hora ([`letra_palavras`]).

use std::time::Duration;

use serde_json::Value;

use core_model::texto::comparavel;

use crate::http::{self, Res, Ritmo};
use crate::letra_palavras;
use crate::letras::Linha;

const BASE: &str = "https://lrclib.net/api";
static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(1500));

/// Letra achada online.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LetraOnline {
    /// LRC com tempos, se houver.
    pub sincronizada: Option<String>,
    /// Texto puro.
    pub simples: Option<String>,
    /// A faixa é instrumental (não tem letra, e isso é uma resposta).
    pub instrumental: bool,
    /// O tempo de cada palavra da `sincronizada`, como [`letra_palavras::escrever`] guarda.
    pub palavras: Option<String>,
    /// A procura do tempo das palavras não terminou (o serviço recusou no meio): vale tentar de novo.
    pub palavras_depois: bool,
}

impl LetraOnline {
    pub fn vazia(&self) -> bool {
        self.sincronizada.is_none() && self.simples.is_none() && !self.instrumental
    }
}

fn texto(v: &Value, chave: &str) -> Option<String> {
    v.get(chave)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn de_json(v: &Value) -> LetraOnline {
    let sincronizada = texto(v, "syncedLyrics");
    let palavras = sincronizada
        .as_deref()
        .zip(v.get("lyricsfile").and_then(Value::as_str))
        .and_then(|(lrc, y)| letra_palavras::do_registro(lrc, y, duracao_ms(v)));
    LetraOnline {
        sincronizada,
        simples: texto(v, "plainLyrics"),
        instrumental: v.get("instrumental").and_then(Value::as_bool).unwrap_or(false),
        palavras,
        palavras_depois: false,
    }
}

fn duracao_ms(v: &Value) -> u64 {
    // o `as` de um número fora da faixa para no limite, sem pânico
    (v.get("duration").and_then(Value::as_f64).unwrap_or(0.0).max(0.0) * 1000.0) as u64
}

fn perto(r: &Value, duracao_s: u32) -> bool {
    duracao_s == 0
        || r.get("duration")
            .and_then(Value::as_f64)
            .is_some_and(|d| (d - f64::from(duracao_s)).abs() <= 3.0)
}

/// O resultado é desta faixa: o mesmo título (sem os enfeites), o mesmo artista e quase a mesma duração.
fn mesma_faixa(r: &Value, artista: &str, titulo: &str, duracao_s: u32) -> bool {
    let nome = |s: &str| comparavel(&http::limpar_titulo(s));
    let (a, b) = (comparavel(&http::s(r, "artistName")), comparavel(artista));
    perto(r, duracao_s)
        && nome(&http::s(r, "trackName")) == nome(titulo)
        && !a.is_empty()
        && !b.is_empty()
        && (a.contains(&b) || b.contains(&a))
}

/// O tempo das palavras para estas linhas, entre os resultados da mesma faixa.
fn palavras_para(resultados: &[Value], linhas: &[Linha], artista: &str, titulo: &str, dur: u32) -> Option<String> {
    resultados
        .iter()
        .filter(|r| mesma_faixa(r, artista, titulo, dur))
        .find_map(|r| {
            let de = letra_palavras::do_lyricsfile(r.get("lyricsfile")?.as_str()?, duracao_ms(r))?;
            Some(letra_palavras::escrever(linhas, &letra_palavras::casar(linhas, &de)?))
        })
}

/// Junta a resposta da busca exata (se houve) com as da busca livre: por linha ganha de sem tempo, e o tempo das
/// palavras entra se algum resultado da mesma gravação o tiver.
pub fn completar(
    exata: Option<LetraOnline>,
    resultados: &[Value],
    artista: &str,
    titulo: &str,
    duracao_s: u32,
) -> Option<LetraOnline> {
    let mut l = match exata {
        None => escolher(resultados, duracao_s)?,
        Some(l) if l.sincronizada.is_none() && !l.instrumental => {
            let texto = l.simples.as_deref().map(comparavel);
            let da_faixa: Vec<Value> = resultados
                .iter()
                .filter(|r| {
                    mesma_faixa(r, artista, titulo, duracao_s) && Some(comparavel(&http::s(r, "plainLyrics"))) == texto
                })
                .cloned()
                .collect();
            escolher(&da_faixa, duracao_s)
                .filter(|x| x.sincronizada.is_some())
                .unwrap_or(l)
        }
        Some(l) => l,
    };
    if l.palavras.is_none()
        && let Some(crate::letras::Letra::Sincronizada(linhas)) =
            l.sincronizada.as_deref().and_then(crate::letras::interpretar)
    {
        l.palavras = palavras_para(resultados, &linhas, artista, titulo, duracao_s);
    }
    Some(l)
}

/// Entre os resultados da busca livre, o de duração mais próxima (até 3 s), preferindo os sincronizados.
pub fn escolher(resultados: &[Value], duracao_s: u32) -> Option<LetraOnline> {
    resultados
        .iter()
        .filter_map(|r| {
            let d = r.get("duration").and_then(Value::as_f64)?;
            let dif = (d - f64::from(duracao_s)).abs();
            perto(r, duracao_s).then(|| {
                let l = de_json(r);
                // menor é melhor: sincronizada ganha; depois, a duração mais próxima
                let peso = if l.sincronizada.is_some() { 0.0 } else { 10.0 } + dif;
                (peso, l)
            })
        })
        .filter(|(_, l)| !l.vazia())
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, l)| l)
}

fn exata(artista: &str, titulo: &str, album: &str, duracao_s: u32) -> Res<Option<Value>> {
    let dur = duracao_s.to_string();
    let mut q = vec![("artist_name", artista), ("track_name", titulo)];
    if !album.is_empty() {
        q.push(("album_name", album));
    }
    if duracao_s > 0 {
        q.push(("duration", dur.as_str()));
    }
    let r = http::get_com_ritmo(&RITMO, &format!("{BASE}/get"), &q)?;
    match r.status {
        404 => Ok(None),
        _ => r.json_ok().map(Some),
    }
}

/// A busca livre, com o título limpo.
fn livre(artista: &str, titulo: &str) -> Res<Vec<Value>> {
    let limpo = http::limpar_titulo(titulo);
    let r = http::get_com_ritmo(
        &RITMO,
        &format!("{BASE}/search"),
        &[("track_name", limpo.as_str()), ("artist_name", artista)],
    )?;
    Ok(match r.json_ok()? {
        Value::Array(v) => v,
        _ => Vec::new(),
    })
}

/// Procura a letra. `Ok(None)`: o serviço respondeu e não tem.
pub fn buscar(artista: &str, titulo: &str, album: &str, duracao_s: u32) -> Res<Option<LetraOnline>> {
    let artista = http::primeiro_artista(artista);
    if artista.is_empty() || titulo.trim().is_empty() {
        return Ok(None);
    }
    let achada = exata(&artista, titulo, album, duracao_s)?
        .map(|v| de_json(&v))
        .filter(|l| !l.vazia());
    if let Some(l) = &achada
        && (l.palavras.is_some() || l.instrumental)
    {
        return Ok(achada);
    }
    match (livre(&artista, titulo), achada) {
        (Ok(v), achada) => Ok(completar(achada, &v, &artista, titulo, duracao_s)),
        // a letra já veio: o que falta fica para depois
        (Err(_), Some(l)) => Ok(Some(LetraOnline {
            palavras_depois: true,
            ..l
        })),
        (Err(e), None) => Err(e),
    }
}

/// O tempo das palavras para uma letra que a faixa já tem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Palavras {
    /// As linhas ficam onde estão.
    Certas(String),
    /// O texto é o mesmo, mas as linhas começariam noutra hora: quem tem a letra decide.
    MudamLinhas(String),
}

/// Só o tempo das palavras, para a letra por linha que a faixa já tem. `Ok(None)`: o serviço não tem o desta letra.
pub fn buscar_palavras(
    artista: &str,
    titulo: &str,
    album: &str,
    duracao_s: u32,
    linhas: &[Linha],
) -> Res<Option<Palavras>> {
    let artista = http::primeiro_artista(artista);
    if artista.is_empty() || titulo.trim().is_empty() {
        return Ok(None);
    }
    let v = livre(&artista, titulo)?;
    if let Some(p) = palavras_para(&v, linhas, &artista, titulo, duracao_s) {
        return Ok(Some(Palavras::Certas(p)));
    }
    let Some(r) = exata(&artista, titulo, album, duracao_s)? else {
        return Ok(None);
    };
    Ok(palavras_da_exata(&r, linhas, &artista, titulo, duracao_s))
}

fn palavras_da_exata(r: &Value, linhas: &[Linha], artista: &str, titulo: &str, dur: u32) -> Option<Palavras> {
    if let Some(p) = palavras_para(std::slice::from_ref(r), linhas, artista, titulo, dur) {
        return Some(Palavras::Certas(p));
    }
    let de = letra_palavras::do_lyricsfile(r.get("lyricsfile")?.as_str()?, duracao_ms(r))?;
    let novas = letra_palavras::casar_registro(linhas, &de)?;
    Some(Palavras::MudamLinhas(letra_palavras::escrever(linhas, &novas)))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn escolhe_a_sincronizada_de_duracao_proxima() {
        let r = vec![
            json!({"duration": 200.0, "plainLyrics": "a", "syncedLyrics": null}),
            json!({"duration": 202.0, "plainLyrics": "b", "syncedLyrics": "[00:01.00]b"}),
            json!({"duration": 260.0, "plainLyrics": "c", "syncedLyrics": "[00:01.00]c"}),
        ];
        let l = escolher(&r, 201).unwrap();
        assert_eq!(l.simples.as_deref(), Some("b"));
        assert!(escolher(&r, 100).is_none(), "nenhuma perto de 100 s");
        let inst = vec![json!({"duration": 100.0, "instrumental": true})];
        assert!(escolher(&inst, 100).unwrap().instrumental);
    }

    fn com_palavras(dur: f64, titulo: &str, atraso: u64) -> Value {
        let t = |ms: u64| ms + atraso;
        json!({"duration": dur, "trackName": titulo, "artistName": "Banda Inventada", "hasWordSync": true,
            "plainLyrics": "o barco foi\nvolta já",
            "syncedLyrics": format!("[00:{:05.2}]o barco foi\n[00:{:05.2}]volta já", t(1000) as f64 / 1e3, t(5000) as f64 / 1e3),
            "lyricsfile": format!("version: '1.0'\nlines:\n- text: o barco foi\n  start_ms: {}\n  words:\n  - text: 'o '\n    start_ms: {}\n  - text: 'barco '\n    start_ms: {}\n  - text: foi\n    start_ms: {}\n- text: volta já\n  start_ms: {}\n  words:\n  - text: 'volta '\n    start_ms: {}\n  - text: já\n    start_ms: {}\n",
                t(1000), t(1000), t(1200), t(1800), t(5000), t(5000), t(5600))})
    }

    fn por_linha(dur: f64) -> Value {
        json!({"duration": dur, "trackName": "Maré (Remastered 2011)", "artistName": "Banda Inventada", "hasWordSync": false,
            "plainLyrics": "O barco foi,\nvolta já!", "syncedLyrics": "[00:01.20]O barco foi,\n[00:05.10]volta já!"})
    }

    #[test]
    fn a_mesma_gravacao_ganha_o_tempo_das_palavras_e_o_texto_fica() {
        let l = completar(
            Some(de_json(&por_linha(200.0))),
            &[com_palavras(201.0, "Maré", 0)],
            "Banda Inventada",
            "Maré",
            200,
        )
        .unwrap();
        assert_eq!(
            l.sincronizada.as_deref(),
            Some("[00:01.20]O barco foi,\n[00:05.10]volta já!")
        );
        let mut linhas = match crate::letras::interpretar(l.sincronizada.as_deref().unwrap()) {
            Some(crate::letras::Letra::Sincronizada(v)) => v,
            x => panic!("{x:?}"),
        };
        assert!(letra_palavras::aplicar(&mut linhas, l.palavras.as_deref().unwrap()));
        let tempos: Vec<u64> = linhas.iter().flat_map(|l| &l.palavras).map(|p| p.inicio_ms).collect();
        assert_eq!(tempos, [1200, 1200, 1800, 5100, 5600]);
    }

    #[test]
    fn a_gravacao_certa_nao_perde_para_outra_com_palavra() {
        let certa = || Some(de_json(&por_linha(200.0)));
        let igual = |outra: Value| {
            let l = completar(certa(), &[outra], "Banda Inventada", "Maré", 200).unwrap();
            assert_eq!(Some(l), certa());
        };
        igual(com_palavras(230.0, "Maré", 0)); // outra duração
        igual(com_palavras(200.0, "Maré", 4000)); // ao vivo: o mesmo texto noutra hora
        igual(com_palavras(200.0, "Maré Alta", 0)); // outra música
        let mut outro = com_palavras(200.0, "Maré", 0);
        outro["artistName"] = json!("Tributo");
        igual(outro);
        // sem a exata, a escolha é a de sempre (a duração), e a palavra de outra gravação não entra
        let v = [com_palavras(202.5, "Maré", 4000), por_linha(200.0)];
        let l = completar(None, &v, "Banda Inventada", "Maré", 200).unwrap();
        assert_eq!(l, certa().unwrap());
    }

    #[test]
    fn a_letra_de_quem_ja_tem_so_muda_de_hora_se_a_pessoa_quiser() {
        let Some(crate::letras::Letra::Sincronizada(minhas)) =
            crate::letras::interpretar("[00:01.20]O barco foi,\n[00:05.10]volta já!")
        else {
            panic!()
        };
        let com = |atraso| {
            palavras_da_exata(
                &com_palavras(200.0, "Maré", atraso),
                &minhas,
                "Banda Inventada",
                "Maré",
                200,
            )
        };
        assert!(matches!(com(0), Some(Palavras::Certas(_))));
        assert!(matches!(com(2000), Some(Palavras::MudamLinhas(p)) if p.contains(">300:")));
        assert_eq!(com(9000), None);
    }

    #[test]
    fn por_linha_ganha_de_sem_tempo_so_com_a_mesma_letra() {
        let sem = |t: &str| LetraOnline {
            simples: Some(t.into()),
            ..Default::default()
        };
        let v = [com_palavras(200.0, "Maré", 0)];
        let l = completar(Some(sem("O barco foi\n\nVolta já")), &v, "Banda Inventada", "Maré", 200).unwrap();
        assert!(l.sincronizada.is_some() && l.palavras.is_some());
        let l = completar(Some(sem("outra letra")), &v, "Banda Inventada", "Maré", 200).unwrap();
        assert_eq!(l, sem("outra letra"));
    }

    #[test]
    fn lyricsfile_torto_fica_por_linha() {
        let mut r = com_palavras(200.0, "Maré", 0);
        r["lyricsfile"] = json!(
            r["lyricsfile"]
                .as_str()
                .unwrap()
                .replace("start_ms: 1800", "start_ms: 900")
        );
        let l = de_json(&r);
        assert!(l.sincronizada.is_some() && l.palavras.is_none());
        for torto in [json!(3), json!(null), json!("\u{0}"), json!({"a": 1})] {
            r["lyricsfile"] = torto;
            assert!(de_json(&r).palavras.is_none());
        }
    }
}
