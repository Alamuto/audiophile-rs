//! O manifesto (R5.3): o que um aparelho deve ter, montado a partir dos prontos.
//!
//! Vai **tudo o que está nos prontos**, como o Syncthing mandava (o `.stignore` do Python só tirava
//! `*.part.*` e `.audiofilo/tmp`). Um **álbum** é uma pasta (fora a raiz) com pelo menos um arquivo de
//! áudio; vão todos os arquivos dela (áudio, `cover.jpg`, `.lrc`, `.m3u`), e ela chega inteira. O resto
//! são os **extras**, um a um: `.audiofilo/` (biblioteca, estatísticas), `Playlists/`, `.m3u` e outros
//! arquivos soltos na raiz ou em pastas sem áudio.
//!
//! Fica de fora: arquivos temporários ou ocultos (`.tmp`, `.part`, `*.part.*`, `.stignore`), pastas que
//! começam com ponto (lixeira, `.stfolder`, `.stversions`), exceto `.audiofilo` sem o `tmp`, o
//! `_substituidos`, as pastas ignoradas na configuração e **álbum sendo escrito** (um pedido convertendo
//! para ele, ou um arquivo mexido há menos de `quieto_s`): ele entra na próxima rodada, inteiro, e o
//! aparelho guarda o que já tem dele enquanto isso.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Extensões de áudio (o que faz uma pasta ser um álbum).
pub const AUDIO: &[&str] = &[
    "opus", "ogg", "oga", "mp3", "m4a", "aac", "flac", "wav", "aif", "aiff", "wv", "ape",
];
/// A pasta do app dentro dos prontos (a única com ponto que vai), e a temporária dela, que não vai.
pub const AUDIOFILO: &str = ".audiofilo";
pub const AUDIOFILO_TMP: &str = ".audiofilo/tmp";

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
    /// Artista + álbum normalizados ([`chave_aproximada`]): o aparelho reconhece o álbum que já tem
    /// em outra pasta ou noutra conversão e não baixa de novo. Vazio: o PC não soube ler as tags.
    ///
    /// Também vazia no álbum **parcial** (só as músicas escolhidas): um celular antigo compararia "tenho 3
    /// faixas deste disco" com as 2 que vão e deixaria de receber a que falta. O novo usa a de baixo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chave: String,
    /// Álbum parcial: a chave do disco e quantas músicas ele tem inteiro no PC. Só quem tem o disco todo por
    /// outro caminho deixa de receber.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chave_parcial: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub musicas_no_pc: Option<usize>,
}

/// Artista e álbum reduzidos ao que identifica o disco: minúsculas, sem acento, sem o que está entre
/// parênteses ou colchetes ("Remastered", "Deluxe", o ano), sem "the" no começo do artista e só letras
/// e números. Sem título de álbum, vazia.
pub fn chave_aproximada(artista: &str, album: &str) -> String {
    fn limpar(s: &str) -> String {
        let mut fora = 0i32;
        let mut o = String::new();
        for c in s.chars() {
            match c {
                '(' | '[' | '{' => fora += 1,
                ')' | ']' | '}' => fora = (fora - 1).max(0),
                _ if fora > 0 => {}
                _ => {
                    for m in c.to_lowercase() {
                        let b = match m {
                            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                            'é' | 'è' | 'ê' | 'ë' => 'e',
                            'í' | 'ì' | 'î' | 'ï' => 'i',
                            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
                            'ú' | 'ù' | 'û' | 'ü' => 'u',
                            'ç' => 'c',
                            'ñ' => 'n',
                            '&' => ' ',
                            x => x,
                        };
                        if b.is_alphanumeric() {
                            o.push(b);
                        } else {
                            o.push(' ');
                        }
                    }
                }
            }
        }
        o.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    let al = limpar(album);
    if al.is_empty() {
        return String::new();
    }
    let ar = limpar(artista);
    let ar = ar.strip_prefix("the ").unwrap_or(&ar).replace(' ', "");
    format!("{ar}|{}", al.replace(' ', ""))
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
    /// Pastas de álbum deixadas para a próxima rodada (sendo escritas): o aparelho não apaga o que
    /// já tem delas.
    #[serde(default)]
    pub adiados: Vec<String>,
    /// Álbuns escolhidos que não couberam no limite de espaço do aparelho.
    #[serde(default)]
    pub fora_por_espaco: usize,
    /// Álbuns tirados pela limpeza do que não toca no aparelho.
    #[serde(default)]
    pub fora_por_limpeza: usize,
    /// Músicas escolhidas uma a uma que não couberam.
    #[serde(default)]
    pub musicas_fora_por_espaco: usize,
    /// De qual escolha saiu ([`crate::selecao::Selecao::impressao`]).
    #[serde(default)]
    pub escolha: String,
}

impl Manifesto {
    pub fn bytes(&self) -> u64 {
        self.albuns.iter().map(AlbumNoManifesto::bytes).sum::<u64>()
            + self.extras.iter().map(|e| e.tamanho).sum::<u64>()
    }

    pub fn arquivos(&self) -> impl Iterator<Item = &ArquivoNoManifesto> {
        self.albuns
            .iter()
            .flat_map(|a| a.arquivos.iter())
            .chain(self.extras.iter())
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
    n.starts_with('.')
        || n.starts_with('~')
        || n.contains(".part.")
        || [".tmp", ".part", ".partial", ".crdownload", ".!qb"]
            .iter()
            .any(|e| n.ends_with(e))
}

fn audio(nome: &str) -> bool {
    nome.rsplit_once('.')
        .is_some_and(|(_, e)| AUDIO.contains(&e.to_lowercase().as_str()))
}

fn rel_de(base: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(base).ok()?;
    let partes: Vec<String> = r
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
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
    (nome.starts_with('.') && rel != AUDIOFILO)
        || rel == AUDIOFILO_TMP
        || nome == "_substituidos"
        || regras.ignorar.iter().any(|i| {
            let i = i.trim().trim_matches(['/', '\\']).replace('\\', "/").to_lowercase();
            !i.is_empty() && (i == nome || i == rel || rel.starts_with(&format!("{i}/")))
        })
}

/// Álbuns achados: a pasta (relativa) e os arquivos dela.
pub type Albuns = Vec<(String, Vec<Achado>)>;

/// A listagem dos prontos: álbuns (pasta → arquivos), extras e as pastas de álbum adiadas.
pub fn listar(prontos: &Path, regras: &Regras, agora: i64) -> (Albuns, Vec<Achado>, Vec<String>) {
    let mut albuns = Vec::new();
    let mut extras = Vec::new();
    let mut adiados = Vec::new();
    let mut pilha = vec![prontos.to_path_buf()];
    while let Some(dir) = pilha.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let rel_dir = rel_de(prontos, &dir).unwrap_or_default();
        let mut arquivos = Vec::new();
        let mut tem_audio = false;
        for e in rd.flatten() {
            let p = e.path();
            let nome = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                let rel = rel_de(prontos, &p).unwrap_or_default();
                if !ignorada(&rel, &nome, regras) {
                    pilha.push(p);
                }
            } else if ft.is_file() && !temporario(&nome) {
                if audio(&nome) {
                    tem_audio = true;
                }
                if let Some(a) = achar(prontos, &p) {
                    arquivos.push(a);
                }
            }
        }
        if arquivos.is_empty() {
            continue;
        }
        // a raiz e as pastas sem áudio: arquivo por arquivo
        if !tem_audio || dir == prontos || rel_dir.starts_with(AUDIOFILO) {
            extras.extend(arquivos);
            continue;
        }
        let sendo_escrito = regras.ocupadas.iter().any(|o| mesmo_lugar(o, &dir))
            || arquivos.iter().any(|a| agora - a.modificado < regras.quieto_s);
        if sendo_escrito {
            adiados.push(rel_dir);
            continue;
        }
        arquivos.sort_by(|a, b| a.rel.cmp(&b.rel));
        albuns.push((rel_dir, arquivos));
    }
    albuns.sort_by(|a, b| a.0.cmp(&b.0));
    extras.sort_by(|a, b| a.rel.cmp(&b.rel));
    adiados.sort();
    (albuns, extras, adiados)
}

/// Compara pastas sem diferença de maiúsculas e de separador (Windows).
pub fn mesmo_lugar(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    n(a) == n(b)
}

/// Monta o manifesto com os álbuns que passam no filtro (a seleção do aparelho, R5.4). `hash` devolve
/// o BLAKE3 (do cache ou calculado); arquivo que some no meio é deixado de fora, com o álbum inteiro.
pub fn montar(
    albuns: Albuns,
    extras: Vec<Achado>,
    adiados: Vec<String>,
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
                m.adiados.push(pasta);
                continue 'album;
            };
            v.push(ArquivoNoManifesto {
                caminho: a.rel.clone(),
                tamanho: a.tamanho,
                hash: h,
            });
        }
        m.albuns.push(AlbumNoManifesto {
            pasta,
            arquivos: v,
            chave: String::new(),
            chave_parcial: String::new(),
            musicas_no_pc: None,
        });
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
        escrever(&d.join("Favoritas.m3u"), b"#EXTM3U");
        escrever(&d.join("Massive Attack/Mezzanine/03 Teardrop.part.opus"), b"meio");
        escrever(&d.join(".audiofilo/tmp/x.json"), b"{}");
        escrever(&d.join(".stignore"), b"*.part.*");
        escrever(&d.join(".stfolder/x"), b"");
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
        assert_eq!(
            ex,
            [
                ".audiofilo/biblioteca.json",
                ".audiofilo/outra.json",
                "Favoritas.m3u",
                "Playlists/Estrada.m3u8",
                "Portishead/Dummy/notas.txt",
                "solto.opus"
            ]
        );
        assert!(adiados.is_empty());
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
        assert_eq!(adiados.len(), 3);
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
        assert_eq!(adiados, ["Massive Attack/Mezzanine"]);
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
        assert_eq!(m.extras.len(), 6);
        assert_eq!(m.bytes(), 3 + 8 + 5 + 9 + (2 + 2 + 7 + 7 + 14 + 7));
        // arquivo que some no meio derruba o álbum (vai inteiro na próxima)
        let (albuns, extras, _) = listar(&d, &Regras::default(), i64::MAX / 2);
        let m = montar(
            albuns,
            extras,
            vec![],
            |_, _| true,
            |a| (!a.rel.ends_with("cover.jpg")).then(|| "h".into()),
        );
        assert_eq!(m.albuns.len(), 2, "Dummy e o podcast; o Mezzanine fica");
        assert!(!m.albuns.iter().any(|a| a.pasta.contains("Mezzanine")));
        assert_eq!(m.adiados, ["Massive Attack/Mezzanine"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
