//! Buscas: o termo como o Nicotine+ trata (aspas, `-excluir`, `*parcial`, pontuação), os modos
//! (global, sala, amigos, usuário, wishlist), os resultados e o agrupamento por usuário e pasta.

use std::collections::BTreeMap;

use slsk_net::proto::tipos::Arquivo;

use crate::filtro::Alvo;

/// Caracteres que não vão na busca transmitida (viram espaço), como no Nicotine+.
const REMOVIDOS: &[char] = &[
    '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/', ':', ';', '<', '=', '>', '?', '@', '[',
    '\\', ']', '^', '_', '`', '{', '|', '}', '~', '–', '—', '‐', '’', '“', '”', '…',
];

fn pontuacao(c: char) -> bool {
    c.is_ascii_punctuation() || is_unicode_punct(c)
}

fn is_unicode_punct(c: char) -> bool {
    matches!(
        c,
        '\u{00A1}' | '\u{00A7}' | '\u{00AB}' | '\u{00B6}' | '\u{00B7}' | '\u{00BB}' | '\u{00BF}'
    ) || ('\u{2010}'..='\u{2027}').contains(&c)
        || ('\u{2030}'..='\u{205E}').contains(&c)
        || ('\u{3001}'..='\u{3003}').contains(&c)
        || ('\u{3008}'..='\u{3011}').contains(&c)
}

/// Troca a pontuação por espaço (palavras do índice e das buscas).
pub fn sem_pontuacao(s: &str) -> String {
    s.chars().map(|c| if pontuacao(c) { ' ' } else { c }).collect()
}

fn sem_removidos(s: &str) -> String {
    s.chars()
        .map(|c| if REMOVIDOS.contains(&c) { ' ' } else { c })
        .collect()
}

/// Separa por espaço respeitando aspas duplas (as aspas ficam na palavra).
fn palavras(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut atual = String::new();
    let mut aspas = false;
    for c in t.chars() {
        if c == '"' {
            aspas = !aspas;
            atual.push(c);
        } else if c.is_whitespace() && !aspas {
            if !atual.is_empty() {
                out.push(std::mem::take(&mut atual));
            }
        } else {
            atual.push(c);
        }
    }
    if !atual.is_empty() {
        out.push(atual);
    }
    if aspas {
        // aspas sem fechar: como o shlex falhando, divide por espaço
        return t.split_whitespace().map(str::to_owned).collect();
    }
    out
}

/// O termo depois de tratado.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Termo {
    /// como mostrar
    pub limpo: String,
    /// o que vai para a rede
    pub transmitido: String,
    /// palavras que todo resultado precisa ter (minúsculas)
    pub incluir: Vec<String>,
    /// palavras que derrubam o resultado
    pub excluir: Vec<String>,
}

pub fn tratar(termo: &str) -> Termo {
    let termo = termo.trim();
    let mut incluir = Vec::new();
    let mut excluir = Vec::new();
    let mut mostradas: Vec<String> = Vec::new();
    let mut transmitidas: Vec<String> = Vec::new();
    for p in palavras(termo) {
        let primeiro = p.chars().next().unwrap_or(' ');
        let n = p.chars().count();
        if primeiro == '*' && n > 1 {
            incluir.push(p[1..].to_lowercase());
            mostradas.push(p.clone());
            transmitidas.push(p);
        } else if primeiro == '-' && n > 1 {
            excluir.push(p[1..].to_lowercase());
            mostradas.push(p.clone());
            transmitidas.push(p);
        } else if primeiro == '"' && p.ends_with('"') && n > 2 {
            let dentro = &p[1..p.len() - 1];
            incluir.push(dentro.to_lowercase());
            mostradas.push(p.clone());
            transmitidas.extend(sem_removidos(dentro).split_whitespace().map(str::to_owned));
        } else {
            let junta = sem_removidos(&p).split_whitespace().collect::<Vec<_>>().join(" ");
            if junta.is_empty() {
                continue;
            }
            incluir.extend(sem_pontuacao(&junta).split_whitespace().map(str::to_lowercase));
            mostradas.push(junta.clone());
            transmitidas.push(junta);
        }
    }
    let transmitido = transmitidas.join(" ").trim().to_owned();
    if transmitido.is_empty() {
        return Termo {
            limpo: termo.to_owned(),
            transmitido: termo.to_owned(),
            incluir,
            excluir,
        };
    }
    Termo {
        limpo: mostradas.join(" ").trim().to_owned(),
        transmitido,
        incluir,
        excluir,
    }
}

/// Onde a busca vai.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Modo {
    Global,
    Sala(String),
    Amigos,
    Usuario(String),
    Desejo,
}

impl Modo {
    pub fn nome(&self) -> String {
        match self {
            Modo::Global => "Rede".into(),
            Modo::Sala(s) => format!("Sala {s}"),
            Modo::Amigos => "Amigos".into(),
            Modo::Usuario(u) => format!("Usuário {u}"),
            Modo::Desejo => "Wishlist".into(),
        }
    }
}

/// Um arquivo encontrado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resultado {
    pub usuario: String,
    /// caminho inteiro, com `\` (como vem na rede)
    pub caminho: String,
    pub tamanho: u64,
    pub kbps: u32,
    pub segundos: u32,
    pub vbr: bool,
    pub taxa: u32,
    pub bits: u32,
    pub vaga_livre: bool,
    /// bytes/s
    pub velocidade: u32,
    pub fila: u32,
    pub privado: bool,
    pub pais: String,
}

impl Resultado {
    pub fn de_arquivo(a: &Arquivo, usuario: &str, privado: bool, r: &Resposta) -> Self {
        let segundos = a.segundos().unwrap_or(0);
        // sem bitrate (sem perdas, quase sempre), estima pelo tamanho e duração
        let kbps = a.kbps().filter(|k| *k > 0).unwrap_or_else(|| {
            if segundos > 0 {
                (a.tamanho * 8 / u64::from(segundos) / 1000).min(u64::from(u32::MAX)) as u32
            } else {
                0
            }
        });
        Self {
            usuario: usuario.to_owned(),
            caminho: a.caminho.clone(),
            tamanho: a.tamanho,
            kbps,
            segundos,
            vbr: a.vbr().unwrap_or(false),
            taxa: a.taxa().unwrap_or(0),
            bits: a.bits().unwrap_or(0),
            vaga_livre: r.vaga_livre,
            velocidade: r.velocidade,
            fila: r.fila,
            privado,
            pais: r.pais.clone(),
        }
    }

    /// Pasta (tudo antes do último `\`).
    pub fn pasta(&self) -> &str {
        self.caminho.rsplit_once('\\').map_or("", |(p, _)| p)
    }

    pub fn nome(&self) -> &str {
        self.caminho.rsplit_once('\\').map_or(self.caminho.as_str(), |(_, n)| n)
    }

    pub fn extensao(&self) -> String {
        self.nome()
            .rsplit_once('.')
            .map_or(String::new(), |(_, e)| e.to_lowercase())
    }

    pub fn alvo(&self) -> Alvo<'_> {
        Alvo {
            caminho: &self.caminho,
            usuario: &self.usuario,
            tamanho: self.tamanho,
            kbps: self.kbps,
            segundos: self.segundos,
            pais: &self.pais,
            vaga_livre: self.vaga_livre,
            privado: self.privado,
        }
    }

    /// "FLAC 24/96", "MP3 320", "MP3 V0 (245)".
    pub fn qualidade(&self) -> String {
        let ext = self.extensao().to_uppercase();
        if self.bits > 0 && self.taxa > 0 {
            let khz = self.taxa as f64 / 1000.0;
            let khz = if (khz - khz.round()).abs() < 0.05 {
                format!("{}", khz.round() as u32)
            } else {
                format!("{khz:.1}")
            };
            return format!("{ext} {}/{khz}", self.bits);
        }
        if self.kbps > 0 {
            return if self.vbr {
                format!("{ext} VBR {}", self.kbps)
            } else {
                format!("{ext} {}", self.kbps)
            };
        }
        ext
    }
}

/// Dados comuns de uma resposta (os mesmos para todos os arquivos dela).
#[derive(Clone, Debug, Default)]
pub struct Resposta {
    pub vaga_livre: bool,
    pub velocidade: u32,
    pub fila: u32,
    pub pais: String,
}

/// Confere o termo no caminho: todas as palavras incluídas e nenhuma excluída (clientes mandam
/// resultado errado às vezes).
pub fn confere_termo(t: &Termo, caminho: &str) -> bool {
    let c = caminho.to_lowercase();
    !t.excluir.iter().any(|w| c.contains(w.as_str())) && t.incluir.iter().all(|w| c.contains(w.as_str()))
}

/// Resultados agrupados por usuário e pasta, na ordem em que chegaram.
pub fn agrupar(rs: &[Resultado]) -> Vec<(String, String, Vec<usize>)> {
    let mut ordem: Vec<(String, String)> = Vec::new();
    let mut grupos: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for (i, r) in rs.iter().enumerate() {
        let k = (r.usuario.clone(), r.pasta().to_owned());
        let v = grupos.entry(k.clone()).or_default();
        if v.is_empty() {
            ordem.push(k);
        }
        v.push(i);
    }
    ordem
        .into_iter()
        .map(|k| {
            let v = grupos.remove(&k).unwrap_or_default();
            (k.0, k.1, v)
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn termo_como_o_nicotine() {
        let t = tratar("  Miles Davis -live *blue \"Kind of Blue\" ");
        assert_eq!(t.transmitido, "Miles Davis -live *blue Kind of Blue");
        assert_eq!(t.incluir, vec!["miles", "davis", "blue", "kind of blue"]);
        assert_eq!(t.excluir, vec!["live"]);
        let t = tratar("AC/DC - Back.In.Black");
        assert_eq!(t.transmitido, "AC DC Back In Black");
        assert_eq!(t.incluir, vec!["ac", "dc", "back", "in", "black"]);
        // só pontuação: vai como está
        let t = tratar("!!!");
        assert_eq!(t.transmitido, "!!!");
        // aspas sem fechar
        let t = tratar("\"abc def");
        assert_eq!(t.transmitido, "abc def");
    }

    #[test]
    fn confere_palavras() {
        let t = tratar("miles -live");
        assert!(confere_termo(&t, "Jazz\\Miles Davis\\01.flac"));
        assert!(!confere_termo(&t, "Jazz\\Miles Davis Live\\01.flac"));
        assert!(!confere_termo(&t, "Jazz\\Coltrane\\01.flac"));
    }

    fn r(usuario: &str, caminho: &str) -> Resultado {
        Resultado {
            usuario: usuario.into(),
            caminho: caminho.into(),
            tamanho: 0,
            kbps: 0,
            segundos: 0,
            vbr: false,
            taxa: 0,
            bits: 0,
            vaga_livre: true,
            velocidade: 0,
            fila: 0,
            privado: false,
            pais: String::new(),
        }
    }

    #[test]
    fn agrupa_por_pasta() {
        let rs = vec![
            r("ana", "M\\A\\1.flac"),
            r("bia", "X\\1.mp3"),
            r("ana", "M\\A\\2.flac"),
            r("ana", "M\\B\\1.flac"),
        ];
        let g = agrupar(&rs);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0], ("ana".into(), "M\\A".into(), vec![0, 2]));
        assert_eq!(g[1].1, "X");
        assert_eq!(rs[0].nome(), "1.flac");
        assert_eq!(rs[0].pasta(), "M\\A");
    }

    #[test]
    fn qualidade_legivel() {
        let mut x = r("a", "a\\b.flac");
        x.bits = 24;
        x.taxa = 96000;
        assert_eq!(x.qualidade(), "FLAC 24/96");
        x.taxa = 44100;
        x.bits = 16;
        assert_eq!(x.qualidade(), "FLAC 16/44.1");
        let mut y = r("a", "a\\b.mp3");
        y.kbps = 320;
        assert_eq!(y.qualidade(), "MP3 320");
        y.vbr = true;
        y.kbps = 245;
        assert_eq!(y.qualidade(), "MP3 VBR 245");
    }
}
