//! O tempo de cada palavra, separado da letra. A letra (o texto e o começo de cada linha) continua a que a pessoa
//! tem; isto só diz quando cada palavra dela é cantada, e só vale onde o texto e o tempo da linha batem.
//!
//! Há dois jeitos de juntar os dois. [`casar`]: as linhas começam na mesma hora e ficam onde estão, só ganham as
//! palavras; serve para a letra que a pessoa tem. [`casar_registro`]: o LRCLIB às vezes traz, na mesma gravação, a
//! letra por linha e a por palavra alinhadas por gente diferente, até uns 2 s longe uma da outra; aí o começo da linha
//! também passa a ser o da por palavra. O começo novo fica anotado, e o da letra não se perde.
//!
//! O LRCLIB manda o tempo das palavras no `lyricsfile`, um YAML de fora: tem teto de tamanho e de linhas, e qualquer
//! coisa torta (tempo que volta, passa da duração, texto diferente) faz a letra ficar por linha.
//!
//! No `.lrc` vai numa linha de informação do formato, `[palavras:…]`, no começo do arquivo: quem não a conhece (outros
//! tocadores, o app até a 2.5.1) pula, como faz com `[ar:…]`, e mostra a letra por linha sem sujeira nenhuma.

use std::collections::HashMap;

use serde::Deserialize;

use core_model::texto::comparavel;

use crate::letras::{Letra, Linha, Palavra, interpretar};

/// O nome da linha de informação no `.lrc`.
pub const MARCA: &str = "palavras";

const MAX_BYTES: usize = 512 * 1024;
const MAX_LINHAS: usize = 2000;
const MAX_PALAVRAS: usize = 20_000;
/// Duas transcrições da mesma gravação começam a linha mais ou menos aqui.
const PERTO_MS: u64 = 750;
/// No mesmo registro, o texto diz qual linha é qual; mais longe que isto, é outra vez do refrão.
const LONGE_MS: u64 = 5000;
/// Quanto a letra pode passar do fim da música (o mesmo da duração de outra edição).
const SOBRA_MS: u64 = 3000;

#[derive(Deserialize)]
struct Arquivo {
    #[serde(default)]
    lines: Vec<LinhaYaml>,
}

#[derive(Deserialize)]
struct LinhaYaml {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    start_ms: Option<u64>,
    #[serde(default)]
    words: Option<Vec<PalavraYaml>>,
}

#[derive(Deserialize)]
struct PalavraYaml {
    text: String,
    start_ms: u64,
}

/// Lê o `lyricsfile` do LRCLIB: as linhas que têm palavras. `None`: não tem, ou está torto.
pub fn do_lyricsfile(texto: &str, duracao_ms: u64) -> Option<Vec<Linha>> {
    if texto.len() > MAX_BYTES || !texto.contains("words") {
        return None;
    }
    let a: Arquivo = core_model::protecao::sem_panico(|| serde_saphyr::from_str(texto))
        .ok()?
        .ok()?;
    let total: usize = a.lines.iter().map(|l| l.words.as_ref().map_or(0, Vec::len)).sum();
    if a.lines.len() > MAX_LINHAS || total > MAX_PALAVRAS {
        return None;
    }
    let teto = if duracao_ms == 0 {
        u64::MAX
    } else {
        duracao_ms + SOBRA_MS
    };
    let mut linhas = Vec::new();
    let mut linha_antes = 0;
    for l in a.lines {
        let inicio = l.start_ms.unwrap_or(0);
        if inicio < linha_antes || inicio > teto {
            return None;
        }
        linha_antes = inicio;
        let Some(ws) = l.words.filter(|w| !w.is_empty()) else {
            continue;
        };
        l.start_ms?;
        let junto: String = ws.iter().map(|w| w.text.as_str()).collect();
        if l.text.is_some_and(|t| comparavel(&t) != comparavel(&junto)) {
            return None;
        }
        let mut antes = inicio;
        for w in &ws {
            if w.start_ms < antes || w.start_ms > teto {
                return None;
            }
            antes = w.start_ms;
        }
        linhas.push(Linha {
            inicio_ms: inicio,
            texto: junto.trim().to_owned(),
            palavras: ws
                .into_iter()
                .map(|w| Palavra {
                    inicio_ms: w.start_ms,
                    texto: w.text,
                })
                .collect(),
        });
    }
    (!linhas.is_empty()).then_some(linhas)
}

/// As palavras de `de` escritas como em `texto` (a pontuação e as maiúsculas são as de `texto`). O texto dos dois
/// já se sabe igual por [`comparavel`].
fn recortar(texto: &str, de: &[Palavra]) -> Vec<Palavra> {
    // onde cada palavra acaba, em letras que contam
    let mut fins = Vec::with_capacity(de.len());
    let mut n = 0;
    for p in de {
        n += comparavel(&p.texto).chars().count();
        fins.push(n);
    }
    let mut saida: Vec<Palavra> = Vec::with_capacity(de.len());
    let mut buf = String::new();
    let mut lidas = 0;
    let mut k = 0;
    let mut resto = texto.chars().peekable();
    while let Some(c) = resto.next() {
        buf.push(c);
        lidas += comparavel(c.encode_utf8(&mut [0; 4])).chars().count();
        // a palavra acabou, e o que vem já é da próxima: o espaço e a pontuação colada ficam com a que passou
        let acabou = lidas >= fins[k] && k + 1 < fins.len();
        let proxima_comeca = resto.peek().is_some_and(|p| p.is_alphanumeric())
            || (c.is_whitespace() && resto.peek().is_some_and(|p| !p.is_whitespace()));
        if acabou && proxima_comeca {
            saida.push(Palavra {
                inicio_ms: de[k].inicio_ms,
                texto: std::mem::take(&mut buf),
            });
            while k + 1 < fins.len() && fins[k] <= lidas {
                k += 1;
            }
        }
    }
    if !buf.is_empty() {
        saida.push(Palavra {
            inicio_ms: de[k].inicio_ms,
            texto: buf,
        });
    }
    saida
}

/// Põe em `linhas` o tempo das palavras de `de`, se as duas são a mesma letra da mesma gravação: quase todas as
/// linhas com o mesmo texto, começando na mesma hora. `None`: não são.
pub fn casar(linhas: &[Linha], de: &[Linha]) -> Option<Vec<Linha>> {
    let chaves: Vec<String> = de.iter().map(|l| comparavel(&l.texto)).collect();
    let mut novas = linhas.to_vec();
    let (mut com_texto, mut casadas) = (0usize, 0usize);
    for l in &mut novas {
        let chave = comparavel(&l.texto);
        if chave.is_empty() {
            continue;
        }
        com_texto += 1;
        let ini = de.partition_point(|x| x.inicio_ms + PERTO_MS < l.inicio_ms);
        let achada = (ini..de.len())
            .take_while(|j| de[*j].inicio_ms <= l.inicio_ms + PERTO_MS)
            .filter(|j| chaves[*j] == chave)
            .min_by_key(|j| de[*j].inicio_ms.abs_diff(l.inicio_ms));
        if let Some(j) = achada {
            casadas += 1;
            l.palavras = recortar(&l.texto, &de[j].palavras);
        }
    }
    (casadas > 0 && casadas * 100 >= com_texto * 80).then_some(novas)
}

/// Como [`casar`], para a letra por linha e a por palavra do mesmo registro do LRCLIB: o mesmo texto, na mesma ordem.
/// As linhas passam a começar onde a por palavra diz; a vazia (e a que não se achou) fica entre as vizinhas.
pub fn casar_registro(linhas: &[Linha], de: &[Linha]) -> Option<Vec<Linha>> {
    let chave = |v: &[Linha]| v.iter().map(|l| comparavel(&l.texto)).collect::<Vec<_>>();
    let (a, b) = (chave(linhas), chave(de));
    if a.len() > MAX_LINHAS || b.len() > MAX_LINHAS {
        return None;
    }
    // a maior sequência em comum: o refrão repetido casa na ordem
    let mut t = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i][j] = if !a[i].is_empty() && a[i] == b[j] {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    let mut novas = linhas.to_vec();
    let mut achadas = vec![false; a.len()];
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if !a[i].is_empty() && a[i] == b[j] {
            if de[j].inicio_ms.abs_diff(linhas[i].inicio_ms) <= LONGE_MS {
                novas[i].inicio_ms = de[j].inicio_ms;
                novas[i].palavras = recortar(&linhas[i].texto, &de[j].palavras);
                achadas[i] = true;
            }
            (i, j) = (i + 1, j + 1);
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let com_texto = a.iter().filter(|x| !x.is_empty()).count();
    let casadas = achadas.iter().filter(|x| **x).count();
    if casadas == 0 || casadas * 100 < com_texto * 80 {
        return None;
    }
    let mut piso = 0;
    for i in 0..novas.len() {
        if achadas[i] {
            piso = novas[i].palavras.last().map_or(novas[i].inicio_ms, |p| p.inicio_ms);
        } else {
            let teto = (i + 1..novas.len())
                .find(|k| achadas[*k])
                .map_or(u64::MAX, |k| novas[k].inicio_ms);
            novas[i].inicio_ms = novas[i].inicio_ms.max(piso).min(teto);
            piso = novas[i].inicio_ms;
        }
    }
    novas.is_sorted_by_key(|l| l.inicio_ms).then_some(novas)
}

/// Uma marca curta do texto da linha: se ele mudar, o tempo guardado não vale mais.
fn marca(texto: &str) -> u16 {
    // FNV-1a: a mesma em toda versão do app, no PC e no celular
    let h = comparavel(texto)
        .bytes()
        .fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    (h >> 16) as u16 ^ h as u16
}

/// O tempo das palavras num texto de uma linha só: `134.5f0a:10+0,8+785;212.00c1>198:…`. O começo da linha na letra, em
/// centésimos, e a [`marca`] do texto; depois de `>`, onde ela passa a começar ([`casar_registro`]); e, de cada palavra,
/// quantas letras ela tem e quantos milissegundos depois do começo da linha é cantada. `linhas` são as de `letra`, já com as palavras.
pub fn escrever(letra: &[Linha], linhas: &[Linha]) -> String {
    letra
        .iter()
        .zip(linhas)
        .filter(|(a, l)| !l.palavras.is_empty() || a.inicio_ms / 10 != l.inicio_ms / 10)
        .map(|(a, l)| {
            let ps: Vec<String> = l
                .palavras
                .iter()
                .map(|p| {
                    format!(
                        "{}+{}",
                        p.texto.chars().count(),
                        p.inicio_ms.saturating_sub(l.inicio_ms)
                    )
                })
                .collect();
            let (de, para) = (a.inicio_ms / 10, l.inicio_ms / 10);
            let novo = if de == para { String::new() } else { format!(">{para}") };
            format!("{de}.{:04x}{novo}:{}", marca(&a.texto), ps.join(","))
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// O guardado por começo (em centésimos) e [`marca`] da linha: onde ela passa a começar e as palavras.
type DaHora<'a> = HashMap<(u64, u16), Vec<(Option<u64>, &'a str)>>;

/// Põe nas linhas o que [`escrever`] guardou. A linha que mudou desde então (outro começo, outro tamanho) fica por
/// linha. Devolve se alguma ganhou palavras.
pub fn aplicar(linhas: &mut Vec<Linha>, guardado: &str) -> bool {
    if guardado.is_empty() || guardado.len() > MAX_BYTES || linhas.iter().any(|l| !l.palavras.is_empty()) {
        return false;
    }
    let mut da_hora: DaHora = HashMap::new();
    for parte in guardado.split(';').take(MAX_LINHAS) {
        let Some((t, ps)) = parte.split_once(':') else {
            continue;
        };
        let (de, para) = t.split_once('>').map_or((t, None), |(a, b)| (a, Some(b)));
        let para = para.map(str::parse::<u32>);
        if let Some((t, m)) = de.split_once('.')
            && let (Ok(t), Ok(m)) = (t.parse(), u16::from_str_radix(m, 16))
            && !matches!(para, Some(Err(_)))
        {
            let para = para.and_then(Result::ok).map(|p| u64::from(p) * 10);
            da_hora.entry((t, m)).or_default().push((para, ps));
        }
    }
    let mut novas = linhas.clone();
    let mut algum = false;
    for l in &mut novas {
        let Some(v) = da_hora.get(&(l.inicio_ms / 10, marca(&l.texto))) else {
            continue;
        };
        for (para, ps) in v {
            let inicio = para.unwrap_or(l.inicio_ms);
            if ps.is_empty() {
                l.inicio_ms = inicio;
                break;
            }
            if let Some(p) = palavras_de(&l.texto, inicio, ps) {
                (l.inicio_ms, l.palavras) = (inicio, p);
                algum = true;
                break;
            }
        }
    }
    // se uma linha não achou o seu começo novo, a ordem pode ter se desfeito: fica tudo como estava
    let certo = algum && novas.is_sorted_by_key(|l| l.inicio_ms);
    if certo {
        *linhas = novas;
    }
    certo
}

fn palavras_de(texto: &str, inicio: u64, guardado: &str) -> Option<Vec<Palavra>> {
    let mut letras = texto.chars();
    let mut saida = Vec::new();
    let mut antes = 0u64;
    for p in guardado.split(',') {
        let (n, d) = p.split_once('+')?;
        let (n, d): (usize, u64) = (n.parse().ok()?, d.parse().ok()?);
        if n == 0 || d < antes {
            return None;
        }
        antes = d;
        let t: String = letras.by_ref().take(n).collect();
        if t.chars().count() != n {
            return None;
        }
        saida.push(Palavra {
            inicio_ms: inicio.checked_add(d)?,
            texto: t,
        });
    }
    letras.next().is_none().then_some(saida)
}

/// Aplica o guardado numa letra inteira. Devolve se ela ganhou o tempo de alguma palavra.
pub fn aplicar_na_letra(l: &mut Letra, guardado: &str) -> bool {
    match l {
        Letra::Sincronizada(v) => aplicar(v, guardado),
        Letra::Simples(_) => false,
    }
}

/// O texto do `.lrc` com o tempo das palavras numa linha de informação no começo.
pub fn no_lrc(lrc: &str, guardado: &str) -> String {
    let lrc = lrc.trim_start_matches('\u{feff}');
    format!("[{MARCA}:{guardado}]\n{lrc}")
}

/// O tempo das palavras de um registro do LRCLIB para a letra por linha dele mesmo: o que [`escrever`] guarda.
pub fn do_registro(lrc: &str, lyricsfile: &str, duracao_ms: u64) -> Option<String> {
    let Some(Letra::Sincronizada(linhas)) = interpretar(lrc) else {
        return None;
    };
    let de = do_lyricsfile(lyricsfile, duracao_ms)?;
    Some(escrever(&linhas, &casar_registro(&linhas, &de)?))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A mesma forma do que o LRCLIB manda; a letra é inventada.
    const YAML: &str = "version: '1.0'
metadata:
  title: Canção de Teste
  artist: Banda Inventada
  duration_ms: 20000
  instrumental: false
lines:
- text: O barco d'água, foi embora
  start_ms: 1340
  end_ms: 4000
  words:
  - text: 'O '
    start_ms: 1340
  - text: 'barco '
    start_ms: 1500
  - text: 'd''água, '
    start_ms: 2100
  - text: 'foi '
    start_ms: 2600
  - text: embora
    start_ms: 3000
- text: ''
  start_ms: 4000
- text: 夜の海
  start_ms: 5000
  end_ms: 8000
  words:
  - text: 夜
    start_ms: 5000
  - text: の
    start_ms: 5400
  - text: 海
    start_ms: 5900
plain: |-
  O barco d'água, foi embora

  夜の海
";
    const LRC: &str = "[00:01.34]O barco d'água, foi embora\n[00:04.00]\n[00:05.00]夜の海\n";

    fn linhas(t: &str) -> Vec<Linha> {
        match interpretar(t) {
            Some(Letra::Sincronizada(v)) => v,
            x => panic!("{x:?}"),
        }
    }

    fn ver(l: &Linha) -> Vec<(u64, &str)> {
        l.palavras.iter().map(|p| (p.inicio_ms, p.texto.as_str())).collect()
    }

    #[test]
    fn do_lrclib_ate_a_linha_pintada() {
        let g = do_registro(LRC, YAML, 20_000).unwrap();
        let mut l = linhas(LRC);
        assert!(aplicar(&mut l, &g));
        assert_eq!(
            ver(&l[0]),
            [
                (1340, "O "),
                (1500, "barco "),
                (2100, "d'água, "),
                (2600, "foi "),
                (3000, "embora")
            ]
        );
        assert_eq!(ver(&l[2]), [(5000, "夜"), (5400, "の"), (5900, "海")]);
        assert_eq!(
            l.iter().map(|x| x.texto.clone()).collect::<Vec<_>>(),
            linhas(LRC).iter().map(|x| x.texto.clone()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn no_arquivo_lrc_vai_e_volta_e_quem_nao_conhece_pula() {
        let g = do_registro(LRC, YAML, 20_000).unwrap();
        let t = no_lrc(LRC, &g);
        let l = linhas(&t);
        assert_eq!(l[0].palavras.len(), 5);
        assert_eq!(l.len(), 3);
        // o resto do arquivo é o mesmo, e a linha nova é de informação: sem tempo e sem outro colchete
        let (info, resto) = t.split_once('\n').unwrap();
        assert_eq!(resto, LRC);
        assert!(info.starts_with("[palavras:") && info.ends_with(']') && info.matches(['[', ']', '<']).count() == 2);
    }

    #[test]
    fn a_escrita_da_pessoa_fica_e_as_palavras_se_acham() {
        // outra pontuação, outras maiúsculas, sem acento, 300 ms depois
        let mut minha = linhas("[00:01.64]o BARCO (d'agua) foi embora!\n[00:05.20]夜の海");
        let de = do_lyricsfile(YAML, 20_000).unwrap();
        let antes = minha.clone();
        minha = casar(&minha, &de).unwrap();
        assert_eq!(minha[0].texto, "o BARCO (d'agua) foi embora!");
        assert_eq!(minha[0].inicio_ms, 1640);
        let p: Vec<&str> = minha[0].palavras.iter().map(|p| p.texto.as_str()).collect();
        assert_eq!(p, ["o ", "BARCO ", "(d'agua) ", "foi ", "embora!"]);
        let g = escrever(&antes, &minha);
        let mut de_volta = linhas("[00:01.64]o BARCO (d'agua) foi embora!\n[00:05.20]夜の海");
        assert!(aplicar(&mut de_volta, &g));
        // a primeira palavra não acende antes da linha
        assert_eq!(de_volta[0].palavras[0].inicio_ms, 1640);
        assert_eq!(de_volta[0].palavras[2].inicio_ms, 2100);
    }

    #[test]
    fn outra_gravacao_nao_empresta_o_tempo() {
        let de = do_lyricsfile(YAML, 20_000).unwrap();
        // mesmo texto, dois segundos depois (ao vivo)
        assert!(casar(&linhas("[00:03.34]O barco d'água, foi embora\n[00:07.00]夜の海"), &de).is_none());
        // duas linhas de cinco batem por acaso
        let em_parte = "[00:01.34]O barco d'água, foi embora\n[00:02.00]mas aqui\n[00:03.00]o resto\n[00:04.00]é outro\n[00:05.00]夜の海";
        assert!(casar(&linhas(em_parte), &de).is_none());
        // mesma hora, outra letra
        assert!(casar(&linhas("[00:01.34]Outra coisa\n[00:05.00]bem diferente"), &de).is_none());
    }

    #[test]
    fn o_registro_alinhado_por_outra_pessoa_muda_a_linha_de_lugar() {
        // a por linha começa 1,3 s depois da por palavra; a vazia cairia depois da linha seguinte
        let lrc = "[00:02.64]O barco d'água, foi embora\n[00:05.30]\n[00:06.30]夜の海\n[00:09.00]\n";
        let g = do_registro(lrc, YAML, 20_000).unwrap();
        let t = no_lrc(lrc, &g);
        let l = linhas(&t);
        assert_eq!(l.iter().map(|x| x.inicio_ms).collect::<Vec<_>>(), [1340, 5000, 5000]);
        assert_eq!(ver(&l[0])[1], (1500, "barco "));
        assert_eq!(ver(&l[2])[2], (5900, "海"));
        assert_eq!(
            crate::letras::linha_em(&l, 5000),
            Some(2),
            "a vazia não esconde a linha cantada"
        );
        // sem a linha de informação, a letra é a mesma de sempre
        assert_eq!(linhas(lrc)[0].inicio_ms, 2640);
        // e se uma linha saiu do lugar à mão, nada muda de lugar fora da ordem
        let mut mexida = linhas(&lrc.replace("00:02.64", "00:05.10"));
        assert!(!aplicar(&mut mexida, &g));
        assert_eq!(mexida[0].inicio_ms, 5100);
    }

    #[test]
    fn refrao_repetido_casa_na_ordem() {
        let y = |t: &[u64]| {
            t.iter().fold("lines:\n".to_owned(), |s, t| {
                format!("{s}- text: lá vem\n  start_ms: {t}\n  words:\n  - text: 'lá '\n    start_ms: {t}\n  - text: vem\n    start_ms: {}\n", t + 100)
            })
        };
        let lrc = "[00:02.00]lá vem\n[00:04.00]Lá vem!\n[00:06.00]lá vem";
        let g = do_registro(lrc, &y(&[3000, 5000, 7000]), 20_000).unwrap();
        let m = format!("{:04x}", marca("lá vem"));
        assert_eq!(
            g,
            format!("200.{m}>300:3+0,3+100;400.{m}>500:3+0,4+100;600.{m}>700:3+0,3+100")
        );
        assert!(
            do_registro(lrc, &y(&[13000, 15000, 17000]), 20_000).is_none(),
            "longe demais"
        );
    }

    #[test]
    fn arquivo_torto_fica_por_linha() {
        assert!(do_lyricsfile(YAML, 20_000).is_some());
        let casos = [
            ("a palavra volta no tempo", YAML.replace("start_ms: 2600", "start_ms: 1400")),
            ("antes da linha", YAML.replace("start_ms: 1500", "start_ms: 100")),
            ("a linha volta no tempo", YAML.replace("start_ms: 5000\n  end", "start_ms: 900\n  end")),
            ("depois do fim da música", YAML.replace("start_ms: 5900", "start_ms: 59000")),
            ("texto diferente do da linha", YAML.replace("text: embora", "text: agora")),
            ("tempo negativo", YAML.replace("start_ms: 5900", "start_ms: -3")),
            ("tempo que não é número", YAML.replace("start_ms: 5900", "start_ms: já")),
            ("tempo enorme", YAML.replace("start_ms: 5900", "start_ms: 99999999999999999999999")),
            ("cortado no meio", YAML[..YAML.find("  - text: の").unwrap() + 6].to_owned()),
            ("não é YAML", "words: [[[{{{".to_owned()),
            ("vazio", String::new()),
            ("grande demais", format!("{YAML}{}", " ".repeat(MAX_BYTES))),
            (
                "linhas demais",
                format!("lines:\n{}", "- text: a\n  start_ms: 1\n  words:\n  - text: a\n    start_ms: 1\n".repeat(MAX_LINHAS + 1)),
            ),
            ("fundo demais", format!("words: 1\nlines: {}", "[".repeat(100_000))),
            (
                "apelidos que explodem",
                "words: 0\na: &a [x,x,x,x,x,x,x,x,x]\nb: &b [*a,*a,*a,*a,*a,*a,*a,*a]\nc: &c [*b,*b,*b,*b,*b,*b,*b,*b]\nd: &d [*c,*c,*c,*c,*c,*c,*c,*c]\ne: &e [*d,*d,*d,*d,*d,*d,*d,*d]\nlines: [*e,*e,*e]".to_owned(),
            ),
        ];
        for (nome, y) in casos {
            assert!(do_lyricsfile(&y, 20_000).is_none(), "{nome}");
        }
    }

    #[test]
    fn guardado_torto_nao_muda_nada() {
        let g = do_registro(LRC, YAML, 20_000).unwrap();
        for ruim in [
            "",
            ";;;",
            "134",
            "134:",
            "134:x+1",
            "134:2+0",
            "134:999+0",
            "134:0+0,26+1",
            "134:20+500,6+100",
            "134:26+18446744073709551615",
            "99999999999999999999:1+1",
            "134>x:26+0",
            "134>99999999999:26+0",
            "134>900:26+0",
            "134>5:",
        ] {
            let mut l = linhas(LRC);
            // com a marca certa, para o resto é que estar torto
            let ruim = ruim.replace("134", &format!("134.{:04x}", marca(&l[0].texto)));
            assert!(!aplicar(&mut l, &ruim), "{ruim}");
            assert!(l.iter().all(|x| x.palavras.is_empty()));
        }
        // outra letra, com a mesma hora e o mesmo tamanho
        let mut l = linhas("[00:01.34]A nave da Terra, vai agora\n[00:05.00]昼の山");
        assert_eq!(l[0].texto.chars().count(), linhas(LRC)[0].texto.chars().count());
        assert!(!aplicar(&mut l, &g));
        // a marca não pode mudar entre versões: está gravada em arquivos
        assert_eq!(marca("Olá, Mar!"), marca("ola mar"));
        assert_eq!(marca("abc"), 0xf34c);
        // a pessoa mudou uma linha: só ela fica por linha
        let mut l = linhas(&LRC.replace("foi embora", "já foi embora"));
        assert!(aplicar(&mut l, &g));
        assert!(l[0].palavras.is_empty() && !l[2].palavras.is_empty());
    }
}
