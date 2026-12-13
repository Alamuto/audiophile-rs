//! O que havia em cada pasta da coleção na última varredura (só no celular): no Android cada listagem de
//! pasta passa pelo FUSE do sistema e custa dezenas de milissegundos; uma pasta cuja data não mudou não
//! precisa ser listada de novo.

use std::collections::HashMap;

use rusqlite::params;

use crate::{Banco, Res};

/// Uma pasta lembrada: a data dela, os arquivos comuns e as subpastas visíveis (só os nomes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiretorioLembrado {
    pub modificado_ns: i64,
    pub arquivos: Vec<String>,
    pub subpastas: Vec<String>,
}

const TABELA: &str = "CREATE TABLE IF NOT EXISTS diretorio (
    pasta_id INTEGER NOT NULL, caminho TEXT NOT NULL, modificado_ns INTEGER NOT NULL,
    arquivos TEXT NOT NULL, subpastas TEXT NOT NULL, PRIMARY KEY (pasta_id, caminho))";

fn juntar(v: &[String]) -> String {
    v.join("\n")
}

fn separar(s: String) -> Vec<String> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split('\n').map(str::to_owned).collect()
    }
}

impl Banco {
    /// As pastas lembradas da pasta da coleção `pasta_id`, pelo caminho.
    pub fn diretorios(&self, pasta_id: i64) -> Res<HashMap<String, DiretorioLembrado>> {
        self.conn.execute_batch(TABELA)?;
        let mut st = self
            .conn
            .prepare("SELECT caminho, modificado_ns, arquivos, subpastas FROM diretorio WHERE pasta_id = ?1")?;
        let linhas = st.query_map(params![pasta_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                DiretorioLembrado {
                    modificado_ns: r.get(1)?,
                    arquivos: separar(r.get(2)?),
                    subpastas: separar(r.get(3)?),
                },
            ))
        })?;
        Ok(linhas.collect::<Result<_, _>>()?)
    }

    /// Troca as lembradas que ficam em `escopo` (ou abaixo dele) pelas `novas`.
    pub fn gravar_diretorios(&mut self, pasta_id: i64, escopo: &str, novas: &[(String, DiretorioLembrado)]) -> Res<()> {
        self.conn.execute_batch(TABELA)?;
        let tx = self.conn.transaction()?;
        let sep = if escopo.contains('\\') { '\\' } else { '/' };
        let base = escopo.trim_end_matches(sep);
        let abaixo = format!("{base}{sep}%");
        tx.execute(
            "DELETE FROM diretorio WHERE pasta_id = ?1 AND (caminho = ?2 OR caminho LIKE ?3)",
            params![pasta_id, base, abaixo],
        )?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR REPLACE INTO diretorio (pasta_id, caminho, modificado_ns, arquivos, subpastas)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (c, d) in novas {
                st.execute(params![
                    pasta_id,
                    c,
                    d.modificado_ns,
                    juntar(&d.arquivos),
                    juntar(&d.subpastas)
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Esquece as pastas lembradas de `pasta_id` (a pasta saiu da coleção).
    pub fn esquecer_diretorios(&mut self, pasta_id: i64) -> Res<()> {
        self.conn.execute_batch(TABELA)?;
        self.conn
            .execute("DELETE FROM diretorio WHERE pasta_id = ?1", params![pasta_id])?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn lembra_troca_o_escopo_e_esquece() {
        let mut b = Banco::em_memoria().unwrap();
        let d = |n: i64, a: &[&str]| DiretorioLembrado {
            modificado_ns: n,
            arquivos: a.iter().map(|s| (*s).to_owned()).collect(),
            subpastas: Vec::new(),
        };
        b.gravar_diretorios(
            1,
            "/m",
            &[
                ("/m".into(), d(1, &[])),
                ("/m/a".into(), d(2, &["x.flac", "y.flac"])),
                ("/m/ab".into(), d(3, &["z.flac"])),
            ],
        )
        .unwrap();
        assert_eq!(b.diretorios(1).unwrap()["/m/a"], d(2, &["x.flac", "y.flac"]));
        // rever só /m/a não mexe em /m/ab
        b.gravar_diretorios(1, "/m/a", &[("/m/a".into(), d(5, &["x.flac"]))])
            .unwrap();
        let t = b.diretorios(1).unwrap();
        assert_eq!((t.len(), t["/m/a"].modificado_ns, t["/m/ab"].modificado_ns), (3, 5, 3));
        b.esquecer_diretorios(1).unwrap();
        assert!(b.diretorios(1).unwrap().is_empty());
    }
}
