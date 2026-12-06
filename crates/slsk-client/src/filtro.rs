//! Filtros de resultado de busca, com a sintaxe do Nicotine+ para quem vem de lá:
//! - texto (incluir/excluir): expressão regular sem diferenciar maiúsculas, contra o caminho
//!   inteiro; expressão inválida vale como texto literal;
//! - tamanho, bitrate e duração: condições separadas por espaço, `|` ou `&`, todas precisam valer;
//!   operadores `>`, `>=`, `<`, `<=`, `=`, `!=` (`!` sozinho é `!=`; sem operador é `>=`);
//!   tamanho aceita k, m, g (binários; `kb`/`mb` decimais, `kib`/`mib` binários) e, **diferente
//!   do Nicotine+**, um número sem unidade é MiB (ninguém digita bytes); duração aceita segundos,
//!   `m:ss` e `h:mm:ss`; valor desconhecido (0) não passa;
//! - país: códigos separados, `!XX` exclui;
//! - tipo: extensões ou grupos (`audio`, `imagem`/`image`, `video`, `documento`/`document`,
//!   `texto`/`text`, `arquivo`/`archive`, `executavel`/`executable`), `!` exclui;
//! - vaga livre e só públicos.

use regex::{Regex, RegexBuilder};

pub const AUDIO: &[&str] = &[
    "aac", "ac3", "afc", "aifc", "aif", "aiff", "ape", "au", "bwav", "bwf", "dff", "dsd", "dsf", "dts", "flac", "gbs",
    "gym", "it", "m4a", "m4b", "mid", "midi", "mka", "mod", "mp1", "mp2", "mp3", "mp+", "mpc", "nsf", "nsfe", "ofr",
    "ofs", "oga", "ogg", "opus", "psf", "psf1", "psf2", "s3m", "sid", "spc", "spx", "ssf", "tak", "tta", "wav", "vgm",
    "vgz", "wma", "vqf", "wv", "xm",
];
pub const ARQUIVO: &[&str] = &[
    "7z", "br", "bz2", "gz", "iso", "lz", "lzma", "rar", "tar", "tbz", "tbz2", "tgz", "xz", "zip", "zst",
];
pub const EXECUTAVEL: &[&str] = &[
    "apk", "appimage", "bat", "deb", "dmg", "flatpak", "exe", "jar", "msi", "pkg", "rpm", "sh",
];
pub const IMAGEM: &[&str] = &[
    "apng", "avif", "bmp", "gif", "heic", "heif", "ico", "jfif", "jp2", "jpg", "jpe", "jpeg", "jxl", "png", "psd",
    "raw", "svg", "svgz", "tif", "tiff", "webp",
];
pub const DOCUMENTO: &[&str] = &[
    "doc", "docx", "epub", "mobi", "odp", "ods", "odt", "opf", "oxps", "pdf", "ppt", "pptx", "rtf", "xls", "xlsx",
    "xps",
];
pub const TEXTO: &[&str] = &[
    "cue", "csv", "htm", "html", "m3u", "m3u8", "md5", "log", "lrc", "md", "mks", "nfo", "ps", "rst", "sfv", "sha1",
    "sha256", "srt", "txt",
];
pub const VIDEO: &[&str] = &[
    "3gp", "amv", "asf", "avi", "f4v", "flv", "m2ts", "m2v", "m4p", "m4v", "mov", "mp4", "mpe", "mpeg", "mpg", "mkv",
    "mts", "ogv", "ts", "vob", "webm", "wmv",
];

/// Sugestões prontas para cada campo (as do Nicotine+, nas unidades daqui).
pub const SUGESTOES_BITRATE: &[&str] = &["!0", "128 <=192", ">192 <320", "=320", ">320"];
pub const SUGESTOES_TAMANHO: &[&str] = &[">50m", ">20m <=50m", ">10m <=20m", ">5m <=10m", "<=5m"];
pub const SUGESTOES_TIPO: &[&str] = &["audio", "flac", "mp3", "imagem", "video", "!executavel"];
pub const SUGESTOES_DURACAO: &[&str] = &[">15:00", ">8:00 <=15:00", ">5:00 <=8:00", ">2:00 <=5:00", "<=2:00"];

fn grupo(nome: &str) -> Option<&'static [&'static str]> {
    Some(match nome {
        "audio" | "áudio" => AUDIO,
        "imagem" | "image" => IMAGEM,
        "video" | "vídeo" => VIDEO,
        "documento" | "document" => DOCUMENTO,
        "texto" | "text" => TEXTO,
        "arquivo" | "archive" | "compactado" => ARQUIVO,
        "executavel" | "executável" | "executable" => EXECUTAVEL,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Menor,
    MenorIgual,
    Igual,
    Diferente,
    MaiorIgual,
    Maior,
}

impl Op {
    fn separar(c: &str) -> (Op, &str) {
        for (p, op) in [
            (">=", Op::MaiorIgual),
            ("<=", Op::MenorIgual),
            ("==", Op::Igual),
            ("!=", Op::Diferente),
        ] {
            if let Some(r) = c.strip_prefix(p) {
                return (op, r);
            }
        }
        for (p, op) in [
            (">", Op::Maior),
            ("<", Op::Menor),
            ("=", Op::Igual),
            ("!", Op::Diferente),
        ] {
            if let Some(r) = c.strip_prefix(p) {
                return (op, r);
            }
        }
        (Op::MaiorIgual, c)
    }
    fn vale(self, v: u64, d: u64) -> bool {
        match self {
            Op::Menor => v < d,
            Op::MenorIgual => v <= d,
            Op::Igual => v == d,
            Op::Diferente => v != d,
            Op::MaiorIgual => v >= d,
            Op::Maior => v > d,
        }
    }
}

/// Uma condição numérica: operação, valor e folga para "igual" (tamanhos são aproximados).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Condicao {
    op: Op,
    valor: u64,
    folga: u64,
}

/// Tamanho em bytes e o fator da unidade: `k`/`m`/`g` e `kib`/`mib`/`gib` binários, `kb`/`mb`/`gb`
/// decimais, `b` bytes, sem unidade MiB.
pub fn tamanho(t: &str) -> Option<(u64, u64)> {
    let s = t.trim().to_lowercase();
    let unidade = |c: char, base: u64| match c {
        'k' => Some(base),
        'm' => Some(base.pow(2)),
        'g' => Some(base.pow(3)),
        _ => None,
    };
    let (num, fator) = if let Some(r) = s.strip_suffix("ib") {
        let c = r.chars().last()?;
        (&r[..r.len() - c.len_utf8()], unidade(c, 1024)?)
    } else if let Some(r) = s.strip_suffix('b') {
        match r.chars().last().and_then(|c| unidade(c, 1000).map(|f| (c, f))) {
            Some((c, f)) => (&r[..r.len() - c.len_utf8()], f),
            None => (r, 1),
        }
    } else if let Some(f) = s.chars().last().and_then(|c| unidade(c, 1024)) {
        (&s[..s.len() - 1], f)
    } else {
        (s.as_str(), 1024 * 1024)
    };
    let n: f64 = num.trim().replace(',', ".").parse().ok()?;
    if !(0.0..1e18).contains(&n) {
        return None;
    }
    Some(((n * fator as f64) as u64, fator))
}

/// Duração em segundos: `90`, `1:30`, `1:02:03`.
pub fn duracao(t: &str) -> Option<u64> {
    let t = t.trim();
    if let Ok(n) = t.parse::<u64>() {
        return Some(n);
    }
    if !t.contains(':') {
        return None;
    }
    let mut total = 0u64;
    for (i, parte) in t.rsplit(':').enumerate() {
        if i > 2 {
            return None;
        }
        total += parte.parse::<u64>().ok()? * [1, 60, 3600][i];
    }
    Some(total)
}

fn separar_numerico(t: &str) -> Vec<String> {
    // separa por espaço, | e &, mas "> 10" (operador solto) gruda no número seguinte
    let mut out: Vec<String> = Vec::new();
    for p in t.split(|c: char| c.is_whitespace() || c == '|' || c == '&') {
        if p.is_empty() {
            continue;
        }
        if let Some(ult) = out.last_mut()
            && matches!(ult.as_str(), "<" | ">" | "<=" | ">=" | "=" | "==" | "!" | "!=")
        {
            ult.push_str(p);
            continue;
        }
        out.push(p.to_owned());
    }
    out
}

fn condicoes(t: &str, tipo: u8) -> Vec<Condicao> {
    separar_numerico(t)
        .into_iter()
        .filter_map(|c| {
            let (op, resto) = Op::separar(&c);
            match tipo {
                0 => tamanho(resto).map(|(v, f)| Condicao {
                    op,
                    valor: v,
                    // "igual" com folga de 1/8 da unidade (MiB: ~0,1) ou uma unidade acima de 100 MiB
                    folga: if f > 1024 && v < 100 * 1024 * 1024 { f / 8 } else { f },
                }),
                1 => resto.trim().parse().ok().map(|v| Condicao { op, valor: v, folga: 0 }),
                _ => duracao(resto).map(|v| Condicao { op, valor: v, folga: 0 }),
            }
        })
        .collect()
}

fn confere(cs: &[Condicao], valor: u64) -> bool {
    let (mut aceito, mut barrado) = (false, false);
    for c in cs {
        if c.valor.saturating_sub(c.folga) <= valor && valor <= c.valor + c.folga {
            if c.op == Op::Igual {
                return true;
            }
            if c.op == Op::Diferente {
                return false;
            }
        }
        if valor > 0 && c.op.vale(valor, c.valor) && !barrado {
            aceito = true;
            continue;
        }
        barrado = true;
    }
    !barrado && aceito
}

/// Os filtros como o usuário digitou (é o que se guarda no histórico e na wishlist).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Filtros {
    pub incluir: String,
    pub excluir: String,
    pub tamanho: String,
    pub bitrate: String,
    pub duracao: String,
    pub pais: String,
    pub tipo: String,
    pub vaga_livre: bool,
    pub so_publicos: bool,
}

impl Filtros {
    pub fn ativos(&self) -> usize {
        [
            &self.incluir,
            &self.excluir,
            &self.tamanho,
            &self.bitrate,
            &self.duracao,
            &self.pais,
            &self.tipo,
        ]
        .iter()
        .filter(|s| !s.trim().is_empty())
        .count()
            + usize::from(self.vaga_livre)
            + usize::from(self.so_publicos)
    }

    pub fn compilar(&self) -> Filtro {
        let rx = |t: &str| -> Option<Regex> {
            let t = t.trim();
            if t.is_empty() {
                return None;
            }
            RegexBuilder::new(t)
                .case_insensitive(true)
                .size_limit(1 << 20)
                .build()
                .or_else(|_| RegexBuilder::new(&regex::escape(t)).case_insensitive(true).build())
                .ok()
        };
        let lista = |t: &str| -> Vec<String> {
            t.split(|c: char| c.is_whitespace() || matches!(c, '|' | '&' | ',' | ';'))
                .filter(|p| !p.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let mut tipos_sim = Vec::new();
        let mut tipos_nao = Vec::new();
        for p in lista(&self.tipo.to_lowercase()) {
            let (nao, nome) = match p.strip_prefix('!') {
                Some(r) => (true, r.to_owned()),
                None => (false, p),
            };
            let nome = nome.trim_start_matches('.').to_owned();
            let alvo = if nao { &mut tipos_nao } else { &mut tipos_sim };
            match grupo(&nome) {
                Some(g) => alvo.extend(g.iter().map(|s| (*s).to_owned())),
                None if !nome.is_empty() => alvo.push(nome),
                None => {}
            }
        }
        let mut paises_sim = Vec::new();
        let mut paises_nao = Vec::new();
        for p in lista(&self.pais.to_uppercase()) {
            match p.strip_prefix('!') {
                Some(r) => paises_nao.push(r.to_owned()),
                None => paises_sim.push(p),
            }
        }
        Filtro {
            incluir: rx(&self.incluir),
            excluir: rx(&self.excluir),
            tamanho: condicoes(&self.tamanho, 0),
            bitrate: condicoes(&self.bitrate, 1),
            duracao: condicoes(&self.duracao, 2),
            paises_sim,
            paises_nao,
            tipos_sim,
            tipos_nao,
            vaga_livre: self.vaga_livre,
            so_publicos: self.so_publicos,
        }
    }
}

/// Filtros prontos para aplicar a muitos resultados.
#[derive(Clone, Debug, Default)]
pub struct Filtro {
    incluir: Option<Regex>,
    excluir: Option<Regex>,
    tamanho: Vec<Condicao>,
    bitrate: Vec<Condicao>,
    duracao: Vec<Condicao>,
    paises_sim: Vec<String>,
    paises_nao: Vec<String>,
    tipos_sim: Vec<String>,
    tipos_nao: Vec<String>,
    vaga_livre: bool,
    so_publicos: bool,
}

/// O que um filtro olha num resultado.
pub struct Alvo<'a> {
    pub caminho: &'a str,
    pub usuario: &'a str,
    pub tamanho: u64,
    pub kbps: u32,
    pub segundos: u32,
    pub pais: &'a str,
    pub vaga_livre: bool,
    pub privado: bool,
}

impl Filtro {
    pub fn aceita(&self, a: &Alvo) -> bool {
        if let Some(r) = &self.incluir
            && !r.is_match(a.caminho)
            && !r.is_match(a.usuario)
        {
            return false;
        }
        if let Some(r) = &self.excluir
            && (r.is_match(a.caminho) || r.is_match(a.usuario))
        {
            return false;
        }
        if self.vaga_livre && !a.vaga_livre {
            return false;
        }
        if self.so_publicos && a.privado {
            return false;
        }
        if !self.tamanho.is_empty() && !confere(&self.tamanho, a.tamanho) {
            return false;
        }
        if !self.bitrate.is_empty() && !confere(&self.bitrate, u64::from(a.kbps)) {
            return false;
        }
        if !self.duracao.is_empty() && !confere(&self.duracao, u64::from(a.segundos)) {
            return false;
        }
        if !self.paises_sim.is_empty() || !self.paises_nao.is_empty() {
            if self.paises_nao.iter().any(|p| p == a.pais) {
                return false;
            }
            if !self.paises_sim.is_empty() && !self.paises_sim.iter().any(|p| p == a.pais) {
                return false;
            }
        }
        if !self.tipos_sim.is_empty() || !self.tipos_nao.is_empty() {
            let nome = a.caminho.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
            let ext = nome.rsplit_once('.').map_or("", |(_, e)| e);
            if self.tipos_nao.iter().any(|t| t == ext) {
                return false;
            }
            if !self.tipos_sim.is_empty() && !self.tipos_sim.iter().any(|t| t == ext) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn alvo(caminho: &str, tamanho: u64, kbps: u32, segundos: u32) -> Alvo<'_> {
        Alvo {
            caminho,
            usuario: "ana",
            tamanho,
            kbps,
            segundos,
            pais: "BR",
            vaga_livre: true,
            privado: false,
        }
    }

    fn f(campo: &str, v: &str) -> Filtro {
        let mut x = Filtros::default();
        match campo {
            "tamanho" => x.tamanho = v.into(),
            "bitrate" => x.bitrate = v.into(),
            "duracao" => x.duracao = v.into(),
            "tipo" => x.tipo = v.into(),
            "pais" => x.pais = v.into(),
            "incluir" => x.incluir = v.into(),
            "excluir" => x.excluir = v.into(),
            _ => unreachable!(),
        }
        x.compilar()
    }

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn unidades() {
        assert_eq!(tamanho("10m"), Some((10 * MIB, MIB)));
        assert_eq!(tamanho("10MiB"), Some((10 * MIB, MIB)));
        assert_eq!(tamanho("10MB"), Some((10_000_000, 1_000_000)));
        assert_eq!(tamanho("1,5g"), Some((1536 * MIB, 1024 * MIB)));
        assert_eq!(tamanho("50"), Some((50 * MIB, MIB)));
        assert_eq!(tamanho("500b"), Some((500, 1)));
        assert_eq!(tamanho("x"), None);
        assert_eq!(duracao("1:30"), Some(90));
        assert_eq!(duracao("1:02:03"), Some(3723));
        assert_eq!(duracao("1:2:3:4"), None);
    }

    #[test]
    fn bitrate_como_o_nicotine() {
        let a = |k| alvo("a.mp3", MIB, k, 100);
        assert!(f("bitrate", "320").aceita(&a(320)));
        assert!(!f("bitrate", "320").aceita(&a(256)));
        assert!(f("bitrate", ">192 <320").aceita(&a(256)));
        assert!(!f("bitrate", ">192 <320").aceita(&a(320)));
        assert!(f("bitrate", "=320").aceita(&a(320)));
        assert!(!f("bitrate", "=320").aceita(&a(321)));
        assert!(f("bitrate", "!0").aceita(&a(128)));
        assert!(!f("bitrate", "!0").aceita(&a(0)));
        assert!(f("bitrate", "> 192").aceita(&a(256)));
        // inválido é ignorado: sem condições, nada barra
        assert!(f("bitrate", "abc").aceita(&a(1)));
    }

    #[test]
    fn tamanho_e_duracao() {
        assert!(f("tamanho", ">20m <=50m").aceita(&alvo("x", 30 * MIB, 0, 0)));
        assert!(!f("tamanho", ">20m <=50m").aceita(&alvo("x", 60 * MIB, 0, 0)));
        // "igual" aproximado
        assert!(f("tamanho", "=10m").aceita(&alvo("x", 10 * MIB + 50_000, 0, 0)));
        assert!(f("duracao", ">5:00 <=8:00").aceita(&alvo("x", 1, 0, 400)));
        assert!(!f("duracao", ">5:00 <=8:00").aceita(&alvo("x", 1, 0, 200)));
    }

    #[test]
    fn tipo_pais_e_texto() {
        let a = alvo("Musica\\Artista\\01 Faixa.FLAC", MIB, 900, 200);
        assert!(f("tipo", "audio").aceita(&a));
        assert!(f("tipo", "flac mp3").aceita(&a));
        assert!(!f("tipo", "mp3").aceita(&a));
        assert!(!f("tipo", "!flac").aceita(&a));
        assert!(f("tipo", "!executavel").aceita(&a));
        assert!(f("pais", "BR").aceita(&a));
        assert!(!f("pais", "!br").aceita(&a));
        assert!(!f("pais", "US DE").aceita(&a));
        assert!(f("incluir", "artista").aceita(&a));
        assert!(f("incluir", "faixa\\.flac$").aceita(&a));
        assert!(!f("excluir", "artista").aceita(&a));
        // expressão inválida vale como texto
        assert!(!f("incluir", "(abc").aceita(&a));
        assert!(f("incluir", "(abc").aceita(&alvo("x (abc).mp3", 1, 0, 0)));
    }

    #[test]
    fn conta_ativos() {
        let x = Filtros {
            bitrate: "320".into(),
            vaga_livre: true,
            ..Filtros::default()
        };
        assert_eq!(x.ativos(), 2);
    }
}
