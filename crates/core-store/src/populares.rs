//! O cache das gravações mais ouvidas de cada artista (veja `migracoes/0016_populares.sql`).

use rusqlite::params;

use crate::{Banco, Res};

/// Uma gravação popular guardada (a mesma forma do `core_meta::listenbrainz::Popular`, sem depender dele).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Popular {
    pub mbid: String,
    pub titulo: String,
    pub album: String,
    pub duracao_ms: u64,
    pub escutas: u64,
}

impl Banco {
    /// A lista guardada do artista (pela chave) e quando foi consultada; `None`: nunca consultada.
    pub fn populares(&self, artista: &str) -> Res<Option<(i64, Vec<Popular>)>> {
        let quando: Option<i64> = self
            .conn
            .query_row(
                "SELECT quando FROM populares_consulta WHERE artista = ?1",
                [artista],
                |r| r.get(0),
            )
            .ok();
        let Some(quando) = quando else { return Ok(None) };
        let mut st = self.conn.prepare(
            "SELECT mbid, titulo, album, duracao_ms, escutas FROM populares
              WHERE artista = ?1 ORDER BY posicao",
        )?;
        let v = st
            .query_map([artista], |r| {
                Ok(Popular {
                    mbid: r.get(0)?,
                    titulo: r.get(1)?,
                    album: r.get(2)?,
                    duracao_ms: r.get::<_, i64>(3)?.max(0) as u64,
                    escutas: r.get::<_, i64>(4)?.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some((quando, v)))
    }

    /// Troca a lista guardada do artista pela nova (vazia também conta: "consultado, nada").
    pub fn gravar_populares(&mut self, artista: &str, quando: i64, lista: &[Popular]) -> Res<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM populares_consulta WHERE artista = ?1", [artista])?;
        tx.execute(
            "INSERT INTO populares_consulta (artista, quando) VALUES (?1, ?2)",
            params![artista, quando],
        )?;
        {
            let mut st = tx.prepare(
                "INSERT INTO populares (artista, posicao, mbid, titulo, album, duracao_ms, escutas)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (i, p) in lista.iter().enumerate() {
                st.execute(params![
                    artista,
                    i as i64,
                    p.mbid,
                    p.titulo,
                    p.album,
                    p.duracao_ms as i64,
                    p.escutas as i64
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_e_troca() {
        let mut b = Banco::em_memoria().unwrap();
        assert_eq!(b.populares("x").unwrap(), None);
        let p = |t: &str, n| Popular {
            titulo: t.into(),
            escutas: n,
            ..Default::default()
        };
        b.gravar_populares("x", 10, &[p("A", 9), p("B", 3)]).unwrap();
        let (q, l) = b.populares("x").unwrap().unwrap();
        assert_eq!(q, 10);
        assert_eq!(l, vec![p("A", 9), p("B", 3)]);
        b.gravar_populares("x", 20, &[]).unwrap();
        assert_eq!(b.populares("x").unwrap(), Some((20, vec![])), "vazia também fica");
    }
}
