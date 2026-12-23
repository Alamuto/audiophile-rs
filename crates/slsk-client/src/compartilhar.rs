//! O que compartilhamos: varredura das pastas, nomes virtuais, filtros, atributos de áudio, índice de
//! palavras e as respostas por nível de permissão (busca, navegar, conteúdo de pasta).
//!
//! O caminho real nunca sai daqui: os outros só veem `nome virtual\resto\do\caminho`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use core_model::arquivos;
use regex::{Regex, RegexBuilder};
use slsk_net::proto::pares::{FolderContentsResponse, SharedFileListResponse};
use slsk_net::proto::tipos::{Arquivo, Pasta as PastaProto, atributo};
use tracing::{debug, warn};

use crate::busca::sem_pontuacao;
use crate::config::Pasta;

/// Em que grupo uma pasta está compartilhada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Nivel {
    Publico,
    Amigos,
    Confianca,
}

/// O que um usuário pode ver de nós.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Permissao {
    /// banido (pela lista, pelo IP ou pelo país), com o motivo a mandar se houver
    Banido(Option<String>),
    Publico,
    Amigo,
    Confiavel,
}

impl Permissao {
    /// Pode ver (e baixar) arquivos deste nível.
    pub fn alcanca(&self, n: Nivel) -> bool {
        match self {
            Self::Banido(_) => false,
            Self::Publico => n == Nivel::Publico,
            Self::Amigo => n != Nivel::Confianca,
            Self::Confiavel => true,
        }
    }
}

/// Mostrar aos outros que existem pastas de amigos / de confiança (aparecem bloqueadas).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Revelar {
    pub amigos: bool,
    pub confianca: bool,
}

impl Revelar {
    fn nivel(self, n: Nivel) -> bool {
        match n {
            Nivel::Publico => true,
            Nivel::Amigos => self.amigos,
            Nivel::Confianca => self.confianca,
        }
    }
}

/// Um arquivo compartilhado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    /// caminho virtual inteiro (`Música\Artista\Álbum\01.flac`)
    pub virtual_: String,
    pub real: PathBuf,
    pub tamanho: u64,
    pub atributos: Vec<(u32, u32)>,
    pub nivel: Nivel,
    /// índice da pasta em [`Indice::pastas`]
    pasta: u32,
}

impl Entrada {
    /// Como vai nas respostas de busca (caminho inteiro).
    pub fn arquivo(&self) -> Arquivo {
        Arquivo {
            caminho: self.virtual_.clone(),
            tamanho: self.tamanho,
            extensao: String::new(),
            atributos: self.atributos.clone(),
        }
    }

    fn arquivo_curto(&self) -> Arquivo {
        Arquivo {
            caminho: self.virtual_.rsplit('\\').next().unwrap_or("").to_owned(),
            ..self.arquivo()
        }
    }
}

#[derive(Clone, Debug, Default)]
struct PastaIndice {
    virtual_: String,
    nivel: Option<Nivel>,
    arquivos: Vec<u32>,
}

/// O índice inteiro, montado por [`escanear`].
#[derive(Clone, Debug, Default)]
pub struct Indice {
    pub arquivos: Vec<Entrada>,
    pastas: Vec<PastaIndice>,
    por_pasta: HashMap<String, u32>,
    palavras: HashMap<String, Vec<u32>>,
    /// caminho virtual em minúsculas → arquivo (há clientes que pedem com a caixa trocada)
    minusculas: HashMap<String, u32>,
    exato: HashMap<String, u32>,
    /// avisos da varredura (pasta sumiu, sem permissão...), para o registro
    pub avisos: Vec<String>,
}

/// O que varrer.
#[derive(Clone, Debug, Default)]
pub struct Varredura {
    pub grupos: Vec<(Nivel, Vec<Pasta>)>,
    pub filtros: Vec<String>,
    /// arquivo de cache dos atributos (não relê o áudio que não mudou)
    pub cache: Option<PathBuf>,
}

/// Monta o par de expressões (arquivo, pasta) dos filtros de compartilhamento, como o Nicotine+:
/// `*` vale qualquer coisa; terminado em `\` é filtro de pasta. A extensão daqui: `?` vale um caractere.
pub fn filtros(padroes: &[String]) -> (Option<Regex>, Option<Regex>) {
    let mut arquivos = Vec::new();
    let mut pastas = Vec::new();
    let mut ordenados: Vec<&String> = padroes.iter().filter(|p| !p.trim().is_empty()).collect();
    ordenados.sort();
    ordenados.dedup();
    for p in ordenados {
        let e = regex::escape(p).replace("\\*", ".*").replace("\\?", ".");
        if e.ends_with("\\\\") || e.ends_with("\\\\.*") {
            pastas.push(e);
        } else {
            arquivos.push(e);
        }
    }
    let montar = |v: Vec<String>| {
        if v.is_empty() {
            return None;
        }
        RegexBuilder::new(&format!("(\\\\({})$)", v.join("|")))
            .case_insensitive(true)
            .build()
            .ok()
    };
    (montar(arquivos), montar(pastas))
}

/// Nome virtual limpo: sem barras, nunca vazio.
pub fn nome_virtual(p: &Pasta) -> String {
    let n = p.nome.trim().replace(['\\', '/'], "_");
    if !n.is_empty() {
        return n;
    }
    p.caminho
        .file_name()
        .map(|s| s.to_string_lossy().replace('\\', "_"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Compartilhado".to_owned())
}

// ---------- cache dos atributos ----------

type Cache = HashMap<PathBuf, (u128, u64, Vec<(u32, u32)>)>;

const CABECALHO_CACHE: &str = "audiophile-compartilhar 1";

fn ler_cache(p: &Path) -> Cache {
    let mut c = Cache::new();
    let Ok(f) = std::fs::File::open(p) else { return c };
    let mut linhas = BufReader::new(f).lines();
    if linhas.next().and_then(Result::ok).as_deref() != Some(CABECALHO_CACHE) {
        return c;
    }
    for l in linhas.map_while(Result::ok) {
        let mut partes = l.splitn(4, '\t');
        let (Some(m), Some(t), Some(a), Some(caminho)) = (partes.next(), partes.next(), partes.next(), partes.next())
        else {
            continue;
        };
        let (Ok(m), Ok(t)) = (m.parse(), t.parse()) else {
            continue;
        };
        let atributos = a
            .split(',')
            .filter_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                Some((k.parse().ok()?, v.parse().ok()?))
            })
            .collect();
        c.insert(PathBuf::from(caminho), (m, t, atributos));
    }
    c
}

fn gravar_cache(p: &Path, arquivos: &[Entrada], tempos: &HashMap<PathBuf, u128>) {
    let tmp = p.with_extension("tmp");
    let r = (|| -> std::io::Result<()> {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut w = BufWriter::new(std::fs::File::create(&tmp)?);
        writeln!(w, "{CABECALHO_CACHE}")?;
        for e in arquivos {
            let Some(m) = tempos.get(&e.real) else { continue };
            let Some(caminho) = e.real.to_str() else { continue };
            if caminho.contains(['\n', '\r']) {
                continue;
            }
            let a: Vec<String> = e.atributos.iter().map(|(k, v)| format!("{k}={v}")).collect();
            writeln!(w, "{m}\t{}\t{}\t{caminho}", e.tamanho, a.join(","))?;
        }
        w.flush()?;
        drop(w);
        std::fs::rename(&tmp, p)
    })();
    if let Err(e) = r {
        warn!("não deu para gravar o cache do compartilhamento: {e}");
        let _ = std::fs::remove_file(&tmp);
    }
}

// ---------- atributos de áudio ----------

/// Atributos como o Nicotine+ manda: sem perda (tem profundidade) → duração, taxa e bits; com perda
/// → kbps, duração e VBR.
pub fn atributos(caminho: &Path, tamanho: u64) -> Vec<(u32, u32)> {
    let ext = arquivos::extensao(caminho);
    if tamanho <= 128 || !arquivos::AUDIO_DA_BIBLIOTECA.contains(&ext.as_str()) {
        return Vec::new();
    }
    let opcoes = lofty::config::ParseOptions::new()
        .read_tags(false)
        .read_cover_art(false);
    // cercada: um arquivo malformado perde os atributos, não a varredura dos compartilhados
    let lido = core_model::protecao::sem_panico(|| {
        lofty::probe::Probe::open(caminho)
            .and_then(|p| Ok(p.options(opcoes).guess_file_type()?))
            .and_then(lofty::probe::Probe::read)
            .map_err(|e| e.to_string())
    });
    let arquivo = match lido.and_then(|r| r) {
        Ok(a) => a,
        Err(e) => {
            debug!("sem atributos de áudio: {e}");
            return Vec::new();
        }
    };
    use lofty::file::AudioFile;
    let p = arquivo.properties();
    let segundos = u32::try_from(p.duration().as_secs()).ok();
    let taxa = p.sample_rate().filter(|t| *t > 0);
    let bits = p.bit_depth().map(u32::from).filter(|b| *b > 0);
    let mut a = Vec::new();
    if let Some(bits) = bits {
        if let Some(s) = segundos {
            a.push((atributo::SEGUNDOS, s));
        }
        if let Some(t) = taxa {
            a.push((atributo::TAXA, t));
        }
        a.push((atributo::BITS, bits));
    } else {
        let mut kbps = p.audio_bitrate().or(p.overall_bitrate()).filter(|k| *k > 0);
        let vbr = ext == "mp3" && mp3_vbr(caminho);
        // o lofty tira a média do tamanho; num MP3 CBR vale a taxa padrão mais próxima (192, não 193)
        if ext == "mp3" && !vbr {
            kbps = kbps.map(|k| *TAXAS_MP3.iter().min_by_key(|t| t.abs_diff(k)).unwrap_or(&k));
        }
        if let Some(k) = kbps {
            a.push((atributo::KBPS, k));
        }
        if let Some(s) = segundos {
            a.push((atributo::SEGUNDOS, s));
        }
        if kbps.is_some() {
            a.push((atributo::VBR, u32::from(vbr)));
        }
    }
    a
}

const TAXAS_MP3: &[u32] = &[
    8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 192, 224, 256, 320,
];

/// MP3 com cabeçalho Xing ou VBRI é VBR ("Info" é o mesmo cabeçalho num CBR).
fn mp3_vbr(caminho: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(caminho) else {
        return false;
    };
    let mut b = vec![0u8; 64 * 1024];
    let n = f.read(&mut b).unwrap_or(0);
    let b = &b[..n];
    // pula a tag ID3v2, se houver
    let mut ini = 0;
    if b.len() >= 10 && &b[..3] == b"ID3" {
        let t = b[6..10]
            .iter()
            .fold(0usize, |acc, x| (acc << 7) | usize::from(x & 0x7f));
        ini = 10 + t;
    }
    let resto = b.get(ini..).unwrap_or(&[]);
    let janela = &resto[..resto.len().min(4096)];
    janela.windows(4).any(|w| w == b"Xing" || w == b"VBRI")
}

// ---------- varredura ----------

#[cfg(windows)]
fn escondido(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // oculto, de sistema ou temporário
    m.file_attributes() & (0x2 | 0x4 | 0x100) != 0
}

#[cfg(not(windows))]
fn escondido(_: &std::fs::Metadata) -> bool {
    false
}

/// Nome que nunca sai daqui: oculto (`.nome`, mas não um disco chamado `...And Justice`), pastas de trabalho da
/// esteira e downloads pela metade.
fn nome_de_fora(nome: &str) -> bool {
    let oculto = nome.starts_with('.') && !nome.starts_with("..");
    let incompleto = nome
        .strip_prefix(crate::download::PREFIXO_INCOMPLETO)
        .is_some_and(|r| r.len() > 32 && r.bytes().take(32).all(|b| b.is_ascii_hexdigit()));
    oculto || incompleto || arquivos::pasta_de_trabalho(nome)
}

fn audio_que_sai(nome: &str) -> bool {
    let p = Path::new(nome);
    arquivos::e_audio(p) && !nome_de_fora(nome) && !arquivos::parcial_ou_lixo(p)
}

/// De quem é a pasta, para saber se os acompanhantes (letras, capas, encarte...) saem com a música.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lugar {
    /// a pasta escolhida: nunca é um disco, mesmo com música solta nela
    Raiz,
    /// dentro de uma pasta que não é disco
    Fora,
    /// dentro de um disco: `Scans` e `CD1` são dele, outra pasta não
    NoDisco,
    /// dentro de `Scans` e afins de um disco
    NoAnexo,
}

/// A pasta tem música direto nela, ou é um álbum de vários discos (`CD1`, `CD2`...).
fn e_disco(entradas: &[std::fs::DirEntry]) -> bool {
    let nome = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().into_owned();
    let audio = |e: &std::fs::DirEntry| {
        audio_que_sai(&nome(e)) && std::fs::metadata(e.path()).is_ok_and(|m| m.is_file() && !escondido(&m))
    };
    entradas.iter().any(audio)
        || entradas.iter().any(|e| {
            arquivos::pasta_de_disco(&nome(e))
                && std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir() && !escondido(&m))
                && std::fs::read_dir(e.path()).is_ok_and(|d| d.filter_map(Result::ok).any(|e| audio(&e)))
        })
}

fn mtime(m: &std::fs::Metadata) -> u128 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// Varre tudo (bloqueia: rode fora do runtime). Só entram no índice as músicas e, nas pastas de disco, o que
/// as acompanha ([`arquivos::ACOMPANHANTES`]). Busca, navegação e envio leem só o índice: o que fica de fora
/// não aparece nem pode ser pedido. Os filtros da pessoa tiram mais, nunca põem de volta.
pub fn escanear(v: &Varredura) -> Indice {
    let (filtro_arquivo, filtro_pasta) = filtros(&v.filtros);
    let cache = v.cache.as_deref().map(ler_cache).unwrap_or_default();
    let mut tempos: HashMap<PathBuf, u128> = HashMap::new();
    let mut ix = Indice::default();
    let mut vistos_reais: HashSet<PathBuf> = HashSet::new();
    let mut nomes: HashSet<String> = HashSet::new();

    for (nivel, pastas) in &v.grupos {
        for p in pastas {
            if p.caminho.as_os_str().is_empty() {
                continue;
            }
            // nomes virtuais repetidos ganham sufixo, como no Nicotine+
            let base = nome_virtual(p);
            let mut nome = base.clone();
            let mut n = 1;
            while !nomes.insert(nome.to_lowercase()) {
                n += 1;
                nome = format!("{base}{n}");
            }
            let mut pilha: Vec<(PathBuf, String, Lugar)> = vec![(p.caminho.clone(), nome, Lugar::Raiz)];
            while let Some((real, virtual_, lugar)) = pilha.pop() {
                if ix.por_pasta.contains_key(&virtual_) {
                    continue;
                }
                if real != p.caminho
                    && let Some(f) = &filtro_pasta
                    && f.is_match(&format!("\\{virtual_}\\"))
                {
                    continue;
                }
                let entradas = match std::fs::read_dir(&real) {
                    Ok(e) => e,
                    Err(e) => {
                        ix.avisos.push(format!("pasta {}: {e}", real.display()));
                        continue;
                    }
                };
                // o índice da pasta só nasce com o primeiro arquivo: o nome de uma pasta de documentos também não sai
                let id_pasta = ix.pastas.len() as u32;
                let nova = PastaIndice {
                    virtual_: virtual_.clone(),
                    nivel: Some(*nivel),
                    arquivos: Vec::new(),
                };
                if lugar == Lugar::Raiz {
                    ix.pastas.push(nova.clone());
                    ix.por_pasta.insert(virtual_.clone(), id_pasta);
                }
                let palavras_pasta: Vec<String> = sem_pontuacao(&virtual_.to_lowercase())
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect();
                let mut filhos = Vec::new();
                let mut lista: Vec<_> = entradas.filter_map(Result::ok).collect();
                lista.sort_by_key(std::fs::DirEntry::file_name);
                let nome_pasta = real.file_name().map(|n| n.to_string_lossy().into_owned());
                let nome_pasta = nome_pasta.unwrap_or_default();
                let anexo = lugar == Lugar::NoAnexo
                    || lugar == Lugar::NoDisco
                        && (arquivos::pasta_de_anexos(&nome_pasta) || arquivos::pasta_de_disco(&nome_pasta));
                let disco = lugar != Lugar::Raiz && e_disco(&lista);
                let dentro = if disco {
                    Lugar::NoDisco
                } else if anexo {
                    Lugar::NoAnexo
                } else {
                    Lugar::Fora
                };
                for e in lista {
                    let caminho = e.path();
                    let Ok(meta) = std::fs::metadata(&caminho) else {
                        continue;
                    };
                    if escondido(&meta) {
                        continue;
                    }
                    let nome_arq = e.file_name().to_string_lossy().replace('\\', "@@BACKSLASH@@");
                    if nome_de_fora(&nome_arq) {
                        continue;
                    }
                    if meta.is_dir() {
                        filhos.push((caminho, format!("{virtual_}\\{nome_arq}"), dentro));
                        continue;
                    }
                    let sai = audio_que_sai(&nome_arq)
                        || (disco || anexo)
                            && arquivos::e_acompanhante(&caminho)
                            && !arquivos::parcial_ou_lixo(Path::new(&nome_arq));
                    if !sai || !meta.is_file() || !vistos_reais.insert(caminho.clone()) {
                        continue;
                    }
                    let virtual_arq = format!("{virtual_}\\{nome_arq}");
                    if let Some(f) = &filtro_arquivo
                        && f.is_match(&format!("\\{virtual_arq}"))
                    {
                        continue;
                    }
                    let tamanho = meta.len();
                    let m = mtime(&meta);
                    let atrib = match cache.get(&caminho) {
                        Some((cm, ct, a)) if *cm == m && *ct == tamanho => a.clone(),
                        _ => atributos(&caminho, tamanho),
                    };
                    tempos.insert(caminho.clone(), m);
                    let id = ix.arquivos.len() as u32;
                    let mut palavras: Vec<String> = palavras_pasta.clone();
                    palavras.extend(
                        sem_pontuacao(&nome_arq.to_lowercase())
                            .split_whitespace()
                            .map(str::to_owned),
                    );
                    palavras.sort();
                    palavras.dedup();
                    for w in palavras {
                        ix.palavras.entry(w).or_default().push(id);
                    }
                    ix.minusculas.insert(virtual_arq.to_lowercase(), id);
                    ix.exato.insert(virtual_arq.clone(), id);
                    if ix.pastas.len() as u32 == id_pasta {
                        ix.pastas.push(nova.clone());
                        ix.por_pasta.insert(virtual_.clone(), id_pasta);
                    }
                    ix.pastas[id_pasta as usize].arquivos.push(id);
                    ix.arquivos.push(Entrada {
                        virtual_: virtual_arq,
                        real: caminho,
                        tamanho,
                        atributos: atrib,
                        nivel: *nivel,
                        pasta: id_pasta,
                    });
                }
                // a pilha tira do fim: invertendo, as subpastas saem em ordem alfabética
                filhos.reverse();
                pilha.extend(filhos);
            }
        }
    }
    if let Some(c) = &v.cache {
        gravar_cache(c, &ix.arquivos, &tempos);
    }
    ix
}

// ---------- consultas ----------

/// Termo de busca já separado em palavras (regras do Nicotine+ para quem responde).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consulta {
    pub incluir: Vec<String>,
    pub excluir: Vec<String>,
    /// `*fim`: palavras que terminam assim
    pub parciais: Vec<String>,
}

pub fn consulta(termo: &str) -> Consulta {
    let termo = termo.to_lowercase();
    let mut excluir: HashSet<String> = HashSet::new();
    let mut parciais: HashSet<String> = HashSet::new();
    if termo.contains(['-', '*']) {
        for w in termo.split_whitespace() {
            if let Some(r) = w.strip_prefix('-') {
                excluir.extend(sem_pontuacao(r).split_whitespace().map(str::to_owned));
            } else if let Some(r) = w.strip_prefix('*') {
                parciais.extend(sem_pontuacao(r).split_whitespace().map(str::to_owned));
            }
        }
    }
    let mut incluir: Vec<String> = Vec::new();
    for w in sem_pontuacao(&termo).split_whitespace() {
        if !excluir.contains(w) && !parciais.contains(w) && !incluir.iter().any(|x| x == w) {
            incluir.push(w.to_owned());
        }
    }
    let mut excluir: Vec<String> = excluir.into_iter().collect();
    let mut parciais: Vec<String> = parciais.into_iter().collect();
    excluir.sort();
    parciais.sort();
    Consulta {
        incluir,
        excluir,
        parciais,
    }
}

fn intersecao(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

impl Indice {
    pub fn vazio(&self) -> bool {
        self.arquivos.is_empty()
    }

    /// Índices dos arquivos que casam (pelo menos uma palavra inteira é obrigatória).
    pub fn procurar(&self, c: &Consulta) -> Vec<u32> {
        let mut ordem: Vec<&Vec<u32>> = Vec::with_capacity(c.incluir.len());
        for w in &c.incluir {
            match self.palavras.get(w) {
                Some(l) => ordem.push(l),
                None => return Vec::new(),
            }
        }
        if ordem.is_empty() {
            return Vec::new();
        }
        // começa pela lista menor: a interseção fica barata
        ordem.sort_by_key(|l| l.len());
        let mut r = ordem[0].clone();
        for l in &ordem[1..] {
            r = intersecao(&r, l);
            if r.is_empty() {
                return r;
            }
        }
        for p in &c.parciais {
            let mut achados: Vec<u32> = Vec::new();
            for (w, l) in &self.palavras {
                if w.len() >= p.len() && w.ends_with(p.as_str()) {
                    achados.extend(intersecao(&r, l));
                }
            }
            if achados.is_empty() {
                return Vec::new();
            }
            achados.sort_unstable();
            achados.dedup();
            r = achados;
        }
        for x in &c.excluir {
            if let Some(l) = self.palavras.get(x) {
                let fora: HashSet<u32> = l.iter().copied().collect();
                r.retain(|i| !fora.contains(i));
                if r.is_empty() {
                    return r;
                }
            }
        }
        r
    }

    /// Resposta de busca: (públicos, privados), cada lista em ordem de caminho. `frases` são as
    /// frases que o servidor proíbe (em minúsculas).
    pub fn responder(
        &self,
        termo: &str,
        max: usize,
        permissao: &Permissao,
        revelar: Revelar,
        frases: &[String],
    ) -> (Vec<Arquivo>, Vec<Arquivo>) {
        if matches!(permissao, Permissao::Banido(_)) || max == 0 {
            return (Vec::new(), Vec::new());
        }
        let achados = self.procurar(&consulta(termo));
        let mut publicos = Vec::new();
        let mut privados = Vec::new();
        for i in achados {
            if publicos.len() + privados.len() >= max {
                break;
            }
            let e = &self.arquivos[i as usize];
            let destino = if permissao.alcanca(e.nivel) {
                &mut publicos
            } else if revelar.nivel(e.nivel) {
                &mut privados
            } else {
                continue;
            };
            let baixo = e.virtual_.to_lowercase();
            if frases.iter().any(|f| !f.is_empty() && baixo.contains(f.as_str())) {
                continue;
            }
            destino.push(e.arquivo());
        }
        publicos.sort_by(|a, b| a.caminho.cmp(&b.caminho));
        privados.sort_by(|a, b| a.caminho.cmp(&b.caminho));
        (publicos, privados)
    }

    fn pasta_proto(&self, p: &PastaIndice) -> PastaProto {
        PastaProto {
            caminho: p.virtual_.clone(),
            arquivos: p
                .arquivos
                .iter()
                .map(|i| self.arquivos[*i as usize].arquivo_curto())
                .collect(),
        }
    }

    /// Lista completa para navegar, conforme a permissão. Banido recebe a lista vazia.
    pub fn lista(&self, permissao: &Permissao, revelar: Revelar) -> SharedFileListResponse {
        let mut r = SharedFileListResponse::default();
        if matches!(permissao, Permissao::Banido(_)) {
            return r;
        }
        let mut grupos: BTreeMap<Nivel, Vec<&PastaIndice>> = BTreeMap::new();
        for p in &self.pastas {
            if let Some(n) = p.nivel {
                grupos.entry(n).or_default().push(p);
            }
        }
        for (n, pastas) in grupos {
            let destino = if permissao.alcanca(n) {
                &mut r.pastas
            } else if revelar.nivel(n) {
                &mut r.privadas
            } else {
                continue;
            };
            destino.extend(pastas.into_iter().map(|p| self.pasta_proto(p)));
        }
        r
    }

    /// Conteúdo de uma pasta (só a própria pasta, como o Nicotine+). `None`: não existe para quem pede.
    pub fn conteudo(&self, token: u32, pasta: &str, permissao: &Permissao, revelar: Revelar) -> FolderContentsResponse {
        let mut r = FolderContentsResponse {
            token,
            pasta: pasta.to_owned(),
            pastas: Vec::new(),
        };
        if matches!(permissao, Permissao::Banido(_)) {
            return r;
        }
        if let Some(i) = self.por_pasta.get(pasta) {
            let p = &self.pastas[*i as usize];
            if let Some(n) = p.nivel
                && (permissao.alcanca(n) || revelar.nivel(n))
            {
                r.pastas.push(self.pasta_proto(p));
            }
        }
        r
    }

    /// O arquivo pedido, se a permissão alcança (aceita a caixa trocada, como o Nicotine+).
    pub fn arquivo(&self, virtual_: &str, permissao: &Permissao) -> Option<&Entrada> {
        let i = self
            .exato
            .get(virtual_)
            .or_else(|| self.minusculas.get(&virtual_.to_lowercase()))?;
        let e = &self.arquivos[*i as usize];
        permissao.alcanca(e.nivel).then_some(e)
    }

    /// Pastas e arquivos que contam para o servidor (os públicos e os revelados).
    pub fn contagem(&self, revelar: Revelar) -> (u32, u32) {
        let pastas = self
            .pastas
            .iter()
            .filter(|p| p.nivel.is_some_and(|n| revelar.nivel(n)))
            .count();
        let arquivos = self.arquivos.iter().filter(|e| revelar.nivel(e.nivel)).count();
        (pastas as u32, arquivos as u32)
    }

    /// Pasta virtual de um arquivo.
    pub fn pasta_de(&self, e: &Entrada) -> &str {
        &self.pastas[e.pasta as usize].virtual_
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn arvore() -> (PathBuf, Indice) {
        let raiz = std::env::temp_dir().join(format!("slsk-comp-{}", fastrand::u64(..)));
        let musica = raiz.join("musica");
        std::fs::create_dir_all(musica.join("Artista - Disco (2001)")).unwrap();
        std::fs::create_dir_all(musica.join(".git")).unwrap();
        std::fs::create_dir_all(musica.join("@eaDir")).unwrap();
        std::fs::write(musica.join("Artista - Disco (2001)").join("01 Faixa Um.flac"), b"x").unwrap();
        std::fs::write(musica.join("Artista - Disco (2001)").join("02 Faixa_Dois.mp3"), b"y").unwrap();
        std::fs::write(musica.join("Artista - Disco (2001)").join("Thumbs.db"), b"z").unwrap();
        std::fs::write(musica.join(".git").join("config"), b"z").unwrap();
        std::fs::write(musica.join("@eaDir").join("lixo.txt"), b"z").unwrap();
        std::fs::write(musica.join(".escondido"), b"z").unwrap();
        let amigos = raiz.join("amigos");
        std::fs::create_dir_all(&amigos).unwrap();
        std::fs::write(amigos.join("Segredo Faixa.ogg"), b"w").unwrap();
        let conf = raiz.join("conf");
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::write(conf.join("Raro Faixa.wav"), b"w").unwrap();
        let v = Varredura {
            grupos: vec![
                (
                    Nivel::Publico,
                    vec![Pasta {
                        nome: "Música".into(),
                        caminho: musica,
                    }],
                ),
                (
                    Nivel::Amigos,
                    vec![Pasta {
                        nome: String::new(),
                        caminho: amigos,
                    }],
                ),
                (
                    Nivel::Confianca,
                    vec![Pasta {
                        nome: "Música".into(),
                        caminho: conf,
                    }],
                ),
            ],
            filtros: crate::config::Transferencias::default().filtros_compartilhar,
            cache: Some(raiz.join("cache.txt")),
        };
        let ix = escanear(&v);
        (raiz, ix)
    }

    #[test]
    fn varredura_filtros_e_nomes() {
        let (raiz, ix) = arvore();
        let nomes: Vec<&str> = ix.arquivos.iter().map(|e| e.virtual_.as_str()).collect();
        assert!(nomes.contains(&"Música\\Artista - Disco (2001)\\01 Faixa Um.flac"));
        assert!(nomes.contains(&"Música\\Artista - Disco (2001)\\02 Faixa_Dois.mp3"));
        assert!(nomes.contains(&"amigos\\Segredo Faixa.ogg"));
        // nome virtual repetido ganha sufixo
        assert!(nomes.contains(&"Música2\\Raro Faixa.wav"));
        assert!(
            !nomes
                .iter()
                .any(|n| n.contains("Thumbs.db") || n.contains(".git") || n.contains("@eaDir"))
        );
        assert!(!nomes.iter().any(|n| n.contains(".escondido")));
        assert_eq!(ix.arquivos.len(), 4);
        // caminho real não aparece no virtual
        assert!(!nomes.iter().any(|n| n.contains(&raiz.to_string_lossy().to_string())));
        // o cache foi gravado e é relido
        let c = ler_cache(&raiz.join("cache.txt"));
        assert_eq!(c.len(), 4);
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[test]
    fn so_musica_e_o_que_acompanha_o_disco() {
        let raiz = std::env::temp_dir().join(format!("slsk-comp-{}", fastrand::u64(..)));
        let saem = [
            "solta.mp3",
            "A/Disco/01.flac",
            "A/Disco/01.lrc",
            "A/Disco/Encarte.PDF",
            "A/Disco/cover.jpg",
            "A/Disco/disco.cue",
            "A/Disco/disco.log",
            "A/Disco/disco.nfo",
            "A/Disco/leia.txt",
            "A/Disco/lista.m3u8",
            "A/Disco/Scans/600dpi/p1.png",
            "A/Disco/Scans/frente.webp",
            "B/Duplo/CD1/01.wma",
            "B/Duplo/CD1/01.lrc",
            "B/Duplo/CD2/01.flac",
            "B/Duplo/Artwork/verso.jpeg",
            "B/Duplo/folder.jpg",
        ];
        let ficam = [
            // a música solta na raiz não libera o resto da raiz
            "contrato.pdf",
            "foto.jpg",
            "solta.lrc",
            "Scans/identidade.jpg",
            "CD1/notas.txt",
            // pasta sem música, ou que só tem discos dentro
            "Documentos/senha.txt",
            "A/diario.txt",
            // dentro do disco, mas noutra pasta
            "A/Disco/Trabalho/recibo.pdf",
            // outras extensões, ocultos, parciais e pastas de trabalho
            "A/Disco/instalar.exe",
            "A/Disco/tudo.zip",
            "A/Disco/carta.docx",
            "A/Disco/sem_extensao",
            "A/Disco/02.flac.tmp",
            "A/Disco/02.part.flac",
            "A/Disco/._01.flac",
            "A/Disco/.oculto.jpg",
            "A/Disco/INCOMPLETE0123456789abcdef0123456789abcdef03.flac",
            ".importando-x/01.flac",
            "_quarentena/D/01.flac",
            "_lixeira/D/cover.jpg",
        ];
        for a in saem.iter().chain(&ficam) {
            let p = raiz.join(a);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        // sem os filtros da pessoa: a regra vale sozinha
        let mut v = Varredura {
            grupos: vec![(
                Nivel::Publico,
                vec![Pasta {
                    nome: "M".into(),
                    caminho: raiz.clone(),
                }],
            )],
            ..Varredura::default()
        };
        let ix = escanear(&v);
        let mut nomes: Vec<String> = ix.arquivos.iter().map(|e| e.virtual_[2..].replace('\\', "/")).collect();
        nomes.sort();
        let mut quer: Vec<String> = saem.iter().map(|s| (*s).to_owned()).collect();
        quer.sort();
        assert_eq!(nomes, quer);
        let publico = Permissao::Publico;
        for a in ficam {
            let virtual_ = format!("M\\{}", a.replace('/', "\\"));
            assert!(ix.arquivo(&virtual_, &publico).is_none(), "{a}");
            assert!(ix.arquivo(&virtual_.to_uppercase(), &publico).is_none(), "{a}");
        }
        for termo in ["contrato", "senha", "recibo", "identidade", "docx", "documentos"] {
            assert!(
                ix.responder(termo, 100, &publico, Revelar::default(), &[]).0.is_empty(),
                "{termo}"
            );
        }
        assert_eq!(ix.responder("encarte", 9, &publico, Revelar::default(), &[]).0.len(), 1);
        // nem o nome da pasta de documentos aparece ao navegar
        let l = ix.lista(&publico, Revelar::default());
        assert!(
            !l.pastas
                .iter()
                .any(|p| p.caminho.contains("Documentos") || p.caminho.contains("Trabalho"))
        );
        assert!(
            ix.conteudo(1, "M\\Documentos", &publico, Revelar::default())
                .pastas
                .is_empty()
        );
        // os filtros da pessoa ainda tiram mais
        v.filtros = vec!["*.log".into(), "Scans\\".into()];
        assert_eq!(escanear(&v).arquivos.len(), saem.len() - 3);
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[cfg(windows)]
    #[test]
    fn ocultos_e_de_sistema_ficam() {
        let raiz = std::env::temp_dir().join(format!("slsk-comp-{}", fastrand::u64(..)));
        std::fs::create_dir_all(raiz.join("D")).unwrap();
        for n in ["01.flac", "02.flac", "AlbumArt.jpg"] {
            std::fs::write(raiz.join("D").join(n), b"x").unwrap();
        }
        for (n, a) in [("02.flac", "+h"), ("AlbumArt.jpg", "+s")] {
            let ok = std::process::Command::new("attrib")
                .arg(a)
                .arg(raiz.join("D").join(n))
                .status();
            assert!(ok.unwrap().success());
        }
        let v = Varredura {
            grupos: vec![(
                Nivel::Publico,
                vec![Pasta {
                    nome: "M".into(),
                    caminho: raiz.clone(),
                }],
            )],
            ..Varredura::default()
        };
        let nomes: Vec<String> = escanear(&v).arquivos.into_iter().map(|e| e.virtual_).collect();
        assert_eq!(nomes, ["M\\D\\01.flac"]);
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[test]
    fn busca_por_palavras() {
        let (raiz, ix) = arvore();
        let todos = Revelar::default();
        let (p, q) = ix.responder("faixa", 100, &Permissao::Publico, todos, &[]);
        assert_eq!(p.len(), 2);
        assert!(q.is_empty());
        let (p, _) = ix.responder("faixa", 100, &Permissao::Confiavel, todos, &[]);
        assert_eq!(p.len(), 4);
        let (p, _) = ix.responder("faixa", 100, &Permissao::Amigo, todos, &[]);
        assert_eq!(p.len(), 3);
        // palavras da pasta valem; pontuação vira espaço
        let (p, _) = ix.responder("artista 2001 dois", 100, &Permissao::Publico, todos, &[]);
        assert_eq!(p.len(), 1);
        assert!(p[0].caminho.ends_with("02 Faixa_Dois.mp3"));
        // exclusão e parcial
        let (p, _) = ix.responder("faixa -dois", 100, &Permissao::Publico, todos, &[]);
        assert_eq!(p.len(), 1);
        let (p, _) = ix.responder("faixa *ois", 100, &Permissao::Publico, todos, &[]);
        assert_eq!(p.len(), 1);
        // palavra que não existe: nada
        let (p, _) = ix.responder("faixa nada", 100, &Permissao::Publico, todos, &[]);
        assert!(p.is_empty());
        // só parcial não basta
        let (p, _) = ix.responder("*aixa", 100, &Permissao::Publico, todos, &[]);
        assert!(p.is_empty());
        // limite e frases proibidas
        let (p, _) = ix.responder("faixa", 1, &Permissao::Publico, todos, &[]);
        assert_eq!(p.len(), 1);
        let (p, _) = ix.responder("faixa", 100, &Permissao::Publico, todos, &["faixa um".into()]);
        assert_eq!(p.len(), 1);
        // revelar: as de amigos aparecem como privadas para quem não é
        let rev = Revelar {
            amigos: true,
            confianca: false,
        };
        let (p, q) = ix.responder("faixa", 100, &Permissao::Publico, rev, &[]);
        assert_eq!((p.len(), q.len()), (2, 1));
        // banido: nada
        let (p, q) = ix.responder("faixa", 100, &Permissao::Banido(None), rev, &[]);
        assert!(p.is_empty() && q.is_empty());
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[test]
    fn navegar_e_pastas() {
        let (raiz, ix) = arvore();
        let l = ix.lista(&Permissao::Publico, Revelar::default());
        let pastas: Vec<&str> = l.pastas.iter().map(|p| p.caminho.as_str()).collect();
        assert_eq!(pastas, ["Música", "Música\\Artista - Disco (2001)"]);
        assert!(l.privadas.is_empty());
        let disco = &l.pastas[1];
        assert_eq!(disco.arquivos[0].caminho, "01 Faixa Um.flac");
        let l = ix.lista(
            &Permissao::Amigo,
            Revelar {
                amigos: false,
                confianca: true,
            },
        );
        assert_eq!(l.pastas.len(), 3);
        assert_eq!(l.privadas.len(), 1);
        assert!(ix.lista(&Permissao::Banido(None), Revelar::default()).pastas.is_empty());

        let c = ix.conteudo(
            7,
            "Música\\Artista - Disco (2001)",
            &Permissao::Publico,
            Revelar::default(),
        );
        assert_eq!(c.pastas.len(), 1);
        assert_eq!(c.pastas[0].arquivos.len(), 2);
        let c = ix.conteudo(7, "amigos", &Permissao::Publico, Revelar::default());
        assert!(c.pastas.is_empty());

        assert!(ix.arquivo("amigos\\Segredo Faixa.ogg", &Permissao::Publico).is_none());
        assert!(ix.arquivo("amigos\\Segredo Faixa.ogg", &Permissao::Amigo).is_some());
        assert!(
            ix.arquivo("música\\artista - disco (2001)\\01 faixa um.flac", &Permissao::Publico)
                .is_some()
        );
        assert_eq!(ix.contagem(Revelar::default()), (2, 2));
        assert_eq!(
            ix.contagem(Revelar {
                amigos: true,
                confianca: true
            }),
            (4, 4)
        );
        let _ = std::fs::remove_dir_all(raiz);
    }

    #[test]
    fn atributos_de_wav() {
        // 2 s de silêncio, 44,1 kHz, 16 bits, estéreo
        let dados = 44_100 * 2 * 2 * 2u32;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + dados).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&44_100u32.to_le_bytes());
        w.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&dados.to_le_bytes());
        w.resize(w.len() + dados as usize, 0);
        let p = std::env::temp_dir().join(format!("slsk-attr-{}.wav", fastrand::u64(..)));
        std::fs::write(&p, &w).unwrap();
        let a = atributos(&p, w.len() as u64);
        assert_eq!(
            a,
            [(atributo::SEGUNDOS, 2), (atributo::TAXA, 44_100), (atributo::BITS, 16)]
        );
        // não é áudio pela extensão: nem tenta
        let q = p.with_extension("txt");
        std::fs::rename(&p, &q).unwrap();
        assert!(atributos(&q, w.len() as u64).is_empty());
        let _ = std::fs::remove_file(q);
    }

    #[test]
    fn consulta_como_nicotine() {
        let c = consulta("Pink Floyd -live *wall");
        assert_eq!(c.incluir, ["pink", "floyd"]);
        assert_eq!(c.excluir, ["live"]);
        assert_eq!(c.parciais, ["wall"]);
        let (a, p) = filtros(&["*.tmp".into(), "cache\\".into()]);
        assert!(a.unwrap().is_match("\\x\\arquivo.TMP"));
        assert!(p.unwrap().is_match("\\Música\\Cache\\"));
    }
}
