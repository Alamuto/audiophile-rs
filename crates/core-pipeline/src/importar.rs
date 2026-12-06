//! Leva o que chegou para a coleção sem nunca deixar um álbum pela metade lá dentro.
//!
//! Dois modos, decididos pela pasta de origem:
//! - já está dentro da coleção (o Soulseek baixou direto nela): nada é movido;
//! - está na pasta de recebidos: os arquivos que ficam são copiados para `coleção/.importando-<id>/`
//!   (ignorada pela varredura e pelo conversor), conferidos pelo tamanho e só então a pasta é renomeada
//!   para o nome final (operação atômica no mesmo disco) e a origem apagada.
//!
//! O destino é gravado no pedido antes de renomear: se o app cair entre o renomear e o apagar, a próxima
//! tentativa reconhece o álbum já importado e só termina a limpeza. A organização por artista e álbum
//! (cue, multidisco, padrão de nomes) é a R4.3.

use std::path::{Path, PathBuf};

use crate::arquivos::{self, PREFIXO_IMPORTANDO, audio_em, dentro_de, fica, limpar_nome, livre, mesmo_lugar};

#[derive(Debug, thiserror::Error)]
pub enum ErroImportar {
    #[error("{0}")]
    Recusado(String),
    #[error("erro de disco: {0}")]
    Disco(#[from] std::io::Error),
}

/// O que a importação fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Importado {
    pub pasta_album: PathBuf,
    pub audio: Vec<PathBuf>,
    /// Arquivos deixados para trás (relativos à origem), como `.exe` e `.url`.
    pub descartados: Vec<String>,
    pub movido: bool,
}

/// Onde as coisas ficam.
#[derive(Debug, Clone)]
pub struct Pastas<'a> {
    pub colecao: &'a Path,
    pub recebidos: Option<&'a Path>,
}

fn recusar<T>(motivo: impl Into<String>) -> Result<T, ErroImportar> {
    Err(ErroImportar::Recusado(motivo.into()))
}

/// Copia e confere pelo tamanho.
fn copiar_conferido(de: &Path, para: &Path) -> Result<(), ErroImportar> {
    if let Some(pai) = para.parent() {
        std::fs::create_dir_all(pai)?;
    }
    std::fs::copy(de, para)?;
    if std::fs::metadata(para)?.len() != std::fs::metadata(de)?.len() {
        return recusar(format!(
            "cópia incompleta de {}",
            de.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    Ok(())
}

/// Importa uma pasta (`soltos` vazio) ou faixas soltas. `destino`: o que uma tentativa anterior decidiu;
/// `ao_decidir` recebe o destino antes do renomear, para ser gravado no pedido.
pub fn importar(
    fonte: &Path,
    pastas: &Pastas<'_>,
    id: &str,
    soltos: &[PathBuf],
    destino: Option<&Path>,
    ao_decidir: &mut dyn FnMut(&Path),
) -> Result<Importado, ErroImportar> {
    if dentro_de(fonte, pastas.colecao) {
        let audio: Vec<PathBuf> = if soltos.is_empty() {
            audio_em(fonte)
        } else {
            soltos
                .iter()
                .filter(|p| p.is_file() && arquivos::e_fonte(p))
                .cloned()
                .collect()
        };
        if audio.is_empty() {
            return recusar("nenhum arquivo de áudio encontrado");
        }
        return Ok(Importado {
            pasta_album: fonte.to_path_buf(),
            audio,
            descartados: Vec::new(),
            movido: false,
        });
    }
    let Some(recebidos) = pastas.recebidos.filter(|r| dentro_de(fonte, r)) else {
        return recusar(format!(
            "a origem não está na coleção nem na pasta de recebidos: {}",
            fonte.display()
        ));
    };
    if !soltos.is_empty() {
        return importar_soltos(soltos, pastas.colecao, recebidos);
    }
    importar_pasta(fonte, pastas.colecao, recebidos, id, destino, ao_decidir)
}

fn importar_pasta(
    fonte: &Path,
    colecao: &Path,
    recebidos: &Path,
    id: &str,
    destino: Option<&Path>,
    ao_decidir: &mut dyn FnMut(&Path),
) -> Result<Importado, ErroImportar> {
    let tmp = colecao.join(format!("{PREFIXO_IMPORTANDO}{id}"));
    if let Some(d) = destino
        && d.is_dir()
        && !tmp.exists()
    {
        // a tentativa anterior renomeou e caiu antes de limpar a origem
        if fonte.exists() && !mesmo_lugar(fonte, recebidos) {
            let _ = std::fs::remove_dir_all(fonte);
        }
        return Ok(Importado {
            pasta_album: d.to_path_buf(),
            audio: audio_em(d),
            descartados: Vec::new(),
            movido: true,
        });
    }
    if !fonte.is_dir() {
        return recusar(format!("a pasta recebida sumiu: {}", fonte.display()));
    }
    if mesmo_lugar(fonte, recebidos) {
        return recusar("a pasta de recebidos inteira não é um álbum");
    }
    let _ = std::fs::remove_dir_all(&tmp); // sobra de uma tentativa interrompida
    let mut descartados = Vec::new();
    let mut com_audio = 0usize;
    let mut todos: Vec<PathBuf> = walkdir::WalkDir::new(fonte)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .collect();
    todos.sort();
    for p in todos {
        let rel = p.strip_prefix(fonte).unwrap_or(&p).to_path_buf();
        if !fica(&p) || arquivos::parcial_ou_lixo(&p) {
            descartados.push(rel.to_string_lossy().replace('\\', "/"));
            continue;
        }
        let mut alvo = tmp.clone();
        let partes: Vec<_> = rel.components().collect();
        for (i, c) in partes.iter().enumerate() {
            let s = c.as_os_str().to_string_lossy();
            // as pastas do meio ganham nome válido; o arquivo fica com o nome que veio
            alvo.push(if i + 1 < partes.len() {
                limpar_nome(&s)
            } else {
                s.into_owned()
            });
        }
        if let Err(e) = copiar_conferido(&p, &alvo) {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
        com_audio += usize::from(arquivos::e_fonte(&p));
    }
    if com_audio == 0 {
        let _ = std::fs::remove_dir_all(&tmp);
        return recusar("nenhum arquivo de áudio na pasta recebida");
    }
    let nome = limpar_nome(&fonte.file_name().unwrap_or_default().to_string_lossy());
    let alvo = match destino {
        Some(d) if !d.exists() => d.to_path_buf(),
        _ => livre(&colecao.join(nome)),
    };
    ao_decidir(&alvo);
    std::fs::rename(&tmp, &alvo)?;
    let _ = std::fs::remove_dir_all(fonte);
    Ok(Importado {
        audio: audio_em(&alvo),
        pasta_album: alvo,
        descartados,
        movido: true,
    })
}

fn importar_soltos(soltos: &[PathBuf], colecao: &Path, recebidos: &Path) -> Result<Importado, ErroImportar> {
    let mut movidos = Vec::new();
    for f in soltos {
        let Some(nome) = f.file_name() else { continue };
        let alvo = colecao.join(nome);
        if !f.exists() {
            if alvo.exists() {
                movidos.push(alvo); // já importado numa tentativa anterior
            }
            continue;
        }
        if !dentro_de(f, recebidos) {
            return recusar(format!("arquivo fora da pasta de recebidos: {}", f.display()));
        }
        if alvo.exists() && std::fs::metadata(&alvo)?.len() == std::fs::metadata(f)?.len() {
            std::fs::remove_file(f)?;
            movidos.push(alvo);
            continue;
        }
        let alvo = livre(&alvo);
        let stem = alvo.file_stem().unwrap_or_default().to_string_lossy();
        let ext = alvo
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let tmp = alvo.with_file_name(format!("{stem}{}{ext}", arquivos::MARCA_PARCIAL));
        copiar_conferido(f, &tmp)?;
        std::fs::rename(&tmp, &alvo)?;
        std::fs::remove_file(f)?;
        movidos.push(alvo);
    }
    let mut audio: Vec<PathBuf> = movidos.into_iter().filter(|p| arquivos::e_fonte(p)).collect();
    audio.sort();
    if audio.is_empty() {
        return recusar("nenhum arquivo de áudio entre as faixas recebidas");
    }
    Ok(Importado {
        pasta_album: colecao.to_path_buf(),
        audio,
        descartados: Vec::new(),
        movido: true,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::Tmp;

    struct Amb {
        t: Tmp,
        colecao: PathBuf,
        recebidos: PathBuf,
    }

    impl Amb {
        fn new(nome: &str) -> Self {
            let t = Tmp::new(nome);
            let colecao = t.0.join("flacs");
            let recebidos = t.0.join("recebidos");
            std::fs::create_dir_all(&colecao).unwrap();
            std::fs::create_dir_all(&recebidos).unwrap();
            Amb { t, colecao, recebidos }
        }
        fn pastas(&self) -> Pastas<'_> {
            Pastas {
                colecao: &self.colecao,
                recebidos: Some(&self.recebidos),
            }
        }
        fn album(&self, base: &Path, nome: &str) -> PathBuf {
            let d = base.join(nome);
            std::fs::create_dir_all(d.join("CD1")).unwrap();
            std::fs::write(d.join("CD1").join("01.flac"), [b'a'; 100]).unwrap();
            std::fs::write(d.join("cover.jpg"), b"j").unwrap();
            std::fs::write(d.join("virus.exe"), b"x").unwrap();
            std::fs::write(d.join("link.url"), b"x").unwrap();
            d
        }
        fn imp(&self, fonte: &Path, soltos: &[PathBuf], destino: Option<&Path>) -> Result<Importado, ErroImportar> {
            importar(fonte, &self.pastas(), "r1", soltos, destino, &mut |_| {})
        }
    }

    #[test]
    fn pasta_da_colecao_fica_como_esta() {
        let a = Amb::new("imp-colecao");
        let d = a.album(&a.colecao, "(1993) Álbum");
        let r = a.imp(&d, &[], None).unwrap();
        assert_eq!(
            (r.pasta_album.as_path(), r.movido, r.audio.len()),
            (d.as_path(), false, 1)
        );
        assert!(d.join("virus.exe").exists());
    }

    #[test]
    fn recebidos_entra_inteiro_e_filtrado() {
        let a = Amb::new("imp-atomico");
        let d = a.album(&a.recebidos, "(1993) Álbum");
        let mut decidido = Vec::new();
        let r = importar(&d, &a.pastas(), "r1", &[], None, &mut |p| {
            decidido.push(p.to_path_buf())
        })
        .unwrap();
        assert_eq!(r.pasta_album, a.colecao.join("(1993) Álbum"));
        assert_eq!(decidido, std::slice::from_ref(&r.pasta_album));
        let mut desc = r.descartados.clone();
        desc.sort();
        assert_eq!(desc, ["link.url", "virus.exe"]);
        assert!(r.pasta_album.join("CD1").join("01.flac").exists());
        assert!(r.pasta_album.join("cover.jpg").exists());
        assert!(!r.pasta_album.join("virus.exe").exists());
        assert!(!d.exists());
        assert!(
            !std::fs::read_dir(&a.colecao)
                .unwrap()
                .any(|e| { e.unwrap().file_name().to_string_lossy().starts_with(PREFIXO_IMPORTANDO) })
        );
        drop(a.t);
    }

    #[test]
    fn nome_repetido_ganha_sufixo() {
        let a = Amb::new("imp-colisao");
        std::fs::create_dir_all(a.colecao.join("(1993) Álbum")).unwrap();
        let d = a.album(&a.recebidos, "(1993) Álbum");
        assert_eq!(
            a.imp(&d, &[], None).unwrap().pasta_album.file_name().unwrap(),
            "(1993) Álbum [2]"
        );
    }

    #[test]
    fn retomar_depois_de_queda_nao_duplica() {
        let a = Amb::new("imp-retomar");
        let d = a.album(&a.recebidos, "(1993) Álbum");
        let alvo = a.colecao.join("(1993) Álbum");
        // a tentativa anterior chegou a renomear
        std::fs::create_dir_all(alvo.join("CD1")).unwrap();
        std::fs::write(alvo.join("CD1").join("01.flac"), [b'a'; 100]).unwrap();
        let r = a.imp(&d, &[], Some(&alvo)).unwrap();
        assert_eq!(r.pasta_album, alvo);
        assert!(!d.exists());
        let nomes: Vec<_> = std::fs::read_dir(&a.colecao)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(nomes, ["(1993) Álbum"]);
    }

    #[test]
    fn sobra_de_tentativa_e_refeita() {
        let a = Amb::new("imp-sobra");
        let d = a.album(&a.recebidos, "(1993) Álbum");
        std::fs::create_dir_all(a.colecao.join(".importando-r1").join("lixo")).unwrap();
        let r = a.imp(&d, &[], None).unwrap();
        assert!(!r.pasta_album.join("lixo").exists());
    }

    #[test]
    fn faixas_soltas() {
        let a = Amb::new("imp-soltas");
        let f = a.recebidos.join("Solta.flac");
        std::fs::write(&f, [b'a'; 10]).unwrap();
        std::fs::write(a.colecao.join("Solta.flac"), [b'b'; 3]).unwrap();
        let r = a.imp(&a.recebidos, std::slice::from_ref(&f), None).unwrap();
        let nomes: Vec<_> = r.audio.iter().map(|p| p.file_name().unwrap().to_owned()).collect();
        assert_eq!(nomes, ["Solta [2].flac"]);
        assert!(!f.exists());
    }

    #[test]
    fn recusa_fora_e_vazio() {
        let a = Amb::new("imp-recusa");
        assert!(matches!(a.imp(&a.t.0, &[], None), Err(ErroImportar::Recusado(_))));
        let vazia = a.recebidos.join("vazia");
        std::fs::create_dir_all(&vazia).unwrap();
        std::fs::write(vazia.join("a.txt"), "x").unwrap();
        assert!(matches!(a.imp(&vazia, &[], None), Err(ErroImportar::Recusado(_))));
        assert!(vazia.exists(), "a origem fica intacta quando falha");
        assert!(matches!(a.imp(&a.recebidos, &[], None), Err(ErroImportar::Recusado(_))));
    }
}
