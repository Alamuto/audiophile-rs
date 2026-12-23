//! O catálogo de fora (o MusicBrainz) e o que a pessoa guardou dele: artistas que acompanha, álbuns para depois
//! e o que saiu de novo. Fica em `salvos.json`, na pasta de dados.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use core_meta::musicbrainz;
use core_model::trava::Trava as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Erro, Motor, Res};

/// De quanto em quanto tempo procurar novidades de cada artista.
const CONFERIR_S: i64 = 86_400;
/// Uma gravação por vez: a tela e o relógio podem mexer juntos.
static ARQUIVO: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Album {
    /// ID do grupo de lançamento no MusicBrainz.
    pub grupo: String,
    pub titulo: String,
    pub artista: String,
    /// `AAAA`, `AAAA-MM` ou `AAAA-MM-DD`; vazio se ninguém sabe.
    pub data: String,
    /// Album, Single, EP…
    pub tipo: String,
}

impl Album {
    pub fn ano(&self) -> Option<i32> {
        self.data.get(..4)?.parse().ok()
    }

    pub fn consulta(&self) -> String {
        format!("{} {}", self.artista, self.titulo)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Artista {
    pub mbid: String,
    pub nome: String,
    /// O que ajuda a distinguir de outro com o mesmo nome ("banda de Recife").
    pub sobre: String,
    /// Os álbuns que ele já tinha quando se olhou da última vez.
    pub conhecidos: BTreeSet<String>,
    /// Quando se olhou (0: ainda não).
    pub conferido: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Salvos {
    pub artistas: Vec<Artista>,
    pub albuns: Vec<Album>,
    /// O que saiu dos artistas acompanhados e a pessoa ainda não dispensou.
    pub novidades: Vec<Album>,
}

impl Salvos {
    pub fn tem_artista(&self, mbid: &str) -> bool {
        self.artistas.iter().any(|a| a.mbid == mbid)
    }

    pub fn tem_album(&self, grupo: &str) -> bool {
        self.albuns.iter().any(|a| a.grupo == grupo)
    }

    /// Anota os álbuns que o artista tem agora. Na primeira vez nada é novidade: é só o que já existia.
    fn atualizar(&mut self, mbid: &str, lista: Vec<Album>, agora: i64) -> usize {
        let Some(a) = self.artistas.iter_mut().find(|a| a.mbid == mbid) else {
            return 0;
        };
        let primeira = a.conferido == 0;
        a.conferido = agora;
        let mut n = 0;
        for x in lista {
            if a.conhecidos.insert(x.grupo.clone()) && !primeira {
                self.novidades.insert(0, x);
                n += 1;
            }
        }
        n
    }
}

/// O que o catálogo achou; em cada álbum, se a coleção já tem.
#[derive(Debug, Clone, Default)]
pub struct Achados {
    pub artistas: Vec<Artista>,
    pub albuns: Vec<(Album, bool)>,
}

fn t(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_owned()
}

fn album_de(v: &Value, artista: Option<&str>) -> Option<Album> {
    let a = Album {
        grupo: t(v, "id"),
        titulo: t(v, "title"),
        artista: artista.map_or_else(|| musicbrainz::creditos(v), str::to_owned),
        data: t(v, "first-release-date"),
        tipo: t(v, "primary-type"),
    };
    (!a.grupo.is_empty() && !a.titulo.is_empty()).then_some(a)
}

fn artista_de(v: &Value) -> Option<Artista> {
    let a = Artista {
        mbid: t(v, "id"),
        nome: t(v, "name"),
        sobre: [t(v, "disambiguation"), t(v, "country")]
            .into_iter()
            .find(|x| !x.is_empty())
            .unwrap_or_default(),
        ..Default::default()
    };
    (!a.mbid.is_empty() && !a.nome.is_empty()).then_some(a)
}

fn itens<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}

/// Os que casam bem com a busca: o MusicBrainz sempre completa a lista com o que é só parecido.
fn bons<'a>(v: &'a Value, k: &str, minimo: i64) -> impl Iterator<Item = &'a Value> {
    itens(v, k).filter(move |x| x["score"].as_i64().unwrap_or(100) >= minimo)
}

/// Os álbuns do artista, sem coletâneas nem ao vivo.
fn discografia(mbid: &str, nome: &str) -> core_meta::http::Res<Vec<Album>> {
    let v = musicbrainz::grupos_do_artista(mbid, 100)?;
    Ok(itens(&v, "release-groups")
        .filter(|g| g["secondary-types"].as_array().is_none_or(Vec::is_empty))
        .filter_map(|g| album_de(g, Some(nome)))
        .collect())
}

fn ler(arquivo: &Path) -> Salvos {
    std::fs::read_to_string(arquivo)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn gravar(arquivo: &Path, s: &Salvos) -> std::io::Result<()> {
    let tmp = arquivo.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
    std::fs::rename(&tmp, arquivo)
}

impl Motor {
    fn arquivo_salvos(&self) -> PathBuf {
        self.locais().dados.join("salvos.json")
    }

    pub fn salvos(&self) -> Salvos {
        ler(&self.arquivo_salvos())
    }

    pub fn mexer_salvos<T>(&self, f: impl FnOnce(&mut Salvos) -> T) -> Res<T> {
        let _um = ARQUIVO.trava();
        let arq = self.arquivo_salvos();
        let mut s: Salvos = core_library::guardado::ler_para_mudar(&arq)?;
        let r = f(&mut s);
        gravar(&arq, &s).map_err(|e| Erro::Arquivo(e.to_string()))?;
        Ok(r)
    }

    /// Procura artistas e álbuns no MusicBrainz. Demora alguns segundos: fora da linha da interface.
    pub fn procurar_no_catalogo(&self, q: &str) -> Result<Achados, String> {
        musicbrainz::definir_contato(&self.config().esteira.contato_musicbrainz);
        let e = |e: core_meta::http::ErroRede| e.to_string();
        let artistas = musicbrainz::procurar("artist", q, 8).map_err(e)?;
        let artistas: Vec<Artista> = bons(&artistas, "artists", 85).filter_map(artista_de).take(4).collect();
        // o nome de um artista pede os discos dele, não os discos de outros que têm esse nome
        let dele = artistas
            .first()
            .filter(|a| core_store::dobrar(&a.nome) == core_store::dobrar(q.trim()));
        let albuns = match dele {
            Some(a) => {
                let mut l = discografia(&a.mbid, &a.nome).map_err(e)?;
                l.sort_by(|a, b| b.data.cmp(&a.data));
                l
            }
            None => {
                let v = musicbrainz::procurar("release-group", q, 40).map_err(e)?;
                bons(&v, "release-groups", 60)
                    .filter_map(|v| album_de(v, None))
                    .collect()
            }
        };
        Ok(Achados {
            artistas,
            albuns: albuns
                .into_iter()
                .map(|a| {
                    let tem = self.ja_tenho(&a.artista, &a.titulo, "").is_ok_and(|j| j.na_colecao);
                    (a, tem)
                })
                .collect(),
        })
    }

    /// Procura o que saiu dos artistas acompanhados que ainda não foram olhados hoje. Devolve quantos são novos.
    pub fn conferir_novidades(&self) -> usize {
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let vencidos: Vec<Artista> = self
            .salvos()
            .artistas
            .into_iter()
            .filter(|a| agora - a.conferido >= CONFERIR_S)
            .collect();
        let mut n = 0;
        for a in vencidos {
            match discografia(&a.mbid, &a.nome) {
                Ok(l) => n += self.mexer_salvos(|s| s.atualizar(&a.mbid, l, agora)).unwrap_or(0),
                Err(e) => {
                    tracing::debug!("novidades: {e}");
                    break;
                }
            }
        }
        n
    }
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;

    fn album(id: &str) -> Album {
        Album {
            grupo: id.into(),
            titulo: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn so_o_que_apareceu_depois_e_novidade() {
        let mut s = Salvos {
            artistas: vec![Artista {
                mbid: "a".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(s.atualizar("a", vec![album("1"), album("2")], 10), 0);
        assert_eq!(s.atualizar("a", vec![album("1"), album("2"), album("3")], 20), 1);
        assert_eq!(s.atualizar("a", vec![album("3")], 30), 0);
        assert_eq!(s.novidades, [album("3")]);
        assert_eq!(s.atualizar("outro", vec![album("9")], 30), 0);
    }

    #[test]
    fn le_o_musicbrainz_e_larga_o_que_so_parece() {
        let v = json!({"release-groups": [
            {"id": "g", "score": 100, "title": "Sol", "first-release-date": "1999-05", "primary-type": "Album",
             "artist-credit": [{"name": "Banda", "joinphrase": ""}]},
            {"id": "h", "score": 20, "title": "Outro"}
        ]});
        let l: Vec<Album> = bons(&v, "release-groups", 60)
            .filter_map(|x| album_de(x, None))
            .collect();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].ano(), l[0].consulta().as_str()), (Some(1999), "Banda Sol"));
        assert!(artista_de(&json!({"id": "a"})).is_none());
    }
}
