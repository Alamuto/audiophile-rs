//! Sincronização com os aparelhos (R5.3): o cache de BLAKE3 dos prontos e o que cada aparelho tem.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use crate::{Banco, Res, agora_s};

/// Uma faixa da coleção tocada (ou favorita) num aparelho.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TocadaNoAparelho {
    pub caminho: String,
    pub vezes: u64,
    /// Segundos (0: nunca).
    pub ultima: i64,
    pub favorita: bool,
}

/// Um arquivo de música da pasta Prontos, e não capa, letra, playlist ou arquivo interno.
fn e_musica(caminho: &str) -> bool {
    const EXTENSOES: [&str; 9] = ["opus", "mp3", "m4a", "flac", "ogg", "wav", "aac", "aif", "aiff"];
    !caminho.starts_with(".audiofilo")
        && caminho
            .rsplit_once('.')
            .is_some_and(|(_, e)| EXTENSOES.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

impl Banco {
    /// O hash guardado, se o tamanho e a data ainda são os mesmos.
    pub fn sync_hash(&self, caminho: &str, tamanho: u64, modificado: i64) -> Res<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT hash FROM sync_hashes WHERE caminho = ?1 AND tamanho = ?2 AND modificado = ?3",
                params![caminho, tamanho as i64, modificado],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn sync_guardar_hash(&mut self, caminho: &str, tamanho: u64, modificado: i64, hash: &str) -> Res<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO sync_hashes (caminho, tamanho, modificado, hash) VALUES (?1, ?2, ?3, ?4)",
            params![caminho, tamanho as i64, modificado, hash],
        )?;
        Ok(())
    }

    /// Todo o cache de hashes: caminho → (tamanho, data, hash). Uma consulta só (o manifesto de uma
    /// coleção grande fazia uma por arquivo).
    pub fn sync_hashes(&self) -> Res<HashMap<String, (u64, i64, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, tamanho, modificado, hash FROM sync_hashes")?;
        let v = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get::<_, i64>(1)? as u64, r.get(2)?, r.get(3)?),
                ))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(v)
    }

    /// Guarda vários hashes numa transação só.
    pub fn sync_guardar_hashes(&mut self, v: &[(String, u64, i64, String)]) -> Res<()> {
        let tx = self.conn.transaction()?;
        {
            let mut st = tx.prepare(
                "INSERT OR REPLACE INTO sync_hashes (caminho, tamanho, modificado, hash) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (c, t, m, h) in v {
                st.execute(params![c, *t as i64, m, h])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Esquece os hashes de arquivos que não existem mais (os caminhos que continuam ficam).
    pub fn sync_podar_hashes(&mut self, existentes: &[String]) -> Res<usize> {
        let tx = self.conn.transaction()?;
        tx.execute("CREATE TEMP TABLE IF NOT EXISTS _vivos (caminho TEXT PRIMARY KEY)", [])?;
        tx.execute("DELETE FROM _vivos", [])?;
        {
            let mut st = tx.prepare("INSERT OR IGNORE INTO _vivos (caminho) VALUES (?1)")?;
            for c in existentes {
                st.execute([c])?;
            }
        }
        let n = tx.execute(
            "DELETE FROM sync_hashes WHERE caminho NOT IN (SELECT caminho FROM _vivos)",
            [],
        )?;
        tx.execute("DELETE FROM _vivos", [])?;
        tx.commit()?;
        Ok(n)
    }

    /// O aparelho confirmou ter estes arquivos. `tudo`: a lista é tudo o que ele tem (o resto sai).
    /// Devolve quantas músicas são novas lá (ou mudaram).
    pub fn sync_entregues_marcar(&mut self, aparelho: &str, arquivos: &[(String, String)], tudo: bool) -> Res<usize> {
        let agora = agora_s();
        let tx = self.conn.transaction()?;
        let mut novas = 0;
        {
            let mut tem =
                tx.prepare("SELECT 1 FROM sync_entregues WHERE aparelho = ?1 AND caminho = ?2 AND hash = ?3")?;
            for (c, h) in arquivos.iter().filter(|(c, _)| e_musica(c)) {
                novas += usize::from(!tem.exists(params![aparelho, c, h])?);
            }
        }
        if tudo {
            tx.execute("DELETE FROM sync_entregues WHERE aparelho = ?1", [aparelho])?;
        }
        {
            let mut st = tx.prepare(
                "INSERT OR REPLACE INTO sync_entregues (aparelho, caminho, hash, em) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (c, h) in arquivos {
                st.execute(params![aparelho, c, h, agora])?;
            }
        }
        // a lista inteira só vem no fim da rodada; sem música, ela traz só os arquivos internos (`.audiofilo`)
        if tudo && arquivos.iter().any(|(c, _)| e_musica(c)) {
            tx.execute(
                "UPDATE aparelhos SET rodada = ?2 WHERE id = ?1",
                params![aparelho, agora],
            )?;
        }
        tx.commit()?;
        Ok(novas)
    }

    /// O que o aparelho tem: caminho → hash.
    pub fn sync_entregues(&self, aparelho: &str) -> Res<HashMap<String, String>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, hash FROM sync_entregues WHERE aparelho = ?1")?;
        let v = st
            .query_map([aparelho], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<HashMap<String, String>>>()?;
        Ok(v)
    }

    /// Quando cada arquivo chegou ao aparelho (segundos).
    pub fn sync_entregues_em(&self, aparelho: &str) -> Res<HashMap<String, i64>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, em FROM sync_entregues WHERE aparelho = ?1")?;
        let v = st
            .query_map([aparelho], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<HashMap<String, i64>>>()?;
        Ok(v)
    }

    /// Troca o que o aparelho tocou (caminho na coleção, vezes, última vez, favorita).
    pub fn aparelho_tocadas_trocar(&mut self, aparelho: &str, linhas: &[TocadaNoAparelho]) -> Res<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM aparelho_tocadas WHERE aparelho = ?1", [aparelho])?;
        {
            let mut st = tx.prepare(
                "INSERT INTO aparelho_tocadas (aparelho, caminho, vezes, ultima, favorita) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(aparelho, caminho) DO UPDATE SET vezes = vezes + excluded.vezes,
                   ultima = MAX(ultima, excluded.ultima), favorita = MAX(favorita, excluded.favorita)",
            )?;
            for l in linhas {
                st.execute(params![
                    aparelho,
                    l.caminho,
                    l.vezes as i64,
                    l.ultima,
                    l.favorita as i64
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// O que o aparelho tocou (vazio se ele nunca mandou).
    pub fn aparelho_tocadas(&self, aparelho: &str) -> Res<Vec<TocadaNoAparelho>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, vezes, ultima, favorita FROM aparelho_tocadas WHERE aparelho = ?1")?;
        let v = st
            .query_map([aparelho], |r| {
                Ok(TocadaNoAparelho {
                    caminho: r.get(0)?,
                    vezes: r.get::<_, i64>(1)? as u64,
                    ultima: r.get(2)?,
                    favorita: r.get::<_, i64>(3)? != 0,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Esquece o que um aparelho tinha (esquecido da lista).
    pub fn sync_esquecer(&mut self, aparelho: &str) -> Res<()> {
        self.conn
            .execute("DELETE FROM sync_entregues WHERE aparelho = ?1", [aparelho])?;
        self.conn
            .execute("DELETE FROM aparelho_tocadas WHERE aparelho = ?1", [aparelho])?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn hash_vale_enquanto_tamanho_e_data_nao_mudam() {
        let mut b = Banco::em_memoria().unwrap();
        assert_eq!(b.sync_hash("a", 10, 5).unwrap(), None);
        b.sync_guardar_hash("a", 10, 5, "h1").unwrap();
        assert_eq!(b.sync_hash("a", 10, 5).unwrap().as_deref(), Some("h1"));
        assert_eq!(b.sync_hash("a", 11, 5).unwrap(), None);
        assert_eq!(b.sync_hash("a", 10, 6).unwrap(), None);
        b.sync_guardar_hash("b", 1, 1, "h2").unwrap();
        assert_eq!(b.sync_podar_hashes(&["a".into()]).unwrap(), 1);
        assert_eq!(b.sync_hash("b", 1, 1).unwrap(), None);
        assert!(b.sync_hash("a", 10, 5).unwrap().is_some());
    }

    #[test]
    fn entregues_somam_ou_trocam_tudo() {
        let mut b = Banco::em_memoria().unwrap();
        let uma = [("A/1.opus".into(), "h1".into())];
        assert_eq!(b.sync_entregues_marcar("k", &uma, false).unwrap(), 1);
        // a mesma, de novo, não é novidade
        assert_eq!(b.sync_entregues_marcar("k", &uma, false).unwrap(), 0);
        b.sync_entregues_marcar("k", &[("A/2.opus".into(), "h2".into())], false)
            .unwrap();
        assert_eq!(b.sync_entregues("k").unwrap().len(), 2);
        b.sync_entregues_marcar("k", &[("B/1.opus".into(), "h3".into())], true)
            .unwrap();
        let e = b.sync_entregues("k").unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e["B/1.opus"], "h3");
        assert!(b.sync_entregues("outro").unwrap().is_empty());
        b.sync_esquecer("k").unwrap();
        assert!(b.sync_entregues("k").unwrap().is_empty());
    }

    #[test]
    fn tocadas_do_aparelho_sao_trocadas_inteiras() {
        let mut b = Banco::em_memoria().unwrap();
        let t = |c: &str, v, u, f| TocadaNoAparelho {
            caminho: c.into(),
            vezes: v,
            ultima: u,
            favorita: f,
        };
        b.aparelho_tocadas_trocar("k", &[t("a", 3, 10, false), t("b", 0, 0, true)])
            .unwrap();
        b.aparelho_tocadas_trocar("k", &[t("a", 5, 20, true), t("a", 1, 30, false)])
            .unwrap();
        b.aparelho_tocadas_trocar("outro", &[t("c", 1, 1, false)]).unwrap();
        let v = b.aparelho_tocadas("k").unwrap();
        assert_eq!(v, vec![t("a", 6, 30, true)]);
        assert_eq!(b.sync_entregues_em("k").unwrap().len(), 0);
        b.sync_esquecer("k").unwrap();
        assert!(b.aparelho_tocadas("k").unwrap().is_empty());
        assert_eq!(b.aparelho_tocadas("outro").unwrap().len(), 1);
    }
}
