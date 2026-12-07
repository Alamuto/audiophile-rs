//! Sincronização com os aparelhos (R5.3): o cache de BLAKE3 dos prontos e o que cada aparelho tem.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use crate::{Banco, Res, agora_s};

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
    pub fn sync_entregues_marcar(&mut self, aparelho: &str, arquivos: &[(String, String)], tudo: bool) -> Res<()> {
        let agora = agora_s();
        let tx = self.conn.transaction()?;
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
        tx.commit()?;
        Ok(())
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

    /// Esquece o que um aparelho tinha (esquecido da lista).
    pub fn sync_esquecer(&mut self, aparelho: &str) -> Res<()> {
        self.conn
            .execute("DELETE FROM sync_entregues WHERE aparelho = ?1", [aparelho])?;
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
        b.sync_entregues_marcar("k", &[("A/1.opus".into(), "h1".into())], false).unwrap();
        b.sync_entregues_marcar("k", &[("A/2.opus".into(), "h2".into())], false).unwrap();
        assert_eq!(b.sync_entregues("k").unwrap().len(), 2);
        b.sync_entregues_marcar("k", &[("B/1.opus".into(), "h3".into())], true).unwrap();
        let e = b.sync_entregues("k").unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e["B/1.opus"], "h3");
        assert!(b.sync_entregues("outro").unwrap().is_empty());
        b.sync_esquecer("k").unwrap();
        assert!(b.sync_entregues("k").unwrap().is_empty());
    }
}
