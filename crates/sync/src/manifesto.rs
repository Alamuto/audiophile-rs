//! O manifesto (R5.3): o que um aparelho deve ter, montado a partir dos prontos.
//!
//! Um **álbum** é uma pasta dos prontos com pelo menos um arquivo de áudio; vão todos os arquivos
//! dela (áudio, `cover.jpg`, `.lrc`), cada um com o BLAKE3. Os **extras** são os arquivos que o celular
//! lê para funcionar sem rede: `.audiofilo/biblioteca.json`, `.audiofilo/estatisticas-pc.json` e as
//! playlists em `Playlists/`.
//!
//! Fica de fora: pastas que começam com ponto (lixeira, `.audiofilo` fora os extras, temporárias),
//! `_substituidos`, as pastas ignoradas na configuração, arquivos temporários e **álbum sendo escrito**
//! (um pedido convertendo para ele, ou um arquivo mexido há menos de `quieto_s`): ele entra na próxima
//! rodada, inteiro.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Extensões de áudio (o que faz uma pasta ser um álbum).
pub const AUDIO: &[&str] = &["opus", "ogg", "oga", "mp3", "m4a", "aac", "flac", "wav", "aif", "aiff", "wv", "ape"];
/// Extras dentro de `.audiofilo`.
pub const EXTRAS_AUDIOFILO: &[&str] = &["biblioteca.json", "estatisticas-pc.json"];
/// Pasta das playlists dos prontos.
pub const PLAYLISTS: &str = "Playlists";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArquivoNoManifesto {
    /// Relativo aos prontos, com `/`.
    pub caminho: String,
    pub tamanho: u64,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumNoManifesto {
    /// A pasta, relativa aos prontos, com `/`.
    pub pasta: String,
    pub arquivos: Vec<ArquivoNoManifesto>,
}

impl AlbumNoManifesto {
    pub fn bytes(&self) -> u64 {
        self.arquivos.iter().map(|a| a.tamanho).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Manifesto {
    pub albuns: Vec<AlbumNoManifesto>,
    pub extras: Vec<ArquivoNoManifesto>,
    /// Álbuns deixados para a próxima rodada (sendo escritos).
    #[serde(default)]
    pub adiados: usize,
}

impl Manifesto {
    pub fn bytes(&self) -> u64 {
        self.albuns.iter().map(AlbumNoManifesto::bytes).sum::<u64>() + self.extras.iter().map(|e| e.tamanho).sum::<u64>()
    }

    pub fn arquivos(&self) -> impl Iterator<Item = &ArquivoNoManifesto> {
        self.albuns.iter().flat_map(|a| a.arquivos.iter()).chain(self.extras.iter())
    }
}

/// Um arquivo achado nos prontos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Achado {
    pub rel: String,
    pub abs: PathBuf,
    pub tamanho: u64,
    /// Segundos Unix.
    pub modificado: i64,
}

/// As regras da listagem.
#[derive(Debug, Clone, Default)]
pub struct Regras {
    /// Pastas a ignorar (nome da pasta ou caminho relativo, sem diferença de maiúsculas).
    pub ignorar: Vec<String>,
    /// Arquivo mexido há menos que isto adia o álbum.
    pub quieto_s: i64,
    /// Pastas de álbum sendo escritas agora (pedidos convertendo).
    pub ocupadas: Vec<PathBuf>,
}

fn temporario(nome: &str) -> bool {
    let n = nome.to_lowercase();
    n.starts_with('.') || n.starts_with('~') || [".tmp", ".part", ".partial", ".crdownload", ".!qb"].iter().any(|e| n.ends_with(e))
}

fn audio(nome: &str) -> bool {
    nome.rsplit_once('.')
        .is_some_and(|(_, e)| AUDIO.contains(&e.to_lowercase().as_str()))
}

fn rel_de(base: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(base).ok()?;
    let partes: Vec<String> = r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    Some(partes.join("/"))
}

fn achar(base: &Path, p: &Path) -> Option<Achado> {
    let md = std::fs::metadata(p).ok()?;
    if !md.is_file() {
        return None;
    }
    let modificado = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Some(Achado {
        rel: rel_de(base, p)?,
        abs: p.to_path_buf(),
        tamanho: md.len(),
        modificado,
    })
}

fn ignorada(rel: &str, nome: &str, regras: &Regras) -> bool {
    let (rel, nome) = (rel.to_lowercase(), nome.to_lowercase());
    nome.starts_with('.')
        || nome == "_substituidos"
        || regras.ignorar.iter().any(|i| {
            let i = i.trim().trim_matches(['/', '\\']).replace('\\', "/").to_lowercase();
            !i.is_empty() && (i == nome || i == rel || rel.starts_with(&format!("{i}/")))
        })
}

/// Álbuns achados: a pasta (relativa) e os arquivos dela.
pub type Albuns = Vec<(String, Vec<Achado>)>;

/// A listagem dos prontos: álbuns (pasta → arquivos), extras e quantos álbuns ficaram adiados.
pub fn listar(prontos: &Path, regras: &Regras, agora: i64) -> (Albuns, Vec<Achado>, usize) {
    let mut albuns = Vec::new();
    let mut adiados = 0;
    let mut pilha = vec![prontos.to_path_buf()];
    while let Some(dir) = pilha.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut arquivos = Vec::new();
        let mut tem_audio = false;
        for e in rd.flatten() {
            let p = e.path();
            let nome = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                let rel = rel_de(prontos, &p).unwrap_or_default();
                if dir == prontos && nome.eq_ignore_ascii_case(PLAYLISTS) {
                    continue;
                }
                if !ignorada(&rel, &nome, regras) {
                    pilha.push(p);
                }
            } else if ft.is_file() && dir != prontos && !temporario(&nome) {
                if audio(&nome) {
                    tem_audio = true;
                }
                if let Some(a) = achar(prontos, &p) {
                    arquivos.push(a);
                }
            }
        }
        if !tem_audio || arquivos.is_empty() {
            continue;
        }
        let sendo_escrito = regras
            .ocupadas
            .iter()
            .any(|o| mesmo_lugar(o, &dir))
            || arquivos.iter().any(|a| agora - a.modificado < regras.quieto_s);
        if sendo_escrito {
            adiados += 1;
            continue;
        }
        arquivos.sort_by(|a, b| a.rel.cmp(&b.rel));
        albuns.push((rel_de(prontos, &dir).unwrap_or_default(), arquivos));
    }
    albuns.sort_by(|a, b| a.0.cmp(&b.0));
    let mut extras: Vec<Achado> = EXTRAS_AUDIOFILO
        .iter()
        .filter_map(|n| achar(prontos, &prontos.join(".audiofilo").join(n)))
        .collect();
    if let Ok(rd) = std::fs::read_dir(prontos.join(PLAYLISTS)) {
        for e in rd.flatten() {
            let nome = e.file_name().to_string_lossy().to_lowercase();
            if (nome.ends_with(".m3u8") || nome.ends_with(".m3u"))
                && !temporario(&nome)
                && let Some(a) = achar(prontos, &e.path())
            {
                extras.push(a);
            }
        }
    }
    extras.sort_by(|a, b| a.rel.cmp(&b.rel));
    (albuns, extras, adiados)
}

/// Compara pastas sem diferença de maiúsculas e de separador (Windows).
pub fn mesmo_lugar(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    n(a) == n(b)
}

/// Monta o manifesto com os álbuns que passam no filtro (a seleção do aparelho, R5.4). `hash` devolve
/// o BLAKE3 (do cache ou calculado); arquivo que some no meio é deixado de fora, com o álbum inteiro.
pub fn montar(
    albuns: Albuns,
    extras: Vec<Achado>,
    adiados: usize,
    quer: impl Fn(&str, &[Achado]) -> bool,
    mut hash: impl FnMut(&Achado) -> Option<String>,
) -> Manifesto {
    let mut m = Manifesto {
        adiados,
        ..Default::default()
    };
    'album: for (pasta, arqs) in albuns {
        if !quer(&pasta, &arqs) {
            continue;
        }
        let mut v = Vec::with_capacity(arqs.len());
        for a in &arqs {
            let Some(h) = hash(a) else {
                m.adiados += 1;
                continue 'album;
            };
            v.push(ArquivoNoManifesto {
                caminho: a.rel.clone(),
                tamanho: a.tamanho,
                hash: h,
            });
        }
        m.albuns.push(AlbumNoManifesto { pasta, arquivos: v });
    }
    for a in &extras {
        if let Some(h) = hash(a) {
            m.extras.push(ArquivoNoManifesto {
                caminho: a.rel.clone(),
                tamanho: a.tamanho,
                hash: h,
            });
        }
    }
    m
}

/// BLAKE3 de um arquivo, em hexadecimal.
pub fn hash_arquivo(p: &Path) -> std::io::Result<String> {
    let mut h = blake3::Hasher::new();
    h.update_reader(std::fs::File::open(p)?)?;
    Ok(h.finalize().to_hex().to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn escrever(p: &Path, b: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }

    fn prontos(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("manifesto-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        escrever(&d.join("Massive Attack/Mezzanine/01 Angel.opus"), b"angel");
        escrever(&d.join("Massive Attack/Mezzanine/02 Risingson.opus"), b"risingson");
        escrever(&d.join("Massive Attack/Mezzanine/cover.jpg"), b"jpg");
        escrever(&d.join("Massive Attack/Mezzanine/01 Angel.lrc"), b"[00:01]x");
        escrever(&d.join("Massive Attack/Mezzanine/02 Risingson.opus.tmp"), b"meio");
        escrever(&d.join("Portishead/Dummy/CD1/01 Mysterons.opus"), b"m");
        escrever(&d.join("Portishead/Dummy/notas.txt"), b"sem audio aqui");
        escrever(&d.join(".audiophile-lixeira/2026-12-01/X/1.opus"), b"lixo");
        escrever(&d.join(".audiofilo/biblioteca.json"), b"{}");
        escrever(&d.join(".audiofilo/outra.json"), b"{}");
        escrever(&d.join("Playlists/Estrada.m3u8"), b"#EXTM3U");
        escrever(&d.join("_substituidos/A/1.opus"), b"velho");
        escrever(&d.join("Podcasts/Ep 1/ep.mp3"), b"pod");
        escrever(&d.join("solto.opus"), b"na raiz");
        d
    }

    #[test]
    fn lista_albuns_extras_e_ignora_o_resto() {
        let d = prontos("lista");
        let regras = Regras {
            ignorar: vec!["podcasts".into()],
            quieto_s: 0,
            ocupadas: vec![],
        };
        let (albuns, extras, adiados) = listar(&d, &regras, i64::MAX / 2);
        let pastas: Vec<&str> = albuns.iter().map(|a| a.0.as_str()).collect();
        assert_eq!(pastas, ["Massive Attack/Mezzanine", "Portishead/Dummy/CD1"]);
        let mezz: Vec<&str> = albuns[0].1.iter().map(|a| a.rel.as_str()).collect();
        assert_eq!(
            mezz,
            [
                "Massive Attack/Mezzanine/01 Angel.lrc",
                "Massive Attack/Mezzanine/01 Angel.opus",
                "Massive Attack/Mezzanine/02 Risingson.opus",
                "Massive Attack/Mezzanine/cover.jpg"
            ]
        );
        let ex: Vec<&str> = extras.iter().map(|a| a.rel.as_str()).collect();
        assert_eq!(ex, [".audiofilo/biblioteca.json", "Playlists/Estrada.m3u8"]);
        assert_eq!(adiados, 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn album_sendo_escrito_fica_para_depois() {
        let d = prontos("quieto");
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        // tudo acabou de ser escrito
        let (albuns, _, adiados) = listar(
            &d,
            &Regras {
                quieto_s: 60,
                ..Default::default()
            },
            agora,
        );
        assert!(albuns.is_empty());
        assert_eq!(adiados, 3);
        // pedido convertendo para o Mezzanine
        let (albuns, _, adiados) = listar(
            &d,
            &Regras {
                ocupadas: vec![d.join("massive attack").join("MEZZANINE")],
                ..Default::default()
            },
            agora,
        );
        assert!(!albuns.iter().any(|a| a.0.contains("Mezzanine")));
        assert_eq!(adiados, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn montar_com_filtro_e_hash() {
        let d = prontos("montar");
        let (albuns, extras, adiados) = listar(&d, &Regras::default(), i64::MAX / 2);
        let m = montar(
            albuns,
            extras,
            adiados,
            |pasta, _| pasta.starts_with("Massive"),
            |a| hash_arquivo(&a.abs).ok(),
        );
        assert_eq!(m.albuns.len(), 1);
        assert_eq!(m.albuns[0].arquivos.len(), 4);
        assert_eq!(
            m.albuns[0].arquivos[1].hash,
            blake3::hash(b"angel").to_hex().to_string()
        );
        assert_eq!(m.extras.len(), 2);
        assert_eq!(m.bytes(), 3 + 8 + 5 + 9 + 2 + 7);
        // arquivo que some no meio derruba o álbum (vai inteiro na próxima)
        let (albuns, extras, _) = listar(&d, &Regras::default(), i64::MAX / 2);
        let m = montar(albuns, extras, 0, |_, _| true, |a| (!a.rel.ends_with("cover.jpg")).then(|| "h".into()));
        assert_eq!(m.albuns.len(), 2, "Dummy e o podcast; o Mezzanine fica");
        assert!(!m.albuns.iter().any(|a| a.pasta.contains("Mezzanine")));
        assert_eq!(m.adiados, 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
