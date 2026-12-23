//! Achar na coleção uma faixa do Spotify, sem chutar: ISRC igual; depois artista, título e duração (ou o
//! álbum, quando o arquivo não traz a duração). O parecido vai para a pessoa conferir.

use std::collections::{BTreeSet, HashMap, HashSet};

use core_library::colecao::Colecao;
use core_store::dobrar;

use super::ler::{AlbumSpotify, FaixaSpotify};

/// Diferença de duração que ainda é a mesma gravação (masterizações e silêncios do fim).
const IGUAL_MS: u64 = 3_000;
/// Até aqui pode ser a mesma, e quem decide é a pessoa; além disso é outra gravação.
const PARECIDA_MS: u64 = 30_000;
const MAX_CANDIDATOS: usize = 4;

/// Quanto a duração pode variar e ainda ser a mesma gravação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Folga {
    /// até aqui pode ser a mesma, e quem decide é a pessoa
    pub parecida_ms: u64,
    /// uma só candidata do mesmo artista e mesmo título, até aqui mais longa, vale como certa (o clipe tem
    /// introdução e final); 0: nunca
    pub unica_mais_longa_ms: u64,
}

impl Folga {
    /// O arquivo do Spotify diz a duração da faixa.
    pub const FAIXA: Folga = Folga {
        parecida_ms: PARECIDA_MS,
        unica_mais_longa_ms: 0,
    };
    /// A duração de um clipe: introdução, final, cenas sem música.
    pub const VIDEO: Folga = Folga {
        parecida_ms: 10 * 60_000,
        unica_mais_longa_ms: 45_000,
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Veredito {
    /// índice em `Colecao::faixas`
    Tem(usize),
    Duvida(Vec<usize>),
    Falta,
}

/// Só letras e números, sem acento; o texto dobrado inteiro quando não sobra nada ("?", "÷").
fn norma(s: &str) -> String {
    let d = dobrar(s);
    let t: String = d
        .replace('&', " and ")
        .chars()
        // "don't" e "dont" são a mesma palavra
        .filter(|c| !matches!(c, '\'' | '’'))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { d.trim().to_owned() } else { t }
}

fn norma_artista(s: &str) -> String {
    let n = norma(s);
    n.strip_prefix("the ").map(str::to_owned).unwrap_or(n)
}

/// Os nomes pelos quais um artista pode aparecer: inteiro e cada parte de "A feat. B & C".
fn nomes(artistas: &[String]) -> BTreeSet<String> {
    const SEPARAM: [&str; 9] = [
        " feat. ",
        " feat ",
        " ft. ",
        " featuring ",
        " & ",
        "; ",
        ", ",
        " x ",
        " / ",
    ];
    let mut v = BTreeSet::new();
    for a in artistas {
        v.insert(norma_artista(a));
        let mut partes = vec![dobrar(a)];
        for sep in SEPARAM {
            partes = partes
                .iter()
                .flat_map(|s| s.split(sep).map(str::to_owned).collect::<Vec<_>>())
                .collect();
        }
        v.extend(partes.iter().map(|p| norma_artista(p)));
    }
    v.remove("");
    v
}

/// As palavras que fazem de uma faixa outra gravação, por família.
const VERSOES: &[(&str, &[&str])] = &[
    (
        "ao vivo",
        &[
            "live",
            "ao vivo",
            "en vivo",
            "en directo",
            "dal vivo",
            "en concert",
            "unplugged",
            "session",
            "sessions",
        ],
    ),
    ("remix", &["remix", "mix", "rework", "dub", "vip", "bootleg", "mashup"]),
    (
        "acústica",
        &["acoustic", "acustico", "acustica", "acoustique", "akustik"],
    ),
    ("instrumental", &["instrumental", "karaoke", "playback"]),
    (
        "demo",
        &["demo", "rehearsal", "outtake", "alternate", "alternative", "take"],
    ),
    ("corte", &["edit", "radio", "single", "extended", "short", "long"]),
    (
        "outra",
        &[
            "cover",
            "rerecorded",
            "taylors",
            "orchestral",
            "cappella",
            "reprise",
            "sped up",
            "slowed",
            "nightcore",
        ],
    ),
];
/// Anotações que não mudam a gravação.
const NEUTRAS: &[&str] = &[
    "remaster",
    "remastered",
    "remasterizado",
    "remasterizada",
    "mono",
    "stereo",
    "deluxe",
    "bonus",
    "explicit",
    "clean",
    "original",
    "album",
    "version",
    "versao",
];
const CONVIDADOS: &[&str] = &["feat", "ft", "featuring", "with", "com", "part"];

/// O título sem as anotações, e o que elas dizem da gravação.
fn titulo(t: &str) -> (String, BTreeSet<&'static str>) {
    // separa "( … )", "[ … ]" e o que vem depois de " - "
    let mut base = String::new();
    let mut notas: Vec<String> = Vec::new();
    let mut nota: Option<String> = None;
    for c in dobrar(t).chars() {
        match (&mut nota, c) {
            (None, '(' | '[') => nota = Some(String::new()),
            (Some(_), ')' | ']') => notas.extend(nota.take()),
            (Some(n), c) => n.push(c),
            (None, c) => base.push(c),
        }
    }
    notas.extend(nota);
    let mut partes = base.split(" - ");
    let mut limpa = partes.next().unwrap_or_default().to_owned();
    notas.extend(partes.map(str::to_owned));
    for s in [" feat. ", " feat ", " ft. ", " featuring "] {
        if let Some(i) = limpa.find(s).filter(|&i| i > 0) {
            limpa.truncate(i);
        }
    }
    let mut versoes = BTreeSet::new();
    for n in &notas {
        let n = norma(n);
        if n.split(' ').next().is_some_and(|p| CONVIDADOS.contains(&p)) {
            continue;
        }
        let cheia = format!(" {n} ");
        let tem = |p: &&str| cheia.contains(&format!(" {p} "));
        let antes = versoes.len();
        versoes.extend(VERSOES.iter().filter(|(_, ps)| ps.iter().any(&tem)).map(|(k, _)| *k));
        if versoes.len() == antes && !NEUTRAS.iter().any(&tem) {
            // "(I Can't Get No) Satisfaction": faz parte do nome
            limpa.push(' ');
            limpa.push_str(&n);
        }
    }
    let b = norma(&limpa);
    (if b.is_empty() { norma(t) } else { b }, versoes)
}

/// O título para buscar: sem "(Remastered 2011)" nem "(feat. X)", que só escondem resultados; "ao vivo" e
/// "remix" ficam.
pub fn para_busca(t: &str) -> String {
    let mut s = String::new();
    let por = |s: &mut String, nota: &str| {
        let n = norma(nota);
        let cheia = format!(" {n} ");
        let tem = |p: &&str| cheia.contains(&format!(" {p} "));
        let convidado = n.split(' ').next().is_some_and(|p| CONVIDADOS.contains(&p));
        let outra = VERSOES.iter().any(|(_, ps)| ps.iter().any(&tem));
        if !convidado && (outra || !NEUTRAS.iter().any(&tem)) {
            s.push(' ');
            s.push_str(nota);
        }
    };
    for (n, parte) in t.split(" - ").enumerate() {
        for (m, pedaco) in parte.split(['(', '[', ')', ']']).enumerate() {
            if n == 0 && m == 0 {
                s.push_str(pedaco);
            } else if !pedaco.trim().is_empty() {
                por(&mut s, pedaco);
            }
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Preparada {
    base: String,
    versoes: BTreeSet<&'static str>,
    album: String,
}

/// A coleção arrumada para procurar.
pub struct Indice<'a> {
    col: &'a Colecao,
    faixas: Vec<Preparada>,
    por_artista: HashMap<String, Vec<usize>>,
    por_titulo: HashMap<String, Vec<usize>>,
    por_isrc: HashMap<String, Vec<usize>>,
}

impl<'a> Indice<'a> {
    pub fn novo(col: &'a Colecao) -> Self {
        let mut i = Indice {
            col,
            faixas: Vec::with_capacity(col.faixas.len()),
            por_artista: HashMap::new(),
            por_titulo: HashMap::new(),
            por_isrc: HashMap::new(),
        };
        for (n, f) in col.faixas.iter().enumerate() {
            let (base, versoes) = titulo(f.titulo_ou_arquivo());
            let mut quem = nomes(&f.artistas);
            quem.extend(nomes(&f.artistas_album));
            for a in quem {
                i.por_artista.entry(a).or_default().push(n);
            }
            i.por_titulo.entry(base.clone()).or_default().push(n);
            i.faixas.push(Preparada {
                base,
                versoes,
                album: titulo(&f.album).0,
            });
        }
        i
    }

    /// As faixas que podem interessar a estas (mesmo artista ou mesmo título): só delas vale ler o ISRC.
    pub fn vizinhas<'b>(&self, alvos: impl Iterator<Item = &'b FaixaSpotify>) -> HashSet<usize> {
        let mut v = HashSet::new();
        let mut vistos = HashSet::new();
        for a in alvos.filter(|a| !a.isrc.is_empty()) {
            for n in nomes(&a.artistas) {
                if !vistos.contains(&n) {
                    v.extend(self.por_artista.get(&n).into_iter().flatten());
                    vistos.insert(n);
                }
            }
            v.extend(self.por_titulo.get(&titulo(&a.titulo).0).into_iter().flatten());
        }
        v
    }

    pub fn usar_isrcs(&mut self, v: impl IntoIterator<Item = (usize, String)>) {
        for (i, isrc) in v {
            self.por_isrc.entry(isrc).or_default().push(i);
        }
    }

    fn do_artista(&self, artistas: &[String]) -> BTreeSet<usize> {
        nomes(artistas)
            .iter()
            .filter_map(|n| self.por_artista.get(n))
            .flatten()
            .copied()
            .collect()
    }

    /// A melhor cópia entre gravações iguais: a do mesmo álbum, a que não é cópia, a de duração mais perto, a
    /// de mais qualidade.
    fn melhor(&self, v: &[usize], alvo: &FaixaSpotify) -> usize {
        let album = titulo(&alvo.album).0;
        *v.iter()
            .min_by_key(|&&i| {
                let f = &self.col.faixas[i];
                (
                    self.faixas[i].album != album,
                    f.copia_de.is_some(),
                    f.duracao_ms.abs_diff(alvo.duracao_ms) / 1000,
                    std::cmp::Reverse((f.bits, f.kbps)),
                    i,
                )
            })
            .expect("não vazio")
    }

    pub fn faixa(&self, alvo: &FaixaSpotify) -> Veredito {
        self.faixa_com(alvo, Folga::FAIXA)
    }

    pub fn faixa_com(&self, alvo: &FaixaSpotify, folga: Folga) -> Veredito {
        if let Some(v) = self.por_isrc.get(&alvo.isrc).filter(|_| !alvo.isrc.is_empty()) {
            return Veredito::Tem(self.melhor(v, alvo));
        }
        let (base, versoes) = titulo(&alvo.titulo);
        let album = titulo(&alvo.album).0;
        let dif = |i: usize| {
            let d = self.col.faixas[i].duracao_ms;
            (d > 0 && alvo.duracao_ms > 0).then(|| d.abs_diff(alvo.duracao_ms))
        };
        let (mut certas, mut talvez, mut quase) = (Vec::new(), Vec::new(), Vec::new());
        for i in self.do_artista(&alvo.artistas) {
            let f = &self.faixas[i];
            if f.base == base && f.versoes == versoes {
                match dif(i) {
                    Some(d) if d <= IGUAL_MS => certas.push(i),
                    Some(d) if d <= folga.unica_mais_longa_ms && alvo.duracao_ms > self.col.faixas[i].duracao_ms => {
                        quase.push(i)
                    }
                    Some(d) if d <= folga.parecida_ms => talvez.push(i),
                    Some(_) => {}
                    None if !album.is_empty() && f.album == album => certas.push(i),
                    None => talvez.push(i),
                }
            } else if f.base == base {
                // "ao vivo" de um lado só: só há dúvida se a duração não os separa
                if dif(i).is_none_or(|d| d <= IGUAL_MS) {
                    talvez.push(i);
                }
            } else if dif(i).is_some_and(|d| d <= IGUAL_MS / 2)
                && base.len().min(f.base.len()) >= 4
                && (f.base.contains(&base) || base.contains(&f.base))
            {
                talvez.push(i);
            }
        }
        if !certas.is_empty() {
            return Veredito::Tem(self.melhor(&certas, alvo));
        }
        quase.retain(|&i| self.col.faixas[i].copia_de.is_none());
        if quase.len() == 1 && talvez.is_empty() {
            return Veredito::Tem(quase[0]);
        }
        talvez.extend(quase);
        if talvez.is_empty() {
            // o artista escrito de outro jeito ("Jorge Ben" e "Jorge Ben Jor")
            let palavras = |a: &[String]| -> HashSet<String> {
                nomes(a)
                    .iter()
                    .flat_map(|n| n.split(' ').map(str::to_owned).collect::<Vec<_>>())
                    .filter(|p| p.len() > 2)
                    .collect()
            };
            let quem = palavras(&alvo.artistas);
            for &i in self.por_titulo.get(&base).into_iter().flatten() {
                let f = &self.faixas[i];
                let parecido = !quem.is_disjoint(&palavras(&self.col.faixas[i].artistas));
                if f.versoes == versoes
                    && dif(i).is_some_and(|d| d <= IGUAL_MS)
                    && (parecido || (!album.is_empty() && f.album == album))
                {
                    talvez.push(i);
                }
            }
        }
        talvez.retain(|&i| self.col.faixas[i].copia_de.is_none());
        talvez.sort_by_key(|&i| (dif(i).unwrap_or(u64::MAX), i));
        talvez.truncate(MAX_CANDIDATOS);
        if talvez.is_empty() {
            Veredito::Falta
        } else {
            Veredito::Duvida(talvez)
        }
    }

    /// `i` diz ser a mesma gravação que `t` (as duas ao vivo, as duas de estúdio…)? "Interlúdio 1" e
    /// "Interlúdio 2" são parecidas no texto e outra música.
    pub fn mesma_versao(&self, i: usize, t: &str) -> bool {
        let numeros = |s: &str| -> Vec<String> {
            s.split(|c: char| !c.is_ascii_digit())
                .filter(|x| !x.is_empty())
                .map(|x| x.trim_start_matches('0').to_owned())
                .collect()
        };
        let (base, versoes) = titulo(t);
        let (a, b) = (numeros(&base), numeros(&titulo(&self.col.faixas[i].titulo).0));
        self.faixas[i].versoes == versoes && (a.is_empty() || b.is_empty() || a == b)
    }

    /// Quando o artista é só um palpite: as faixas de mesmo título e mesma versão, com a duração perto,
    /// de qualquer artista (para a pessoa conferir).
    pub fn so_pelo_titulo(&self, alvo: &FaixaSpotify, folga: Folga) -> Vec<usize> {
        let (base, versoes) = titulo(&alvo.titulo);
        let mut v: Vec<usize> = self
            .por_titulo
            .get(&base)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&i| {
                let d = self.col.faixas[i].duracao_ms;
                self.faixas[i].versoes == versoes
                    && self.col.faixas[i].copia_de.is_none()
                    && (d == 0 || alvo.duracao_ms == 0 || d.abs_diff(alvo.duracao_ms) <= folga.parecida_ms)
            })
            .collect();
        v.sort_by_key(|&i| (self.col.faixas[i].duracao_ms.abs_diff(alvo.duracao_ms), i));
        v.truncate(MAX_CANDIDATOS);
        v
    }

    /// A faixa de uma reprodução antiga, pelo artista e título iguais (o histórico não traz a duração, e a
    /// conta de vezes é da música, não da gravação).
    pub fn mesma_musica(&self, t: &str, artista: &str, album: &str) -> Option<usize> {
        let (base, versoes) = titulo(t);
        let v: Vec<usize> = self
            .do_artista(&[artista.to_owned()])
            .into_iter()
            .filter(|&i| self.faixas[i].base == base && self.faixas[i].versoes == versoes)
            .collect();
        (!v.is_empty()).then(|| {
            self.melhor(
                &v,
                &FaixaSpotify {
                    album: album.to_owned(),
                    ..Default::default()
                },
            )
        })
    }

    /// O álbum salvo já está na coleção? Só conta inteiro: as faixas curtidas que vieram dele não bastam.
    /// Devolve o índice da primeira faixa.
    pub fn album(&self, alvo: &AlbumSpotify) -> Option<usize> {
        let base = titulo(&alvo.titulo).0;
        let mut por_album: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in self.do_artista(&alvo.artistas) {
            if self.faixas[i].album == base {
                por_album.entry(self.col.faixas[i].album_idx).or_default().push(i);
            }
        }
        let minimo = if alvo.faixas > 0 { alvo.faixas as usize } else { 4 };
        por_album
            .into_values()
            .filter(|v| v.len() >= minimo)
            .max_by_key(Vec::len)
            .and_then(|v| v.into_iter().min())
    }
}

#[cfg(test)]
mod testes {
    use core_store::LinhaColecao;

    use super::*;

    fn col(v: &[(&str, &str, &str, u64)]) -> Colecao {
        let linhas = v
            .iter()
            .enumerate()
            .map(|(i, (t, a, al, ms))| LinhaColecao {
                id: i as i64 + 1,
                caminho: format!("D:\\m\\{i}.flac"),
                titulo: (*t).into(),
                artistas: format!(";{a};"),
                artistas_album: format!(";{a};"),
                album: (*al).into(),
                chave_album: format!("{a}{al}"),
                duracao_ms: *ms,
                ..Default::default()
            })
            .collect();
        Colecao::montar(linhas, &[], &[], &[])
    }

    fn alvo(t: &str, a: &str, al: &str, ms: u64) -> FaixaSpotify {
        FaixaSpotify {
            titulo: t.into(),
            artistas: vec![a.into()],
            album: al.into(),
            duracao_ms: ms,
            ..Default::default()
        }
    }

    #[test]
    fn certo_duvidoso_e_falta() {
        let c = col(&[
            ("Águas de Março", "Elis Regina", "Elis & Tom", 212_000),
            ("Airbag", "Radiohead", "OK Computer", 284_000),
            ("Creep (Acoustic)", "Radiohead", "My Iron Lung", 259_000),
            ("Satisfaction", "The Rolling Stones", "Hits", 223_000),
            ("País Tropical", "Jorge Ben Jor", "Ao Vivo", 250_000),
            ("Don’t Stop", "Simon & Garfunkel", "X", 180_000),
        ]);
        let i = Indice::novo(&c);
        let f = |t, a, al, ms| i.faixa(&alvo(t, a, al, ms));
        // remasterização, acento, pontuação e "The" não atrapalham
        assert_eq!(
            f("Aguas de Marco - 2012 Remaster", "Elis Regina", "x", 213_500),
            Veredito::Tem(0)
        );
        assert_eq!(f("Airbag (feat. Ninguém)", "radiohead", "x", 284_000), Veredito::Tem(1));
        assert_eq!(f("Don't Stop", "Simon and Garfunkel", "x", 180_000), Veredito::Tem(5));
        // outra gravação, com outra duração: falta
        assert_eq!(f("Creep", "Radiohead", "Pablo Honey", 238_000), Veredito::Falta);
        assert_eq!(f("Airbag", "Radiohead", "x", 340_000), Veredito::Falta);
        // ao vivo com a mesma duração, ou a duração um pouco longe: pergunta
        assert_eq!(
            f("Airbag - Live in Oxford", "Radiohead", "x", 284_000),
            Veredito::Duvida(vec![1])
        );
        assert_eq!(
            f("Airbag", "Radiohead", "OK Computer", 292_000),
            Veredito::Duvida(vec![1])
        );
        assert_eq!(
            f("(I Can't Get No) Satisfaction", "The Rolling Stones", "x", 223_000),
            Veredito::Duvida(vec![3])
        );
        assert_eq!(f("País Tropical", "Jorge Ben", "x", 250_000), Veredito::Duvida(vec![4]));
        // mesmo título, outro artista
        assert_eq!(f("Airbag", "Elis Regina", "x", 284_000), Veredito::Falta);
        // sem duração (arquivo oficial): o álbum decide
        assert_eq!(f("Airbag", "Radiohead", "OK Computer (Deluxe)", 0), Veredito::Tem(1));
        assert_eq!(f("Airbag", "Radiohead", "Best of", 0), Veredito::Duvida(vec![1]));
    }

    #[test]
    fn o_clipe_tem_folga_na_duracao() {
        let c = col(&[
            ("Manhã", "Banda Sol", "Disco", 200_000),
            ("Noite", "Banda Sol", "Disco", 180_000),
            ("Noite", "Banda Sol", "Ao Vivo", 260_000),
            ("Tarde", "Lua", "Outro", 150_000),
        ]);
        let i = Indice::novo(&c);
        let v = |t, a, ms| i.faixa_com(&alvo(t, a, "", ms), Folga::VIDEO);
        // o clipe 30 s mais longo, uma só candidata: é ela
        assert_eq!(v("Manhã", "Banda Sol", 230_000), Veredito::Tem(0));
        // pelo arquivo do Spotify, a mesma diferença deixa dúvida, e 40 s já é outra gravação
        assert_eq!(
            i.faixa(&alvo("Manhã", "Banda Sol", "", 230_000)),
            Veredito::Duvida(vec![0])
        );
        assert_eq!(i.faixa(&alvo("Manhã", "Banda Sol", "", 240_000)), Veredito::Falta);
        assert_eq!(v("Manhã", "Banda Sol", 240_000), Veredito::Tem(0));
        // bem mais longo ou mais curto: pergunta
        assert_eq!(v("Manhã", "Banda Sol", 320_000), Veredito::Duvida(vec![0]));
        assert_eq!(v("Manhã", "Banda Sol", 170_000), Veredito::Duvida(vec![0]));
        // duas parecidas: pergunta
        assert_eq!(v("Noite", "Banda Sol", 210_000), Veredito::Duvida(vec![1, 2]));
        // o artista era só o canal: pelo título, para conferir
        assert_eq!(
            i.so_pelo_titulo(&alvo("Tarde", "Canal", "", 151_000), Folga::VIDEO),
            [3]
        );
        assert!(
            i.so_pelo_titulo(&alvo("Tarde (Live)", "Canal", "", 151_000), Folga::VIDEO)
                .is_empty()
        );
    }

    #[test]
    fn busca_sem_anotacoes() {
        assert_eq!(para_busca("Airbag - 2017 Remaster"), "Airbag");
        assert_eq!(para_busca("Creep (feat. X) [Live]"), "Creep Live");
        assert_eq!(
            para_busca("(I Can't Get No) Satisfaction"),
            "I Can't Get No Satisfaction"
        );
    }

    #[test]
    fn isrc_vale_mais_que_o_texto() {
        let c = col(&[
            ("Título japonês", "坂本龍一", "A", 100_000),
            ("Merry", "Ryuichi Sakamoto", "B", 200_000),
        ]);
        let mut i = Indice::novo(&c);
        i.usar_isrcs([(0usize, "JPABC1234567".to_owned())]);
        let mut a = alvo("Merry", "Ryuichi Sakamoto", "B", 200_000);
        assert_eq!(i.faixa(&a), Veredito::Tem(1));
        a.isrc = "JPABC1234567".into();
        assert_eq!(i.faixa(&a), Veredito::Tem(0));
    }

    #[test]
    fn album_so_conta_inteiro() {
        let c = col(&[
            ("A", "Elis", "Disco", 1),
            ("B", "Elis", "Disco", 1),
            ("C", "Elis", "Outro", 1),
        ]);
        let i = Indice::novo(&c);
        let a = |t: &str, n| AlbumSpotify {
            titulo: t.into(),
            artistas: vec!["Elis".into()],
            faixas: n,
            ..Default::default()
        };
        assert_eq!(i.album(&a("Disco", 2)), Some(0));
        assert_eq!(i.album(&a("Outro", 12)), None);
        assert_eq!(i.album(&a("Disco", 0)), None);
    }
}
