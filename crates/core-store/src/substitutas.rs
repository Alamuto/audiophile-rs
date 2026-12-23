//! Substitutas para as faixas de uma playlist cujo arquivo sumiu: a mesma música, outra cópia que já está
//! na coleção. Nunca copia arquivo nenhum: só troca o caminho da entrada da playlist.
//!
//! - [`Banco::procurar_substitutas`] diz, para cada entrada que falta, se há uma cópia certa
//!   ([`Par::Uma`]), mais de uma possível ([`Par::Varias`]: a pessoa escolhe) ou nenhuma.
//! - [`Banco::usar_substituta`] faz a troca e a registra em `playlist_trocas`;
//!   [`Banco::desfazer_troca`] devolve o caminho de antes.
//!
//! O que se sabe de uma entrada que falta vem de `faixas_saidas` (título, artistas, álbum e duração
//! guardados quando o arquivo saiu) ou, sem esse registro, só do caminho (o nome do arquivo dá o título e
//! as pastas costumam ter o nome do artista).

use std::collections::{HashMap, HashSet};

use rusqlite::params;

use crate::religar::{FOLGA_MS, chave, principal, titulos_do_arquivo};
use crate::{Banco, Res, agora_s};

/// Os formatos sem perdas (os mesmos da busca de qualidade do `core-pipeline`).
const SEM_PERDAS: &[&str] = &["flac", "wav", "aiff", "aif", "ape", "wv", "alac", "dsf", "dff"];

/// O que o banco guardou de uma faixa que saiu: título, artistas, álbum e duração.
type Saida = (String, String, String, i64);

/// Uma cópia da coleção que pode ficar no lugar de uma faixa que falta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opcao {
    pub caminho: String,
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub duracao_ms: i64,
    pub formato: String,
    pub bits: i64,
    pub taxa: i64,
    pub kbps: i64,
    /// FLAC falso (o Verificador): os kbps prováveis de onde veio. 0: não é falso, ou não se sabe
    pub fonte_kbps: i64,
}

impl Opcao {
    pub fn sem_perdas(&self) -> bool {
        let f = self.formato.trim_start_matches('.').to_ascii_lowercase();
        self.fonte_kbps == 0 && SEM_PERDAS.contains(&f.as_str())
    }

    /// Maior é melhor: sem perdas ganha de com perdas; depois mais bits, maior amostragem e maior taxa.
    /// A cópia guardada em `_substituidos` (a velha, depois de uma troca de qualidade) perde de todas.
    fn nota(&self) -> (bool, bool, i64, i64, i64) {
        let (bits, taxa, kbps) = if self.fonte_kbps > 0 {
            (0, 0, self.fonte_kbps)
        } else {
            (self.bits, self.taxa, self.kbps)
        };
        (
            !self.caminho.contains("_substituidos"),
            self.sem_perdas(),
            bits,
            taxa,
            kbps,
        )
    }
}

/// O que a procura achou para uma entrada que falta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Par {
    /// A mesma música, sem dúvida: a de melhor qualidade entre as cópias.
    Uma(Opcao),
    /// Mais de uma gravação possível (ou o artista não se confirma): a pessoa escolhe. Melhor primeiro.
    Varias(Vec<Opcao>),
    Nenhuma,
}

/// Uma entrada da playlist cujo arquivo sumiu, e o que há para pôr no lugar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Falta {
    pub playlist: i64,
    /// o caminho que sumiu
    pub de: String,
    /// o título que se sabe (das tags guardadas ou do nome do arquivo)
    pub titulo: String,
    pub artista: String,
    pub par: Par,
}

/// Uma troca feita (pode ser desfeita).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Troca {
    pub id: i64,
    pub playlist: i64,
    pub posicao: i64,
    pub de: String,
    pub para: String,
    pub quando: i64,
}

/// O que se sabe de uma entrada que falta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Alvo {
    /// chaves de título possíveis, a mais provável primeiro
    pub titulos: Vec<String>,
    /// chave do artista principal (vazia: não se sabe)
    pub artista: String,
    /// chave do álbum (vazia: não se sabe)
    pub album: String,
    /// 0: não se sabe
    pub duracao_ms: i64,
    /// chave das pastas do caminho que sumiu (para confirmar o artista pelo nome da pasta)
    pub pastas: String,
}

impl Alvo {
    /// Pelo registro de quando a faixa saiu.
    pub fn das_tags(titulo: &str, artistas: &str, album: &str, duracao_ms: i64, caminho: &str) -> Self {
        let mut a = Self::do_caminho(caminho);
        let t = chave(titulo);
        if !t.is_empty() {
            a.titulos.retain(|x| *x != t);
            a.titulos.insert(0, t);
        }
        a.artista = chave(principal(artistas));
        a.album = chave(album);
        a.duracao_ms = duracao_ms;
        a
    }

    /// Só pelo caminho.
    pub fn do_caminho(caminho: &str) -> Self {
        let pastas = caminho.rsplit_once(['/', '\\']).map_or("", |(d, _)| d);
        Self {
            titulos: titulos_do_arquivo(caminho),
            pastas: chave(pastas),
            ..Self::default()
        }
    }
}

/// Grupos de gravações: ordena pela duração e corta onde ela salta mais que a folga.
fn gravacoes(mut v: Vec<&Opcao>) -> Vec<Vec<&Opcao>> {
    v.sort_by_key(|o| o.duracao_ms);
    let mut grupos: Vec<Vec<&Opcao>> = Vec::new();
    for o in v {
        match grupos.last_mut() {
            Some(g) if o.duracao_ms - g[0].duracao_ms <= FOLGA_MS => g.push(o),
            _ => grupos.push(vec![o]),
        }
    }
    grupos
}

fn melhor<'a>(v: &[&'a Opcao]) -> &'a Opcao {
    v.iter()
        .copied()
        .max_by(|a, b| a.nota().cmp(&b.nota()).then_with(|| b.caminho.cmp(&a.caminho)))
        .expect("grupo vazio")
}

/// A decisão, sem banco: `por_titulo` são as cópias da coleção agrupadas pela chave do título.
///
/// - Artista conhecido (das tags): tem de ser o mesmo. Desconhecido: confirma-se quando o nome do artista
///   da cópia aparece nas pastas do caminho que sumiu; sem confirmação, a pessoa escolhe.
/// - Duração conhecida: a até 3 s. Desconhecida e mais de uma gravação (ao vivo e de estúdio): a pessoa
///   escolhe.
/// - Álbum conhecido e presente entre as cópias: fica só com as dele.
/// - Entre cópias da mesma gravação, a de melhor qualidade.
pub fn parear(alvo: &Alvo, por_titulo: &HashMap<String, Vec<Opcao>>) -> Par {
    let Some(todas) = alvo
        .titulos
        .iter()
        .find_map(|t| por_titulo.get(t).filter(|v| !v.is_empty()))
    else {
        return Par::Nenhuma;
    };
    let mesmo_artista = |o: &Opcao| chave(principal_de(o)) == alvo.artista;
    let (mut v, confirmado): (Vec<&Opcao>, bool) = if alvo.artista.is_empty() {
        let pela_pasta: Vec<&Opcao> = todas
            .iter()
            .filter(|o| {
                let a = chave(principal_de(o));
                !a.is_empty() && alvo.pastas.contains(&a)
            })
            .collect();
        if pela_pasta.is_empty() {
            (todas.iter().collect(), false)
        } else {
            (pela_pasta, true)
        }
    } else {
        (todas.iter().filter(|o| mesmo_artista(o)).collect(), true)
    };
    if alvo.duracao_ms > 0 {
        v.retain(|o| (o.duracao_ms - alvo.duracao_ms).abs() <= FOLGA_MS);
    }
    if v.is_empty() {
        return Par::Nenhuma;
    }
    if !alvo.album.is_empty() && v.iter().any(|o| chave(&o.album) == alvo.album) {
        v.retain(|o| chave(&o.album) == alvo.album);
    }
    let grupos = if alvo.duracao_ms > 0 { vec![v] } else { gravacoes(v) };
    if confirmado && grupos.len() == 1 {
        return Par::Uma(melhor(&grupos[0]).clone());
    }
    let mut opcoes: Vec<Opcao> = grupos.iter().map(|g| melhor(g).clone()).collect();
    opcoes.sort_by(|a, b| b.nota().cmp(&a.nota()).then_with(|| a.caminho.cmp(&b.caminho)));
    Par::Varias(opcoes)
}

/// O artista principal de uma opção (guardado já como o principal).
fn principal_de(o: &Opcao) -> &str {
    &o.artista
}

impl Banco {
    /// As cópias da coleção (só as pastas da coleção), pela chave do título.
    fn opcoes_da_colecao(&self) -> Res<HashMap<String, Vec<Opcao>>> {
        let mut st = self.conn.prepare(
            "SELECT f.caminho, f.titulo, f.artistas, f.album, f.duracao_ms, f.formato, f.bits, f.taxa, f.kbps
               FROM faixas f JOIN pastas p ON p.id = f.pasta_id
              WHERE f.titulo <> '' AND f.leitura_ok <> 0 AND p.na_colecao <> 0",
        )?;
        let mut m: HashMap<String, Vec<Opcao>> = HashMap::new();
        for o in st.query_map([], |r| {
            let artistas: String = r.get(2)?;
            Ok(Opcao {
                caminho: r.get(0)?,
                titulo: r.get(1)?,
                artista: principal(&artistas).to_owned(),
                album: r.get(3)?,
                duracao_ms: r.get(4)?,
                formato: r.get(5)?,
                bits: r.get(6)?,
                taxa: r.get(7)?,
                kbps: r.get(8)?,
                fonte_kbps: 0,
            })
        })? {
            let o = o?;
            m.entry(chave(&o.titulo)).or_default().push(o);
        }
        Ok(m)
    }

    /// O que o banco guardou das entradas da playlist cujo arquivo saiu da coleção: caminho → (título,
    /// artista principal, álbum). Só as que têm dados (as que saíram depois de entrar na playlist).
    pub fn saidas_da_playlist(&self, playlist: i64) -> Res<HashMap<String, (String, String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT DISTINCT s.caminho, s.titulo, s.artistas, s.album
               FROM playlist_faixas f JOIN faixas_saidas s ON s.caminho = f.caminho
              WHERE f.playlist = ?1
                AND NOT EXISTS (SELECT 1 FROM faixas x WHERE x.caminho = f.caminho)",
        )?;
        let v = st
            .query_map([playlist], |r| {
                let artistas: String = r.get(2)?;
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get(1)?, principal(&artistas).to_owned(), r.get(3)?),
                ))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(v)
    }

    /// Procura uma substituta para cada entrada da playlist cujo arquivo sumiu (`so`: só estes caminhos).
    /// Uma playlist inteligente não guarda faixas: volta vazio.
    pub fn procurar_substitutas(&self, playlist: i64, so: Option<&[String]>) -> Res<Vec<Falta>> {
        self.procurar_substitutas_com(playlist, so, &|_| 0)
    }

    /// O mesmo, sabendo quais são FLAC falsos: `fonte_kbps` diz de quantos kbps o arquivo veio (0: não é falso).
    pub fn procurar_substitutas_com(
        &self,
        playlist: i64,
        so: Option<&[String]>,
        fonte_kbps: &dyn Fn(&str) -> u32,
    ) -> Res<Vec<Falta>> {
        let mortas: Vec<(String, Option<Saida>)> = {
            let mut st = self.conn.prepare(
                "SELECT DISTINCT f.caminho, s.titulo, s.artistas, s.album, s.duracao_ms
                   FROM playlist_faixas f JOIN playlists p ON p.id = f.playlist
                   LEFT JOIN faixas_saidas s ON s.caminho = f.caminho
                  WHERE f.playlist = ?1 AND p.regras = ''
                    AND NOT EXISTS (SELECT 1 FROM faixas x WHERE x.caminho = f.caminho)
                  ORDER BY f.posicao",
            )?;
            st.query_map([playlist], |r| {
                let t: Option<String> = r.get(1)?;
                Ok((
                    r.get(0)?,
                    match t {
                        Some(t) => Some((t, r.get(2)?, r.get(3)?, r.get(4)?)),
                        None => None,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?
        };
        let so: Option<HashSet<&str>> = so.map(|v| v.iter().map(String::as_str).collect());
        let mortas: Vec<_> = mortas
            .into_iter()
            .filter(|(c, _)| so.as_ref().is_none_or(|s| s.contains(c.as_str())))
            .collect();
        if mortas.is_empty() {
            return Ok(Vec::new());
        }
        let mut opcoes = self.opcoes_da_colecao()?;
        for o in opcoes.values_mut().flatten() {
            o.fonte_kbps = fonte_kbps(&o.caminho).into();
        }
        Ok(mortas
            .into_iter()
            .map(|(de, tags)| {
                let (alvo, titulo, artista) = match &tags {
                    Some((t, a, al, d)) => (Alvo::das_tags(t, a, al, *d, &de), t.clone(), principal(a).to_owned()),
                    None => {
                        let nome = de.rsplit(['/', '\\']).next().unwrap_or(&de);
                        let nome = nome.rsplit_once('.').map_or(nome, |(n, _)| n).to_owned();
                        (Alvo::do_caminho(&de), nome, String::new())
                    }
                };
                Falta {
                    playlist,
                    par: parear(&alvo, &opcoes),
                    de,
                    titulo,
                    artista,
                }
            })
            .collect())
    }

    /// Põe `para` no lugar de cada entrada `de` da playlist e registra a troca. Devolve os ids das trocas
    /// (vazio: a entrada não estava mais lá).
    pub fn usar_substituta(&mut self, playlist: i64, de: &str, para: &str) -> Res<Vec<i64>> {
        let tx = self.conn.transaction()?;
        let posicoes: Vec<i64> = {
            let mut st = tx
                .prepare("SELECT posicao FROM playlist_faixas WHERE playlist = ?1 AND caminho = ?2 ORDER BY posicao")?;
            st.query_map(params![playlist, de], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        let agora = agora_s();
        let mut ids = Vec::new();
        for pos in posicoes {
            tx.execute(
                "UPDATE playlist_faixas SET caminho = ?3 WHERE playlist = ?1 AND posicao = ?2",
                params![playlist, pos, para],
            )?;
            tx.execute(
                "INSERT INTO playlist_trocas (playlist, posicao, de, para, quando) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![playlist, pos, de, para, agora],
            )?;
            ids.push(tx.last_insert_rowid());
        }
        if !ids.is_empty() {
            tx.execute(
                "UPDATE playlists SET modificada = ?2 WHERE id = ?1",
                params![playlist, agora],
            )?;
        }
        tx.commit()?;
        Ok(ids)
    }

    /// As trocas desta playlist que ainda valem (a substituta continua nela), mais nova primeiro.
    pub fn trocas_da_playlist(&self, playlist: i64) -> Res<Vec<Troca>> {
        let mut st = self.conn.prepare(
            "SELECT t.id, t.playlist, t.posicao, t.de, t.para, t.quando FROM playlist_trocas t
              WHERE t.playlist = ?1
                AND EXISTS (SELECT 1 FROM playlist_faixas f WHERE f.playlist = t.playlist AND f.caminho = t.para)
              ORDER BY t.quando DESC, t.id DESC",
        )?;
        let v = st
            .query_map([playlist], |r| {
                Ok(Troca {
                    id: r.get(0)?,
                    playlist: r.get(1)?,
                    posicao: r.get(2)?,
                    de: r.get(3)?,
                    para: r.get(4)?,
                    quando: r.get(5)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Volta a entrada ao caminho de antes da troca. Se a playlist foi reordenada depois, acha a
    /// substituta pelo caminho. `false`: ela já saiu da playlist (o registro some do mesmo jeito).
    pub fn desfazer_troca(&mut self, id: i64) -> Res<bool> {
        let tx = self.conn.transaction()?;
        let Some((playlist, posicao, de, para)) = tx
            .query_row(
                "SELECT playlist, posicao, de, para FROM playlist_trocas WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })?
        else {
            return Ok(false);
        };
        let mut n = tx.execute(
            "UPDATE playlist_faixas SET caminho = ?3 WHERE playlist = ?1 AND posicao = ?2 AND caminho = ?4",
            params![playlist, posicao, de, para],
        )?;
        if n == 0 {
            n = tx.execute(
                "UPDATE playlist_faixas SET caminho = ?2 WHERE playlist = ?1 AND posicao =
                    (SELECT MIN(posicao) FROM playlist_faixas WHERE playlist = ?1 AND caminho = ?3)",
                params![playlist, de, para],
            )?;
        }
        tx.execute("DELETE FROM playlist_trocas WHERE id = ?1", [id])?;
        if n > 0 {
            tx.execute(
                "UPDATE playlists SET modificada = ?2 WHERE id = ?1",
                params![playlist, agora_s()],
            )?;
        }
        tx.commit()?;
        Ok(n > 0)
    }

    /// "Manter": as trocas desta playlist deixam de aparecer para desfazer.
    pub fn esquecer_trocas(&mut self, playlist: i64) -> Res<()> {
        self.conn
            .execute("DELETE FROM playlist_trocas WHERE playlist = ?1", [playlist])?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Faixa;

    #[allow(clippy::too_many_arguments)]
    fn f(
        caminho: &str,
        titulo: &str,
        artista: &str,
        album: &str,
        dur: u64,
        formato: &str,
        bits: u32,
        kbps: u32,
    ) -> Faixa {
        Faixa {
            caminho: caminho.into(),
            nome_arquivo: caminho.rsplit('\\').next().unwrap().into(),
            titulo: titulo.into(),
            artistas: format!(";{artista};"),
            album: album.into(),
            duracao_ms: dur as _,
            formato: formato.into(),
            bits,
            taxa: 44_100,
            kbps,
            leitura_ok: true,
            ..Default::default()
        }
    }

    fn lista(b: &mut Banco, c: &[&str]) -> i64 {
        let id = b.criar_playlist("L", None, "").unwrap();
        let c: Vec<String> = c.iter().map(|s| (*s).to_owned()).collect();
        b.definir_faixas_da_playlist(id, &c).unwrap();
        id
    }

    fn par_de<'a>(v: &'a [Falta], de: &str) -> &'a Par {
        &v.iter().find(|x| x.de == de).unwrap().par
    }

    /// Uma faixa que sumiu depois de entrar na playlist (fica registrada em `faixas_saidas`).
    fn sumir(b: &mut Banco, p: i64, faixa: Faixa) {
        let c = faixa.caminho.clone();
        b.gravar_faixas(p, &[faixa]).unwrap();
        let id = b
            .conn
            .query_row("SELECT MAX(id) FROM playlists", [], |r| r.get::<_, i64>(0))
            .unwrap();
        let mut atuais = b.faixas_da_playlist(id).unwrap();
        if !atuais.contains(&c) {
            atuais.push(c.clone());
            b.definir_faixas_da_playlist(id, &atuais).unwrap();
        }
        b.apagar_faixas(&[c]).unwrap();
    }

    #[test]
    fn a_de_melhor_qualidade_entre_as_copias_da_mesma_musica() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[
                f(
                    "D:\\m\\a\\nude.mp3",
                    "Nude",
                    "Radiohead",
                    "In Rainbows",
                    255_000,
                    "mp3",
                    0,
                    320,
                ),
                f(
                    "D:\\m\\b\\nude.flac",
                    "Nude",
                    "Radiohead",
                    "In Rainbows",
                    255_300,
                    "flac",
                    16,
                    900,
                ),
                f(
                    "D:\\m\\c\\nude.flac",
                    "Nude",
                    "Radiohead",
                    "In Rainbows",
                    255_100,
                    "flac",
                    24,
                    2000,
                ),
                f("D:\\m\\d\\nude.flac", "Nude", "Outro", "X", 255_000, "flac", 24, 2000),
            ],
        )
        .unwrap();
        let l = lista(&mut b, &[]);
        sumir(
            &mut b,
            p,
            f(
                "D:\\m\\z\\07.flac",
                "Nude",
                "Radiohead",
                "In Rainbows",
                255_000,
                "flac",
                16,
                800,
            ),
        );
        let v = b.procurar_substitutas(l, None).unwrap();
        match par_de(&v, "D:\\m\\z\\07.flac") {
            Par::Uma(o) => assert_eq!(o.caminho, "D:\\m\\c\\nude.flac", "24 bits ganha de 16 e de mp3"),
            outro => panic!("{outro:?}"),
        }
    }

    #[test]
    fn sem_perdas_ganha_de_com_perdas_de_taxa_maior() {
        let a = Opcao {
            caminho: "a.mp3".into(),
            titulo: "x".into(),
            artista: "y".into(),
            album: String::new(),
            duracao_ms: 1000,
            formato: "mp3".into(),
            bits: 0,
            taxa: 48_000,
            kbps: 320,
            fonte_kbps: 0,
        };
        let b_ = Opcao {
            caminho: "b.flac".into(),
            formato: "flac".into(),
            bits: 16,
            taxa: 44_100,
            kbps: 700,
            fonte_kbps: 0,
            ..a.clone()
        };
        assert_eq!(melhor(&[&a, &b_]).caminho, "b.flac");
        // o FLAC falso, feito de um MP3 de 128, perde do MP3 320 de verdade
        let falso = Opcao {
            fonte_kbps: 128,
            ..b_.clone()
        };
        assert_eq!(melhor(&[&a, &falso]).caminho, a.caminho);
    }

    #[test]
    fn sem_par_e_ambiguo() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[
                f("D:\\m\\j\\wave.flac", "Wave", "Jobim", "Wave", 176_000, "flac", 16, 900),
                f(
                    "D:\\m\\j\\wave-vivo.flac",
                    "Wave",
                    "Jobim",
                    "Ao Vivo",
                    260_000,
                    "flac",
                    16,
                    900,
                ),
                f(
                    "D:\\m\\s\\wave.flac",
                    "Wave",
                    "Sinatra",
                    "Reprise",
                    201_000,
                    "flac",
                    16,
                    900,
                ),
                f(
                    "D:\\m\\r\\15.flac",
                    "15 Step",
                    "Radiohead",
                    "In Rainbows",
                    238_000,
                    "flac",
                    16,
                    900,
                ),
            ],
        )
        .unwrap();
        let l = lista(
            &mut b,
            &[
                // só o nome do arquivo: duas gravações do Jobim (a pasta diz o artista) e uma do Sinatra
                "D:\\velho\\Jobim\\Wave\\19 - Wave.flac",
                // sem pasta que diga o artista: há uma só cópia, mas a pessoa confirma
                "D:\\velho\\x\\234 - 15 Step.flac",
                "D:\\velho\\x\\20 - Não Tem.flac",
            ],
        );
        let v = b.procurar_substitutas(l, None).unwrap();
        assert_eq!(v.len(), 3);
        match par_de(&v, "D:\\velho\\Jobim\\Wave\\19 - Wave.flac") {
            Par::Varias(o) => {
                let c: Vec<&str> = o.iter().map(|o| o.caminho.as_str()).collect();
                assert_eq!(c.len(), 2, "o Sinatra fica de fora: a pasta é do Jobim");
                assert!(c.iter().all(|c| c.starts_with("D:\\m\\j\\")));
            }
            outro => panic!("{outro:?}"),
        }
        assert!(matches!(par_de(&v, "D:\\velho\\x\\234 - 15 Step.flac"), Par::Varias(o) if o.len() == 1));
        assert_eq!(*par_de(&v, "D:\\velho\\x\\20 - Não Tem.flac"), Par::Nenhuma);
        // `so` limita a procura
        assert_eq!(
            b.procurar_substitutas(l, Some(&["D:\\velho\\x\\20 - Não Tem.flac".to_owned()]))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn duracao_diferente_nao_e_a_mesma_musica() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[f(
                "D:\\m\\v\\w.flac",
                "Wave",
                "Jobim",
                "Ao Vivo",
                260_000,
                "flac",
                16,
                900,
            )],
        )
        .unwrap();
        let l = lista(&mut b, &[]);
        sumir(
            &mut b,
            p,
            f("D:\\m\\e\\w.flac", "Wave", "Jobim", "Wave", 176_000, "flac", 16, 900),
        );
        assert_eq!(
            *par_de(&b.procurar_substitutas(l, None).unwrap(), "D:\\m\\e\\w.flac"),
            Par::Nenhuma
        );
    }

    #[test]
    fn fora_da_colecao_nao_conta() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        let fora = b.adicionar_pasta("D:\\fora").unwrap();
        b.conn
            .execute("UPDATE pastas SET na_colecao = 0 WHERE id = ?1", [fora])
            .unwrap();
        b.gravar_faixas(
            fora,
            &[f(
                "D:\\fora\\n.flac",
                "Nude",
                "Radiohead",
                "In Rainbows",
                255_000,
                "flac",
                16,
                900,
            )],
        )
        .unwrap();
        let l = lista(&mut b, &[]);
        sumir(
            &mut b,
            p,
            f(
                "D:\\m\\n.flac",
                "Nude",
                "Radiohead",
                "In Rainbows",
                255_000,
                "flac",
                16,
                900,
            ),
        );
        assert_eq!(
            *par_de(&b.procurar_substitutas(l, None).unwrap(), "D:\\m\\n.flac"),
            Par::Nenhuma
        );
    }

    #[test]
    fn saidas_da_playlist_dao_artista_e_album() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(p, &[f("D:\\m\\a.flac", "A", "X; Z", "Y", 100_000, "flac", 16, 900)])
            .unwrap();
        let l = lista(&mut b, &["D:\\m\\a.flac", "D:\\velho\\b.flac"]);
        assert!(b.saidas_da_playlist(l).unwrap().is_empty(), "nada saiu ainda");
        b.apagar_faixas(&["D:\\m\\a.flac".into()]).unwrap();
        let s = b.saidas_da_playlist(l).unwrap();
        assert_eq!(s.len(), 1, "a sem dados guardados não entra");
        assert_eq!(s["D:\\m\\a.flac"], ("A".into(), "X".into(), "Y".into()));
    }

    #[test]
    fn trocar_e_desfazer() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[
                f("D:\\m\\a.flac", "A", "X", "Y", 100_000, "flac", 16, 900),
                f("D:\\m\\b.flac", "B", "X", "Y", 100_000, "flac", 16, 900),
            ],
        )
        .unwrap();
        let l = lista(&mut b, &["D:\\m\\a.flac", "D:\\sumiu\\a.flac", "D:\\m\\b.flac"]);
        let ids = b.usar_substituta(l, "D:\\sumiu\\a.flac", "D:\\m\\a.flac").unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(b.faixas_da_playlist(l).unwrap()[1], "D:\\m\\a.flac");
        assert_eq!(b.trocas_da_playlist(l).unwrap().len(), 1);
        assert!(b.desfazer_troca(ids[0]).unwrap());
        assert_eq!(
            b.faixas_da_playlist(l).unwrap(),
            ["D:\\m\\a.flac", "D:\\sumiu\\a.flac", "D:\\m\\b.flac"],
            "volta para o caminho e o lugar de antes"
        );
        assert!(b.trocas_da_playlist(l).unwrap().is_empty());
        assert!(!b.desfazer_troca(ids[0]).unwrap(), "desfazer de novo não faz nada");

        // reordenada depois da troca: desfaz pela substituta, onde ela estiver
        let ids = b.usar_substituta(l, "D:\\sumiu\\a.flac", "D:\\m\\b.flac").unwrap();
        b.definir_faixas_da_playlist(
            l,
            &["D:\\m\\b.flac".into(), "D:\\m\\a.flac".into(), "D:\\m\\b.flac".into()],
        )
        .unwrap();
        assert!(b.desfazer_troca(ids[0]).unwrap());
        assert_eq!(b.faixas_da_playlist(l).unwrap()[0], "D:\\sumiu\\a.flac");

        // "manter": as trocas somem da lista de desfazer, a playlist fica como está
        b.usar_substituta(l, "D:\\sumiu\\a.flac", "D:\\m\\a.flac").unwrap();
        b.esquecer_trocas(l).unwrap();
        assert!(b.trocas_da_playlist(l).unwrap().is_empty());
        assert_eq!(b.faixas_da_playlist(l).unwrap()[0], "D:\\m\\a.flac");
    }

    #[test]
    fn inteligente_nao_tem_o_que_trocar() {
        let b = Banco::em_memoria().unwrap();
        let l = b.criar_playlist("I", None, "{\"regras\":[]}").unwrap();
        assert!(b.procurar_substitutas(l, None).unwrap().is_empty());
    }
}
