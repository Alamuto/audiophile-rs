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

use core_store::diretorios::DiretorioLembrado;
use core_store::{Assinatura, Banco, Capa, Extra, Faixa};
use rayon::prelude::*;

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
    /// Não lista de novo as pastas cuja data não mudou desde a última varredura (usa o que o banco lembra).
    /// Só o celular liga: lá cada listagem passa pelo FUSE do Android. Os arquivos continuam todos
    /// conferidos (tamanho e data), então etiqueta editada no lugar ainda aparece.
    pub reusar_pastas: bool,
}

impl Opcoes {
    pub fn new(dir_capas: impl Into<PathBuf>) -> Self {
        Self {
            dir_capas: dir_capas.into(),
            separadores: SEPARADORES_PADRAO.iter().map(|s| (*s).to_owned()).collect(),
            excecoes: Vec::new(),
            lote: 256,
            reler_tudo: false,
            reusar_pastas: false,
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
    /// Entradas de playlist que passaram para a cópia que ficou.
    pub religadas: usize,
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
/// `ao_achar` recebe, de 500 em 500, quantos arquivos de áudio já apareceram: numa coleção grande (ou
/// num celular lento) a listagem leva um tempo e a tela mostra que está andando.
fn listar(
    inicio: &Path,
    rel: &mut Relatorio,
    lembradas: Option<&HashMap<String, DiretorioLembrado>>,
    ao_achar: &mut dyn FnMut(usize),
) -> Listagem {
    let mut audio = Vec::new();
    let mut extras = Vec::new();
    let mut por_pasta: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut caminhos_audio: Vec<PathBuf> = Vec::new();
    let mut caminhos_extras: Vec<(PathBuf, &'static str)> = Vec::new();
    let (lista, vistas) = arvore(inicio, lembradas);
    for (p, erro) in lista {
        let Some(p) = p else {
            // a raiz do escopo pode não existir mais (pasta apagada): isso não é erro
            if erro && inicio.exists() {
                rel.inacessiveis += 1;
            }
            continue;
        };
        if let (Some(pai), Some(nome)) = (p.parent(), p.file_name()) {
            por_pasta
                .entry(pai.to_path_buf())
                .or_default()
                .push(nome.to_string_lossy().into_owned());
        }
        if e_audio(&p) {
            caminhos_audio.push(p);
            if caminhos_audio.len().is_multiple_of(500) {
                ao_achar(caminhos_audio.len());
            }
        } else if let Some(tipo) = tipo_extra(&p) {
            caminhos_extras.push((p, tipo));
        }
    }
    // o tamanho e a data de cada arquivo, em paralelo: no Android cada consulta passa pelo FUSE do
    // sistema (que confere a permissão arquivo por arquivo, alguns milissegundos cada); em sequência,
    // 20 mil faixas levavam minutos a cada abertura do app. No PC ajuda em discos de rede.
    let metas_audio = metadados_em_paralelo(&caminhos_audio);
    for (p, m) in caminhos_audio.into_iter().zip(metas_audio) {
        match m {
            Some(m) => audio.push(Achado {
                caminho: p,
                assinatura: Assinatura {
                    tamanho: m.len(),
                    modificado_ns: ns(m.modified()),
                },
                criado_ns: ns(m.created()),
            }),
            None => rel.inacessiveis += 1,
        }
    }
    let so_caminhos: Vec<PathBuf> = caminhos_extras.iter().map(|(p, _)| p.clone()).collect();
    for ((p, tipo), m) in caminhos_extras.into_iter().zip(metadados_em_paralelo(&so_caminhos)) {
        if let Some(m) = m {
            extras.push(Extra {
                caminho: p.to_string_lossy().into_owned(),
                diretorio: p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
                tipo: tipo.to_owned(),
                tamanho: m.len(),
                modificado_ns: ns(m.modified()),
            });
        }
    }
    (audio, por_pasta, extras, vistas)
}

/// Os arquivos comuns sob `inicio` (sem seguir atalhos; `inicio` pode ser um arquivo só). Pastas ocultas
/// (`.audiophile/versoes` da sincronização, `.stversions`, `.Trash`…) não são coleção: as versões guardadas
/// apareciam como álbuns repetidos (retorno 1.0). Lê as pastas nível a nível, até 8 ao mesmo tempo: no
/// Android cada listagem passa pelo FUSE do sistema, que confere cada pasta no banco de mídia (dezenas de
/// milissegundos); uma de cada vez, 20 mil faixas em 2.500 pastas levavam ~95 s a cada abertura do app.
/// O que cada pasta tem agora, para o banco lembrar (caminho da pasta).
type Lembrar = Vec<(String, DiretorioLembrado)>;
/// Uma pasta lida: arquivos, subpastas e o que lembrar dela (ou erro).
type Lido = Result<(Vec<PathBuf>, Vec<PathBuf>, Option<DiretorioLembrado>), ()>;
/// Áudio, nomes por pasta, extras e as pastas para lembrar.
type Listagem = (Vec<Achado>, HashMap<PathBuf, Vec<String>>, Vec<Extra>, Lembrar);

/// Pastas mexidas há menos que isso são sempre listadas de novo (ver `arvore`).
const RELER_PASTAS_RECENTES_NS: i64 = 24 * 3600 * 1_000_000_000;

/// `(None, true)`: uma pasta que não deu para ler. Com `lembradas`, uma pasta cuja data é a mesma da última
/// vez não é listada (vale o que o banco lembra); devolve também o que vale agora para cada pasta, para o
/// banco lembrar.
fn arvore(
    inicio: &Path,
    lembradas: Option<&HashMap<String, DiretorioLembrado>>,
) -> (Vec<(Option<PathBuf>, bool)>, Lembrar) {
    const THREADS: usize = 8;
    let mut saida = Vec::new();
    let mut vistas = Vec::new();
    match std::fs::symlink_metadata(inicio) {
        Ok(m) if m.is_file() => return (vec![(Some(inicio.to_path_buf()), false)], vistas),
        Ok(m) if m.is_dir() => {}
        Ok(_) => return (saida, vistas),
        Err(_) => return (vec![(None, true)], vistas),
    }
    let agora_ns = ns(Ok(std::time::SystemTime::now()));
    // uma pasta: os arquivos (na ordem do disco) e as subpastas visíveis, ou erro
    let ler = |d: &Path| -> Lido {
        let chave = d.to_string_lossy();
        let data = lembradas.map(|_| std::fs::symlink_metadata(d).map(|m| ns(m.modified())).unwrap_or(0));
        if let (Some(l), Some(data)) = (lembradas.and_then(|l| l.get(chave.as_ref())), data)
            && data != 0
            && l.modificado_ns == data
        {
            return Ok((
                l.arquivos.iter().map(|n| d.join(n)).collect(),
                l.subpastas.iter().map(|n| d.join(n)).collect(),
                Some(l.clone()),
            ));
        }
        let mut arquivos = Vec::new();
        let mut pastas = Vec::new();
        for e in std::fs::read_dir(d).map_err(|_| ())? {
            let Ok(e) = e else { continue };
            let Ok(t) = e.file_type() else { continue };
            if t.is_file() {
                arquivos.push(e.path());
            } else if t.is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
                pastas.push(e.path());
            }
        }
        let lembrar = data.map(|data| DiretorioLembrado {
            // mexida nas últimas 24 h (ou sem data): lista de novo na próxima. No Android um arquivo que
            // o sistema ainda não indexou não aparece para o app, e a data da pasta não muda quando ele passa a
            // aparecer; um dia depois não sobra nada por indexar. Também cobre o FAT (hora de 2 em 2 s).
            modificado_ns: if data == 0 || agora_ns - data < RELER_PASTAS_RECENTES_NS {
                0
            } else {
                data
            },
            arquivos: arquivos
                .iter()
                .filter_map(|a| a.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect(),
            subpastas: pastas
                .iter()
                .filter_map(|a| a.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect(),
        });
        Ok((arquivos, pastas, lembrar))
    };
    let ler = &ler;
    let mut nivel = vec![inicio.to_path_buf()];
    while !nivel.is_empty() {
        let lidos: Vec<Lido> = if nivel.len() < 4 {
            nivel.iter().map(|d| ler(d)).collect()
        } else {
            let pedaco = nivel.len().div_ceil(THREADS);
            std::thread::scope(|s| {
                let tarefas: Vec<_> = nivel
                    .chunks(pedaco)
                    .map(|c| s.spawn(move || c.iter().map(|d| ler(d)).collect::<Vec<_>>()))
                    .collect();
                tarefas.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
            })
        };
        let mut proximo = Vec::new();
        for (d, r) in nivel.iter().zip(lidos) {
            match r {
                Ok((arquivos, pastas, lembrar)) => {
                    saida.extend(arquivos.into_iter().map(|a| (Some(a), false)));
                    proximo.extend(pastas);
                    if let Some(l) = lembrar {
                        vistas.push((d.to_string_lossy().into_owned(), l));
                    }
                }
                Err(()) => saida.push((None, true)),
            }
        }
        nivel = proximo;
    }
    (saida, vistas)
}

/// `symlink_metadata` de cada caminho (o mesmo que o `DirEntry::metadata` do walkdir), em até 8 threads,
/// na ordem dada.
fn metadados_em_paralelo(caminhos: &[PathBuf]) -> Vec<Option<std::fs::Metadata>> {
    const THREADS: usize = 8;
    if caminhos.len() < 64 {
        return caminhos.iter().map(|p| std::fs::symlink_metadata(p).ok()).collect();
    }
    let pedaco = caminhos.len().div_ceil(THREADS);
    std::thread::scope(|s| {
        let tarefas: Vec<_> = caminhos
            .chunks(pedaco)
            .map(|c| s.spawn(move || c.iter().map(|p| std::fs::symlink_metadata(p).ok()).collect::<Vec<_>>()))
            .collect();
        tarefas.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    })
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
    let lembradas = if op.reusar_pastas && !op.reler_tudo {
        Some(banco.diretorios(pasta_id)?)
    } else {
        None
    };
    let (achados, por_pasta, extras, vistas) = listar(inicio, &mut rel, lembradas.as_ref(), &mut |n| {
        ao_progredir(Progresso {
            fase: Fase::Listando,
            feitos: n,
            total: 0,
        })
    });
    rel.encontrados = achados.len();
    rel.extras = extras.len();
    banco.gravar_extras(pasta_id, &inicio.to_string_lossy(), &extras)?;
    if op.reusar_pastas {
        banco.gravar_diretorios(pasta_id, &inicio.to_string_lossy(), &vistas)?;
    }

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

    // depois de entrar o que é novo: um arquivo movido sai num lugar e entra em outro na mesma rodada
    rel.religadas = banco.religar_playlists()?;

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

    #[test]
    fn arquivo_que_derruba_a_leitura_nao_para_a_varredura() {
        let d = std::env::temp_dir().join(format!("audiophile-varrer-panico-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["a.wav", "b-panico-na-tag.wav", "c.wav"] {
            std::fs::write(d.join(n), wav(100)).unwrap();
        }
        let l = tags::ler(&d.join("b-panico-na-tag.wav")).faixa;
        assert!(!l.leitura_ok && l.leitura_erro.contains("etiqueta malformada"));
        assert_eq!(
            (l.nome_arquivo.as_str(), l.formato.as_str()),
            ("b-panico-na-tag.wav", "wav")
        );
        let mut banco = Banco::em_memoria().unwrap();
        let pid = banco.adicionar_pasta(&d.to_string_lossy()).unwrap();
        let op = Opcoes::new(d.join("capas"));
        let r = varrer(&mut banco, pid, &d, None, &op, |_| {}).unwrap();
        assert_eq!((r.encontrados, r.novos, r.erros_leitura), (3, 3, 1));
        let _ = std::fs::remove_dir_all(&d);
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

    /// Põe a data de uma pasta no passado (as mexidas nas últimas 24 h nunca são lembradas).
    fn envelhecer(d: &Path) {
        let mut o = std::fs::OpenOptions::new();
        o.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.write(true).custom_flags(0x0200_0000); // FILE_FLAG_BACKUP_SEMANTICS: abrir uma pasta
        }
        let f = o.open(d).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
    }

    #[test]
    fn pastas_sem_mudanca_nao_sao_listadas_de_novo() {
        let base = std::env::temp_dir().join(format!("audiophile-pastas-lembradas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let raiz = base.join("musica");
        let (a, b) = (raiz.join("A"), raiz.join("B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("1.wav"), wav(50)).unwrap();
        std::fs::write(b.join("2.wav"), wav(50)).unwrap();
        for d in [&a, &b, &raiz] {
            envelhecer(d);
        }
        let mut banco = Banco::em_memoria().unwrap();
        let pid = banco.adicionar_pasta(&raiz.to_string_lossy()).unwrap();
        let mut op = Opcoes::new(base.join("capas"));
        op.reusar_pastas = true;
        assert_eq!(varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap().novos, 2);
        assert_eq!(banco.diretorios(pid).unwrap().len(), 3);
        // um arquivo posto em A sem a data de A mudar não é visto (prova de que A não foi listada)...
        std::fs::write(a.join("3.wav"), wav(50)).unwrap();
        envelhecer(&a);
        let r = varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap();
        assert_eq!((r.encontrados, r.novos), (2, 0));
        // ... mas uma faixa trocada no lugar é (os arquivos continuam conferidos)
        std::fs::write(b.join("2.wav"), wav(80)).unwrap();
        assert_eq!(varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap().alterados, 1);
        // uma pasta que muda de data é listada de novo
        std::fs::write(b.join("4.wav"), wav(50)).unwrap();
        let r = varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap();
        assert_eq!(r.novos, 1);
        // "ler tudo de novo" não usa o que o banco lembra
        op.reler_tudo = true;
        let r = varrer(&mut banco, pid, &raiz, None, &op, |_| {}).unwrap();
        assert_eq!(r.encontrados, 4);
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
