//! Varredura incremental de uma pasta da coleção.
//!
//! Anda pela pasta (ou só por um pedaço dela, quando o observador avisa uma mudança), compara
//! tamanho e data de cada arquivo com o que o banco já tem, lê em paralelo só o que é novo ou
//! mudou, grava em lotes e tira do banco o que sumiu do disco. Faixas que o usuário removeu da
//! coleção não voltam.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_store::{Assinatura, Banco, Capa, Extra, Faixa};
use rayon::prelude::*;
use walkdir::WalkDir;

use crate::agrupar::{SEPARADORES_PADRAO, chave_album, chave_album2, chave_album3, chave_artistas};
use crate::capas;
use crate::delimitado::de_delimitado;
use crate::tags::{self, e_audio};

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    #[error("banco: {0}")]
    Banco(#[from] core_store::Erro),
}

#[derive(Debug, Clone)]
pub struct Opcoes {
    /// Onde as capas e miniaturas ficam guardadas.
    pub dir_capas: PathBuf,
    /// Separadores de artista (Dopamine: `[feat.][ft.]`).
    pub separadores: Vec<String>,
    /// Nomes que nunca se separam, mesmo contendo um separador.
    pub excecoes: Vec<String>,
    /// Faixas por transação; também o ritmo dos avisos de progresso.
    pub lote: usize,
    /// Relê as etiquetas de todos os arquivos, mesmo os que não mudaram (Auxio: "rescan").
    pub reler_tudo: bool,
}

impl Opcoes {
    pub fn new(dir_capas: impl Into<PathBuf>) -> Self {
        Self {
            dir_capas: dir_capas.into(),
            separadores: SEPARADORES_PADRAO.iter().map(|s| (*s).to_owned()).collect(),
            excecoes: Vec::new(),
            lote: 256,
            reler_tudo: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fase {
    /// Andando pelas pastas; `total` ainda é desconhecido.
    Listando,
    /// Lendo tags e capas.
    Lendo,
    Concluida,
}

#[derive(Debug, Clone, Copy)]
pub struct Progresso {
    pub fase: Fase,
    pub feitos: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relatorio {
    /// Arquivos de áudio achados no disco (dentro do escopo).
    pub encontrados: usize,
    pub novos: usize,
    pub alterados: usize,
    pub inalterados: usize,
    pub removidos: usize,
    /// Pulados por terem sido tirados da coleção pelo usuário.
    pub ignorados: usize,
    pub erros_leitura: usize,
    pub capas_embutidas: usize,
    pub capas_da_pasta: usize,
    pub sem_capa: usize,
    /// Pastas ou arquivos que o sistema não deixou ler.
    pub inacessiveis: usize,
    /// Encartes, scans, .cue, .log e textos achados nas pastas.
    pub extras: usize,
    pub duracao: Duration,
}

/// Que tipo de extra é um arquivo da pasta, se for um.
fn tipo_extra(p: &Path) -> Option<&'static str> {
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "pdf" => "encarte",
        "jpg" | "jpeg" | "png" | "webp" | "tif" | "tiff" | "bmp" | "gif" => "imagem",
        "cue" => "cue",
        "log" => "log",
        "txt" | "nfo" | "md" | "accurip" => "texto",
        _ => return None,
    })
}

struct Achado {
    caminho: PathBuf,
    assinatura: Assinatura,
    criado_ns: i64,
}

fn ns(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64)
}

/// Lista a árvore: arquivos de áudio com a assinatura, e o nome de todos os arquivos de cada
/// pasta (para achar a capa externa sem listar a pasta de novo).
fn listar(inicio: &Path, rel: &mut Relatorio) -> (Vec<Achado>, HashMap<PathBuf, Vec<String>>, Vec<Extra>) {
    let mut audio = Vec::new();
    let mut extras = Vec::new();
    let mut por_pasta: HashMap<PathBuf, Vec<String>> = HashMap::new();
    // pastas ocultas (`.audiophile/versoes` da sincronização, `.stversions`, `.Trash`…) não são coleção:
    // as versões guardadas apareciam como álbuns repetidos (retorno 1.0)
    let visivel = |e: &walkdir::DirEntry| {
        e.depth() == 0 || !e.file_type().is_dir() || !e.file_name().to_string_lossy().starts_with('.')
    };
    for e in WalkDir::new(inicio).follow_links(false).into_iter().filter_entry(visivel) {
        let e = match e {
            Ok(e) => e,
            Err(_) => {
                // a raiz do escopo pode não existir mais (pasta apagada): isso não é erro
                if inicio.exists() {
                    rel.inacessiveis += 1;
                }
                continue;
            }
        };
        if !e.file_type().is_file() {
            continue;
        }
        let p = e.path();
        if let Some(pai) = p.parent() {
            por_pasta
                .entry(pai.to_path_buf())
                .or_default()
                .push(e.file_name().to_string_lossy().into_owned());
        }
        if !e_audio(p) {
            if let (Some(tipo), Ok(m)) = (tipo_extra(p), e.metadata()) {
                extras.push(Extra {
                    caminho: p.to_string_lossy().into_owned(),
                    diretorio: p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
                    tipo: tipo.to_owned(),
                    tamanho: m.len(),
                    modificado_ns: ns(m.modified()),
                });
            }
            continue;
        }
        match e.metadata() {
            Ok(m) => audio.push(Achado {
                caminho: p.to_path_buf(),
                assinatura: Assinatura {
                    tamanho: m.len(),
                    modificado_ns: ns(m.modified()),
                },
                criado_ns: ns(m.created()),
            }),
            Err(_) => rel.inacessiveis += 1,
        }
    }
    (audio, por_pasta, extras)
}

#[derive(Default)]
struct CacheCapas {
    /// capa externa por arquivo de imagem (várias faixas da mesma pasta usam a mesma)
    externas: Mutex<HashMap<PathBuf, Option<Capa>>>,
}

impl CacheCapas {
    fn externa(&self, dir_capas: &Path, arquivo: &Path) -> Option<Capa> {
        if let Some(c) = self.externas.lock().unwrap().get(arquivo) {
            return c.clone();
        }
        let capa = std::fs::read(arquivo)
            .ok()
            .and_then(|b| capas::guardar(dir_capas, &b).ok());
        self.externas
            .lock()
            .unwrap()
            .insert(arquivo.to_path_buf(), capa.clone());
        capa
    }
}

fn montar(a: &Achado, por_pasta: &HashMap<PathBuf, Vec<String>>, op: &Opcoes, cache: &CacheCapas) -> Faixa {
    let lido = tags::ler(&a.caminho);
    let mut f = lido.faixa;
    f.tamanho = a.assinatura.tamanho;
    f.modificado_ns = a.assinatura.modificado_ns;
    f.criado_ns = a.criado_ns;

    let pasta = a.caminho.parent().unwrap_or(Path::new(""));
    if let Some(c) = lido.capa.and_then(|c| capas::guardar(&op.dir_capas, &c.bytes).ok()) {
        f.capa = Some(c);
        f.capa_origem = "embutida".into();
    } else {
        let sem_ext = a.caminho.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
        let externa = por_pasta
            .get(pasta)
            .and_then(|arqs| capas::externa(arqs, &sem_ext))
            .and_then(|nome| cache.externa(&op.dir_capas, &pasta.join(nome)));
        if let Some(c) = externa {
            f.capa = Some(c);
            f.capa_origem = "pasta".into();
        }
    }

    let seps: Vec<&str> = op.separadores.iter().map(String::as_str).collect();
    let exc: Vec<&str> = op.excecoes.iter().map(String::as_str).collect();
    let artistas_album: Vec<String> = de_delimitado(&f.artistas_album);
    f.chave_album = chave_album(&f.album, &artistas_album);
    f.chave_album2 = chave_album2(&f.album);
    f.chave_album3 = chave_album3(&pasta.to_string_lossy());
    f.chave_artistas = chave_artistas(&f.artistas, &seps, &exc);
    f
}

/// Varre `raiz` (a pasta da coleção, já registrada como `pasta_id`). Com `escopo`, só aquele
/// pedaço da árvore é comparado: o que está fora dele fica como está.
pub fn varrer(
    banco: &mut Banco,
    pasta_id: i64,
    raiz: &Path,
    escopo: Option<&Path>,
    op: &Opcoes,
    mut ao_progredir: impl FnMut(Progresso),
) -> Result<Relatorio, Erro> {
    let t0 = Instant::now();
    let mut rel = Relatorio::default();
    let inicio = escopo.filter(|e| e.starts_with(raiz)).unwrap_or(raiz);

    ao_progredir(Progresso {
        fase: Fase::Listando,
        feitos: 0,
        total: 0,
    });
    let (achados, por_pasta, extras) = listar(inicio, &mut rel);
    rel.encontrados = achados.len();
    rel.extras = extras.len();
    banco.gravar_extras(pasta_id, &inicio.to_string_lossy(), &extras)?;

    let mut conhecidas = banco.assinaturas(pasta_id)?;
    conhecidas.retain(|c, _| Path::new(c).starts_with(inicio));
    let removidas = banco.removidas()?;

    let mut vistos = HashSet::with_capacity(achados.len());
    let mut ler: Vec<&Achado> = Vec::new();
    for a in &achados {
        let chave = a.caminho.to_string_lossy().into_owned();
        if removidas.contains(&chave) {
            rel.ignorados += 1;
            continue;
        }
        match conhecidas.get(&chave) {
            Some(s) if *s == a.assinatura && !op.reler_tudo => rel.inalterados += 1,
            Some(_) => {
                rel.alterados += 1;
                ler.push(a);
            }
            None => {
                rel.novos += 1;
                ler.push(a);
            }
        }
        vistos.insert(chave);
    }

    let sumidas: Vec<String> = conhecidas.into_keys().filter(|c| !vistos.contains(c)).collect();
    if !sumidas.is_empty() {
        rel.removidos = banco.apagar_faixas(&sumidas)?;
    }

    let total = ler.len();
    let cache = CacheCapas::default();
    let mut feitos = 0;
    ao_progredir(Progresso {
        fase: Fase::Lendo,
        feitos,
        total,
    });
    for lote in ler.chunks(op.lote.max(1)) {
        let faixas: Vec<Faixa> = lote.par_iter().map(|a| montar(a, &por_pasta, op, &cache)).collect();
        for f in &faixas {
            if !f.leitura_ok {
                rel.erros_leitura += 1;
            }
            match f.capa_origem.as_str() {
                "embutida" => rel.capas_embutidas += 1,
                "pasta" => rel.capas_da_pasta += 1,
                _ => rel.sem_capa += 1,
            }
        }
        banco.gravar_faixas(pasta_id, &faixas)?;
        feitos += faixas.len();
        ao_progredir(Progresso {
            fase: Fase::Lendo,
            feitos,
            total,
        });
    }

    rel.duracao = t0.elapsed();
    ao_progredir(Progresso {
        fase: Fase::Concluida,
        feitos,
        total,
    });
    Ok(rel)
}

#[cfg(test)]
mod testes {
    use std::io::Cursor;

    use lofty::config::WriteOptions;
    use lofty::picture::{Picture, PictureType};
    use lofty::prelude::*;
    use lofty::tag::{Tag, TagType};

    use super::*;

    /// WAV PCM 16 bits mono de `ms` milissegundos de silêncio.
    pub(crate) fn wav(ms: u32) -> Vec<u8> {
        let taxa = 8000u32;
        let dados = taxa * ms / 1000 * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + dados).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&taxa.to_le_bytes());
        v.extend_from_slice(&(taxa * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&dados.to_le_bytes());
        v.resize(v.len() + dados as usize, 0);
        v
    }

    fn png(cor: u8) -> Vec<u8> {
        let mut b = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(40, 40, image::Rgb([cor, 0, 0])))
            .write_to(&mut Cursor::new(&mut b), image::ImageFormat::Png)
            .unwrap();
        b
    }

    fn com_tags(p: &Path, titulo: &str, artista: &str, album: &str, capa: Option<Vec<u8>>) {
        let mut t = Tag::new(TagType::Id3v2);
        t.set_title(titulo.into());
        t.set_artist(artista.into());
        t.set_album(album.into());
        t.set_track(1);
        t.insert_text(ItemKey::AlbumArtist, artista.into());
        t.insert_text(ItemKey::ReplayGainTrackGain, "-7.25 dB".into());
        t.insert_text(ItemKey::Producer, "Rick Rubin".into());
        t.insert_text(ItemKey::MusicBrainzReleaseGroupId, "1234-abcd".into());
        if let Some(c) = capa {
            let mut pic = Picture::from_reader(&mut Cursor::new(c)).unwrap();
            pic.set_pic_type(PictureType::CoverFront);
            t.push_picture(pic);
        }
        t.save_to_path(p, WriteOptions::default()).unwrap();
    }

    #[test]
    fn varredura_incremental_de_ponta_a_ponta() {
        let base = std::env::temp_dir().join(format!("audiophile-varredura-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let raiz = base.join("musica");
        let (a, b) = (raiz.join("Artista A - Disco"), raiz.join("B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        for n in ["01.wav", "02.wav"] {
            std::fs::write(a.join(n), wav(500)).unwrap();
        }
        std::fs::write(a.join("Folder.PNG"), png(200)).unwrap();
        com_tags(&a.join("01.wav"), "Primeira", "Artista A feat. Outra", "Disco", None);
        std::fs::write(b.join("x.wav"), wav(250)).unwrap();
        com_tags(&b.join("x.wav"), "Água", "Fulano", "Bê", Some(png(30)));
        std::fs::write(b.join("quebrado.flac"), b"nada").unwrap();
        std::fs::write(b.join("notas.txt"), b"ignorar").unwrap();

        let mut banco = Banco::em_memoria().unwrap();
        let pid = banco.adicionar_pasta(&raiz.to_string_lossy()).unwrap();
        let op = Opcoes::new(base.join("capas"));
        let mut fases = Vec::new();
        let r = varrer(&mut banco, pid, &raiz, None, &op, |p| fases.push(p.fase)).unwrap();
        assert_eq!((r.encontrados, r.novos, r.erros_leitura), (4, 4, 1));
        assert_eq!((r.capas_embutidas, r.capas_da_pasta, r.sem_capa), (1, 2, 1));
        assert_eq!(r.extras, 2, "Folder.PNG e notas.txt");
        assert_eq!(banco.extras_de(&b.to_string_lossy()).unwrap()[0].tipo, "texto");
        assert_eq!(fases.first(), Some(&Fase::Listando));
        assert_eq!(fases.last(), Some(&Fase::Concluida));

        let achou = banco.buscar("agua", 5).unwrap();
        assert_eq!(achou.len(), 1);
        assert_eq!(achou[0].album, "Bê");
        let primeira = &banco.buscar("primeira", 5).unwrap()[0];
        assert_eq!(primeira.artistas, ";Artista A feat. Outra;");
        let c = banco.contagens().unwrap();
        assert_eq!((c.faixas, c.capas, c.com_erro), (4, 2, 1));

        // de novo: nada muda
        let r = varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap();
        assert_eq!((r.novos, r.alterados, r.inalterados, r.removidos), (0, 0, 4, 0));

        // muda um, apaga outro, e o usuário tira um terceiro da coleção
        std::fs::write(a.join("02.wav"), wav(900)).unwrap();
        std::fs::remove_file(b.join("quebrado.flac")).unwrap();
        let tirar = vec![b.join("x.wav").to_string_lossy().into_owned()];
        banco.remover_da_colecao(&tirar, 1).unwrap();
        let r = varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap();
        assert_eq!((r.alterados, r.removidos, r.ignorados, r.inalterados), (1, 1, 1, 1));
        assert_eq!(banco.contagens().unwrap().faixas, 2);

        // escopo: apagar a pasta A inteira e varrer só ela
        std::fs::remove_dir_all(&a).unwrap();
        let r = varrer(&mut banco, pid, &raiz, Some(&a), &op, |_| {}).unwrap();
        assert_eq!((r.encontrados, r.removidos, r.inacessiveis), (0, 2, 0));
        assert_eq!(banco.contagens().unwrap().faixas, 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn tags_lidas_de_um_wav() {
        let base = std::env::temp_dir().join(format!("audiophile-tagwav-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let p = base.join("t.wav");
        std::fs::write(&p, wav(1000)).unwrap();
        com_tags(&p, " Título ", "AC/DC", "Álbum", Some(png(1)));
        let l = tags::ler(&p);
        assert!(l.faixa.leitura_ok, "{}", l.faixa.leitura_erro);
        assert_eq!(l.faixa.titulo, "Título");
        assert_eq!(l.faixa.album, "Álbum");
        assert_eq!(l.faixa.faixa_numero, 1);
        assert_eq!(l.faixa.rg_faixa_ganho, Some(-7.25));
        assert_eq!((l.faixa.taxa, l.faixa.canais, l.faixa.bits), (8000, 1, 16));
        assert!((990..=1010).contains(&l.faixa.duracao_ms), "{}", l.faixa.duracao_ms);
        assert!(l.capa.is_some());
        assert!(l.faixa.artistas.contains("AC/DC"), "{}", l.faixa.artistas);
        assert_eq!(l.faixa.mb_grupo, "1234-abcd");
        assert_eq!(
            l.faixa.creditos,
            [core_store::Credito {
                papel: "produção".into(),
                nome: "Rick Rubin".into()
            }]
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
