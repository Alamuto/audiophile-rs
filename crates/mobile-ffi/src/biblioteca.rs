//! A biblioteca do celular (R6.1): o mesmo núcleo do PC (`core-library` + `core-store`) varrendo as
//! pastas do celular e montando a coleção. Regra da prova 5: o Kotlin recebe a coleção inteira em
//! **um** lote e só pede de novo quando ela muda; nada de uma chamada por item de lista.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use core_library::colecao::{Colecao, TipoArtista};
use core_library::{capas, varredura};
use core_store::{Banco, Reproducao};

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ErroBiblioteca {
    #[error("{detalhe}")]
    Falhou { detalhe: String },
}

fn falhou(e: impl std::fmt::Display) -> ErroBiblioteca {
    ErroBiblioteca::Falhou { detalhe: e.to_string() }
}

/// Uma faixa como a interface precisa. `album` é o índice em `ColecaoInfo::albuns`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FaixaInfo {
    pub caminho: String,
    pub titulo: String,
    pub artistas: Vec<String>,
    pub album: u32,
    pub numero: u32,
    pub disco: u32,
    pub ano: u32,
    pub duracao_ms: u64,
    pub generos: Vec<String>,
    /// "FLAC 24/96", "OPUS 160".
    pub qualidade: String,
    /// Hash da capa (para `caminho_capa`).
    pub capa: Option<String>,
    pub adicionada_em: i64,
    pub tocadas: u32,
    pub tocada_em: i64,
    pub amada: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AlbumInfo {
    pub titulo: String,
    pub artista: String,
    pub ano: u32,
    /// Índices em `faixas`, na ordem do disco.
    pub faixas: Vec<u32>,
    pub duracao_ms: u64,
    pub capa: Option<String>,
    pub qualidade: String,
    pub hi_res: bool,
    pub adicionado: i64,
    pub tocado_em: i64,
    pub tocadas: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ArtistaInfo {
    pub nome: String,
    pub albuns: Vec<u32>,
    pub faixas: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GeneroInfo {
    pub nome: String,
    pub faixas: Vec<u32>,
}

/// A coleção inteira, num lote só.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ColecaoInfo {
    pub faixas: Vec<FaixaInfo>,
    pub albuns: Vec<AlbumInfo>,
    /// Artistas de álbum (como a aba Artistas do Spotify).
    pub artistas: Vec<ArtistaInfo>,
    pub generos: Vec<GeneroInfo>,
}

/// O que casou com a busca, em índices da coleção, do mais relevante para o menos.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Achados {
    pub faixas: Vec<u32>,
    pub albuns: Vec<u32>,
    pub artistas: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FaseVarredura {
    Listando,
    Lendo,
    Concluida,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ResumoVarredura {
    pub encontrados: u32,
    pub novos: u32,
    pub alterados: u32,
    pub removidos: u32,
    pub erros: u32,
    pub ms: u64,
}

/// O Kotlin implementa: o andamento da varredura.
#[uniffi::export(with_foreign)]
pub trait OuvinteVarredura: Send + Sync {
    fn andamento(&self, fase: FaseVarredura, feitos: u32, total: u32);
}

#[derive(uniffi::Object)]
pub struct Biblioteca {
    banco: Mutex<Banco>,
    capas: PathBuf,
    colecao: Mutex<Option<Arc<Colecao>>>,
}

/// Abre (ou cria) a biblioteca na pasta de dados do app.
#[uniffi::export]
pub fn abrir_biblioteca(dados: String) -> Result<Arc<Biblioteca>, ErroBiblioteca> {
    let dir = PathBuf::from(dados);
    std::fs::create_dir_all(dir.join("capas")).map_err(falhou)?;
    let banco = Banco::abrir(&dir.join("biblioteca.db")).map_err(falhou)?;
    Ok(Arc::new(Biblioteca {
        banco: Mutex::new(banco),
        capas: dir.join("capas"),
        colecao: Mutex::new(None),
    }))
}

fn u(v: &[usize]) -> Vec<u32> {
    v.iter().map(|&i| i as u32).collect()
}

fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Biblioteca {
    fn montar(&self) -> Result<Arc<Colecao>, ErroBiblioteca> {
        if let Some(c) = self.colecao.lock().unwrap().clone() {
            return Ok(c);
        }
        let (linhas, raizes) = {
            let b = self.banco.lock().unwrap();
            let linhas = b.linhas_colecao().map_err(falhou)?;
            let raizes: Vec<String> = b
                .pastas()
                .map_err(falhou)?
                .into_iter()
                .filter(|p| p.na_colecao)
                .map(|p| p.caminho)
                .collect();
            (linhas, raizes)
        };
        let seps: Vec<&str> = core_library::agrupar::SEPARADORES_PADRAO.to_vec();
        let c = Arc::new(Colecao::montar(linhas, &seps, &[], &raizes));
        *self.colecao.lock().unwrap() = Some(c.clone());
        Ok(c)
    }

    fn sujar(&self) {
        *self.colecao.lock().unwrap() = None;
    }
}

#[uniffi::export]
impl Biblioteca {
    /// Varre as pastas (as que não estão mais na lista saem, com as faixas). Bloqueia: chame fora da
    /// thread da interface.
    pub fn varrer(
        &self,
        pastas: Vec<String>,
        ouvinte: Arc<dyn OuvinteVarredura>,
    ) -> Result<ResumoVarredura, ErroBiblioteca> {
        let t0 = std::time::Instant::now();
        let mut b = self.banco.lock().unwrap();
        // acerta a lista de pastas com o banco
        for p in b.pastas().map_err(falhou)? {
            if !pastas.contains(&p.caminho) {
                b.remover_pasta(p.id).map_err(falhou)?;
            }
        }
        let op = varredura::Opcoes::new(&self.capas);
        let mut r = ResumoVarredura {
            encontrados: 0,
            novos: 0,
            alterados: 0,
            removidos: 0,
            erros: 0,
            ms: 0,
        };
        for p in &pastas {
            let raiz = Path::new(p);
            if !raiz.is_dir() {
                continue;
            }
            let id = b.adicionar_pasta(p).map_err(falhou)?;
            let rel = varredura::varrer(&mut b, id, raiz, None, &op, |g| {
                let fase = match g.fase {
                    varredura::Fase::Listando => FaseVarredura::Listando,
                    varredura::Fase::Lendo => FaseVarredura::Lendo,
                    varredura::Fase::Concluida => FaseVarredura::Concluida,
                };
                ouvinte.andamento(fase, g.feitos as u32, g.total as u32);
            })
            .map_err(falhou)?;
            r.encontrados += rel.encontrados as u32;
            r.novos += rel.novos as u32;
            r.alterados += rel.alterados as u32;
            r.removidos += rel.removidos as u32;
            r.erros += rel.erros_leitura as u32;
        }
        drop(b);
        self.sujar();
        r.ms = t0.elapsed().as_millis() as u64;
        Ok(r)
    }

    /// A coleção inteira, num lote.
    pub fn colecao(&self) -> Result<ColecaoInfo, ErroBiblioteca> {
        let c = self.montar()?;
        Ok(ColecaoInfo {
            faixas: c
                .faixas
                .iter()
                .map(|f| FaixaInfo {
                    caminho: f.caminho.clone(),
                    titulo: f.titulo_ou_arquivo().to_owned(),
                    artistas: f.artistas.clone(),
                    album: f.album_idx as u32,
                    numero: f.numero,
                    disco: f.disco,
                    ano: f.ano,
                    duracao_ms: f.duracao_ms,
                    generos: f.generos.clone(),
                    qualidade: f.qualidade(),
                    capa: f.capa.clone(),
                    adicionada_em: f.adicionada_em,
                    tocadas: f.tocada_vezes,
                    tocada_em: f.tocada_em,
                    amada: f.amada,
                })
                .collect(),
            albuns: c
                .albuns
                .iter()
                .map(|a| AlbumInfo {
                    titulo: a.titulo.clone(),
                    artista: a.artista.clone(),
                    ano: a.ano,
                    faixas: u(&a.faixas),
                    duracao_ms: a.duracao_ms,
                    capa: a.capa.clone(),
                    qualidade: a.qualidade.clone(),
                    hi_res: a.hi_res,
                    adicionado: a.adicionado,
                    tocado_em: a.tocado_em,
                    tocadas: a.tocadas,
                })
                .collect(),
            artistas: c
                .artistas(TipoArtista::Album)
                .iter()
                .map(|a| ArtistaInfo {
                    nome: a.nome.clone(),
                    albuns: u(&a.albuns),
                    faixas: u(&a.faixas),
                })
                .collect(),
            generos: c
                .generos
                .iter()
                .map(|g| GeneroInfo {
                    nome: g.nome.clone(),
                    faixas: u(&g.faixas),
                })
                .collect(),
        })
    }

    /// Busca na coleção (sem acento, aproximada), a cada tecla.
    pub fn buscar(&self, termo: String, limite: u32) -> Result<Achados, ErroBiblioteca> {
        let c = self.montar()?;
        let t = termo.trim();
        if t.is_empty() {
            return Ok(Achados {
                faixas: vec![],
                albuns: vec![],
                artistas: vec![],
            });
        }
        let n = limite as usize;
        let mut faixas =
            c.faixas_em(core_library::colecao::ColunaFaixa::Tocadas, true, t);
        faixas.truncate(n);
        let mut albuns = c.albuns_em(core_library::colecao::OrdemAlbum::MaisTocados, t);
        albuns.truncate(n);
        let mut artistas = c.artistas_em(TipoArtista::Album, t);
        artistas.truncate(n);
        Ok(Achados {
            faixas: u(&faixas),
            albuns: u(&albuns),
            artistas: u(&artistas),
        })
    }

    /// O arquivo da capa: a miniatura da grade (256 px) ou a grande (512 px).
    pub fn caminho_capa(&self, hash: String, grande: bool) -> Option<String> {
        let p = if grande {
            Some(capas::miniatura(&self.capas, &hash)).filter(|p| p.exists())
        } else {
            capas::garantir_grade(&self.capas, &hash)
        };
        p.map(|p| p.to_string_lossy().into_owned())
    }

    /// Uma faixa tocou (conta como tocada a partir da metade ou de 4 minutos, quem decide é o player).
    pub fn tocou(&self, caminho: String, tocado_ms: u64) -> Result<(), ErroBiblioteca> {
        let c = self.montar()?;
        let f = c.faixas.iter().find(|f| f.caminho == caminho);
        let agora = agora_s();
        let b = self.banco.lock().unwrap();
        b.registrar_reproducao(&Reproducao {
            faixa_id: f.map(|f| f.id),
            caminho: caminho.clone(),
            titulo: f.map(|f| f.titulo.clone()).unwrap_or_default(),
            artistas: f.map(|f| f.artistas_texto()).unwrap_or_default(),
            album: f.map(|f| f.album.clone()).unwrap_or_default(),
            duracao_ms: f.map_or(0, |f| f.duracao_ms),
            quando: agora,
            tocado_ms,
            aparelho: "celular".into(),
        })
        .map_err(falhou)?;
        b.contar_reproducao(&caminho, agora).map_err(falhou)?;
        drop(b);
        self.sujar();
        Ok(())
    }

    /// As últimas faixas tocadas (caminhos, da mais recente), sem repetir.
    pub fn recentes(&self, limite: u32) -> Result<Vec<String>, ErroBiblioteca> {
        let h = self.banco.lock().unwrap().historico(limite as usize * 4).map_err(falhou)?;
        let mut v: Vec<String> = Vec::new();
        for r in h {
            if !v.contains(&r.caminho) {
                v.push(r.caminho);
            }
            if v.len() >= limite as usize {
                break;
            }
        }
        Ok(v)
    }

    pub fn amar(&self, caminhos: Vec<String>, amada: bool) -> Result<u32, ErroBiblioteca> {
        let n = self
            .banco
            .lock()
            .unwrap()
            .definir_amada(&caminhos, amada)
            .map_err(falhou)?;
        self.sujar();
        Ok(n as u32)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// WAV PCM 16 bits mono de `ms` milissegundos de silêncio.
    fn wav(ms: u32) -> Vec<u8> {
        let taxa = 8000u32;
        let dados = taxa * ms / 1000 * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + dados).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&taxa.to_le_bytes());
        v.extend_from_slice(&(taxa * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&dados.to_le_bytes());
        v.resize(v.len() + dados as usize, 0);
        v
    }

    struct Mudo;
    impl OuvinteVarredura for Mudo {
        fn andamento(&self, _: FaseVarredura, _: u32, _: u32) {}
    }

    #[test]
    fn varre_monta_busca_e_conta() {
        let base = std::env::temp_dir().join(format!("ffi-biblioteca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musica = base.join("Music").join("Artista X - Disco Y");
        std::fs::create_dir_all(&musica).unwrap();
        let f1 = musica.join("01 - Primeira.wav");
        std::fs::write(&f1, wav(1500)).unwrap();
        std::fs::write(musica.join("02 - Segunda.wav"), wav(800)).unwrap();
        let dados = base.join("dados");

        let bib = abrir_biblioteca(dados.to_string_lossy().into_owned()).unwrap();
        let pasta = base.join("Music").to_string_lossy().into_owned();
        let r = bib.varrer(vec![pasta.clone()], Arc::new(Mudo)).unwrap();
        assert_eq!(r.encontrados, 2);
        assert_eq!(r.novos, 2);

        let c = bib.colecao().unwrap();
        assert_eq!(c.faixas.len(), 2);
        assert_eq!(c.albuns.len(), 1);
        assert_eq!(c.albuns[0].faixas.len(), 2);

        let a = bib.buscar("primeira".into(), 10).unwrap();
        assert_eq!(a.faixas.len(), 1);

        let caminho = c.faixas.iter().find(|f| f.titulo.contains("Primeira")).unwrap().caminho.clone();
        bib.tocou(caminho.clone(), 1500).unwrap();
        assert_eq!(bib.recentes(5).unwrap(), vec![caminho.clone()]);
        let c = bib.colecao().unwrap();
        assert_eq!(c.faixas.iter().find(|f| f.caminho == caminho).unwrap().tocadas, 1);

        assert_eq!(bib.amar(vec![caminho.clone()], true).unwrap(), 1);
        assert!(bib.colecao().unwrap().faixas.iter().any(|f| f.amada));

        // segunda varredura: nada novo; tirar a pasta da lista some com tudo
        let r = bib.varrer(vec![pasta], Arc::new(Mudo)).unwrap();
        assert_eq!(r.novos, 0);
        bib.varrer(vec![], Arc::new(Mudo)).unwrap();
        assert!(bib.colecao().unwrap().faixas.is_empty());
        drop(bib);
        let _ = std::fs::remove_dir_all(&base);
    }
}
