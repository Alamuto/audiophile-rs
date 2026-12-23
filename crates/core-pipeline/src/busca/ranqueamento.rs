//! Agrupa as respostas de uma busca no Soulseek em candidatos (uma pasta de um usuário = um álbum) e dá
//! uma nota a cada um. Porte fiel do `hub/ranking.py`: puro e determinístico, sem rede, disco ou relógio.
//!
//! Pesos: correspondência 0,30 · completude 0,25 · qualidade 0,20 · disponibilidade 0,20 · higiene 0,05.
//! Pastas idênticas (mesmos nomes e tamanhos) em usuários diferentes viram um candidato só, com as outras
//! como alternativas (fonte reserva se a primeira falhar).
//!
//! Confiança "alta" (a única que permite baixar sozinho): nota ≥ 0,85, álbum completo, sem perdas, e
//! alternativa ou usuário confiável.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use core_model::texto::{dobrar, tokens};

pub const PESO_CORRESPONDENCIA: f64 = 0.30;
pub const PESO_COMPLETUDE: f64 = 0.25;
pub const PESO_QUALIDADE: f64 = 0.20;
pub const PESO_DISPONIBILIDADE: f64 = 0.20;
pub const PESO_HIGIENE: f64 = 0.05;

pub const SEM_PERDAS: &[&str] = &["flac", "ape", "wv", "wav", "aiff", "aif", "alac", "dsf", "dff"];
pub const COM_PERDAS: &[&str] = &["mp3", "m4a", "aac", "ogg", "opus", "wma", "mpc"];
const INDESEJADAS: &[&str] = &[
    "live",
    "karaoke",
    "instrumental",
    "remix",
    "remixes",
    "cover",
    "covers",
    "tribute",
    "bootleg",
    "acapella",
    "8bit",
    "8-bit",
    "lullaby",
];
const PASTAS_GENERICAS: &[&str] = &[
    "music",
    "musica",
    "música",
    "musicas",
    "músicas",
    "mp3",
    "flac",
    "audio",
    "albums",
    "albuns",
    "downloads",
    "complete",
    "shared",
    "share",
    "soulseek",
    "my music",
    "lossless",
    "cd",
    "rips",
];

/// bytes/s: daí para cima, velocidade não pesa mais.
pub const BOA_VELOCIDADE: f64 = 2_000_000.0;
/// FLAC "de verdade" quase nunca fica abaixo disso.
pub const FLAC_KBPS_MINIMO: u32 = 400;
/// Quantos candidatos uma busca devolve.
pub const LIMITE: usize = 30;

static DISCO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(cd|disc|disco|disk)\s*\d+$").unwrap());
static ANO_NA_PASTA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\(\[\{]?\b(19[5-9]\d|20[0-4]\d)\b[\)\]\}]?").unwrap());
static ETIQUETA_TECNICA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[\(\[\{][^\)\]\}]*(flac|mp3|kbps|bit|khz|web|cd|vinyl|lossless)[^\)\]\}]*[\)\]\}]").unwrap()
});
static ESPACOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static NUMERADO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\d{1,3}").unwrap());

pub fn e_audio(ext: &str) -> bool {
    SEM_PERDAS.contains(&ext) || COM_PERDAS.contains(&ext)
}

pub fn sem_perdas(ext: &str) -> bool {
    SEM_PERDAS.contains(&ext)
}

/// Partes do caminho, separadas por `\` ou `/`.
pub fn partes(caminho: &str) -> Vec<&str> {
    caminho.split(['\\', '/']).filter(|p| !p.is_empty()).collect()
}

/// O ano (1950 a 2049) que aparece sozinho no texto, sem dígitos colados (`(?<!\d)…(?!\d)`).
fn ano_em(texto: &str) -> Option<i32> {
    let c: Vec<char> = texto.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // uma sequência de dígitos: o ano tem de estar nela com nenhum dígito colado. Como o Python, a
        // primeira posição em que 4 dígitos formam um ano e não há dígito antes nem depois.
        let mut j = i;
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        if j - i == 4 {
            let s: String = c[i..j].iter().collect();
            let n: i32 = s.parse().unwrap_or(0);
            if (1950..=2049).contains(&n) {
                return Some(n);
            }
        }
        i = j;
    }
    None
}

/// Um arquivo de uma resposta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ArquivoFonte {
    /// Caminho virtual no Soulseek (para pedir o download).
    pub caminho: String,
    pub tamanho: u64,
    pub ext: String,
    #[serde(default)]
    pub segundos: Option<u32>,
    #[serde(default)]
    pub kbps: Option<u32>,
    #[serde(default)]
    pub bits: Option<u32>,
    #[serde(default)]
    pub taxa: Option<u32>,
}

impl ArquivoFonte {
    pub fn nome(&self) -> &str {
        partes(&self.caminho).last().copied().unwrap_or("")
    }
}

/// Uma resposta de um usuário a uma busca.
#[derive(Debug, Clone, Default)]
pub struct Resposta {
    pub usuario: String,
    pub vaga_livre: bool,
    pub velocidade: u64,
    pub fila: u64,
    pub arquivos: Vec<ArquivoFonte>,
}

/// Uma pasta de um usuário.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Fonte {
    pub usuario: String,
    pub pasta: String,
    pub vaga_livre: bool,
    pub velocidade: u64,
    pub fila: u64,
    pub arquivos: Vec<ArquivoFonte>,
    #[serde(default)]
    pub confiabilidade: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Confianca {
    Alta,
    Media,
    #[default]
    Baixa,
}

impl Confianca {
    pub fn rotulo(self) -> &'static str {
        match self {
            Confianca::Alta => "alta",
            Confianca::Media => "média",
            Confianca::Baixa => "baixa",
        }
    }
}

/// A nota de cada componente (para explicar e testar).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Partes {
    pub correspondencia: f64,
    pub completude: f64,
    pub qualidade: f64,
    pub disponibilidade: f64,
    pub higiene: f64,
}

impl Partes {
    fn nota(&self) -> f64 {
        PESO_CORRESPONDENCIA * self.correspondencia
            + PESO_COMPLETUDE * self.completude
            + PESO_QUALIDADE * self.qualidade
            + PESO_DISPONIBILIDADE * self.disponibilidade
            + PESO_HIGIENE * self.higiene
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Candidato {
    pub id: String,
    pub nota: f64,
    pub confianca: Confianca,
    pub artista: String,
    pub album: String,
    pub ano: Option<i32>,
    /// "FLAC", "MP3"…
    pub formato: String,
    pub bits: Option<u32>,
    pub taxa: Option<u32>,
    pub faixas: usize,
    pub faixas_esperadas: usize,
    pub tamanho_mb: f64,
    pub fonte: Fonte,
    /// Outras cópias da mesma pasta (mesmos nomes e tamanhos), da mais disponível para a menos.
    pub alternativas: Vec<Fonte>,
    pub marcas: Vec<String>,
    pub avisos: Vec<String>,
    pub partes: Partes,
    /// O álbum já está na coleção (preenchido por quem tem a biblioteca).
    #[serde(default)]
    pub na_colecao: bool,
}

impl Candidato {
    pub fn sem_perdas(&self) -> bool {
        sem_perdas(&self.formato.to_lowercase())
    }

    pub fn titulo(&self) -> String {
        match (self.artista.is_empty(), self.album.is_empty()) {
            (false, false) => format!("{} - {}", self.artista, self.album),
            (true, false) => self.album.clone(),
            (false, true) => self.artista.clone(),
            (true, true) => "pedido".into(),
        }
    }
}

/// O que se busca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    #[default]
    Album,
    Faixa,
    /// Discografia: ranqueado como álbum, depois um candidato por álbum.
    Artista,
}

impl Tipo {
    pub fn chave(self) -> &'static str {
        match self {
            Tipo::Album => "album",
            Tipo::Faixa => "faixa",
            Tipo::Artista => "artista",
        }
    }
}

// Agrupamento -------------------------------------------------------------------------------------

/// Respostas → uma fonte por (usuário, pasta) com ao menos um arquivo de áudio.
pub fn agrupar(respostas: &[Resposta]) -> Vec<Fonte> {
    let mut ordem: Vec<(String, String)> = Vec::new();
    let mut por: HashMap<(String, String), Fonte> = HashMap::new();
    for r in respostas {
        if r.usuario.is_empty() {
            continue;
        }
        for f in &r.arquivos {
            let p = partes(&f.caminho);
            if p.len() < 2 {
                continue;
            }
            let pasta = p[..p.len() - 1].join("\\");
            let ext = if f.ext.is_empty() {
                p[p.len() - 1].rsplit('.').next().unwrap_or("").to_lowercase()
            } else {
                f.ext.to_lowercase()
            };
            let chave = (r.usuario.clone(), pasta.clone());
            let fonte = por.entry(chave.clone()).or_insert_with(|| {
                ordem.push(chave);
                Fonte {
                    usuario: r.usuario.clone(),
                    pasta,
                    vaga_livre: r.vaga_livre,
                    velocidade: r.velocidade,
                    fila: r.fila,
                    arquivos: Vec::new(),
                    confiabilidade: None,
                }
            });
            fonte.arquivos.push(ArquivoFonte { ext, ..f.clone() });
        }
    }
    let fontes: Vec<Fonte> = ordem.into_iter().filter_map(|k| por.remove(&k)).collect();
    juntar_discos(fontes)
        .into_iter()
        .filter(|s| s.arquivos.iter().any(|f| e_audio(&f.ext)))
        .collect()
}

/// "Álbum\CD1" e "Álbum\CD2" do mesmo usuário viram um álbum só (pasta = "Álbum").
fn juntar_discos(fontes: Vec<Fonte>) -> Vec<Fonte> {
    let mut grupos: Vec<((String, String), Vec<Fonte>)> = Vec::new();
    let mut resto: Vec<Fonte> = Vec::new();
    for s in fontes {
        let p = partes(&s.pasta);
        if p.len() >= 2 && DISCO.is_match(p[p.len() - 1].trim()) {
            let chave = (s.usuario.clone(), p[..p.len() - 1].join("\\"));
            match grupos.iter_mut().find(|(k, _)| *k == chave) {
                Some((_, v)) => v.push(s),
                None => grupos.push((chave, vec![s])),
            }
        } else {
            resto.push(s);
        }
    }
    for ((usuario, pai), mut discos) in grupos {
        let i = match resto.iter().position(|s| s.usuario == usuario && s.pasta == pai) {
            Some(i) => i,
            None => {
                resto.push(Fonte {
                    usuario,
                    pasta: pai,
                    vaga_livre: discos[0].vaga_livre,
                    velocidade: discos[0].velocidade,
                    fila: discos[0].fila,
                    arquivos: Vec::new(),
                    confiabilidade: None,
                });
                resto.len() - 1
            }
        };
        discos.sort_by(|a, b| a.pasta.cmp(&b.pasta));
        for d in discos {
            resto[i].arquivos.extend(d.arquivos);
        }
    }
    resto
}

/// A assinatura de uma pasta e as fontes que a têm.
type Grupo = (Vec<(String, u64)>, Vec<Fonte>);

fn assinatura(s: &Fonte) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = s
        .arquivos
        .iter()
        .filter(|f| e_audio(&f.ext))
        .map(|f| (f.nome().to_lowercase(), f.tamanho))
        .collect();
    v.sort();
    v
}

// Metadados da pasta ------------------------------------------------------------------------------

fn limpar(t: &str) -> String {
    ESPACOS
        .replace_all(t, " ")
        .trim_matches(|c| matches!(c, ' ' | '-' | '_' | '.'))
        .to_owned()
}

/// (artista, álbum, ano) adivinhados do caminho: `...\Artista\(1993) Álbum` ou `Artista - Álbum (1993)`.
pub fn descrever_pasta(pasta: &str) -> (String, String, Option<i32>) {
    let mut p: Vec<&str> = partes(pasta).into_iter().filter(|x| !x.starts_with("@@")).collect();
    if p.last().is_some_and(|u| DISCO.is_match(u.trim())) {
        p.pop();
    }
    let ultima = p.last().copied().unwrap_or(pasta);
    let mut ano = ano_em(ultima);
    let album = ANO_NA_PASTA.replace_all(ultima, " ");
    let mut album = ETIQUETA_TECNICA.replace_all(&album, " ").into_owned();
    let mut artista = String::new();
    if let Some((a, b)) = album.split_once(" - ") {
        let (a, b) = (a.to_owned(), b.to_owned());
        artista = a;
        album = b;
    } else if p.len() >= 2 && !PASTAS_GENERICAS.contains(&dobrar(p[p.len() - 2]).as_str()) {
        artista = p[p.len() - 2].to_owned();
        if ano.is_none() {
            ano = ano_em(&artista);
        }
    }
    let album_limpo = limpar(&album);
    let album_final = if album_limpo.is_empty() {
        limpar(ultima)
    } else {
        album_limpo
    };
    (limpar(&artista), album_final, ano)
}

// Componentes da nota -----------------------------------------------------------------------------

fn nota_correspondencia(consulta: &str, pasta: &str, nomes: &[&str], tipo: Tipo) -> (f64, Vec<String>) {
    let q: Vec<String> = tokens(consulta)
        .into_iter()
        .filter(|t| t.chars().count() > 1 || t.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if q.is_empty() {
        return (0.0, Vec::new());
    }
    let p = partes(pasta);
    let ultimas = p[p.len().saturating_sub(3)..].join(" ");
    let mut palheiro: HashSet<String> = tokens(&ultimas).into_iter().collect();
    if tipo == Tipo::Faixa {
        palheiro.extend(tokens(&nomes.join(" ")));
    }
    let mut queridas: HashSet<String> = tokens(consulta).into_iter().collect();
    // "Ao Vivo" e "Live" são a mesma coisa para quem pediu uma versão ao vivo
    let vivo = |x: &HashSet<String>| x.contains("live") || (x.contains("ao") && x.contains("vivo"));
    if vivo(&queridas) {
        queridas.insert("live".into());
        if vivo(&palheiro) {
            palheiro.extend(["live", "ao", "vivo"].map(str::to_owned));
        }
    }
    let achadas = q.iter().filter(|t| palheiro.contains(*t)).count();
    let mut nota = achadas as f64 / q.len() as f64;
    let mut avisos = Vec::new();
    let ruins: Vec<&str> = INDESEJADAS
        .iter()
        .copied()
        .filter(|w| palheiro.contains(*w) && !queridas.contains(*w))
        .collect();
    if !ruins.is_empty() {
        nota *= 0.5;
        avisos.push(format!("parece versão diferente ({})", ruins.join(", ")));
    }
    (nota, avisos)
}

struct Qualidade {
    nota: f64,
    formato: String,
    bits: Option<u32>,
    taxa: Option<u32>,
    avisos: Vec<String>,
}

fn nota_qualidade(audio: &[&ArquivoFonte], com_perdas: bool) -> Qualidade {
    let exts: Vec<&str> = audio.iter().map(|f| f.ext.as_str()).collect();
    // o mais frequente; empate: o primeiro em ordem alfabética (max sobre sorted(set) no Python)
    let mut unicas: Vec<&str> = exts.clone();
    unicas.sort_unstable();
    unicas.dedup();
    let conta = |e: &str| exts.iter().filter(|x| **x == e).count();
    let mut principal = unicas[0];
    for e in &unicas[1..] {
        if conta(e) > conta(principal) {
            principal = e;
        }
    }
    let bits = audio.iter().filter_map(|f| f.bits.filter(|b| *b > 0)).max();
    let taxa = audio.iter().filter_map(|f| f.taxa.filter(|t| *t > 0)).max();
    let mut avisos = Vec::new();
    let mut nota;
    if principal == "flac" {
        nota = if bits.is_some() { 1.0 } else { 0.9 };
        let kbps: Vec<u32> = audio.iter().filter_map(|f| f.kbps.filter(|k| *k > 0)).collect();
        if kbps.iter().min().is_some_and(|m| *m < FLAC_KBPS_MINIMO) {
            nota = 0.3;
            avisos.push("FLAC com bitrate baixo demais (possível conversão de MP3)".into());
        }
    } else if sem_perdas(principal) {
        nota = 0.8;
    } else {
        let kbps = audio.iter().filter_map(|f| f.kbps).max().unwrap_or(0);
        nota = if !com_perdas {
            0.0
        } else if kbps >= 320 {
            0.4
        } else {
            0.25
        };
        let k = if kbps > 0 { format!(" {kbps}k") } else { String::new() };
        avisos.push(format!("formato com perdas ({}{k})", principal.to_uppercase()));
    }
    if unicas.len() > 1 {
        nota *= 0.8;
        avisos.push("formatos misturados na pasta".into());
    }
    Qualidade {
        nota,
        formato: principal.to_uppercase(),
        bits,
        taxa,
        avisos,
    }
}

pub fn nota_disponibilidade(s: &Fonte) -> f64 {
    let base = if s.vaga_livre { 0.5 } else { 0.0 }
        + 0.25 / (1.0 + s.fila as f64 / 5.0)
        + 0.25 * (s.velocidade as f64 / BOA_VELOCIDADE).min(1.0);
    let conf = s.confiabilidade.unwrap_or(0.5);
    base * (0.7 + 0.3 * conf)
}

fn nota_higiene(s: &Fonte, audio: &[&ArquivoFonte]) -> (f64, Vec<String>) {
    let mut marcas = Vec::new();
    let exts: HashSet<&str> = s.arquivos.iter().map(|f| f.ext.as_str()).collect();
    let mut nota = 0.0;
    if exts.contains("log") || exts.contains("cue") {
        nota += 0.5;
        marcas.push(if exts.contains("log") { "tem_log" } else { "tem_cue" }.to_owned());
    }
    let numeradas = audio.iter().filter(|f| NUMERADO.is_match(f.nome())).count();
    if !audio.is_empty() && numeradas == audio.len() {
        nota += 0.5;
    }
    if ["jpg", "jpeg", "png"].iter().any(|e| exts.contains(e)) {
        marcas.push("tem_capa".into());
    }
    (nota, marcas)
}

// Ranqueamento ------------------------------------------------------------------------------------

/// Opções do ranqueamento.
#[derive(Debug, Clone, Default)]
pub struct Opcoes {
    pub tipo: Tipo,
    /// Faixas que o álbum deve ter (sem: o tamanho mais comum entre as pastas que melhor batem).
    pub faixas_esperadas: Option<usize>,
    pub com_perdas: bool,
    /// usuário → 0..1 (histórico de entregas)
    pub confiabilidade: HashMap<String, f64>,
    /// 0 = [`LIMITE`]
    pub limite: usize,
}

/// Candidatos, o melhor primeiro.
pub fn ranquear(consulta: &str, respostas: &[Resposta], op: &Opcoes) -> Vec<Candidato> {
    let mut fontes = agrupar(respostas);
    for s in &mut fontes {
        if let Some(c) = op.confiabilidade.get(&s.usuario) {
            s.confiabilidade = Some(*c);
        }
    }
    // pastas idênticas em usuários diferentes → um candidato com alternativas
    let mut grupos: Vec<Grupo> = Vec::new();
    for s in fontes {
        let a = assinatura(&s);
        match grupos.iter_mut().find(|(k, _)| *k == a) {
            Some((_, v)) => v.push(s),
            None => grupos.push((a, vec![s])),
        }
    }
    struct Rascunho {
        melhor: Fonte,
        alternativas: Vec<Fonte>,
        corresp: f64,
        avisos: Vec<String>,
    }
    let mut rascunhos = Vec::new();
    for (_, mut membros) in grupos {
        membros.sort_by(|a, b| {
            nota_disponibilidade(b)
                .total_cmp(&nota_disponibilidade(a))
                .then_with(|| a.usuario.cmp(&b.usuario))
                .then_with(|| a.pasta.cmp(&b.pasta))
        });
        let melhor = membros.remove(0);
        let nomes: Vec<&str> = melhor
            .arquivos
            .iter()
            .filter(|f| e_audio(&f.ext))
            .map(ArquivoFonte::nome)
            .collect();
        let (corresp, avisos) = nota_correspondencia(consulta, &melhor.pasta, &nomes, op.tipo);
        rascunhos.push(Rascunho {
            melhor,
            alternativas: membros,
            corresp,
            avisos,
        });
    }
    let faixas_de = |s: &Fonte| s.arquivos.iter().filter(|f| e_audio(&f.ext)).count();
    let esperadas = match op.faixas_esperadas {
        Some(n) => n,
        None => {
            // o tamanho mais comum entre as pastas que melhor batem com o pedido (o maior enganaria: uma
            // discografia inteira numa pasta só faria todo álbum de verdade parecer incompleto)
            let topo = rascunhos.iter().map(|r| r.corresp).fold(0.0, f64::max);
            let mut faixa: Vec<usize> = Vec::new();
            for r in rascunhos.iter().filter(|r| r.corresp >= topo - 0.05) {
                for _ in 0..=r.alternativas.len() {
                    faixa.push(faixas_de(&r.melhor));
                }
            }
            let conta = |n: usize| faixa.iter().filter(|x| **x == n).count();
            faixa.iter().copied().max_by_key(|n| (conta(*n), *n)).unwrap_or(0)
        }
    };
    let mut saida = Vec::new();
    for r in rascunhos {
        let audio: Vec<&ArquivoFonte> = r.melhor.arquivos.iter().filter(|f| e_audio(&f.ext)).collect();
        let completude = if op.tipo == Tipo::Faixa || esperadas == 0 {
            1.0
        } else {
            (audio.len() as f64 / esperadas as f64).min(1.0)
        };
        let q = nota_qualidade(&audio, op.com_perdas);
        if q.nota == 0.0 {
            continue; // com perdas e o usuário não permite
        }
        let (higiene, mut marcas) = nota_higiene(&r.melhor, &audio);
        let partes = Partes {
            correspondencia: r.corresp,
            completude,
            qualidade: q.nota,
            disponibilidade: nota_disponibilidade(&r.melhor),
            higiene,
        };
        let nota = partes.nota();
        if completude >= 1.0 && op.tipo != Tipo::Faixa {
            marcas.insert(0, "completo".into());
        }
        let mut avisos = r.avisos;
        avisos.extend(q.avisos);
        if completude < 1.0 && op.tipo != Tipo::Faixa {
            avisos.push(format!("incompleto ({}/{esperadas} faixas)", audio.len()));
        }
        let confiavel = r.melhor.confiabilidade.unwrap_or(0.0) >= 0.8;
        let sp = sem_perdas(&q.formato.to_lowercase()) && q.nota >= 0.8;
        let confianca = if nota >= 0.85
            && completude >= 1.0
            && sp
            && (!r.alternativas.is_empty() || confiavel)
            && r.corresp >= 0.75
        {
            Confianca::Alta
        } else if nota >= 0.65 && r.corresp >= 0.5 {
            Confianca::Media
        } else {
            Confianca::Baixa
        };
        let (artista, album, ano) = descrever_pasta(&r.melhor.pasta);
        let id = format!(
            "c_{}",
            &sha1_smol::Sha1::from(format!("{}\0{}", r.melhor.usuario, r.melhor.pasta))
                .digest()
                .to_string()[..12]
        );
        let tamanho_mb = r.melhor.arquivos.iter().map(|f| f.tamanho).sum::<u64>() as f64 / 1_000_000.0;
        saida.push(Candidato {
            id,
            nota,
            confianca,
            artista,
            album,
            ano,
            formato: q.formato,
            bits: q.bits,
            taxa: q.taxa,
            faixas: audio.len(),
            faixas_esperadas: esperadas,
            tamanho_mb,
            fonte: r.melhor,
            alternativas: r.alternativas,
            marcas,
            avisos,
            partes,
            na_colecao: false,
        });
    }
    saida.sort_by(|a, b| {
        b.nota
            .total_cmp(&a.nota)
            .then_with(|| a.fonte.usuario.cmp(&b.fonte.usuario))
            .then_with(|| a.fonte.pasta.cmp(&b.fonte.pasta))
    });
    saida.truncate(if op.limite == 0 { LIMITE } else { op.limite });
    saida
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    pub const ALBUM: &str = r"@@share\Musica\Tower Of Power\(1993) T.O.P";
    const TITULOS: [&str; 5] = [
        "Soul With A Capital S",
        "Dirty Water",
        "Real Love",
        "Can't Stop",
        "Clean Slate",
    ];

    pub struct Album<'a> {
        pub pasta: &'a str,
        pub n: usize,
        pub ext: &'a str,
        pub bits: Option<u32>,
        pub extras: &'a [&'a str],
        pub tamanho: u64,
        pub kbps: Option<u32>,
    }

    impl Default for Album<'_> {
        fn default() -> Self {
            Album {
                pasta: ALBUM,
                n: 5,
                ext: "flac",
                bits: Some(16),
                extras: &["cover.jpg", "rip.log"],
                tamanho: 30_000_000,
                kbps: None,
            }
        }
    }

    pub fn arquivos(a: Album<'_>) -> Vec<ArquivoFonte> {
        let mut v = Vec::new();
        for i in 0..a.n {
            v.push(ArquivoFonte {
                caminho: format!("{}\\{:02} - {}.{}", a.pasta, i + 1, TITULOS[i % TITULOS.len()], a.ext),
                tamanho: a.tamanho + i as u64,
                ext: a.ext.into(),
                segundos: Some(240),
                kbps: a.kbps,
                bits: a.bits,
                taxa: Some(44100),
            });
        }
        for nome in a.extras {
            v.push(ArquivoFonte {
                caminho: format!("{}\\{nome}", a.pasta),
                tamanho: 1000,
                ext: nome.rsplit('.').next().unwrap().into(),
                ..Default::default()
            });
        }
        v
    }

    pub fn resp(usuario: &str, arquivos: Vec<ArquivoFonte>) -> Resposta {
        Resposta {
            usuario: usuario.into(),
            vaga_livre: true,
            velocidade: 3_000_000,
            fila: 0,
            arquivos,
        }
    }

    fn rank(q: &str, r: &[Resposta]) -> Vec<Candidato> {
        ranquear(q, r, &Opcoes::default())
    }

    fn pasta(p: &str) -> Album<'_> {
        Album {
            pasta: p,
            ..Default::default()
        }
    }

    // DescribeTests
    #[test]
    fn artista_pasta_pai_e_ano() {
        assert_eq!(
            descrever_pasta(ALBUM),
            ("Tower Of Power".into(), "T.O.P".into(), Some(1993))
        );
    }

    #[test]
    fn artista_traco_album() {
        assert_eq!(
            descrever_pasta(r"@@x\Downloads\Tower of Power - Back to Oakland (1974) [FLAC]"),
            ("Tower of Power".into(), "Back to Oakland".into(), Some(1974))
        );
    }

    #[test]
    fn pasta_generica_nao_vira_artista() {
        assert_eq!(descrever_pasta(r"@@x\Music\Some Album").0, "");
    }

    #[test]
    fn acentos() {
        assert_eq!(tokens("Ação & Reação"), ["acao", "and", "reacao"]);
    }

    // RankTests
    #[test]
    fn album_completo_flac_com_alternativa_e_confianca_alta() {
        let c = rank(
            "tower of power t.o.p",
            &[
                resp("a", arquivos(Album::default())),
                resp("b", arquivos(Album::default())),
            ],
        );
        assert_eq!(c.len(), 1, "mesma pasta em 2 usuários = 1 candidato");
        let c = &c[0];
        assert_eq!(c.alternativas.len(), 1);
        assert_eq!(c.confianca, Confianca::Alta);
        assert_eq!(
            (c.faixas, c.faixas_esperadas, c.formato.as_str(), c.bits),
            (5, 5, "FLAC", Some(16))
        );
        assert!(c.marcas.contains(&"completo".into()));
        assert!(c.marcas.contains(&"tem_log".into()));
    }

    #[test]
    fn sem_alternativa_nem_confiavel_nao_e_alta() {
        let r = [resp("a", arquivos(Album::default()))];
        assert_ne!(rank("tower of power t.o.p", &r)[0].confianca, Confianca::Alta);
        let op = Opcoes {
            confiabilidade: HashMap::from([("a".to_owned(), 0.95)]),
            ..Default::default()
        };
        assert_eq!(ranquear("tower of power t.o.p", &r, &op)[0].confianca, Confianca::Alta);
    }

    #[test]
    fn incompleto_perde_para_completo() {
        let c = rank(
            "tower of power t.o.p",
            &[
                resp(
                    "parcial",
                    arquivos(Album {
                        n: 3,
                        ..pasta(r"@@p\Tower Of Power\(1993) T.O.P")
                    }),
                ),
                resp("inteiro", arquivos(pasta(r"@@i\Tower Of Power\(1993) T.O.P"))),
            ],
        );
        assert_eq!(c[0].fonte.usuario, "inteiro");
        assert!(c[1].avisos.contains(&"incompleto (3/5 faixas)".into()));
    }

    #[test]
    fn com_perdas_some_a_menos_que_permitido() {
        let mp3 = arquivos(Album {
            ext: "mp3",
            bits: None,
            kbps: Some(320),
            ..pasta(r"@@m\Tower Of Power\(1993) T.O.P")
        });
        assert!(rank("tower of power top", &[resp("m", mp3.clone())]).is_empty());
        let op = Opcoes {
            com_perdas: true,
            ..Default::default()
        };
        let c = ranquear("tower of power top", &[resp("m", mp3)], &op);
        assert_eq!(c[0].formato, "MP3");
        assert_ne!(c[0].confianca, Confianca::Alta);
    }

    #[test]
    fn flac_falso_por_bitrate() {
        let falso = arquivos(Album {
            kbps: Some(256),
            ..Default::default()
        });
        let c = &rank("tower of power t.o.p", &[resp("a", falso.clone()), resp("b", falso)])[0];
        assert_ne!(c.confianca, Confianca::Alta);
        assert!(c.avisos.iter().any(|w| w.contains("bitrate baixo")));
    }

    #[test]
    fn versao_ao_vivo_penalizada_quando_nao_pedida() {
        let ao_vivo = arquivos(Album {
            tamanho: 31_000_000,
            ..pasta(r"@@l\Tower Of Power\(1993) T.O.P (Live)")
        });
        let estudio = arquivos(pasta(r"@@s\Tower Of Power\(1993) T.O.P"));
        let r = [resp("live", ao_vivo), resp("studio", estudio)];
        let c = rank("tower of power t.o.p", &r);
        assert_eq!(c[0].fonte.usuario, "studio");
        assert!(c[1].avisos.iter().any(|w| w.contains("versão diferente")));
        assert_eq!(rank("tower of power t.o.p live", &r)[0].fonte.usuario, "live");
        let c = rank("tower of power t.o.p ao vivo", &r);
        assert_eq!(c[0].fonte.usuario, "live");
        assert!(!c[0].avisos.iter().any(|w| w.contains("versão diferente")));
    }

    #[test]
    fn disponibilidade_desempata() {
        let ocupado = Resposta {
            vaga_livre: false,
            velocidade: 50_000,
            fila: 40,
            ..resp(
                "ocupado",
                arquivos(Album {
                    tamanho: 10,
                    ..pasta(r"@@b\Tower Of Power\(1993) T.O.P")
                }),
            )
        };
        let livre = resp(
            "livre",
            arquivos(Album {
                tamanho: 20,
                ..pasta(r"@@f\Tower Of Power\(1993) T.O.P")
            }),
        );
        assert_eq!(
            rank("tower of power t.o.p", &[ocupado, livre])[0].fonte.usuario,
            "livre"
        );
    }

    #[test]
    fn alternativa_principal_e_a_mais_disponivel() {
        let lento = Resposta {
            vaga_livre: false,
            fila: 30,
            ..resp("lento", arquivos(Album::default()))
        };
        let c = rank(
            "tower of power t.o.p",
            &[lento, resp("rapido", arquivos(Album::default()))],
        );
        assert_eq!(c[0].fonte.usuario, "rapido");
        assert_eq!(c[0].alternativas[0].usuario, "lento");
    }

    #[test]
    fn cd1_cd2_juntam() {
        let cd = |n: &str| {
            arquivos(Album {
                pasta: &format!("{ALBUM}\\{n}"),
                n: 3,
                extras: &[],
                ..Default::default()
            })
        };
        let mut f = cd("CD1");
        f.extend(cd("CD2"));
        let c = rank("tower of power t.o.p", &[resp("a", f)]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].faixas, 6);
        assert_eq!(c[0].fonte.pasta, ALBUM);
    }

    #[test]
    fn faixa() {
        let op = Opcoes {
            tipo: Tipo::Faixa,
            ..Default::default()
        };
        let c = &ranquear("dirty water", &[resp("a", arquivos(Album::default()))], &op)[0];
        assert_eq!(c.partes.correspondencia, 1.0);
    }

    #[test]
    fn determinismo() {
        let r = [
            resp("b", arquivos(Album::default())),
            resp(
                "a",
                arquivos(Album {
                    n: 4,
                    ..pasta(r"@@z\Tower Of Power\(1993) T.O.P")
                }),
            ),
        ];
        let a = rank("tower of power t.o.p", &r);
        let mut inv = r.to_vec();
        inv.reverse();
        assert_eq!(a, rank("tower of power t.o.p", &inv));
        assert!(a[0].id.starts_with("c_") && a[0].id.len() == 14);
        // e o id é o do Python: sha1("usuario\0pasta")[:12]
        assert_eq!(
            a[0].id,
            format!(
                "c_{}",
                &sha1_smol::Sha1::from(format!("b\0{ALBUM}")).digest().to_string()[..12]
            )
        );
    }

    #[test]
    fn entrada_estranha_nao_quebra() {
        let r = [
            Resposta::default(),
            resp(
                "a",
                vec![ArquivoFonte {
                    caminho: "solto.flac".into(),
                    ..Default::default()
                }],
            ),
            resp(
                "b",
                vec![ArquivoFonte {
                    caminho: r"@@x\a\leia.txt".into(),
                    ext: "txt".into(),
                    ..Default::default()
                }],
            ),
        ];
        assert!(rank("x", &r).is_empty());
        assert_eq!(
            rank("", &[resp("a", arquivos(Album::default()))])[0]
                .partes
                .correspondencia,
            0.0
        );
    }

    // LiveRegressionTests
    #[test]
    fn siglas_com_pontos() {
        assert_eq!(tokens("T.O.P"), ["top"]);
        assert_eq!(tokens("R.E.M. - Murmur"), ["rem", "murmur"]);
        assert_eq!(tokens("tower of power t.o.p"), ["tower", "of", "power", "top"]);
        assert_eq!(tokens("vol. 2 a.m."), ["vol", "2", "am"]);
    }

    #[test]
    fn discografia_nao_define_o_tamanho_do_album() {
        let r = [
            resp(
                "disco",
                arquivos(Album {
                    n: 64,
                    ..pasta(r"@@x\Musica\Tower of Power")
                }),
            ),
            resp(
                "a",
                arquivos(Album {
                    n: 14,
                    ..Default::default()
                }),
            ),
            resp(
                "b",
                arquivos(Album {
                    n: 9,
                    ..pasta(r"@@y\Tower Of Power\Bump City")
                }),
            ),
        ];
        let c = rank("tower of power t.o.p", &r);
        assert_eq!(c[0].fonte.usuario, "a");
        assert_eq!(c[0].faixas_esperadas, 14);
        assert!(c[0].marcas.contains(&"completo".into()));
        assert_eq!(c[0].partes.correspondencia, 1.0);
    }

    #[test]
    fn ano_sozinho() {
        assert_eq!(ano_em("(1993) T.O.P"), Some(1993));
        assert_eq!(ano_em("19931 x 2050 1949 2001"), Some(2001));
        assert_eq!(ano_em("sem ano"), None);
    }
}
