//! O celular escolhe o que recebe (19/12/2026): o catálogo do que há nos prontos, a prévia de uma escolha e a
//! gravação que não passa por cima da edição do outro lado.
//!
//! A escolha cobre **só a pasta dos prontos**: é de lá que saem os arquivos. As músicas da biblioteca que não
//! estão nela são contadas (`fora`) para a tela poder dizer isso.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use core_model::Event;
use serde::Serialize;
use serde_json::{Value, json};
use sync::aparelhos::Aparelho;
use sync::manifesto::{self, Regras};
use sync::selecao::{AlbumPronto, Contexto, Selecao, chave_musica, e_audio, escolher};

use crate::{Erro, Motor, Res};

/// Músicas por página do catálogo (perto de 250 KB de JSON).
const MUSICAS_POR_PAGINA: usize = 2_000;
/// Quantas das mais tocadas o catálogo aponta, em ordem.
const MAIS_TOCADAS: usize = 500;
/// Capas por chamada e o lado delas (linhas de 48 dp).
const CAPAS_POR_VEZ: usize = 48;
const CAPA_PX: u32 = 128;
/// Itens nomeados na lista do que sai.
const NOMES: usize = 200;

/// Uma música do catálogo. Nomes curtos: são milhares de linhas.
#[derive(Debug, Clone, Serialize)]
pub struct MusicaDoCatalogo {
    /// O nome do arquivo na pasta do álbum.
    pub f: String,
    /// Título, artista (vazio: o do álbum), número da faixa, duração (ms) e bytes.
    pub t: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub a: String,
    pub n: u32,
    pub d: u64,
    pub b: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlbumDoCatalogo {
    /// A pasta nos prontos: é o que a escolha guarda. A primeira parte é o "artista" da escolha.
    pub p: String,
    /// Título, artista e o hash da capa.
    pub t: String,
    pub a: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c: Option<String>,
    pub m: Vec<MusicaDoCatalogo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistDoCatalogo {
    pub nome: String,
    pub musicas: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Catalogo {
    pub versao: String,
    pub albuns: Vec<AlbumDoCatalogo>,
    pub playlists: Vec<PlaylistDoCatalogo>,
    /// Músicas da biblioteca do PC que não estão nos prontos.
    pub fora: usize,
}

impl Catalogo {
    pub fn musicas(&self) -> usize {
        self.albuns.iter().map(|a| a.m.len()).sum()
    }

    /// Uma página: os álbuns a partir de `desde` até encher, e onde começa a próxima.
    pub fn pagina(&self, desde: usize) -> Value {
        let desde = desde.min(self.albuns.len());
        let mut n = 0;
        let mut fim = desde;
        while fim < self.albuns.len() && n < MUSICAS_POR_PAGINA {
            n += self.albuns[fim].m.len();
            fim += 1;
        }
        json!({
            "versao": self.versao,
            "albuns": &self.albuns[desde..fim],
            "proximo": (fim < self.albuns.len()).then_some(fim),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct QueSai {
    pub titulo: String,
    pub album: String,
}

/// O que acontece com uma escolha, antes de gravar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Previa {
    pub musicas: usize,
    pub albuns: usize,
    pub bytes: u64,
    pub baixar_musicas: usize,
    pub baixar_bytes: u64,
    pub sair_musicas: usize,
    /// Com as capas e letras: é este número que a pessoa confirma.
    pub sair_arquivos: usize,
    pub sair_bytes: u64,
    pub sair: Vec<QueSai>,
    pub fora_por_espaco: usize,
    pub musicas_fora_por_espaco: usize,
    pub fora_por_limpeza: usize,
    pub nao_achadas: usize,
    /// A escolha não leva nada: o que já está no aparelho fica.
    pub fica_como_esta: bool,
}

/// Por que a escolha não foi gravada.
#[derive(Debug)]
pub enum NaoGravou {
    /// O outro lado mudou a escolha no meio: aqui está a de agora.
    Mudou(Box<Selecao>),
    /// Sairiam mais arquivos do aparelho do que os confirmados.
    SaiMais(usize),
    Erro(Erro),
}

impl From<Erro> for NaoGravou {
    fn from(e: Erro) -> Self {
        NaoGravou::Erro(e)
    }
}

/// "03 - Título.opus" → "Título" (para o que a biblioteca do PC não conhece).
pub fn titulo_do_arquivo(nome: &str) -> (u32, String) {
    let base = nome.rsplit_once('.').map_or(nome, |(n, _)| n);
    let digitos = base.chars().take_while(char::is_ascii_digit).count();
    let resto = base[digitos..].trim_start_matches([' ', '.', '-', '_']);
    if digitos == 0 || digitos > 3 || resto.is_empty() || resto.len() == base.len() - digitos {
        return (0, base.to_owned());
    }
    (base[..digitos].parse().unwrap_or(0), resto.to_owned())
}

fn nomes(s: &str) -> String {
    s.split(';')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Extra do app ou playlist: não é música da escolha.
fn e_extra(rel: &str) -> bool {
    !rel.contains('/') || rel.starts_with("Playlists/") || rel.starts_with(manifesto::AUDIOFILO)
}

impl Motor {
    fn prontos_ou_erro(&self) -> Res<PathBuf> {
        let p = self.config().esteira.prontos;
        if p.as_os_str().is_empty() || !p.is_dir() {
            return Err(Erro::Arquivo("o PC não tem pasta de prontos".into()));
        }
        Ok(p)
    }

    fn albuns_prontos(&self, prontos: &Path) -> manifesto::Albuns {
        let regras = Regras {
            ignorar: self.config().rede.ignorar.clone(),
            ..Default::default()
        };
        manifesto::listar(prontos, &regras, crate::sincronia::agora_s()).0
    }

    /// Tudo o que dá para escolher, com os nomes que a biblioteca do PC dá às músicas.
    pub fn catalogo_dos_prontos(&self) -> Res<Catalogo> {
        let prontos = self.prontos_ou_erro()?;
        let albuns = self.albuns_prontos(&prontos);
        let existem: HashSet<String> = albuns
            .iter()
            .flat_map(|(_, v)| v.iter())
            .filter(|x| e_audio(&x.rel))
            .map(|x| chave_musica(&x.rel))
            .collect();
        // cada linha da biblioteca → a música dos prontos que saiu dela
        let colecao = self.config().esteira.colecao;
        let mapa = core_pipeline::curadoria::playlists::MapaFaixas::new(&colecao, &prontos);
        let mut linhas: HashMap<String, core_store::LinhaColecao> = HashMap::new();
        let mut fora = 0;
        for l in self.com_banco(|b| b.linhas_colecao())? {
            let p = Path::new(&l.caminho);
            let chave = match crate::sincronia::rel_de(&prontos, p) {
                Some(rel) => Some(chave_musica(&rel)),
                None => mapa
                    .destinos(p)
                    .iter()
                    .filter_map(|d| crate::sincronia::rel_de(&prontos, d))
                    .map(|r| chave_musica(&r))
                    .find(|k| existem.contains(k)),
            };
            match chave.filter(|k| existem.contains(k)) {
                Some(k) => {
                    linhas.entry(k).or_insert(l);
                }
                None => fora += 1,
            }
        }
        let mut v = Vec::with_capacity(albuns.len());
        for (pasta, arqs) in albuns {
            let mut a = AlbumDoCatalogo {
                t: String::new(),
                a: String::new(),
                c: None,
                m: Vec::new(),
                p: pasta,
            };
            for x in arqs.iter().filter(|x| e_audio(&x.rel)) {
                let nome = x.rel.rsplit('/').next().unwrap_or(&x.rel);
                let (n, titulo) = titulo_do_arquivo(nome);
                let l = linhas.get(&chave_musica(&x.rel));
                if let Some(l) = l {
                    if a.t.is_empty() {
                        a.t = l.album.clone();
                        a.a = Some(nomes(&l.artistas_album))
                            .filter(|x| !x.is_empty())
                            .unwrap_or_else(|| nomes(&l.artistas));
                    }
                    if a.c.is_none() {
                        a.c = l.capa.clone().filter(|c| !c.is_empty());
                    }
                }
                a.m.push(MusicaDoCatalogo {
                    f: nome.to_owned(),
                    t: l.map(|l| l.titulo.clone()).filter(|t| !t.is_empty()).unwrap_or(titulo),
                    a: l.map(|l| nomes(&l.artistas)).unwrap_or_default(),
                    n: l.map(|l| l.disco.saturating_sub(1) * 100 + l.faixa)
                        .filter(|n| *n > 0)
                        .unwrap_or(n),
                    d: l.map_or(0, |l| l.duracao_ms),
                    b: x.tamanho,
                });
            }
            if a.t.is_empty() {
                a.t = a.p.rsplit('/').next().unwrap_or("").to_owned();
            }
            if a.a.is_empty() {
                a.a = a.p.split('/').next().unwrap_or("").to_owned();
            }
            for m in &mut a.m {
                if m.a == a.a {
                    m.a.clear();
                }
            }
            a.m.sort_by(|x, y| x.n.cmp(&y.n).then(x.f.cmp(&y.f)));
            v.push(a);
        }
        v.sort_by_cached_key(|a| (a.a.to_lowercase(), a.t.to_lowercase(), a.p.clone()));
        let mut playlists: Vec<PlaylistDoCatalogo> = crate::sincronia::playlists_dos_prontos(&prontos)
            .into_iter()
            .map(|(nome, texto)| PlaylistDoCatalogo {
                musicas: sync::selecao::musicas_da_playlist(&texto)
                    .iter()
                    .filter(|k| existem.contains(*k))
                    .count(),
                nome,
            })
            .collect();
        playlists.sort_by_cached_key(|p| p.nome.to_lowercase());
        let bytes = serde_json::to_vec(&(&v, &playlists, fora)).unwrap_or_default();
        Ok(Catalogo {
            versao: blake3::hash(&bytes).to_hex()[..16].to_owned(),
            albuns: v,
            playlists,
            fora,
        })
    }

    /// O que muda sem mudar o catálogo: as mais tocadas (na ordem) e as curtidas, pelo número da música no
    /// catálogo (a contagem corrida, álbum por álbum).
    pub fn catalogo_vivo(&self, a: &Aparelho, c: &Catalogo) -> Value {
        let cx = match self.prontos_ou_erro() {
            Ok(p) => self.contexto_da_escolha(a, &p),
            Err(_) => Contexto::default(),
        };
        let mut mais: Vec<(u64, usize)> = Vec::new();
        let mut curtidas: Vec<usize> = Vec::new();
        let musicas = c
            .albuns
            .iter()
            .flat_map(|al| al.m.iter().map(|m| format!("{}/{}", al.p, m.f)));
        for (i, rel) in musicas.enumerate() {
            let k = chave_musica(&rel);
            if let Some(n) = cx.vezes_musica.get(&k).filter(|n| **n > 0) {
                mais.push((*n, i));
            }
            if cx.curtidas.contains(&k) {
                curtidas.push(i);
            }
        }
        mais.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        json!({
            "mais": mais.iter().take(MAIS_TOCADAS).map(|x| x.1).collect::<Vec<_>>(),
            "tocadas": mais.len(),
            "curtidas": curtidas,
        })
    }

    /// Miniaturas pequenas das capas pedidas: hash → JPEG em base64. Só o que está no cache de capas.
    pub fn capas_do_catalogo(&self, hashes: &[String]) -> Value {
        let dir = self.locais().capas();
        let mut r = serde_json::Map::new();
        for h in hashes.iter().take(CAPAS_POR_VEZ) {
            if h.is_empty() || !h.chars().all(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            if let Some(j) = core_library::capas::pequena(&dir, h, CAPA_PX) {
                r.insert(h.clone(), json!(base64::engine::general_purpose::STANDARD.encode(j)));
            }
        }
        Value::Object(r)
    }

    /// O que vai, o que falta baixar e o que sai do aparelho com esta escolha. Não grava nada.
    pub fn previa_da_escolha(&self, a: &Aparelho, s: &Selecao) -> Res<Previa> {
        let prontos = self.prontos_ou_erro()?;
        let albuns = self.albuns_prontos(&prontos);
        let cx = if s.tudo_mesmo() {
            Contexto::default()
        } else {
            self.contexto_da_escolha(a, &prontos)
        };
        let vistos: Vec<AlbumPronto> = albuns.iter().map(|(p, v)| AlbumPronto::de(p, v)).collect();
        let e = escolher(&vistos, s, &cx);
        let tem = self.com_banco(|b| b.sync_entregues(&a.id))?;
        let mut r = Previa {
            albuns: e.vao.len(),
            fora_por_espaco: e.fora_por_espaco,
            musicas_fora_por_espaco: e.musicas_fora_por_espaco,
            fora_por_limpeza: e.fora_por_limpeza,
            nao_achadas: e.nao_achadas,
            fica_como_esta: !s.tudo && e.vao.is_empty(),
            ..Default::default()
        };
        let mut vai: HashSet<&str> = HashSet::new();
        let mut tamanho: HashMap<&str, u64> = HashMap::new();
        for x in albuns.iter().flat_map(|(_, v)| v.iter()) {
            tamanho.insert(&x.rel, x.tamanho);
            if !e.leva(&x.rel) {
                continue;
            }
            vai.insert(&x.rel);
            let musica = usize::from(e_audio(&x.rel));
            r.musicas += musica;
            r.bytes += x.tamanho;
            if !tem.contains_key(&x.rel) {
                r.baixar_musicas += musica;
                r.baixar_bytes += x.tamanho;
            }
        }
        if r.fica_como_esta {
            return Ok(r);
        }
        let mut saem: Vec<&String> = tem
            .keys()
            .filter(|k| !vai.contains(k.as_str()) && !e_extra(k))
            .collect();
        saem.sort();
        for k in saem {
            r.sair_arquivos += 1;
            r.sair_bytes += tamanho.get(k.as_str()).copied().unwrap_or(0);
            if !e_audio(k) {
                continue;
            }
            r.sair_musicas += 1;
            if r.sair.len() < NOMES {
                let mut v = k.rsplit('/');
                let (_, titulo) = titulo_do_arquivo(v.next().unwrap_or(""));
                r.sair.push(QueSai {
                    titulo,
                    album: v.next().unwrap_or("").to_owned(),
                });
            }
        }
        Ok(r)
    }

    /// O aparelho com a escolha guardada, e o texto dela no banco.
    fn escolha_guardada(&self, id: &str) -> Res<(Aparelho, Selecao, String)> {
        let a = self
            .com_banco(|b| b.aparelho(id))?
            .ok_or_else(|| Erro::Arquivo(format!("aparelho {id} não existe")))?;
        let texto = a.selecao.clone();
        let a = Aparelho::from(a);
        let s = Selecao::de(&a.selecao);
        Ok((a, s, texto))
    }

    /// Grava a escolha **se** ela ainda é a `base` de onde a edição partiu, e se não saem do aparelho mais
    /// arquivos do que os confirmados em `sair`. É assim que o PC e o celular editam a mesma escolha sem um
    /// apagar a edição do outro.
    pub fn aparelho_escolher_de(
        &self,
        id: &str,
        s: Selecao,
        base: Option<&Selecao>,
        sair: Option<usize>,
    ) -> Result<Selecao, NaoGravou> {
        let s = s.validar().map_err(Erro::Arquivo)?;
        let (a, atual, texto) = self.escolha_guardada(id)?;
        if base.is_some_and(|b| *b != atual) {
            return Err(NaoGravou::Mudou(Box::new(atual)));
        }
        if let Some(max) = sair {
            let n = self.previa_da_escolha(&a, &s)?.sair_arquivos;
            if n > max {
                return Err(NaoGravou::SaiMais(n));
            }
        }
        let novo = s.para_json().to_string();
        if !self.com_banco(|b| b.aparelho_selecao_se(id, &novo, &texto))? {
            return Err(NaoGravou::Mudou(Box::new(self.escolha_guardada(id)?.1)));
        }
        self.escolha_mudou(id);
        Ok(s)
    }

    /// Avisa as telas, os aparelhos (para largar a rodada com a lista velha) e reavalia os pedidos.
    pub(crate) fn escolha_mudou(&self, id: &str) {
        self.avisar(Event::DevicesChanged);
        if let Some(r) = self.remoto() {
            r.servidor().publicar(&json!({"type": "selection.changed", "id": id}));
        }
        self.sincronia_avaliar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn titulo_pelo_nome_do_arquivo() {
        assert_eq!(titulo_do_arquivo("03 - Teardrop.opus"), (3, "Teardrop".into()));
        assert_eq!(titulo_do_arquivo("1979.opus"), (0, "1979".into()));
        assert_eq!(titulo_do_arquivo("7empest.opus"), (0, "7empest".into()));
        assert_eq!(titulo_do_arquivo("Ágape.opus"), (0, "Ágape".into()));
    }

    #[test]
    fn paginas_cobrem_tudo_sem_repetir() {
        let musica = MusicaDoCatalogo {
            f: "x".into(),
            t: "x".into(),
            a: String::new(),
            n: 1,
            d: 0,
            b: 1,
        };
        let c = Catalogo {
            versao: "v".into(),
            albuns: (0..10)
                .map(|i| AlbumDoCatalogo {
                    p: format!("A/{i}"),
                    t: String::new(),
                    a: String::new(),
                    c: None,
                    m: vec![musica.clone(); 700],
                })
                .collect(),
            ..Default::default()
        };
        let (mut desde, mut vistos, mut paginas) = (0, Vec::new(), 0);
        loop {
            let p = c.pagina(desde);
            vistos.extend(p["albuns"].as_array().unwrap().iter().map(|a| a["p"].clone()));
            paginas += 1;
            match p["proximo"].as_u64() {
                Some(n) => desde = n as usize,
                None => break,
            }
        }
        assert_eq!((vistos.len(), vistos[9].as_str(), paginas), (10, Some("A/9"), 4));
        assert_eq!(c.pagina(99)["albuns"], json!([]));
    }
}
