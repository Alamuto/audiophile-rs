//! Importação organizada (porte do `hub/organize.py`), aplicada a um álbum já dentro da coleção:
//!
//! 1. imagem única + `.cue` → faixas FLAC com as tags do cue;
//! 2. outras origens sem perdas → FLAC, para a coleção ficar homogênea: WAV, AIFF e ALAC por dentro
//!    (amostra por amostra), APE, WavPack e DSD pelo ffmpeg (R-D9; DSD vira FLAC 24 bits / 88,2 kHz,
//!    decisão D6);
//! 3. multidisco: subpastas `CD1`, `Disc 2`, `Disco 3`… ganham a tag de disco quando ela falta;
//! 4. gêneros pelo mapa compartilhado com o Dopamine (`contracts/genre-map.json`).
//!
//! Nada é apagado: o original substituído (a imagem e o cue, o APE…) vai para
//! `coleção/_substituidos/<álbum> (<pedido>)/`. Cada passo é idempotente: se cair no meio, a próxima
//! tentativa refaz só o que falta (a saída nasce `.part` e é renomeada no fim). As tags de disco e de
//! gênero mudam só as linhas delas no bloco de comentários ([`core_library::flac_comentario`]).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use core_audio::decodificar::Decodificador;
use core_library::flac_comentario;
use serde::Serialize;

use crate::arquivos::{self, limpar_nome, parcial_ou_lixo};
use crate::cue::{self, Cue};
use crate::flac::{self, ErroRegravar, EscritorFlac, Imagem};

/// Pasta (dentro da coleção) dos originais trocados por FLAC.
pub const SUBSTITUIDOS: &str = "_substituidos";
/// Viram FLAC.
const PARA_FLAC: &[&str] = &["ape", "wv", "wav", "aiff", "aif", "alac", "m4a", "dsf", "dff"];
/// O decodificador interno lê sem perdas (o resto vai pelo ffmpeg).
const POR_DENTRO: &[&str] = &["wav", "aiff", "aif", "alac", "m4a", "flac"];
const DSD: &[&str] = &["dsf", "dff"];

/// Roda o ffmpeg com os argumentos (sem o nome do programa): (código, stderr). Trocável nos testes.
pub type Ffmpeg = Box<dyn Fn(&[OsString], &AtomicBool) -> std::io::Result<(i32, String)> + Send + Sync>;

/// O ffmpeg do sistema, se houver.
pub fn ffmpeg_do_sistema() -> Option<Ffmpeg> {
    let exe = crate::ffmpeg::achar()?;
    Some(Box::new(move |args: &[OsString], cancelar: &AtomicBool| {
        let a: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
        crate::ffmpeg::rodar(&exe, &a, cancelar)
    }))
}

/// O que organizar fez (vai para o laudo do pedido, chave `importacao`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Relatorio {
    /// "a.wav → a.flac"
    pub convertidos: Vec<String>,
    /// Os cues divididos (nome do arquivo).
    pub cues: Vec<String>,
    /// Discos achados pelas subpastas.
    pub discos: usize,
    /// "Indie Rock / Vocal" → "Alternative"
    pub generos: BTreeMap<String, String>,
    pub problemas: Vec<String>,
}

impl Relatorio {
    pub fn mudou(&self) -> bool {
        !(self.convertidos.is_empty() && self.cues.is_empty() && self.generos.is_empty())
    }

    /// "1 cue dividido, 2 arquivos convertidos para FLAC, 2 discos, gêneros normalizados"
    pub fn resumo(&self) -> String {
        let mut v = Vec::new();
        if !self.cues.is_empty() {
            v.push(format!("{} cue dividido(s)", self.cues.len()));
        }
        if !self.convertidos.is_empty() {
            v.push(format!("{} arquivo(s) convertido(s) para FLAC", self.convertidos.len()));
        }
        if self.discos > 1 {
            v.push(format!("{} discos", self.discos));
        }
        if !self.generos.is_empty() {
            v.push("gêneros normalizados".into());
        }
        v.join(", ")
    }
}

/// O que fazer e com quê.
pub struct Opcoes {
    /// cue → faixas e sem perdas → FLAC.
    pub arquivos: bool,
    /// gêneros pelo mapa.
    pub generos: bool,
    pub ffmpeg: Option<Ffmpeg>,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes {
            arquivos: true,
            generos: true,
            ffmpeg: ffmpeg_do_sistema(),
        }
    }
}

struct Ctx<'a> {
    album: &'a Path,
    colecao: &'a Path,
    id: &'a str,
    op: &'a Opcoes,
    cancelar: &'a AtomicBool,
    rel: Relatorio,
}

fn extensao(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn substituidos(colecao: &Path, album: &Path, id: &str) -> PathBuf {
    let nome = if arquivos::mesmo_lugar(album, colecao) {
        "avulsas".to_owned()
    } else {
        album
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    colecao.join(SUBSTITUIDOS).join(format!("{nome} ({id})"))
}

/// Tira da frente sem apagar: vai para `_substituidos`, com o caminho relativo ao álbum.
fn deixar_de_lado(c: &Ctx<'_>, p: &Path) -> std::io::Result<()> {
    let base = substituidos(c.colecao, c.album, c.id);
    let rel = p
        .strip_prefix(c.album)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| PathBuf::from(p.file_name().unwrap_or_default()));
    let mut destino = base.join(&rel);
    if let Some(d) = destino.parent() {
        std::fs::create_dir_all(d)?;
    }
    if destino.exists() {
        destino = arquivos::livre(&destino);
    }
    std::fs::rename(p, &destino)
}

fn dentro_de_trabalho(c: &Ctx<'_>, p: &Path) -> bool {
    let rel = p.strip_prefix(c.album).unwrap_or(p);
    parcial_ou_lixo(rel) || p.strip_prefix(c.colecao).is_ok_and(|r| r.starts_with(SUBSTITUIDOS))
}

/// Comentários e imagens de uma fonte qualquer, com as chaves do Vorbis: de FLAC e Opus, as linhas como
/// estão; dos outros formatos, pelo `lofty`.
pub fn tags_da_fonte(p: &Path) -> (Vec<(String, String)>, Vec<Imagem>) {
    use lofty::file::TaggedFileExt;
    // FLAC e Opus: as linhas do comentário como estão (o lofty descarta as chaves que não conhece)
    let linhas = match crate::arquivos::extensao(p).as_str() {
        "flac" => core_library::flac_comentario::ler(p).ok(),
        "opus" => crate::ogg::ler_tags(p).ok().map(|t| t.linhas),
        _ => None,
    };
    let lido = lofty::read_from_path(p).ok();
    let tag = lido.as_ref().and_then(|f| f.primary_tag().or_else(|| f.first_tag()));
    let imagens = tag
        .map(|tag| {
            tag.pictures()
                .iter()
                .map(|pic| Imagem {
                    tipo: u32::from(pic.pic_type().as_u8()),
                    mime: pic.mime_type().map_or("image/jpeg", |m| m.as_str()).to_owned(),
                    descricao: pic.description().unwrap_or_default().to_owned(),
                    dados: pic.data().to_vec(),
                })
                .collect()
        })
        .unwrap_or_default();
    let comentarios = match linhas {
        Some(l) => l
            .iter()
            .filter_map(|l| {
                let t = String::from_utf8_lossy(l);
                let (k, v) = t.split_once('=')?;
                (!k.eq_ignore_ascii_case("METADATA_BLOCK_PICTURE")).then(|| (k.to_owned(), v.to_owned()))
            })
            .collect(),
        None => tag
            .map(|tag| {
                let vc: lofty::ogg::tag::VorbisComments = tag.clone().into();
                vc.items().map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
            })
            .unwrap_or_default(),
    };
    (comentarios, imagens)
}

// ffmpeg ------------------------------------------------------------------------------------------

/// Grava `destino` (FLAC) pelo ffmpeg a partir de `fonte`; `trecho` em segundos (início, fim).
fn ffmpeg_para_flac(
    c: &Ctx<'_>,
    fonte: &Path,
    destino: &Path,
    trecho: Option<(f64, Option<f64>)>,
    tags: Option<&[(String, String)]>,
) -> Result<(), ErroRegravar> {
    let Some(rodar) = c.op.ffmpeg.as_ref() else {
        return Err(ErroRegravar::Falhou("precisa do ffmpeg para este formato".into()));
    };
    let dsd = DSD.contains(&extensao(fonte).as_str());
    let parcial = flac::parcial_de(destino);
    let os = |s: &str| OsString::from(s);
    let montar = |sem_soxr: bool| {
        let mut a: Vec<OsString> = vec![os("-y"), os("-i"), fonte.as_os_str().to_owned()];
        if let Some((ini, fim)) = trecho {
            // depois do -i: corte exato na amostra
            a.extend([os("-ss"), os(&format!("{ini:.6}"))]);
            if let Some(f) = fim {
                a.extend([os("-to"), os(&format!("{f:.6}"))]);
            }
        }
        a.extend([
            os("-map"),
            os("0:a:0"),
            os("-map_metadata"),
            os(if tags.is_some() { "-1" } else { "0" }),
        ]);
        if tags.is_none() {
            a.extend([
                os("-map"),
                os("0:v?"),
                os("-c:v"),
                os("copy"),
                os("-disposition:v"),
                os("attached_pic"),
            ]);
        }
        if dsd {
            let filtro = if sem_soxr {
                "aresample=88200"
            } else {
                "aresample=88200:resampler=soxr:precision=28"
            };
            a.extend([
                os("-af"),
                os(filtro),
                os("-sample_fmt"),
                os("s32"),
                os("-bits_per_raw_sample"),
                os("24"),
            ]);
        }
        for (k, v) in tags.unwrap_or_default() {
            if !v.is_empty() {
                a.extend([os("-metadata"), os(&format!("{k}={v}"))]);
            }
        }
        a.extend([
            os("-c:a"),
            os("flac"),
            os("-compression_level"),
            os("8"),
            parcial.as_os_str().to_owned(),
        ]);
        a
    };
    let tentativa = |sem_soxr: bool| -> Result<(i32, String), ErroRegravar> {
        match rodar(&montar(sem_soxr), c.cancelar) {
            Ok(r) => Ok(r),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => Err(ErroRegravar::Cancelado),
            Err(e) => Err(ErroRegravar::Falhou(e.to_string())),
        }
    };
    let limpar = || {
        let _ = std::fs::remove_file(&parcial);
    };
    let (mut codigo, mut err) = tentativa(false).inspect_err(|_| limpar())?;
    if codigo != 0 && dsd && err.contains("soxr") {
        // ffmpeg sem libsoxr: o reamostrador padrão também serve
        limpar();
        (codigo, err) = tentativa(true).inspect_err(|_| limpar())?;
    }
    let tamanho = std::fs::metadata(&parcial).map_or(0, |m| m.len());
    if codigo != 0 || tamanho == 0 {
        limpar();
        let linha = crate::ffmpeg::linha_de_erro(&err);
        return Err(ErroRegravar::Falhou(if linha.is_empty() {
            format!("ffmpeg saiu com código {codigo}")
        } else {
            linha
        }));
    }
    std::fs::rename(&parcial, destino).inspect_err(|_| limpar())?;
    Ok(())
}

// cue -----------------------------------------------------------------------------------------------

/// A imagem abre por dentro, sem perdas, em até 24 bits?
fn le_por_dentro(p: &Path) -> bool {
    POR_DENTRO.contains(&extensao(p).as_str())
        && Decodificador::abrir(p).is_ok_and(|d| d.bits.is_some_and(|b| (4..=24).contains(&b)))
}

fn tags_da_faixa(cue: &Cue, i: usize) -> Vec<(String, String)> {
    let f = &cue.faixas[i];
    let artista = if f.interprete.is_empty() {
        &cue.interprete
    } else {
        &f.interprete
    };
    vec![
        ("TITLE".into(), f.titulo.clone()),
        ("ARTIST".into(), artista.clone()),
        ("ALBUMARTIST".into(), cue.interprete.clone()),
        ("ALBUM".into(), cue.titulo.clone()),
        ("DATE".into(), cue.data.clone()),
        ("GENRE".into(), cue.genero.clone()),
        ("TRACKNUMBER".into(), f.numero.to_string()),
        ("TRACKTOTAL".into(), cue.faixas.len().to_string()),
    ]
}

/// Divide a imagem lendo uma vez só, do começo ao fim: cada amostra vai para a faixa em que cai.
fn dividir_por_dentro(c: &Ctx<'_>, imagem: &Path, cue: &Cue, saidas: &[PathBuf]) -> Result<(), ErroRegravar> {
    let mut dec = Decodificador::abrir(imagem).map_err(|e| ErroRegravar::Falhou(e.to_string()))?;
    let bits = dec
        .bits
        .ok_or_else(|| ErroRegravar::Falhou("a imagem não é sem perdas".into()))?;
    let canais = dec.canais.max(1);
    let inicios: Vec<u64> = cue.faixas.iter().map(|f| f.inicio_em(dec.taxa)).collect();
    if inicios.windows(2).any(|w| w[1] <= w[0]) {
        return Err(ErroRegravar::Falhou("os tempos do cue não estão em ordem".into()));
    }
    if let (Some(total), Some(&ultimo)) = (dec.quadros_total, inicios.last())
        && ultimo >= total
    {
        return Err(ErroRegravar::Falhou("o cue passa do fim da imagem".into()));
    }
    let mut atual: Option<(usize, Option<EscritorFlac>)> = None;
    let mut pos = 0u64;
    let mut buf = Vec::new();
    loop {
        if c.cancelar.load(Ordering::Relaxed) {
            return Err(ErroRegravar::Cancelado);
        }
        buf.clear();
        let n = dec
            .ler_inteiro(&mut buf)
            .map_err(|e| ErroRegravar::Falhou(e.to_string()))?;
        if n == 0 {
            break;
        }
        let mut q = 0usize;
        while q < n {
            let agora = pos + q as u64;
            // em que faixa cai esta amostra (antes da primeira: fora, como no Python)
            let faixa = inicios.iter().rposition(|&s| s <= agora);
            let Some(i) = faixa else {
                let ate = (inicios[0] - agora).min((n - q) as u64) as usize;
                q += ate;
                continue;
            };
            if atual.as_ref().map(|a| a.0) != Some(i) {
                if let Some((_, Some(w))) = atual.take() {
                    w.terminar()?;
                }
                // pronta de uma tentativa anterior: só pula as amostras
                let w = if saidas[i].is_file() {
                    None
                } else {
                    Some(EscritorFlac::novo(
                        &saidas[i],
                        dec.taxa,
                        canais,
                        bits,
                        &tags_da_faixa(cue, i),
                        &[],
                    )?)
                };
                atual = Some((i, w));
            }
            let fim_faixa = inicios.get(i + 1).copied().unwrap_or(u64::MAX);
            let ate = ((fim_faixa - agora).min((n - q) as u64)) as usize;
            if let Some((_, Some(w))) = atual.as_mut() {
                w.escrever(&buf[q * canais..(q + ate) * canais])?;
            }
            q += ate;
        }
        pos += n as u64;
    }
    match atual {
        Some((i, w)) if i + 1 == saidas.len() => {
            if let Some(w) = w {
                w.terminar()?;
            }
            Ok(())
        }
        _ => Err(ErroRegravar::Falhou("a imagem acabou antes da última faixa".into())),
    }
}

/// Devolve as imagens que NÃO foram divididas (falha ou cancelamento): ficam como estão.
fn dividir_cues(c: &mut Ctx<'_>) -> HashSet<PathBuf> {
    let mut mantidas = HashSet::new();
    let mut cues: Vec<PathBuf> = walkdir::WalkDir::new(c.album)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .filter(|p| extensao(p) == "cue")
        .collect();
    cues.sort();
    for caminho in cues {
        if dentro_de_trabalho(c, &caminho) {
            continue;
        }
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut folha = match cue::ler(&caminho) {
            Ok(f) => f,
            Err(e) => {
                c.rel.problemas.push(format!("{nome}: {e}"));
                continue;
            }
        };
        let Some(imagem) = cue::imagem_de(&caminho, &folha) else {
            continue; // cue de faixas já separadas (ou sem imagem): nada a fazer
        };
        folha.faixas.sort_by_key(|f| f.numero);
        let pasta = caminho.parent().unwrap_or(c.album);
        let saidas: Vec<PathBuf> = folha
            .faixas
            .iter()
            .map(|f| {
                let titulo = if f.titulo.trim().is_empty() {
                    format!("Faixa {}", f.numero)
                } else {
                    f.titulo.clone()
                };
                pasta.join(format!("{:02} - {}.flac", f.numero, limpar_nome(&titulo)))
            })
            .collect();
        let r = if le_por_dentro(&imagem) {
            dividir_por_dentro(c, &imagem, &folha, &saidas)
        } else {
            let mut r = Ok(());
            for (i, f) in folha.faixas.iter().enumerate() {
                if saidas[i].is_file() {
                    continue;
                }
                let fim = folha.faixas.get(i + 1).map(|p| p.inicio_s());
                r = ffmpeg_para_flac(
                    c,
                    &imagem,
                    &saidas[i],
                    Some((f.inicio_s(), fim)),
                    Some(&tags_da_faixa(&folha, i)),
                );
                if r.is_err() {
                    break;
                }
            }
            r
        };
        if let Err(e) = r {
            for s in &saidas {
                // não deixa o álbum pela metade
                let _ = std::fs::remove_file(s);
                let _ = std::fs::remove_file(flac::parcial_de(s));
            }
            if !matches!(e, ErroRegravar::Cancelado) {
                c.rel.problemas.push(format!("{nome}: não consegui dividir ({e})"));
            }
            mantidas.insert(imagem);
            continue;
        }
        for p in [&imagem, &caminho] {
            if let Err(e) = deixar_de_lado(c, p) {
                c.rel
                    .problemas
                    .push(format!("{}: não consegui guardar o original ({e})", p.display()));
            }
        }
        c.rel.cues.push(nome);
    }
    mantidas
}

// sem perdas → FLAC -----------------------------------------------------------------------------

fn para_flac(c: &mut Ctx<'_>, faixas: Option<&[PathBuf]>, pular: &HashSet<PathBuf>) -> HashMap<PathBuf, PathBuf> {
    let mut trocados = HashMap::new();
    let candidatos: Vec<PathBuf> = match faixas {
        Some(f) => f.to_vec(),
        None => {
            let mut v: Vec<PathBuf> = walkdir::WalkDir::new(c.album)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|e| e.file_type().is_file())
                .map(walkdir::DirEntry::into_path)
                .collect();
            v.sort();
            v
        }
    };
    for fonte in candidatos {
        let ext = extensao(&fonte);
        if !fonte.is_file()
            || !PARA_FLAC.contains(&ext.as_str())
            || dentro_de_trabalho(c, &fonte)
            || pular.contains(&fonte)
        {
            continue;
        }
        if c.cancelar.load(Ordering::Relaxed) {
            break;
        }
        let por_dentro = le_por_dentro(&fonte);
        if (ext == "m4a" || ext == "alac") && !por_dentro {
            continue; // AAC em .m4a é com perdas: fica como está
        }
        let mut destino = fonte.with_extension("flac");
        if destino.exists() {
            let stem = fonte
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            destino = fonte.with_file_name(format!("{stem} ({ext}).flac"));
        }
        let r = if por_dentro {
            let (comentarios, imagens) = tags_da_fonte(&fonte);
            flac::regravar(&fonte, &destino, &comentarios, &imagens, c.cancelar).map(|_| ())
        } else {
            ffmpeg_para_flac(c, &fonte, &destino, None, None)
        };
        let nome = fonte
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match r {
            Ok(()) => {
                if let Err(e) = deixar_de_lado(c, &fonte) {
                    c.rel
                        .problemas
                        .push(format!("{nome}: não consegui guardar o original ({e})"));
                }
                let novo = destino
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                c.rel.convertidos.push(format!("{nome} → {novo}"));
                trocados.insert(fonte, destino);
            }
            Err(ErroRegravar::Cancelado) => break,
            Err(e) => c.rel.problemas.push(format!("{nome}: não converti para FLAC ({e})")),
        }
    }
    trocados
}

// discos e gêneros --------------------------------------------------------------------------------

/// "CD1", "Disc 2", "disco_03", "DVD 1 - Extras" → o número do disco.
pub fn disco_da_pasta(nome: &str) -> Option<u32> {
    let baixo = nome.to_lowercase();
    for prefixo in ["disco", "disc", "disk", "dvd", "cd"] {
        let Some(resto) = baixo.strip_prefix(prefixo) else {
            continue;
        };
        let resto = resto.trim_start();
        let resto = resto.strip_prefix(['-', '_', '.']).unwrap_or(resto).trim_start();
        let digitos: String = resto.chars().take_while(char::is_ascii_digit).collect();
        if digitos.is_empty() || digitos.len() > 2 {
            continue;
        }
        // fim de palavra depois do número (como o \b do Python)
        let depois = resto[digitos.len()..].chars().next();
        if depois.is_some_and(|ch| ch.is_alphanumeric() || ch == '_') {
            continue;
        }
        return digitos.parse().ok();
    }
    None
}

fn numeros_de_disco(c: &mut Ctx<'_>, atuais: &[PathBuf]) {
    let mut discos: Vec<(&PathBuf, u32)> = Vec::new();
    for f in atuais {
        let Ok(rel) = f.strip_prefix(c.album) else { continue };
        let pastas = rel
            .parent()
            .map(|p| p.components().collect::<Vec<_>>())
            .unwrap_or_default();
        if let Some(n) = pastas
            .iter()
            .find_map(|p| disco_da_pasta(&p.as_os_str().to_string_lossy()))
        {
            discos.push((f, n));
        }
    }
    let Some(total) = discos.iter().map(|d| d.1).max() else {
        return;
    };
    c.rel.discos = discos.iter().map(|d| d.1).collect::<HashSet<_>>().len();
    for (f, n) in discos {
        if extensao(f) != "flac" {
            continue;
        }
        let r = flac_comentario::editar(f, |e| {
            if !flac_comentario::valores(e, "DISCNUMBER").is_empty() {
                return false;
            }
            flac_comentario::trocar(e, "DISCNUMBER", &[n.to_string()]);
            flac_comentario::trocar(e, "TOTALDISCS", &[total.to_string()]);
            true
        });
        if let Err(e) = r {
            c.rel
                .problemas
                .push(format!("{}: não gravei o disco ({e})", f.display()));
        }
    }
}

fn normalizar_generos(c: &mut Ctx<'_>, atuais: &[PathBuf]) {
    for f in atuais {
        if extensao(f) != "flac" {
            continue;
        }
        let mut mudou = None;
        let r = flac_comentario::editar(f, |e| {
            let antes = flac_comentario::valores(e, "GENRE");
            if antes.is_empty() {
                return false;
            }
            let depois = core_library::generos::normalizar(&antes);
            if depois == antes {
                return false;
            }
            flac_comentario::trocar(e, "GENRE", &depois);
            mudou = Some((antes.join(" / "), depois.join(" / ")));
            true
        });
        match r {
            Ok(_) => {
                if let Some((a, d)) = mudou {
                    c.rel.generos.insert(a, d);
                }
            }
            Err(e) => c
                .rel
                .problemas
                .push(format!("{}: não normalizei o gênero ({e})", f.display())),
        }
    }
}

/// Organiza o álbum em `album` (já na coleção). `faixas`: pedido de faixas soltas (só elas; sem cue nem
/// discos). Devolve o relatório e {arquivo antigo: FLAC novo} das conversões.
pub fn organizar(
    album: &Path,
    colecao: &Path,
    id: &str,
    faixas: Option<&[PathBuf]>,
    op: &Opcoes,
    cancelar: &AtomicBool,
) -> (Relatorio, HashMap<PathBuf, PathBuf>) {
    let mut c = Ctx {
        album,
        colecao,
        id,
        op,
        cancelar,
        rel: Relatorio::default(),
    };
    let mut trocados = HashMap::new();
    if op.arquivos {
        let mantidas = if faixas.is_none() {
            dividir_cues(&mut c)
        } else {
            HashSet::new()
        };
        trocados = para_flac(&mut c, faixas, &mantidas);
    }
    let atuais: Vec<PathBuf> = match faixas {
        Some(f) => f
            .iter()
            .map(|p| trocados.get(p).cloned().unwrap_or_else(|| p.clone()))
            .collect(),
        None => arquivos::audio_em(album),
    };
    if faixas.is_none() {
        numeros_de_disco(&mut c, &atuais);
    }
    if op.generos {
        normalizar_generos(&mut c, &atuais);
    }
    (c.rel, trocados)
}

#[cfg(test)]
mod testes {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::testes_comuns::{Tmp, aiff, gravar_flac, wav};

    const CUE: &str = "REM GENRE \"Indie Rock\"\nREM DATE 1999\nPERFORMER \"Banda Teste\"\nTITLE \"Disco Inteiro\"\n\
FILE \"{image}\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Primeira\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n\
    TITLE \"Segunda: a volta?\"\n    PERFORMER \"Convidado\"\n    INDEX 00 00:01:50\n    INDEX 01 00:02:00\n\
  TRACK 03 AUDIO\n    TITLE \"Terceira\"\n    INDEX 01 00:03:37\n";

    fn seno(segundos: f64) -> Vec<i32> {
        let n = (segundos * 44_100.0) as usize;
        (0..n)
            .flat_map(|i| {
                let v = ((i as f64 / 44_100.0 * 330.0 * std::f64::consts::TAU).sin() * 9000.0) as i32 + (i % 5) as i32;
                [v, -v]
            })
            .collect()
    }

    fn sem_ffmpeg() -> Opcoes {
        Opcoes {
            arquivos: true,
            generos: true,
            ffmpeg: None,
        }
    }

    fn nomes(d: &Path, ext: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(ext))
            .collect();
        v.sort();
        v
    }

    fn amostras(p: &Path) -> Vec<i32> {
        let mut d = Decodificador::abrir(p).unwrap();
        let mut v = Vec::new();
        while d.ler_inteiro(&mut v).unwrap() > 0 {}
        v
    }

    fn tag(p: &Path, k: &str) -> Vec<String> {
        flac_comentario::valores(&flac_comentario::ler(p).unwrap(), k)
    }

    #[test]
    fn divide_cue_com_tags_e_guarda_o_original() {
        let t = Tmp::new("org-cue");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        let img = seno(5.0);
        wav(&album.join("disco.wav"), 44_100, 2, 16, &img);
        std::fs::write(album.join("disco.cue"), CUE.replace("{image}", "disco.wav")).unwrap();
        let nada = AtomicBool::new(false);
        let (rel, _) = organizar(&album, &colecao, "r1", None, &sem_ffmpeg(), &nada);
        assert_eq!(
            nomes(&album, ".flac"),
            ["01 - Primeira.flac", "02 - Segunda_ a volta.flac", "03 - Terceira.flac"]
        );
        assert_eq!(rel.cues, ["disco.cue"]);
        assert!(rel.problemas.is_empty(), "{:?}", rel.problemas);
        // os cortes caem na amostra exata e juntas as faixas são a imagem inteira
        let faixas: Vec<Vec<i32>> = nomes(&album, ".flac")
            .iter()
            .map(|n| amostras(&album.join(n)))
            .collect();
        assert_eq!(faixas[0].len() / 2, 2 * 44_100);
        assert_eq!(faixas[2].len() / 2, 5 * 44_100 - (3 * 44_100 + 37 * 588));
        assert_eq!(faixas.concat(), img);
        assert!(!album.join("disco.wav").exists());
        let guardado = colecao.join(SUBSTITUIDOS).join("Album (r1)");
        assert!(guardado.join("disco.wav").exists() && guardado.join("disco.cue").exists());
        let f2 = album.join("02 - Segunda_ a volta.flac");
        assert_eq!(tag(&f2, "TITLE"), ["Segunda: a volta?"]);
        assert_eq!(tag(&f2, "ARTIST"), ["Convidado"]);
        assert_eq!(tag(&f2, "ALBUMARTIST"), ["Banda Teste"]);
        assert_eq!(tag(&f2, "ALBUM"), ["Disco Inteiro"]);
        assert_eq!(tag(&f2, "TRACKNUMBER"), ["2"]);
        assert_eq!(tag(&f2, "GENRE"), ["Alternative"], "cue \"Indie Rock\" → mapa");
        assert_eq!(rel.resumo(), "1 cue dividido(s), gêneros normalizados");
        // de novo: nada a fazer (idempotente)
        let (de_novo, _) = organizar(&album, &colecao, "r1", None, &sem_ffmpeg(), &nada);
        assert!(de_novo.cues.is_empty() && !de_novo.mudou());
    }

    #[test]
    fn cue_de_faixas_ja_separadas_e_ignorado() {
        let t = Tmp::new("org-sep");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        crate::testes_comuns::flac(&album.join("01.flac"), 0.2);
        std::fs::write(
            album.join("x.cue"),
            "FILE \"01.flac\" WAVE\n  TRACK 01 AUDIO\nFILE \"02.flac\" WAVE\n  TRACK 02 AUDIO\n",
        )
        .unwrap();
        let (rel, _) = organizar(&album, &colecao, "r1", None, &sem_ffmpeg(), &AtomicBool::new(false));
        assert!(rel.cues.is_empty());
        assert!(album.join("x.cue").exists());
    }

    #[test]
    fn wav_e_aiff_viram_flac_por_dentro_com_as_tags() {
        let t = Tmp::new("org-wav");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        let a = seno(0.5);
        wav(&album.join("01.wav"), 44_100, 2, 16, &a);
        aiff(&album.join("02.aiff"), 44_100, 2, &a);
        // já existe um 03.flac: o convertido ganha outro nome
        wav(&album.join("03.wav"), 44_100, 2, 16, &a);
        gravar_flac(&album.join("03.flac"), &a, &[]);
        let (rel, trocados) = organizar(&album, &colecao, "r2", None, &sem_ffmpeg(), &AtomicBool::new(false));
        assert_eq!(
            nomes(&album, ".flac"),
            ["01.flac", "02.flac", "03 (wav).flac", "03.flac"]
        );
        assert_eq!(rel.convertidos.len(), 3, "{:?}", rel.problemas);
        assert_eq!(trocados.len(), 3);
        assert_eq!(amostras(&album.join("02.flac")), a, "AIFF chega idêntico");
        assert!(colecao.join(SUBSTITUIDOS).join("Album (r2)").join("01.wav").exists());
        assert!(!album.join("01.wav").exists());
    }

    #[test]
    fn com_ffmpeg_wavpack_e_alac_viram_flac_e_aac_fica() {
        let Some(exe) = crate::ffmpeg::achar() else { return };
        let t = Tmp::new("org-ff");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        let a = seno(1.0);
        let w = wav(&t.0.join("fonte.wav"), 44_100, 2, 16, &a);
        std::fs::create_dir_all(&album).unwrap();
        let nada = AtomicBool::new(false);
        let ff = |args: &[&str]| {
            let mut v: Vec<std::ffi::OsString> = vec!["-y".into(), "-i".into(), w.clone().into()];
            v.extend(args.iter().map(Into::into));
            let a: Vec<&OsStr> = v.iter().map(OsString::as_os_str).collect();
            assert_eq!(crate::ffmpeg::rodar(&exe, &a, &nada).unwrap().0, 0);
        };
        ff(&[album.join("02.wv").to_str().unwrap()]);
        ff(&["-c:a", "alac", album.join("04.m4a").to_str().unwrap()]);
        ff(&["-c:a", "aac", "-b:a", "128k", album.join("05.m4a").to_str().unwrap()]);
        let (rel, trocados) = organizar(&album, &colecao, "r2", None, &Opcoes::default(), &nada);
        assert_eq!(nomes(&album, ".flac"), ["02.flac", "04.flac"], "{:?}", rel.problemas);
        assert!(album.join("05.m4a").exists(), "AAC não vira \"FLAC\"");
        assert_eq!(trocados.len(), 2);
        assert_eq!(amostras(&album.join("02.flac")), a, "WavPack pelo ffmpeg, sem perdas");
        assert_eq!(amostras(&album.join("04.flac")), a, "ALAC por dentro, sem perdas");
        assert!(colecao.join(SUBSTITUIDOS).join("Album (r2)").join("02.wv").exists());
    }

    type Chamadas = Arc<Mutex<Vec<Vec<String>>>>;

    /// ffmpeg de mentira: anota a linha de comando e grava `x` na saída (ou falha quando `falhar` diz).
    fn ffmpeg_falso(falhar: fn(&str) -> bool) -> (Opcoes, Chamadas) {
        let chamadas: Chamadas = Arc::default();
        let c2 = Arc::clone(&chamadas);
        let f: Ffmpeg = Box::new(move |args, _| {
            let v: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
            let saida = v.last().unwrap().clone();
            c2.lock().unwrap().push(v);
            if falhar(&saida) {
                return Ok((1, "erro de teste".into()));
            }
            std::fs::write(saida, b"flac").unwrap();
            Ok((0, String::new()))
        });
        (
            Opcoes {
                arquivos: true,
                generos: false,
                ffmpeg: Some(f),
            },
            chamadas,
        )
    }

    #[test]
    fn dsd_vira_flac_24_88_pelo_ffmpeg() {
        let t = Tmp::new("org-dsd");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("01.dsf"), b"dsd").unwrap();
        let (op, chamadas) = ffmpeg_falso(|_| false);
        let (rel, _) = organizar(&album, &colecao, "r3", None, &op, &AtomicBool::new(false));
        let cmd = chamadas.lock().unwrap()[0].join(" ");
        assert!(cmd.contains("aresample=88200"), "{cmd}");
        assert!(cmd.contains("-bits_per_raw_sample 24"), "{cmd}");
        assert!(album.join("01.flac").exists());
        assert_eq!(rel.convertidos, ["01.dsf → 01.flac"]);
    }

    #[test]
    fn sem_ffmpeg_ape_fica_com_aviso() {
        let t = Tmp::new("org-noff");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("01.ape"), b"ape").unwrap();
        let (rel, _) = organizar(&album, &colecao, "r", None, &sem_ffmpeg(), &AtomicBool::new(false));
        assert!(album.join("01.ape").exists());
        assert!(rel.problemas[0].contains("ffmpeg"), "{:?}", rel.problemas);
    }

    #[test]
    fn falha_no_cue_nao_deixa_metade() {
        let t = Tmp::new("org-falha");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        std::fs::create_dir_all(&album).unwrap();
        // imagem que só o ffmpeg lê
        std::fs::write(album.join("disco.ape"), b"ape").unwrap();
        std::fs::write(album.join("disco.cue"), CUE.replace("{image}", "disco.ape")).unwrap();
        let (op, _) = ffmpeg_falso(|saida| saida.contains("02 - "));
        let (rel, _) = organizar(&album, &colecao, "r4", None, &op, &AtomicBool::new(false));
        assert!(nomes(&album, ".flac").is_empty(), "{:?}", nomes(&album, ".flac"));
        assert!(album.join("disco.ape").exists());
        assert!(!rel.problemas.is_empty());
        assert!(
            rel.convertidos.is_empty(),
            "a imagem que não dividiu não é convertida inteira"
        );
    }

    #[test]
    fn cancelar_no_meio_do_cue_nao_deixa_nada() {
        let t = Tmp::new("org-cancel");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        wav(&album.join("disco.wav"), 44_100, 2, 16, &seno(5.0));
        std::fs::write(album.join("disco.cue"), CUE.replace("{image}", "disco.wav")).unwrap();
        let (rel, _) = organizar(&album, &colecao, "r", None, &sem_ffmpeg(), &AtomicBool::new(true));
        assert!(nomes(&album, ".flac").is_empty());
        assert!(album.join("disco.wav").exists() && album.join("disco.cue").exists());
        assert!(rel.problemas.is_empty(), "cancelar não é problema");
    }

    #[test]
    fn multidisco_e_generos() {
        let t = Tmp::new("org-disco");
        let colecao = t.0.join("flacs");
        let album = colecao.join("Album");
        let a = seno(0.2);
        gravar_flac(
            &album.join("CD1").join("01.flac"),
            &a,
            &[("GENRE", "Indie Rock"), ("GENRE", "Vocal"), ("TRACKNUMBER", "01")],
        );
        gravar_flac(&album.join("Disc 2").join("01.flac"), &a, &[]);
        gravar_flac(&album.join("Disco 3").join("01.flac"), &a, &[("DISCNUMBER", "7")]);
        let (rel, _) = organizar(&album, &colecao, "r5", None, &sem_ffmpeg(), &AtomicBool::new(false));
        assert_eq!(rel.discos, 3);
        assert_eq!(tag(&album.join("Disc 2").join("01.flac"), "DISCNUMBER"), ["2"]);
        assert_eq!(tag(&album.join("CD1").join("01.flac"), "TOTALDISCS"), ["3"]);
        assert_eq!(
            tag(&album.join("Disco 3").join("01.flac"), "DISCNUMBER"),
            ["7"],
            "a tag que existe fica"
        );
        let cd1 = album.join("CD1").join("01.flac");
        assert_eq!(tag(&cd1, "GENRE"), ["Alternative"]);
        assert_eq!(
            tag(&cd1, "TRACKNUMBER"),
            ["01"],
            "o resto do comentário fica byte a byte"
        );
        assert_eq!(
            rel.generos,
            BTreeMap::from([("Indie Rock / Vocal".into(), "Alternative".into())])
        );
        assert_eq!(amostras(&cd1), a, "o áudio não muda");
    }

    #[test]
    fn faixas_soltas_so_elas() {
        let t = Tmp::new("org-soltas");
        let colecao = t.0.join("flacs");
        let a = seno(0.2);
        let um = wav(&colecao.join("um.wav"), 44_100, 2, 16, &a);
        let outro = wav(&colecao.join("outro.wav"), 44_100, 2, 16, &a);
        let (rel, trocados) = organizar(
            &colecao,
            &colecao,
            "r6",
            Some(std::slice::from_ref(&um)),
            &sem_ffmpeg(),
            &AtomicBool::new(false),
        );
        assert_eq!(trocados.get(&um), Some(&colecao.join("um.flac")));
        assert!(outro.exists(), "o que não é do pedido fica");
        assert!(colecao.join(SUBSTITUIDOS).join("avulsas (r6)").join("um.wav").exists());
        assert_eq!(rel.convertidos.len(), 1);
    }

    #[test]
    fn pastas_de_disco() {
        for (n, d) in [
            ("CD1", Some(1)),
            ("Disc 2", Some(2)),
            ("disco_03", Some(3)),
            ("DVD 1 - Extras", Some(1)),
            ("cd-12", Some(12)),
        ] {
            assert_eq!(disco_da_pasta(n), d, "{n}");
        }
        for n in ["Discography", "CD12a", "Disco", "Extras", "cd 123"] {
            assert_eq!(disco_da_pasta(n), None, "{n}");
        }
    }
}
