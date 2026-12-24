//! O que os serviços externos trazem (R2.6): letras do LRCLIB, artistas (foto e biografia),
//! lançamentos do MusicBrainz, capas baixadas e a fila de scrobbles (no histórico).

use rusqlite::{OptionalExtension, params};

use crate::{Banco, Res, agora_s};

/// Letra baixada.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LetraGuardada {
    pub sincronizada: Option<String>,
    pub simples: Option<String>,
    pub instrumental: bool,
    /// `false`: o serviço respondeu que não tem.
    pub achou: bool,
    pub quando: i64,
}

/// O que se sabe do tempo das palavras da letra de uma faixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i64)]
pub enum EstadoPalavras {
    /// o serviço respondeu que não tem
    NaoTem = 0,
    Tem = 1,
    /// a faixa não tinha letra por linha: não havia o que procurar
    SemLinhas = 2,
    /// a pessoa voltou ao tempo por linha: não procura mais sozinho
    Recusada = 3,
}

/// O tempo de cada palavra, à parte da letra (que não muda).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalavrasGuardadas {
    pub palavras: String,
    pub estado: EstadoPalavras,
    pub quando: i64,
}

/// Faixa à espera de letra.
#[derive(Debug, Clone, PartialEq)]
pub struct FaixaSemLetra {
    pub caminho: String,
    pub titulo: String,
    pub artistas: String,
    pub album: String,
    pub duracao_ms: u64,
}

/// Artista com o que se sabe dele.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArtistaInfo {
    pub chave: String,
    pub nome: String,
    pub mbid: String,
    pub wikidata: String,
    pub tipo: String,
    pub pais: String,
    pub imagem: String,
    pub imagem_credito: String,
    pub bio: String,
    pub bio_url: String,
    pub bio_idioma: String,
    pub achou: bool,
    pub quando: i64,
}

/// Lançamento do MusicBrainz.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LancamentoMb {
    pub mbid: String,
    pub titulo: String,
    pub data: String,
    pub tipo: String,
    pub tipos_secundarios: String,
    pub gravadora: String,
    pub pais: String,
    pub generos: String,
    pub grupo: String,
    pub tem_capa: bool,
    pub achou: bool,
    pub quando: i64,
}

/// Serviço de scrobbling (coluna do histórico).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Servico {
    Lastfm,
    ListenBrainz,
}

impl Servico {
    fn coluna(self) -> &'static str {
        match self {
            Servico::Lastfm => "lastfm",
            Servico::ListenBrainz => "listenbrainz",
        }
    }
}

/// Estado de uma reprodução para um serviço.
pub const PENDENTE: u8 = 0;
pub const ENVIADO: u8 = 1;
pub const NAO_SE_APLICA: u8 = 2;

/// Reprodução esperando envio, com o que os serviços pedem a mais.
#[derive(Debug, Clone, PartialEq)]
pub struct Pendente {
    pub id: i64,
    pub titulo: String,
    pub artistas: String,
    pub artistas_album: String,
    pub album: String,
    pub duracao_ms: u64,
    pub quando: i64,
    pub mb_gravacao: String,
}

pub(crate) fn sql_pendentes(coluna: &str) -> String {
    format!(
        "SELECT h.id, h.titulo, h.artistas, COALESCE(f.artistas_album, ''), h.album, h.duracao_ms, h.quando,
                COALESCE(f.mb_gravacao, '')
           FROM historico h LEFT JOIN faixas f ON f.id = h.faixa_id
          WHERE h.{coluna} = 0 AND h.quando >= ?1
          ORDER BY h.quando, h.id LIMIT ?2"
    )
}

impl Banco {
    // ------------------------------------------------------------------ letras

    pub fn letra_online(&self, caminho: &str) -> Res<Option<LetraGuardada>> {
        Ok(self
            .conn
            .query_row(
                "SELECT sincronizada, simples, instrumental, achou, quando FROM letras_online WHERE caminho = ?1",
                [caminho],
                |r| {
                    Ok(LetraGuardada {
                        sincronizada: r.get(0)?,
                        simples: r.get(1)?,
                        instrumental: r.get::<_, i64>(2)? != 0,
                        achou: r.get::<_, i64>(3)? != 0,
                        quando: r.get(4)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn palavras_da_letra(&self, caminho: &str) -> Res<Option<PalavrasGuardadas>> {
        Ok(self
            .conn
            .query_row(
                "SELECT palavras, estado, quando FROM letras_palavras WHERE caminho = ?1",
                [caminho],
                |r| {
                    Ok(PalavrasGuardadas {
                        palavras: r.get(0)?,
                        estado: match r.get::<_, i64>(1)? {
                            1 => EstadoPalavras::Tem,
                            2 => EstadoPalavras::SemLinhas,
                            3 => EstadoPalavras::Recusada,
                            _ => EstadoPalavras::NaoTem,
                        },
                        quando: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn gravar_palavras(&self, caminho: &str, p: &PalavrasGuardadas) -> Res<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO letras_palavras (caminho, palavras, estado, quando) VALUES (?1, ?2, ?3, ?4)",
            params![caminho, p.palavras, p.estado as i64, p.quando],
        )?;
        Ok(())
    }

    /// As faixas de que não se sabe o tempo das palavras (nem se procurou desde `antes_de`). As mais tocadas primeiro.
    pub fn faixas_sem_palavras(&self, antes_de: i64, limite: usize) -> Res<Vec<FaixaSemLetra>> {
        let mut st = self.conn.prepare(
            "SELECT f.caminho, f.titulo, f.artistas, f.album, f.duracao_ms FROM faixas f
             LEFT JOIN letras_palavras p ON p.caminho = f.caminho
             LEFT JOIN letras_online l ON l.caminho = f.caminho
             WHERE f.titulo <> '' AND f.artistas <> '' AND COALESCE(l.instrumental, 0) = 0
               AND (p.caminho IS NULL OR (p.estado IN (0, 2) AND p.quando < ?1))
             ORDER BY f.tocada_vezes DESC, f.id
             LIMIT ?2",
        )?;
        let v = st
            .query_map(params![antes_de, limite as i64], |r| {
                Ok(FaixaSemLetra {
                    caminho: r.get(0)?,
                    titulo: r.get(1)?,
                    artistas: r.get(2)?,
                    album: r.get(3)?,
                    duracao_ms: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Guarda a letra. O tempo das palavras da de antes sai junto (a recusa da pessoa fica).
    pub fn gravar_letra_online(&self, caminho: &str, l: &LetraGuardada) -> Res<()> {
        self.conn.execute(
            "DELETE FROM letras_palavras WHERE caminho = ?1 AND estado <> 3",
            [caminho],
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO letras_online (caminho, sincronizada, simples, instrumental, achou, quando)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                caminho,
                l.sincronizada,
                l.simples,
                l.instrumental as i64,
                l.achou as i64,
                l.quando
            ],
        )?;
        Ok(())
    }

    /// Faixas sem letra nas tags e sem tentativa recente (`antes_de`: tentativas sem resultado mais
    /// velhas que isso voltam para a fila). As tocadas mais vezes primeiro.
    pub fn faixas_sem_letra(&self, antes_de: i64, limite: usize) -> Res<Vec<FaixaSemLetra>> {
        let mut st = self.conn.prepare(
            "SELECT f.caminho, f.titulo, f.artistas, f.album, f.duracao_ms FROM faixas f
             LEFT JOIN letras_online l ON l.caminho = f.caminho
             WHERE f.tem_letra = 0 AND f.titulo <> '' AND f.artistas <> ''
               AND (l.caminho IS NULL OR (l.achou = 0 AND l.quando < ?1))
             ORDER BY f.tocada_vezes DESC, f.id
             LIMIT ?2",
        )?;
        let v = st
            .query_map(params![antes_de, limite as i64], |r| {
                Ok(FaixaSemLetra {
                    caminho: r.get(0)?,
                    titulo: r.get(1)?,
                    artistas: r.get(2)?,
                    album: r.get(3)?,
                    duracao_ms: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Para a procura de letras em massa: as faixas sem letra sincronizada guardada, ou sem o tempo das palavras
    /// (nem resposta de instrumental). `antes_de`: a procura das palavras sem resultado mais velha que isso vale de
    /// novo. `so_sem_letra`: só as que não têm letra nenhuma (nem nas tags, nem guardada). Se o
    /// arquivo já tem uma sincronizada (`.lrc` ou tags), quem chama confere. As mais tocadas primeiro.
    pub fn faixas_para_letras(&self, so_sem_letra: bool, antes_de: i64) -> Res<Vec<FaixaSemLetra>> {
        let mut st = self.conn.prepare(
            "SELECT f.caminho, f.titulo, f.artistas, f.album, f.duracao_ms FROM faixas f
             LEFT JOIN letras_online l ON l.caminho = f.caminho
             LEFT JOIN letras_palavras p ON p.caminho = f.caminho
             WHERE f.titulo <> '' AND f.artistas <> '' AND COALESCE(l.instrumental, 0) = 0
               AND (COALESCE(l.sincronizada, '') = '' OR p.caminho IS NULL
                    OR (p.estado IN (0, 2) AND p.quando < ?2))
               AND (?1 = 0 OR (f.tem_letra = 0 AND COALESCE(l.achou, 0) = 0))
             ORDER BY f.tocada_vezes DESC, f.id",
        )?;
        let v = st
            .query_map(params![i64::from(so_sem_letra), antes_de], |r| {
                Ok(FaixaSemLetra {
                    caminho: r.get(0)?,
                    titulo: r.get(1)?,
                    artistas: r.get(2)?,
                    album: r.get(3)?,
                    duracao_ms: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Quantas faixas já têm letra (das tags, de `.lrc` não se sabe aqui, ou baixada).
    pub fn contar_letras(&self) -> Res<(u64, u64, u64)> {
        let um = |sql: &str| self.conn.query_row(sql, [], |r| r.get::<_, i64>(0)).map(|n| n as u64);
        Ok((
            um("SELECT COUNT(*) FROM faixas WHERE tem_letra = 1")?,
            um("SELECT COUNT(*) FROM letras_online WHERE achou = 1")?,
            um("SELECT COUNT(*) FROM faixas")?,
        ))
    }

    // ------------------------------------------------------------------ artistas

    fn artista_de_linha(r: &rusqlite::Row) -> rusqlite::Result<ArtistaInfo> {
        Ok(ArtistaInfo {
            chave: r.get(0)?,
            nome: r.get(1)?,
            mbid: r.get(2)?,
            wikidata: r.get(3)?,
            tipo: r.get(4)?,
            pais: r.get(5)?,
            imagem: r.get(6)?,
            imagem_credito: r.get(7)?,
            bio: r.get(8)?,
            bio_url: r.get(9)?,
            bio_idioma: r.get(10)?,
            achou: r.get::<_, i64>(11)? != 0,
            quando: r.get(12)?,
        })
    }

    const COLUNAS_ARTISTA: &'static str =
        "chave, nome, mbid, wikidata, tipo, pais, imagem, imagem_credito, bio, bio_url, bio_idioma, achou, quando";

    /// Os artistas conhecidos com a foto que a pessoa escolheu por cima da automática (e os que só têm a dela).
    const ARTISTAS: &'static str = "SELECT * FROM (
        SELECT a.chave, a.nome, a.mbid, a.wikidata, a.tipo, a.pais,
               CASE WHEN COALESCE(f.imagem, '') <> '' THEN f.imagem ELSE a.imagem END,
               CASE WHEN COALESCE(f.imagem, '') <> '' THEN f.credito ELSE a.imagem_credito END,
               a.bio, a.bio_url, a.bio_idioma, a.achou, a.quando
          FROM artistas_info a LEFT JOIN fotos_artista f ON f.chave = a.chave
        UNION ALL
        SELECT chave, '', '', '', '', '', imagem, credito, '', '', '', 0, 0
          FROM fotos_artista f
         WHERE imagem <> '' AND NOT EXISTS (SELECT 1 FROM artistas_info a WHERE a.chave = f.chave))";

    pub fn artista_info(&self, chave: &str) -> Res<Option<ArtistaInfo>> {
        Ok(self
            .conn
            .query_row(
                &format!("{} WHERE chave = ?1", Self::ARTISTAS),
                [chave],
                Self::artista_de_linha,
            )
            .optional()?)
    }

    /// Todos os artistas conhecidos (a interface carrega de uma vez, junto com a coleção).
    pub fn artistas_info(&self) -> Res<Vec<ArtistaInfo>> {
        let mut st = self.conn.prepare(Self::ARTISTAS)?;
        let v = st
            .query_map([], Self::artista_de_linha)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn gravar_artista_info(&self, a: &ArtistaInfo) -> Res<()> {
        self.conn.execute(
            &format!(
                "INSERT OR REPLACE INTO artistas_info ({}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                Self::COLUNAS_ARTISTA
            ),
            params![
                a.chave,
                a.nome,
                a.mbid,
                a.wikidata,
                a.tipo,
                a.pais,
                a.imagem,
                a.imagem_credito,
                a.bio,
                a.bio_url,
                a.bio_idioma,
                a.achou as i64,
                a.quando
            ],
        )?;
        Ok(())
    }

    /// Nomes de artista da coleção (dos campos de artistas e de artistas do álbum), com quantas
    /// faixas têm cada um, do mais presente ao menos.
    /// Títulos, álbuns e artistas da coleção e das playlists, sem repetir (para tirar de um relato).
    pub fn nomes_de_musicas(&self) -> Res<Vec<String>> {
        let mut v = std::collections::HashSet::new();
        let mut st = self
            .conn
            .prepare("SELECT titulo, album, artistas, artistas_album FROM faixas")?;
        let mut linhas = st.query([])?;
        while let Some(r) = linhas.next()? {
            v.insert(r.get::<_, String>(0)?);
            v.insert(r.get::<_, String>(1)?);
            for i in [2, 3] {
                v.extend(r.get::<_, String>(i)?.split(';').map(|n| n.trim().to_owned()));
            }
        }
        let mut st = self.conn.prepare("SELECT nome FROM playlists")?;
        let mut linhas = st.query([])?;
        while let Some(r) = linhas.next()? {
            v.insert(r.get::<_, String>(0)?);
        }
        Ok(v.into_iter().filter(|n| !n.is_empty()).collect())
    }

    /// Pessoas da rede de quem a esteira já baixou.
    pub fn nomes_de_pares(&self) -> Res<Vec<String>> {
        let mut st = self.conn.prepare("SELECT usuario FROM reputacao_pares")?;
        Ok(st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    pub fn nomes_de_artistas(&self) -> Res<Vec<(String, u64)>> {
        let mut st = self.conn.prepare("SELECT artistas, artistas_album FROM faixas")?;
        let mut conta: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        let mut linhas = st.query([])?;
        while let Some(r) = linhas.next()? {
            let a: String = r.get(0)?;
            let b: String = r.get(1)?;
            let mut desta = std::collections::HashSet::new();
            for n in a.split(';').chain(b.split(';')) {
                let n = n.trim();
                if !n.is_empty() && desta.insert(n.to_owned()) {
                    *conta.entry(n.to_owned()).or_default() += 1;
                }
            }
        }
        let mut v: Vec<(String, u64)> = conta.into_iter().collect();
        v.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
        Ok(v)
    }

    // ------------------------------------------------------------------ MusicBrainz

    pub fn lancamento_mb(&self, mbid: &str) -> Res<Option<LancamentoMb>> {
        Ok(self
            .conn
            .query_row(
                "SELECT mbid, titulo, data, tipo, tipos_secundarios, gravadora, pais, generos, grupo, tem_capa, achou, quando
                 FROM lancamentos_mb WHERE mbid = ?1",
                [mbid],
                |r| {
                    Ok(LancamentoMb {
                        mbid: r.get(0)?,
                        titulo: r.get(1)?,
                        data: r.get(2)?,
                        tipo: r.get(3)?,
                        tipos_secundarios: r.get(4)?,
                        gravadora: r.get(5)?,
                        pais: r.get(6)?,
                        generos: r.get(7)?,
                        grupo: r.get(8)?,
                        tem_capa: r.get::<_, i64>(9)? != 0,
                        achou: r.get::<_, i64>(10)? != 0,
                        quando: r.get(11)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn gravar_lancamento_mb(&self, l: &LancamentoMb) -> Res<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO lancamentos_mb
             (mbid, titulo, data, tipo, tipos_secundarios, gravadora, pais, generos, grupo, tem_capa, achou, quando)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                l.mbid,
                l.titulo,
                l.data,
                l.tipo,
                l.tipos_secundarios,
                l.gravadora,
                l.pais,
                l.generos,
                l.grupo,
                l.tem_capa as i64,
                l.achou as i64,
                l.quando
            ],
        )?;
        Ok(())
    }

    /// IDs de lançamento das tags ainda não consultados (ou sem resultado há tempo).
    pub fn lancamentos_pendentes(&self, antes_de: i64, limite: usize) -> Res<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT DISTINCT f.mb_lancamento FROM faixas f
             LEFT JOIN lancamentos_mb l ON l.mbid = f.mb_lancamento
             WHERE f.mb_lancamento <> '' AND (l.mbid IS NULL OR (l.achou = 0 AND l.quando < ?1))
             LIMIT ?2",
        )?;
        let v = st
            .query_map(params![antes_de, limite as i64], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Faixas do lançamento que não têm capa.
    pub fn sem_capa_do_lancamento(&self, mbid: &str) -> Res<u64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM faixas WHERE mb_lancamento = ?1 AND capa IS NULL",
            [mbid],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// Põe a capa baixada nas faixas do lançamento que não têm nenhuma. Devolve quantas mudaram.
    pub fn definir_capa_online(&mut self, mbid: &str, c: &crate::Capa) -> Res<usize> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO capas (hash, mime, largura, altura, bytes) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(hash) DO NOTHING",
            params![c.hash, c.mime, c.largura, c.altura, c.bytes as i64],
        )?;
        let n = tx.execute(
            "UPDATE faixas SET capa = ?1, capa_origem = 'online' WHERE mb_lancamento = ?2 AND capa IS NULL",
            params![c.hash, mbid],
        )?;
        tx.commit()?;
        Ok(n)
    }

    // ------------------------------------------------------------------ scrobbles

    /// Grava a reprodução já dizendo o que cada serviço deve fazer com ela.
    pub fn registrar_reproducao_para(&self, r: &crate::Reproducao, lastfm: u8, listenbrainz: u8) -> Res<i64> {
        self.conn.execute(
            "INSERT INTO historico (faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho, lastfm, listenbrainz)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                r.faixa_id,
                r.caminho,
                r.titulo,
                r.artistas,
                r.album,
                r.duracao_ms as i64,
                r.quando,
                r.tocado_ms as i64,
                r.aparelho,
                lastfm,
                listenbrainz
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Reproduções pendentes para o serviço, desde `desde` (segundos Unix), das mais velhas às novas.
    pub fn pendentes(&self, s: Servico, desde: i64, limite: usize) -> Res<Vec<Pendente>> {
        let col = s.coluna();
        let mut st = self.conn.prepare(&sql_pendentes(col))?;
        let v = st
            .query_map(params![desde, limite as i64], |r| {
                Ok(Pendente {
                    id: r.get(0)?,
                    titulo: r.get(1)?,
                    artistas: r.get(2)?,
                    artistas_album: r.get(3)?,
                    album: r.get(4)?,
                    duracao_ms: r.get::<_, i64>(5)? as u64,
                    quando: r.get(6)?,
                    mb_gravacao: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn marcar_enviadas(&mut self, s: Servico, ids: &[i64], estado: u8) -> Res<()> {
        let col = s.coluna();
        let tx = self.conn.transaction()?;
        {
            let mut st = tx.prepare(&format!("UPDATE historico SET {col} = ?1 WHERE id = ?2"))?;
            for id in ids {
                st.execute(params![estado, id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Pendentes velhas demais para o serviço aceitar viram "não se aplica".
    pub fn vencer_pendentes(&self, s: Servico, antes_de: i64) -> Res<usize> {
        let col = s.coluna();
        Ok(self.conn.execute(
            &format!("UPDATE historico SET {col} = 2 WHERE {col} = 0 AND quando < ?1"),
            [antes_de],
        )?)
    }

    pub fn contar_pendentes(&self, s: Servico) -> Res<u64> {
        let col = s.coluna();
        Ok(self
            .conn
            .query_row(&format!("SELECT COUNT(*) FROM historico WHERE {col} = 0"), [], |r| {
                r.get::<_, i64>(0)
            })? as u64)
    }

    /// O que os serviços pedem além do que a interface já tem: (artistas do álbum, ID da gravação,
    /// ID do lançamento).
    pub fn ids_para_servicos(&self, caminho: &str) -> Res<Option<(String, String, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT artistas_album, mb_gravacao, mb_lancamento FROM faixas WHERE caminho = ?1",
                [caminho],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    /// Momento atual em segundos Unix (o mesmo relógio do banco).
    pub fn agora(&self) -> i64 {
        agora_s()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Reproducao;

    fn banco() -> Banco {
        Banco::em_memoria().unwrap()
    }

    #[test]
    fn letras_artistas_e_lancamentos() {
        let b = banco();
        assert!(b.letra_online("a.flac").unwrap().is_none());
        let l = LetraGuardada {
            sincronizada: Some("[00:01.00]x".into()),
            simples: None,
            instrumental: false,
            achou: true,
            quando: 10,
        };
        b.gravar_letra_online("a.flac", &l).unwrap();
        assert_eq!(b.letra_online("a.flac").unwrap().unwrap(), l);

        // o tempo das palavras fica à parte e sai quando a letra muda; a recusa da pessoa fica
        assert!(b.palavras_da_letra("a.flac").unwrap().is_none());
        let p = |estado| PalavrasGuardadas {
            palavras: "100:1+0".into(),
            estado,
            quando: 10,
        };
        b.gravar_palavras("a.flac", &p(EstadoPalavras::Tem)).unwrap();
        assert_eq!(b.palavras_da_letra("a.flac").unwrap().unwrap(), p(EstadoPalavras::Tem));
        assert_eq!(b.letra_online("a.flac").unwrap().unwrap(), l, "a letra não muda");
        b.gravar_letra_online("a.flac", &l).unwrap();
        assert!(b.palavras_da_letra("a.flac").unwrap().is_none());
        b.gravar_palavras("a.flac", &p(EstadoPalavras::Recusada)).unwrap();
        b.gravar_letra_online("a.flac", &l).unwrap();
        assert_eq!(
            b.palavras_da_letra("a.flac").unwrap().unwrap().estado,
            EstadoPalavras::Recusada
        );

        let a = ArtistaInfo {
            chave: "bjork".into(),
            nome: "Björk".into(),
            achou: true,
            quando: 5,
            ..Default::default()
        };
        b.gravar_artista_info(&a).unwrap();
        assert_eq!(b.artista_info("bjork").unwrap().unwrap(), a);
        assert_eq!(b.artistas_info().unwrap().len(), 1);

        let m = LancamentoMb {
            mbid: "m".into(),
            generos: ";rock;".into(),
            achou: true,
            quando: 1,
            ..Default::default()
        };
        b.gravar_lancamento_mb(&m).unwrap();
        assert_eq!(b.lancamento_mb("m").unwrap().unwrap(), m);
    }

    #[test]
    fn fila_de_scrobbles() {
        let mut b = banco();
        let r = |q: i64| Reproducao {
            faixa_id: None,
            caminho: "x".into(),
            titulo: "T".into(),
            artistas: ";A;".into(),
            album: String::new(),
            duracao_ms: 200_000,
            quando: q,
            tocado_ms: 150_000,
            aparelho: "pc".into(),
        };
        let a = b.registrar_reproducao_para(&r(100), PENDENTE, NAO_SE_APLICA).unwrap();
        let c = b.registrar_reproducao_para(&r(50), PENDENTE, PENDENTE).unwrap();
        let p = b.pendentes(Servico::Lastfm, 0, 10).unwrap();
        assert_eq!(
            p.iter().map(|x| x.id).collect::<Vec<_>>(),
            vec![c, a],
            "mais velha primeiro"
        );
        assert_eq!(b.pendentes(Servico::ListenBrainz, 0, 10).unwrap().len(), 1);
        b.marcar_enviadas(Servico::Lastfm, &[c], ENVIADO).unwrap();
        assert_eq!(b.contar_pendentes(Servico::Lastfm).unwrap(), 1);
        assert_eq!(b.vencer_pendentes(Servico::Lastfm, 101).unwrap(), 1);
        assert_eq!(b.contar_pendentes(Servico::Lastfm).unwrap(), 0);
    }
}
