//! Semelhança de texto e as regras de confiança do enriquecedor do Python (`enricher.py`), linha a
//! linha: a mesma nota para o mesmo candidato, para os limiares de lá valerem iguais aqui.
//!
//! [`razao`] é o `difflib.SequenceMatcher(None, a, b).ratio()` do Python, sobre caracteres (pontos de
//! código), com a mesma heurística de "lixo automático" para textos de 200 caracteres ou mais.

use std::collections::HashMap;

use serde_json::Value;

/// Abaixo disso, melhor não preencher do que preencher errado.
pub const CONFIANCA_MINIMA: f64 = 0.55;
/// Com a revisão ligada: entre a mínima e isto, pergunta antes de gravar.
pub const LIMIAR_REVISAO: f64 = 0.80;
/// Cada campo comparado precisa passar disso, não só a média.
pub const SEMELHANCA_MINIMA_CAMPO: f64 = 0.5;
/// Só um campo comparável = menos evidência = confiança menor.
pub const PENALIDADE_UM_CAMPO: f64 = 0.85;

/// `SequenceMatcher.ratio()`: 2·M / (|a| + |b|), M = caracteres nos blocos em comum.
pub fn razao(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    2.0 * blocos_iguais(&a, &b) as f64 / total as f64
}

/// Soma dos tamanhos de `get_matching_blocks()`.
fn blocos_iguais(a: &[char], b: &[char]) -> usize {
    // b2j, sem os elementos "populares" quando b tem 200 ou mais (autojunk do difflib)
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    let n = b.len();
    if n >= 200 {
        let limite = n / 100 + 1;
        b2j.retain(|_, v| v.len() <= limite);
    }
    let mais_longo = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut bi, mut bj, mut bt) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for (i, c) in a.iter().enumerate().take(ahi).skip(alo) {
            let mut novo: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = b2j.get(c) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = j.checked_sub(1).and_then(|x| j2len.get(&x)).copied().unwrap_or(0) + 1;
                    novo.insert(j, k);
                    if k > bt {
                        bi = i + 1 - k;
                        bj = j + 1 - k;
                        bt = k;
                    }
                }
            }
            j2len = novo;
        }
        // sem "isjunk", nada é lixo: estende pelos elementos populares que ficaram fora do b2j
        while bi > alo && bj > blo && a[bi - 1] == b[bj - 1] {
            bi -= 1;
            bj -= 1;
            bt += 1;
        }
        while bi + bt < ahi && bj + bt < bhi && a[bi + bt] == b[bj + bt] {
            bt += 1;
        }
        (bi, bj, bt)
    };
    let mut fila = vec![(0usize, a.len(), 0usize, b.len())];
    let mut soma = 0;
    while let Some((alo, ahi, blo, bhi)) = fila.pop() {
        let (i, j, k) = mais_longo(alo, ahi, blo, bhi);
        if k > 0 {
            soma += k;
            if alo < i && blo < j {
                fila.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                fila.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    soma
}

/// Semelhança 0,0 a 1,0 sem caixa e sem espaços nas pontas. Campo vazio de um dos lados é neutro (1,0).
pub fn semelhanca(a: Option<&str>, b: Option<&str>) -> f64 {
    match (a.filter(|x| !x.is_empty()), b.filter(|x| !x.is_empty())) {
        (Some(a), Some(b)) => razao(&a.trim().to_lowercase(), &b.trim().to_lowercase()),
        _ => 1.0,
    }
}

/// Confiança de um candidato. Só conta os campos que existem dos dois lados; um campo fraco demais
/// descarta (0,0) mesmo com média alta; o álbum é um bônus de 20%.
pub fn nota_do_candidato(
    titulo: Option<&str>,
    artista: Option<&str>,
    album: Option<&str>,
    c_titulo: Option<&str>,
    c_artista: Option<&str>,
    c_album: Option<&str>,
) -> f64 {
    fn cheio(x: Option<&str>) -> Option<&str> {
        x.filter(|s| !s.is_empty())
    }
    let mut notas = Vec::new();
    if let (Some(t), Some(c)) = (cheio(titulo), cheio(c_titulo)) {
        notas.push(semelhanca(Some(t), Some(c)));
    }
    if let (Some(t), Some(c)) = (cheio(artista), cheio(c_artista)) {
        notas.push(semelhanca(Some(t), Some(c)));
    }
    if notas.is_empty() || notas.iter().copied().fold(f64::INFINITY, f64::min) < SEMELHANCA_MINIMA_CAMPO {
        return 0.0;
    }
    let mut nota = notas.iter().sum::<f64>() / notas.len() as f64;
    if notas.len() == 1 {
        nota *= PENALIDADE_UM_CAMPO;
    }
    if let (Some(a), Some(c)) = (cheio(album), cheio(c_album)) {
        nota = nota * 0.8 + semelhanca(Some(a), Some(c)) * 0.2;
    }
    nota
}

/// Título para comparar na lista de faixas: minúsculas, espaços simples.
pub fn titulo_normal(t: &str) -> String {
    t.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn palavra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// "The Educated Bump, Part II" → "the educated bump part ii" (sem pontuação).
pub fn titulo_solto(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| if palavra(c) || c.is_whitespace() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Os números de um título solto ("part ii", "vol 2"): palavras só de algarismos ou só de i, v, x.
fn numeros(solto: &str) -> Vec<&str> {
    solto
        .split(' ')
        .filter(|w| {
            !w.is_empty() && (w.chars().all(|c| c.is_numeric()) || w.chars().all(|c| matches!(c, 'i' | 'v' | 'x')))
        })
        .collect()
}

/// Lista de faixas de um lançamento: título normal → (número, ID da gravação). Ordenada (para o cache
/// em disco ficar estável).
pub type ListaDeFaixas = std::collections::BTreeMap<String, (String, Option<String>)>;

/// (número, gravação) da faixa com esse título; aceita pequenas diferenças de grafia, nunca números
/// diferentes ("Part I" × "Part II") e nunca um empate.
pub fn achar_na_lista(lista: &ListaDeFaixas, titulo: Option<&str>) -> Option<(String, Option<String>)> {
    let nome = titulo_normal(titulo.unwrap_or(""));
    if nome.is_empty() || lista.is_empty() {
        return None;
    }
    if let Some(v) = lista.get(&nome) {
        return Some(v.clone());
    }
    let solto = titulo_solto(&nome);
    let nums = numeros(&solto);
    let mut notas: Vec<(f64, &(String, Option<String>))> = Vec::new();
    for (outro, valor) in lista {
        let outro_solto = titulo_solto(outro);
        if outro_solto == solto {
            return Some(valor.clone());
        }
        if numeros(&outro_solto) != nums {
            continue;
        }
        notas.push((semelhanca(Some(&solto), Some(&outro_solto)), valor));
    }
    // ordenação estável por nota decrescente (como o `sort` do Python)
    notas.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (melhor, valor) = *notas.first()?;
    if melhor < 0.85 {
        return None;
    }
    if notas.len() > 1 && melhor - notas[1].0 < 0.05 {
        return None; // ambíguo: melhor não numerar do que numerar errado
    }
    Some(valor.clone())
}

/// Palpite "Artista - Título" pelo nome do arquivo (só pista de busca, nunca gravado como tag).
/// Ignora o número da faixa no começo e prefere " - " com espaços (não parte "Jay-Z").
pub fn palpite_do_nome(nome: &str) -> (Option<String>, Option<String>) {
    let s = sem_numero_da_faixa(nome);
    if let Some((a, t)) = s.split_once(" - ")
        && !a.trim().is_empty()
        && !t.trim().is_empty()
    {
        return (Some(a.trim().to_owned()), Some(t.trim().to_owned()));
    }
    // `^\s*([^-]+?)\s*-\s*(.+?)\s*$`
    let s = s.trim_start();
    if let Some(i) = s.find('-') {
        let (a, t) = (s[..i].trim(), s[i + 1..].trim());
        if !s[..i].is_empty() && !t.is_empty() {
            return (Some(a.to_owned()), Some(t.to_owned()));
        }
    }
    (None, None)
}

/// `^\s*\d{1,3}\s*(?:[-._)]\s*|\s+)(?=\S)`, tirado uma vez.
fn sem_numero_da_faixa(s: &str) -> &str {
    let c: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < c.len() && c[i].1.is_whitespace() {
        i += 1;
    }
    let ini = i;
    while i < c.len() && i - ini < 3 && c[i].1.is_ascii_digit() {
        i += 1;
    }
    if i == ini || (i < c.len() && c[i].1.is_ascii_digit()) {
        return s; // sem número, ou mais de 3 algarismos
    }
    let mut j = i;
    while j < c.len() && c[j].1.is_whitespace() {
        j += 1;
    }
    let fim = if j < c.len() && matches!(c[j].1, '-' | '.' | '_' | ')') {
        let mut k = j + 1;
        while k < c.len() && c[k].1.is_whitespace() {
            k += 1;
        }
        k
    } else if j > i {
        j // `\s+` (o `\s*` anterior cedeu os espaços)
    } else {
        return s;
    };
    match c.get(fim) {
        Some((pos, ch)) if !ch.is_whitespace() => &s[*pos..],
        _ => s,
    }
}

// Leitura das respostas do MusicBrainz (JSON da API 2) ---------------------------------------------

fn texto(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// A etiqueta mais votada pela comunidade (usada como gênero). Empate: a primeira.
pub fn etiqueta_mais_votada(lista: Option<&Value>) -> Option<String> {
    let lista = lista?.as_array()?;
    let mut melhor: Option<(i64, String)> = None;
    for t in lista {
        let n = t.get("count").and_then(Value::as_i64).unwrap_or(0);
        let Some(nome) = texto(t, "name") else { continue };
        if melhor.as_ref().is_none_or(|(m, _)| n > *m) {
            melhor = Some((n, nome));
        }
    }
    melhor.map(|(_, n)| n)
}

/// As mídias de um lançamento e as faixas de cada uma (a busca usa `track`, a consulta `tracks`).
pub fn faixas_das_midias(lancamento: &Value) -> Vec<&Value> {
    lancamento
        .get("media")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|m| {
            m.get("tracks")
                .or_else(|| m.get("track"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .collect()
}

/// Número da (primeira) faixa dentro de um lançamento, como vem na busca ou na consulta da gravação.
pub fn numero_da_primeira_faixa(lancamento: &Value) -> Option<String> {
    faixas_das_midias(lancamento)
        .into_iter()
        .find_map(|t| texto(t, "number").or_else(|| t.get("position").and_then(Value::as_i64).map(|p| p.to_string())))
}

/// Entre os lançamentos de uma gravação, o que mais parece o álbum do arquivo; entre títulos iguais, o
/// que tem data e, desses, o mais antigo (o álbum original, não o relançamento).
pub fn escolher_lancamento<'a>(lancamentos: Option<&'a Value>, album: Option<&str>) -> Option<&'a Value> {
    let lista: Vec<&Value> = lancamentos?.as_array()?.iter().filter(|r| r.is_object()).collect();
    let primeiro = *lista.first()?;
    let Some(album) = album.filter(|a| !a.is_empty()) else {
        // Melhoria sobre o Python (que pega o primeiro, muitas vezes uma coletânea ou trilha sonora):
        // sem álbum para comparar, o álbum oficial "puro" (sem tipo secundário) mais antigo.
        let chave = |r: &Value| {
            let g = r.get("release-group");
            let puro = g.and_then(|g| g.get("primary-type")).and_then(Value::as_str) == Some("Album")
                && g.and_then(|g| g.get("secondary-types"))
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty);
            let oficial = r.get("status").and_then(Value::as_str) == Some("Official");
            let (tem_ano, menos_ano) = ano(r);
            (puro, oficial, tem_ano, menos_ano)
        };
        let mut melhor = primeiro;
        let mut k_melhor = chave(primeiro);
        for r in lista.into_iter().skip(1) {
            let k = chave(r);
            if k > k_melhor {
                melhor = r;
                k_melhor = k;
            }
        }
        return Some(melhor);
    };
    let chave = |r: &Value| {
        let sim = texto(r, "title").map_or(0.0, |t| (semelhanca(Some(album), Some(&t)) * 100.0).round() / 100.0);
        let (tem_ano, menos_ano) = ano(r);
        (sim, tem_ano, menos_ano)
    };
    // `max` do Python: o primeiro entre os empatados
    let mut melhor = primeiro;
    let mut k_melhor = chave(primeiro);
    for r in lista.into_iter().skip(1) {
        let k = chave(r);
        if k.0 > k_melhor.0 || (k.0 == k_melhor.0 && (k.1, k.2) > (k_melhor.1, k_melhor.2)) {
            melhor = r;
            k_melhor = k;
        }
    }
    Some(melhor)
}

/// (tem ano, menos o ano): ordenando do maior para o menor, o mais antigo com data vem primeiro.
fn ano(r: &Value) -> (bool, i64) {
    let ano: String = texto(r, "date").unwrap_or_default().chars().take(4).collect();
    let tem = ano.len() == 4 && ano.chars().all(|c| c.is_ascii_digit());
    (tem, if tem { -ano.parse::<i64>().unwrap_or(0) } else { 0 })
}

/// Lista de faixas e gênero (etiqueta mais votada) de um lançamento consultado por ID.
pub fn lista_do_lancamento(lancamento: &Value) -> (ListaDeFaixas, Option<String>) {
    let mut lista = ListaDeFaixas::new();
    for t in faixas_das_midias(lancamento) {
        let rec = t.get("recording");
        let nome = titulo_normal(
            &texto(t, "title")
                .or_else(|| rec.and_then(|r| texto(r, "title")))
                .unwrap_or_default(),
        );
        let num = texto(t, "number").or_else(|| t.get("position").and_then(Value::as_i64).map(|p| p.to_string()));
        if let Some(num) = num
            && !nome.is_empty()
        {
            lista.entry(nome).or_insert((num, rec.and_then(|r| texto(r, "id"))));
        }
    }
    (lista, etiqueta_mais_votada(lancamento.get("tags")))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// Valores de referência tirados do `difflib` do Python 3.14.
    #[test]
    fn razao_igual_ao_difflib() {
        assert!(perto(razao("abcd", "bcde"), 0.75));
        assert!(perto(razao("time", "time"), 1.0));
        assert!(perto(razao("", ""), 1.0));
        assert!(perto(razao("abc", ""), 0.0));
        // "the dark side of the moon" × "dark side of the moon (remastered)"
        assert!(perto(
            razao("the dark side of the moon", "dark side of the moon (remastered)"),
            2.0 * 21.0 / 59.0
        ));
        assert!(perto(razao("pink floyd", "pink floyd (corrigido)"), 2.0 * 10.0 / 32.0));
        // a ordem de busca do difflib: "abxcd" × "abcd" = 4 em comum
        assert!(perto(razao("abxcd", "abcd"), 8.0 / 9.0));
        // texto longo com o "lixo automático": não trava e dá 1,0 em textos iguais
        let longo = "a".repeat(300);
        assert!(perto(razao(&longo, &longo), 1.0));
    }

    #[test]
    fn semelhanca_campo_ausente_neutro() {
        assert!(perto(semelhanca(Some("Time"), Some("time ")), 1.0));
        assert!(perto(semelhanca(None, Some("x")), 1.0));
        assert!(perto(semelhanca(Some(""), Some("x")), 1.0));
        assert!(semelhanca(Some("Time"), Some("Breathe")) < 0.5);
    }

    #[test]
    fn nota_do_candidato_como_o_python() {
        // CandidateScoreRegressionTests
        assert!(
            nota_do_candidato(
                Some("Intro"),
                None,
                None,
                Some("Introspection Blues"),
                Some("Alguem"),
                None
            ) < CONFIANCA_MINIMA
        );
        assert_eq!(
            nota_do_candidato(Some("Intro"), None, None, Some("Zzzzzzzz"), Some("Alguem"), None),
            0.0
        );
        let s = nota_do_candidato(Some("Time"), None, None, Some("Time"), Some("Pink Floyd"), None);
        assert!((CONFIANCA_MINIMA..1.0).contains(&s));
        assert_eq!(
            nota_do_candidato(
                Some("Time"),
                Some("Pink Floyd"),
                None,
                Some("Time"),
                Some("Banda Qualquer XYZ"),
                None
            ),
            0.0
        );
        assert!(perto(
            nota_do_candidato(
                Some("Time"),
                Some("Pink Floyd"),
                None,
                Some("Time"),
                Some("Pink Floyd"),
                None
            ),
            1.0
        ));
        // álbum diferente puxa 20% para baixo
        let a = nota_do_candidato(
            Some("Time"),
            Some("Pink Floyd"),
            Some("DSOTM"),
            Some("Time"),
            Some("Pink Floyd"),
            Some("Zzz"),
        );
        assert!((0.8..0.85).contains(&a));
    }

    #[test]
    fn palpite_pelo_nome() {
        let p = |s: &str| palpite_do_nome(s);
        let par = |a: &str, t: &str| (Some(a.to_owned()), Some(t.to_owned()));
        assert_eq!(p("Pink Floyd - Time"), par("Pink Floyd", "Time"));
        assert_eq!(p("01 - Pink Floyd - Time"), par("Pink Floyd", "Time"));
        assert_eq!(p("07. Pink Floyd - Money"), par("Pink Floyd", "Money"));
        assert_eq!(p("Jay-Z - 99 Problems"), par("Jay-Z", "99 Problems"));
        assert_eq!(p("Artista-Titulo"), par("Artista", "Titulo"));
        assert_eq!(p("01 Intro"), (None, None));
        assert_eq!(p("SemTraco"), (None, None));
        // 4 algarismos não é número de faixa
        assert_eq!(p("1999 - Prince - 1999"), par("1999", "Prince - 1999"));
    }

    #[test]
    fn acha_na_lista_sem_confundir_partes() {
        let mut l = ListaDeFaixas::new();
        l.insert("the educated bump, part i".into(), ("7".into(), Some("g7".into())));
        l.insert("the educated bump, part ii".into(), ("14".into(), Some("g14".into())));
        l.insert("soul with a capital 's'".into(), ("1".into(), None));
        assert_eq!(achar_na_lista(&l, Some("The Educated Bump Part II")).unwrap().0, "14");
        assert_eq!(achar_na_lista(&l, Some("The  Educated Bump, Part I")).unwrap().0, "7");
        assert_eq!(achar_na_lista(&l, Some("Soul With a Capital S")).unwrap().0, "1");
        assert!(achar_na_lista(&l, Some("Outra Coisa")).is_none());
        assert!(achar_na_lista(&l, None).is_none());
        // empate: duas quase iguais
        let mut e = ListaDeFaixas::new();
        e.insert("love song a".into(), ("1".into(), None));
        e.insert("love song b".into(), ("2".into(), None));
        assert!(achar_na_lista(&e, Some("love song c")).is_none());
    }

    #[test]
    fn le_as_respostas() {
        let rec = json!({"releases": [
            {"id": "c", "title": "Greatest Hits", "date": "1990", "status": "Official",
             "release-group": {"primary-type": "Album", "secondary-types": ["Compilation"]}},
            {"id": "r2", "title": "T.O.P.", "date": "2008-01-01"},
            {"id": "r1", "title": "T.O.P.", "date": "1993-03-23", "release-group": {"primary-type": "Album"},
             "media": [{"position": 1, "track": [{"number": "5", "title": "x"}]}]},
            {"id": "r3", "title": "T.O.P."}
        ], "tags": [{"name": "funk", "count": 3}, {"name": "soul", "count": 5}, {"name": "jazz", "count": 5}]});
        let r = escolher_lancamento(rec.get("releases"), Some("T.O.P.")).unwrap();
        assert_eq!(r["id"], "r1");
        assert_eq!(numero_da_primeira_faixa(r).as_deref(), Some("5"));
        // sem álbum: o álbum oficial puro mais antigo, não a coletânea que vem primeiro
        assert_eq!(escolher_lancamento(rec.get("releases"), None).unwrap()["id"], "r1");
        let so_coletanea = json!([{"id": "c", "release-group": {"primary-type": "Album", "secondary-types": ["Soundtrack"]}},
            {"id": "d", "status": "Official", "release-group": {"primary-type": "Album", "secondary-types": []}, "date": "2003"}]);
        assert_eq!(escolher_lancamento(Some(&so_coletanea), None).unwrap()["id"], "d");
        assert_eq!(etiqueta_mais_votada(rec.get("tags")).as_deref(), Some("soul"));
        let lanc = json!({"media": [{"tracks": [
            {"number": "1", "title": "Soul", "recording": {"id": "g1", "title": "Soul"}},
            {"position": 2, "recording": {"id": "g2", "title": "It All Comes Back"}}
        ]}], "tags": []});
        let (l, g) = lista_do_lancamento(&lanc);
        assert_eq!(l.get("it all comes back"), Some(&("2".into(), Some("g2".into()))));
        assert_eq!(g, None);
    }
}
