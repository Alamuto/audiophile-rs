//! Letras: leitura local (arquivo `.lrc` ao lado da música, depois a letra gravada nas tags) e
//! interpretação do formato LRC, inclusive o LRC "rico" com o tempo de cada palavra (`<mm:ss.xx>`).
//!
//! Baixar letras que faltam (LRCLIB) fica na R2.6, em segundo plano e só no computador (R-D14).

use std::path::Path;

/// Uma palavra com o instante em que começa a ser cantada (LRC rico).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palavra {
    pub inicio_ms: u64,
    pub texto: String,
}

/// Uma linha sincronizada. `palavras` fica vazio quando o LRC não traz o tempo de cada palavra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linha {
    pub inicio_ms: u64,
    /// Texto da linha; vazio marca um trecho instrumental.
    pub texto: String,
    pub palavras: Vec<Palavra>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Letra {
    /// Linhas em ordem de tempo.
    Sincronizada(Vec<Linha>),
    /// Texto sem tempos, uma entrada por linha.
    Simples(Vec<String>),
}

/// De onde a letra veio (aparece na interface).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    ArquivoLrc,
    Tags,
    /// Baixada do LRCLIB e guardada no banco (nunca nos arquivos).
    Lrclib,
}

impl Origem {
    pub fn nome(self) -> &'static str {
        match self {
            Origem::ArquivoLrc => i18n::tr!("arquivo .lrc"),
            Origem::Tags => i18n::tr!("tags do arquivo"),
            Origem::Lrclib => "LRCLIB",
        }
    }
}

impl Letra {
    pub fn sincronizada(&self) -> bool {
        matches!(self, Letra::Sincronizada(_))
    }

    /// Tem palavra com tempo próprio (LRC rico)?
    pub fn rica(&self) -> bool {
        matches!(self, Letra::Sincronizada(l) if l.iter().any(|x| !x.palavras.is_empty()))
    }
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx`, `mm:ss.xxx` ou `h:mm:ss.xx` → milissegundos.
fn tempo(s: &str) -> Option<u64> {
    let s = s.trim();
    let (resto, frac) = match s.split_once(['.', ',']) {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let partes: Vec<&str> = resto.split(':').collect();
    if !(2..=3).contains(&partes.len())
        || partes
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n: Vec<u64> = partes.iter().map(|p| p.parse().unwrap_or(0)).collect();
    let (h, m, sec) = if n.len() == 3 {
        (n[0], n[1], n[2])
    } else {
        (0, n[0], n[1])
    };
    if sec >= 60 {
        return None;
    }
    let ms = match frac {
        None => 0,
        Some(f) if !f.is_empty() && f.len() <= 3 && f.bytes().all(|b| b.is_ascii_digit()) => {
            let v: u64 = f.parse().ok()?;
            v * 10u64.pow(3 - f.len() as u32)
        }
        Some(_) => return None,
    };
    // um tempo que não cabe no número não é um tempo
    let min = h.checked_mul(60)?.checked_add(m)?;
    let s = min.checked_mul(60)?.checked_add(sec)?;
    s.checked_mul(1000)?.checked_add(ms)
}

/// Separa as palavras com tempo (`<00:12.30>palavra`) do texto de uma linha.
fn palavras(texto: &str, inicio: u64) -> (String, Vec<Palavra>) {
    if !texto.contains('<') {
        return (texto.trim().to_owned(), Vec::new());
    }
    let mut v: Vec<Palavra> = Vec::new();
    let mut atual = inicio;
    let mut buf = String::new();
    let mut resto = texto;
    let mut achou = false;
    while let Some(i) = resto.find('<') {
        let Some(j) = resto[i..].find('>') else { break };
        let Some(t) = tempo(&resto[i + 1..i + j]) else {
            buf.push_str(&resto[..i + j + 1]);
            resto = &resto[i + j + 1..];
            continue;
        };
        buf.push_str(&resto[..i]);
        if !buf.is_empty() {
            v.push(Palavra {
                inicio_ms: atual,
                texto: std::mem::take(&mut buf),
            });
        }
        achou = true;
        atual = t;
        resto = &resto[i + j + 1..];
    }
    buf.push_str(resto);
    if !buf.trim().is_empty() {
        v.push(Palavra {
            inicio_ms: atual,
            texto: buf,
        });
    }
    if !achou {
        return (texto.trim().to_owned(), Vec::new());
    }
    // a primeira palavra começa no tempo da própria marca, se houver; tira espaços das pontas
    if let Some(p) = v.first_mut() {
        p.texto = p.texto.trim_start().to_owned();
    }
    if let Some(p) = v.last_mut() {
        p.texto = p.texto.trim_end().to_owned();
    }
    v.retain(|p| !p.texto.is_empty());
    let linha: String = v.iter().map(|p| p.texto.as_str()).collect::<String>().trim().to_owned();
    (linha, v)
}

/// Tempo do TTML: `1:02.345`, `00:01:02.5`, `62.3s`, `1500ms`, `2m`, ou segundos soltos.
fn tempo_ttml(s: &str) -> Option<u64> {
    let s = s.trim();
    let numero = |x: &str| x.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    let seg = if let Some(x) = s.strip_suffix("ms") {
        numero(x)? / 1000.0
    } else if let Some(x) = s.strip_suffix('s') {
        numero(x)?
    } else if let Some(x) = s.strip_suffix('m') {
        numero(x)? * 60.0
    } else if let Some(x) = s.strip_suffix('h') {
        numero(x)? * 3600.0
    } else {
        s.split(':').try_fold(0.0, |soma, p| Some(soma * 60.0 + numero(p)?))?
    };
    Some((seg * 1000.0).round() as u64)
}

fn atributo<'a>(tag: &'a str, nome: &str) -> Option<&'a str> {
    let mut resto = tag;
    while let Some(i) = resto.find(nome) {
        let antes = resto[..i].chars().next_back();
        let depois = resto[i + nome.len()..].trim_start();
        if antes.is_some_and(char::is_whitespace)
            && let Some(v) = depois.strip_prefix('=')
        {
            let v = v.trim_start();
            let aspa = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            return v[1..].split(aspa).next();
        }
        resto = &resto[i + nome.len()..];
    }
    None
}

fn sem_entidades(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::new();
    let mut resto = s;
    while let Some(i) = resto.find('&') {
        out.push_str(&resto[..i]);
        resto = &resto[i..];
        let lida = resto.find(';').filter(|f| *f <= 9).and_then(|f| {
            let c = match &resto[1..f] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                n => {
                    let n = n.strip_prefix('#')?;
                    let v = match n.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(v)?
                }
            };
            Some((c, f + 1))
        });
        let (c, n) = lida.unwrap_or(('&', 1));
        out.push(c);
        resto = &resto[n..];
    }
    out.push_str(resto);
    out
}

/// TTML (o XML de legendas que alguns serviços usam): cada `<p>` é uma linha, cada `<span begin>` uma
/// palavra. Traduções e transliterações ficam de fora.
fn ttml(texto: &str) -> Option<Letra> {
    let mut linhas: Vec<Linha> = Vec::new();
    let mut soltas: Vec<String> = Vec::new();
    // a linha aberta: o início (se tem) e as palavras já lidas
    let mut aberta: Option<(Option<u64>, Vec<Palavra>)> = None;
    let mut spans: Vec<(Option<u64>, bool)> = Vec::new();
    let mut resto = texto;
    while let Some(i) = resto.find('<') {
        let (antes, daqui) = resto.split_at(i);
        if let Some((inicio, palavras)) = aberta.as_mut()
            && !antes.is_empty()
            && !spans.iter().any(|s| s.1)
        {
            let bruto = sem_entidades(antes);
            // quebra de linha do arquivo não é texto; um espaço entre palavras é
            let t = if bruto.trim().is_empty() {
                if bruto.contains('\n') { "" } else { " " }.to_owned()
            } else {
                bruto
            };
            let quando = spans.iter().rev().find_map(|s| s.0);
            match (palavras.last_mut(), quando) {
                (_, _) if t.is_empty() => {}
                (Some(p), q) if q.is_none() || q == Some(p.inicio_ms) => p.texto.push_str(&t),
                (_, q) => palavras.push(Palavra {
                    inicio_ms: q.or(*inicio).unwrap_or(0),
                    texto: t,
                }),
            }
        }
        if let Some(r) = daqui.strip_prefix("<!--") {
            resto = r.split_once("-->").map_or("", |x| x.1);
            continue;
        }
        let Some(f) = daqui.find('>') else { break };
        let tag = &daqui[1..f];
        resto = &daqui[f + 1..];
        let fecha = tag.starts_with('/');
        let nome = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or_default();
        let nome = nome.rsplit(':').next().unwrap_or(nome);
        match (nome, fecha) {
            ("p", false) if !tag.ends_with('/') => {
                spans.clear();
                aberta = Some((atributo(tag, "begin").and_then(tempo_ttml), Vec::new()));
            }
            ("p", true) => {
                let Some((inicio, mut ps)) = aberta.take() else {
                    continue;
                };
                if let Some(p) = ps.first_mut() {
                    p.texto = p.texto.trim_start().to_owned();
                }
                if let Some(p) = ps.last_mut() {
                    p.texto = p.texto.trim_end().to_owned();
                }
                ps.retain(|p| !p.texto.is_empty());
                let linha = ps
                    .iter()
                    .map(|p| p.texto.as_str())
                    .collect::<String>()
                    .trim()
                    .to_owned();
                let varias = ps.len() > 1;
                match inicio.or(ps.first().map(|p| p.inicio_ms).filter(|t| *t > 0)) {
                    _ if linha.is_empty() => {}
                    Some(t) => linhas.push(Linha {
                        inicio_ms: t,
                        texto: linha,
                        palavras: if varias { ps } else { Vec::new() },
                    }),
                    None => soltas.push(linha),
                }
            }
            ("span", false) if !tag.ends_with('/') => {
                let papel = atributo(tag, "role")
                    .or_else(|| atributo(tag, "ttm:role"))
                    .unwrap_or("");
                spans.push((
                    atributo(tag, "begin").and_then(tempo_ttml),
                    matches!(papel, "x-translation" | "x-roman"),
                ));
            }
            ("span", true) => {
                spans.pop();
            }
            ("br", _) => {
                if let Some(p) = aberta.as_mut().and_then(|a| a.1.last_mut()) {
                    p.texto.push(' ');
                }
            }
            _ => {}
        }
    }
    if linhas.is_empty() {
        return (!soltas.is_empty()).then_some(Letra::Simples(soltas));
    }
    linhas.sort_by_key(|l| l.inicio_ms);
    Some(Letra::Sincronizada(linhas))
}

fn e_ttml(texto: &str) -> bool {
    let t = texto.trim_start();
    if !t.starts_with('<') {
        return false;
    }
    let mut fim = t.len().min(2000);
    while !t.is_char_boundary(fim) {
        fim -= 1;
    }
    let t = &t[..fim];
    t.contains("<tt ") || t.contains("<tt>") || t.contains("<tt:tt")
}

/// Interpreta LRC (simples ou rico), TTML ou texto puro. `None` se não houver texto nenhum.
pub fn interpretar(texto: &str) -> Option<Letra> {
    let texto = texto.trim_start_matches('\u{feff}');
    if e_ttml(texto) {
        return ttml(texto);
    }
    let mut offset: i64 = 0;
    // o tempo das palavras, à parte (`letra_palavras`)
    let mut das_palavras = "";
    let mut linhas: Vec<Linha> = Vec::new();
    let mut simples: Vec<String> = Vec::new();
    let mut tem_tempo = false;
    for bruta in texto.lines() {
        let mut resto = bruta.trim();
        let mut tempos: Vec<u64> = Vec::new();
        let mut eh_meta = false;
        while resto.starts_with('[') {
            let Some(f) = resto.find(']') else { break };
            let dentro = &resto[1..f];
            if let Some(t) = tempo(dentro) {
                tempos.push(t);
            } else if let Some((chave, valor)) = dentro.split_once(':') {
                // [ar:...], [ti:...], [offset:+250]
                if chave.trim().eq_ignore_ascii_case("offset") {
                    offset = valor.trim().trim_start_matches('+').parse().unwrap_or(0);
                } else if chave == crate::letra_palavras::MARCA {
                    das_palavras = valor;
                }
                eh_meta = true;
            } else {
                break;
            }
            resto = resto[f + 1..].trim_start();
        }
        if !tempos.is_empty() {
            tem_tempo = true;
            for t in tempos {
                let (txt, pal) = palavras(resto, t);
                linhas.push(Linha {
                    inicio_ms: t,
                    texto: txt,
                    palavras: pal,
                });
            }
        } else if !eh_meta {
            simples.push(bruta.trim_end().to_owned());
        }
    }
    if tem_tempo {
        // offset positivo adianta a letra (padrão do formato)
        let ajustar = |t: u64| u64::try_from((i128::from(t) - i128::from(offset)).max(0)).unwrap_or(u64::MAX);
        for l in &mut linhas {
            l.inicio_ms = ajustar(l.inicio_ms);
            for p in &mut l.palavras {
                p.inicio_ms = ajustar(p.inicio_ms);
            }
        }
        linhas.sort_by_key(|l| l.inicio_ms);
        // tira vazias repetidas em seguida (sobra de editores de LRC)
        linhas.dedup_by(|b, a| a.texto.is_empty() && b.texto.is_empty());
        while linhas.last().is_some_and(|l| l.texto.is_empty()) && linhas.len() > 1 {
            linhas.pop();
        }
        if linhas.iter().all(|l| l.texto.is_empty()) {
            return None;
        }
        crate::letra_palavras::aplicar(&mut linhas, das_palavras);
        return Some(Letra::Sincronizada(linhas));
    }
    while simples.first().is_some_and(|s| s.trim().is_empty()) {
        simples.remove(0);
    }
    while simples.last().is_some_and(|s| s.trim().is_empty()) {
        simples.pop();
    }
    (!simples.is_empty()).then_some(Letra::Simples(simples))
}

/// As linhas como um `.lrc` por linha.
pub fn em_lrc(linhas: &[Linha]) -> String {
    linhas.iter().fold(String::new(), |s, l| {
        let cs = l.inicio_ms / 10;
        format!(
            "{s}[{:02}:{:02}.{:02}]{}\n",
            cs / 6000,
            cs / 100 % 60,
            cs % 100,
            l.texto
        )
    })
}

/// Índice da linha que está sendo cantada em `ms` (a última que já começou).
pub fn linha_em(linhas: &[Linha], ms: u64) -> Option<usize> {
    let n = linhas.partition_point(|l| l.inicio_ms <= ms);
    n.checked_sub(1)
}

/// Quanto da linha `i` já foi cantado em `ms`, de 0 a 1, palavra por palavra quando o LRC é rico e
/// proporcional ao tempo até a próxima linha quando não é. Serve para preencher a linha cantada.
pub fn progresso_da_linha(linhas: &[Linha], i: usize, ms: u64) -> f32 {
    let Some(l) = linhas.get(i) else { return 0.0 };
    let fim = linhas
        .get(i + 1)
        .map_or(l.inicio_ms.saturating_add(4000), |p| p.inicio_ms)
        .max(l.inicio_ms.saturating_add(1));
    if ms <= l.inicio_ms {
        return 0.0;
    }
    if ms >= fim {
        return 1.0;
    }
    if l.palavras.is_empty() {
        return (ms - l.inicio_ms) as f32 / (fim - l.inicio_ms) as f32;
    }
    // proporção em caracteres: as palavras inteiras já cantadas e a fração da atual
    let total: usize = l.palavras.iter().map(|p| p.texto.chars().count()).sum::<usize>().max(1);
    let mut feito = 0.0f32;
    for (k, p) in l.palavras.iter().enumerate() {
        let n = p.texto.chars().count() as f32;
        let prox = l.palavras.get(k + 1).map_or(fim, |q| q.inicio_ms);
        if ms >= prox {
            feito += n;
        } else if ms > p.inicio_ms {
            feito += n * (ms - p.inicio_ms) as f32 / (prox - p.inicio_ms).max(1) as f32;
            break;
        } else {
            break;
        }
    }
    (feito / total as f32).clamp(0.0, 1.0)
}

/// As palavras da linha `i` como trechos (bytes) de `texto`, cada uma com o instante em que acende.
///
/// No LRC rico vale o tempo de cada palavra. No simples, o tempo da linha é dividido pelas palavras na
/// proporção das letras, mas só dentro do trecho que a voz provavelmente ocupa: a linha seguinte
/// costuma começar depois de uma pausa, e espalhar as palavras até lá atrasaria as últimas.
/// A interface acende uma palavra inteira de cada vez, o que parece mais em sincronia do que
/// preencher letra a letra.
pub fn palavras_da_linha(linhas: &[Linha], i: usize) -> Vec<(std::ops::Range<usize>, u64)> {
    let Some(l) = linhas.get(i) else { return Vec::new() };
    if !l.palavras.is_empty() {
        let mut v = Vec::with_capacity(l.palavras.len());
        let mut b = 0;
        for p in &l.palavras {
            let fim = (b + p.texto.len()).min(l.texto.len());
            v.push((b..fim, p.inicio_ms));
            b = fim;
        }
        return v;
    }
    // trechos das palavras (sem os espaços) e quantas letras cada uma tem
    let mut trechos: Vec<(std::ops::Range<usize>, usize)> = Vec::new();
    let mut inicio: Option<usize> = None;
    for (b, c) in l.texto.char_indices().chain(std::iter::once((l.texto.len(), ' '))) {
        match (c.is_whitespace(), inicio) {
            (false, None) => inicio = Some(b),
            (true, Some(a)) => {
                trechos.push((a..b, l.texto[a..b].chars().count()));
                inicio = None;
            }
            _ => {}
        }
    }
    let letras: usize = trechos.iter().map(|t| t.1).sum::<usize>().max(1);
    let intervalo = linhas
        .get(i + 1)
        .map_or(4000, |p| p.inicio_ms.saturating_sub(l.inicio_ms))
        .max(1);
    // ~80 ms por letra cantada, nunca além de 90% do intervalo até a próxima linha
    let voz = ((letras as u64) * 80 + 300).min(intervalo * 9 / 10).max(1);
    let mut feitas = 0usize;
    trechos
        .into_iter()
        .map(|(r, n)| {
            let t = l.inicio_ms + voz * feitas as u64 / letras as u64;
            feitas += n;
            (r, t)
        })
        .collect()
}

/// O arquivo `.lrc` de uma música: mesmo nome ao lado dela (`faixa.flac` → `faixa.lrc`).
pub fn arquivo_lrc(musica: &Path) -> std::path::PathBuf {
    musica.with_extension("lrc")
}

/// Lê a letra de uma música: o `.lrc` (ou `.ttml`) ao lado vence (é o que o usuário editou), depois a das tags.
pub fn ler(musica: &Path) -> Option<(Letra, Origem)> {
    for p in [arquivo_lrc(musica), musica.with_extension("ttml")] {
        if let Ok(bytes) = std::fs::read(p) {
            let texto = String::from_utf8(bytes.clone()).unwrap_or_else(|_| latin1(&bytes));
            if let Some(l) = interpretar(&texto) {
                return Some((l, Origem::ArquivoLrc));
            }
        }
    }
    let texto = das_tags(musica)?;
    interpretar(&texto).map(|l| (l, Origem::Tags))
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

fn das_tags(musica: &Path) -> Option<String> {
    use lofty::file::TaggedFileExt;
    use lofty::prelude::ItemKey;
    let f = core_model::protecao::sem_panico(|| lofty::read_from_path(musica))
        .ok()?
        .ok()?;
    for tag in f.tags() {
        for k in [ItemKey::Lyrics, ItemKey::UnsyncLyrics] {
            if let Some(s) = tag.get_string(k)
                && !s.trim().is_empty()
            {
                return Some(s.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sinc(l: Letra) -> Vec<Linha> {
        match l {
            Letra::Sincronizada(v) => v,
            Letra::Simples(_) => panic!("devia ser sincronizada"),
        }
    }

    #[test]
    fn palavras_acendem_uma_a_uma() {
        let Some(Letra::Sincronizada(l)) = interpretar(
            "[00:10.00]Ready aim fire
[00:20.00]x",
        ) else {
            panic!()
        };
        let p = palavras_da_linha(&l, 0);
        let textos: Vec<&str> = p.iter().map(|(r, _)| &l[0].texto[r.clone()]).collect();
        assert_eq!(textos, ["Ready", "aim", "fire"]);
        assert_eq!(p[0].1, 10_000);
        assert!(p[1].1 > p[0].1 && p[2].1 > p[1].1);
        // a voz ocupa ~80 ms por letra, não o intervalo inteiro de 10 s até a próxima linha
        assert!(p[2].1 < 11_500, "{}", p[2].1);
        let Some(Letra::Sincronizada(r)) = interpretar("[00:01.00]<00:01.00>Um <00:01.50>dois") else {
            panic!()
        };
        let p = palavras_da_linha(&r, 0);
        assert_eq!(p.iter().map(|x| x.1).collect::<Vec<_>>(), [1000, 1500]);
        assert_eq!(&r[0].texto[p[1].0.clone()], "dois");
    }

    /// Achado pelo fuzzing: os tempos absurdos davam a volta no número (ou pânico, com as checagens ligadas).
    #[test]
    fn tempos_que_nao_cabem_no_numero() {
        assert_eq!(tempo("6666666666666666:00"), None);
        assert!(matches!(
            interpretar("[307445734561825:00]um"),
            Some(Letra::Simples(_) | Letra::Sincronizada(_))
        ));
        let v = sinc(interpretar("[offset:-9223372036854775808]\n[00:01.00]um").unwrap());
        assert_eq!(v[0].inicio_ms, (1u64 << 63) + 1000);
        let fim = [Linha {
            inicio_ms: u64::MAX,
            texto: "um".into(),
            palavras: vec![],
        }];
        assert_eq!(progresso_da_linha(&fim, 0, u64::MAX), 0.0);
    }

    #[test]
    fn tempos_em_todos_os_formatos() {
        assert_eq!(tempo("01:02"), Some(62_000));
        assert_eq!(tempo("01:02.5"), Some(62_500));
        assert_eq!(tempo("01:02.50"), Some(62_500));
        assert_eq!(tempo("01:02.503"), Some(62_503));
        assert_eq!(tempo("1:01:02.00"), Some(3_662_000));
        assert_eq!(tempo("00:61.00"), None);
        assert_eq!(tempo("ar:Fulano"), None);
        assert_eq!(tempo("01:02.5x"), None);
    }

    #[test]
    fn lrc_simples_com_metadados_varias_marcas_e_offset() {
        let l = sinc(
            interpretar(
                "\u{feff}[ar:Alguém]\r\n[offset:+500]\r\n[00:10.00][00:30.00]Refrão\r\n[00:20.00]Verso\r\n[00:25.00]\r\n[00:26.00]\r\n",
            )
            .unwrap(),
        );
        let v: Vec<(u64, &str)> = l.iter().map(|x| (x.inicio_ms, x.texto.as_str())).collect();
        assert_eq!(
            v,
            [(9_500, "Refrão"), (19_500, "Verso"), (24_500, ""), (29_500, "Refrão")]
        );
        assert_eq!(linha_em(&l, 0), None);
        assert_eq!(linha_em(&l, 9_500), Some(0));
        assert_eq!(linha_em(&l, 22_000), Some(1));
        assert_eq!(linha_em(&l, 99_000), Some(3));
    }

    #[test]
    fn lrc_rico_palavra_por_palavra() {
        let l = sinc(interpretar("[00:01.00]<00:01.00>Olha <00:01.50>que <00:02.00>coisa\n[00:03.00]fim").unwrap());
        assert_eq!(l[0].texto, "Olha que coisa");
        let p: Vec<(u64, &str)> = l[0].palavras.iter().map(|x| (x.inicio_ms, x.texto.as_str())).collect();
        assert_eq!(p, [(1_000, "Olha "), (1_500, "que "), (2_000, "coisa")]);
        assert!(l[1].palavras.is_empty());
        assert!(Letra::Sincronizada(l.clone()).rica());
        // "Olha " são 5 de 14 caracteres: cantada inteira aos 1,5 s
        let a = progresso_da_linha(&l, 0, 1_500);
        assert!((a - 5.0 / 14.0).abs() < 1e-4, "{a}");
        assert_eq!(progresso_da_linha(&l, 0, 900), 0.0);
        assert_eq!(progresso_da_linha(&l, 0, 3_000), 1.0);
        // linha sem palavras: proporcional ao tempo até o fim estimado (4 s)
        assert!((progresso_da_linha(&l, 1, 5_000) - 0.5).abs() < 1e-4);
    }

    #[test]
    fn texto_puro_e_vazio() {
        assert_eq!(
            interpretar("\n\nPrimeira\n\nSegunda\n\n"),
            Some(Letra::Simples(vec!["Primeira".into(), "".into(), "Segunda".into()]))
        );
        assert_eq!(interpretar("  \n "), None);
        assert_eq!(interpretar("[ar:Só metadado]\n[ti:Nada]"), None);
        assert_eq!(interpretar("[00:01.00]\n[00:02.00]"), None, "só marcas vazias");
    }

    #[test]
    fn lrc_ao_lado_vence_e_latin1_funciona() {
        let d = std::env::temp_dir().join(format!("audiophile-letras-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let musica = d.join("faixa.flac");
        std::fs::write(&musica, b"nao e audio").unwrap();
        assert!(ler(&musica).is_none(), "sem .lrc e sem tags legíveis");
        std::fs::write(arquivo_lrc(&musica), b"[00:01.00]Cora\xe7\xe3o").unwrap();
        let (l, o) = ler(&musica).unwrap();
        assert_eq!(o, Origem::ArquivoLrc);
        assert_eq!(sinc(l)[0].texto, "Coração");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ttml_por_palavra_e_por_linha() {
        let x = r#"<?xml version="1.0"?>
<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="x"><head/><body><div>
  <p begin="00:01:02.500" end="1:05.000">
    <span begin="62.5s">Céu</span> <span begin="1:03.1">&amp; mar</span><span ttm:role="x-translation">Sky</span>
  </p>
  <p begin="500ms">Antes<br/>de tudo</p>
</div></body></tt>"#;
        let l = sinc(interpretar(x).unwrap());
        assert_eq!((l[0].inicio_ms, l[0].texto.as_str()), (500, "Antes de tudo"));
        assert!(l[0].palavras.is_empty());
        assert_eq!((l[1].inicio_ms, l[1].texto.as_str()), (62_500, "Céu & mar"));
        assert_eq!(l[1].palavras[1].inicio_ms, 63_100);
        assert_eq!(
            interpretar("<tt><p>uma</p><p>duas</p></tt>"),
            Some(Letra::Simples(vec!["uma".into(), "duas".into()]))
        );
        assert_eq!(interpretar("<3 amor"), Some(Letra::Simples(vec!["<3 amor".into()])));
    }
}
