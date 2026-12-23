//! Tirar faixas da coleção de um jeito que volta inteiro: a linha do banco (contagens, nota, amei), os
//! créditos, a capa e o lugar em cada playlist ficam guardados em [`Retirada`], e
//! [`Banco::devolver_faixas`] os põe de volta. Quem mexe nos arquivos é o motor.

use std::collections::HashMap;

use rusqlite::types::Value;
use rusqlite::{OptionalExtension, Transaction, params};

use crate::{Banco, Res, agora_s};

/// Uma linha de tabela, coluna por coluna (serve a qualquer versão do banco).
#[derive(Debug, Clone, PartialEq)]
struct Linha {
    colunas: Vec<String>,
    valores: Vec<Value>,
}

impl Linha {
    fn valor(&self, coluna: &str) -> Option<&Value> {
        self.colunas.iter().position(|c| c == coluna).map(|i| &self.valores[i])
    }
    fn texto(&self, coluna: &str) -> String {
        match self.valor(coluna) {
            Some(Value::Text(t)) => t.clone(),
            _ => String::new(),
        }
    }
    fn inteiro(&self, coluna: &str) -> i64 {
        match self.valor(coluna) {
            Some(Value::Integer(n)) => *n,
            _ => 0,
        }
    }
}

/// Uma entrada de playlist que mudou.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entrada {
    playlist: i64,
    posicao: usize,
    /// a faixa logo antes, para achar o lugar mesmo que a playlist tenha mudado
    anterior: Option<String>,
    de: String,
    adicionada: i64,
    /// passou a apontar para a que ficou; `false`: a playlist já a tinha, e a entrada saiu
    trocada: bool,
}

/// O que [`Banco::retirar_faixas`] tirou.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Retirada {
    fica: String,
    faixas: Vec<Linha>,
    capas: Vec<Linha>,
    creditos: Vec<Linha>,
    playlists: Vec<Entrada>,
}

fn linhas(tx: &Transaction, sql: &str, p: &dyn rusqlite::ToSql) -> Res<Vec<Linha>> {
    let mut st = tx.prepare(sql)?;
    let colunas: Vec<String> = st.column_names().into_iter().map(str::to_owned).collect();
    let v = st
        .query_map([p], |r| {
            Ok(Linha {
                valores: (0..colunas.len()).map(|i| r.get(i)).collect::<Result<_, _>>()?,
                colunas: colunas.clone(),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn inserir(tx: &Transaction, tabela: &str, l: &Linha) -> Res<usize> {
    let marcas = vec!["?"; l.colunas.len()].join(", ");
    let sql = format!(
        "INSERT OR IGNORE INTO {tabela} ({}) VALUES ({marcas})",
        l.colunas.join(", ")
    );
    Ok(tx.execute(&sql, rusqlite::params_from_iter(l.valores.iter()))?)
}

type Itens = Vec<(String, i64)>;

fn ler_playlist(tx: &Transaction, id: i64) -> Res<Itens> {
    let mut st =
        tx.prepare_cached("SELECT caminho, adicionada FROM playlist_faixas WHERE playlist = ?1 ORDER BY posicao")?;
    let v = st
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn gravar_playlist(tx: &Transaction, id: i64, itens: &Itens) -> Res<()> {
    tx.execute("DELETE FROM playlist_faixas WHERE playlist = ?1", [id])?;
    let mut st = tx.prepare_cached(
        "INSERT INTO playlist_faixas (playlist, posicao, caminho, adicionada) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (i, (c, quando)) in itens.iter().enumerate() {
        st.execute(params![id, i as i64, c, quando])?;
    }
    tx.execute(
        "UPDATE playlists SET modificada = ?2 WHERE id = ?1",
        params![id, agora_s()],
    )?;
    Ok(())
}

impl Banco {
    /// Tira `saem` do banco e faz as playlists apontarem para `fica` (a playlist que já tem `fica` só perde a
    /// repetida). Tudo numa transação.
    pub fn retirar_faixas(&mut self, fica: &str, saem: &[String]) -> Res<Retirada> {
        let tx = self.conn.transaction()?;
        let mut r = Retirada {
            fica: fica.to_owned(),
            ..Default::default()
        };
        for c in saem {
            let v = linhas(&tx, "SELECT * FROM faixas WHERE caminho = ?1", c)?;
            for l in &v {
                let id = l.inteiro("id");
                r.creditos
                    .extend(linhas(&tx, "SELECT * FROM creditos WHERE faixa_id = ?1", &id)?);
                r.capas
                    .extend(linhas(&tx, "SELECT * FROM capas WHERE hash = ?1", &l.texto("capa"))?);
            }
            r.faixas.extend(v);
        }
        for c in saem {
            let listas: Vec<i64> = {
                let mut st = tx.prepare_cached(
                    "SELECT DISTINCT playlist FROM playlist_faixas WHERE caminho = ?1 ORDER BY playlist",
                )?;
                st.query_map([c], |r| r.get(0))?.collect::<Result<_, _>>()?
            };
            for playlist in listas {
                let mut itens = ler_playlist(&tx, playlist)?;
                while let Some(posicao) = itens.iter().position(|(x, _)| x == c) {
                    let trocada = !itens.iter().any(|(x, _)| x == fica);
                    r.playlists.push(Entrada {
                        playlist,
                        posicao,
                        anterior: posicao.checked_sub(1).map(|i| itens[i].0.clone()),
                        de: c.clone(),
                        adicionada: itens[posicao].1,
                        trocada,
                    });
                    if trocada {
                        itens[posicao].0 = fica.to_owned();
                    } else {
                        itens.remove(posicao);
                    }
                }
                gravar_playlist(&tx, playlist, &itens)?;
            }
        }
        for l in &r.faixas {
            let id = l.inteiro("id");
            tx.execute("DELETE FROM faixas_busca WHERE rowid = ?1", [id])?;
            tx.execute("DELETE FROM faixas WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(r)
    }

    /// Desfaz [`Banco::retirar_faixas`]: as faixas voltam com o mesmo id e tudo o que tinham, e as playlists
    /// que ainda existem voltam a apontar para elas, no lugar de antes. Vale em qualquer ordem.
    pub fn devolver_faixas(&mut self, r: &Retirada) -> Res<usize> {
        let tx = self.conn.transaction()?;
        for c in &r.capas {
            inserir(&tx, "capas", c)?;
        }
        let mut n = 0;
        let mut ids = HashMap::new();
        for l in &r.faixas {
            let (caminho, mut linha) = (l.texto("caminho"), l.clone());
            // uma varredura no meio pode ter lido o arquivo de novo
            let lida: Option<i64> = tx
                .query_row("SELECT id FROM faixas WHERE caminho = ?1", [&caminho], |r| r.get(0))
                .optional()?;
            if let Some(id) = lida {
                tx.execute("DELETE FROM faixas_busca WHERE rowid = ?1", [id])?;
                tx.execute("DELETE FROM faixas WHERE id = ?1", [id])?;
            }
            // outra faixa pode ter ganhado o número de antes
            let antigo = l.inteiro("id");
            let ocupado: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM faixas WHERE id = ?1)", [antigo], |r| {
                r.get(0)
            })?;
            let id = if ocupado {
                tx.query_row("SELECT MAX(id) + 1 FROM faixas", [], |r| r.get(0))?
            } else {
                antigo
            };
            if let Some(i) = linha.colunas.iter().position(|c| c == "id") {
                linha.valores[i] = Value::Integer(id);
            }
            n += inserir(&tx, "faixas", &linha)?;
            tx.execute(
                "INSERT INTO faixas_busca (rowid, texto) VALUES (?1, ?2)",
                params![id, l.texto("busca")],
            )?;
            tx.execute(
                "UPDATE historico SET faixa_id = ?1 WHERE caminho = ?2 AND faixa_id IS NULL",
                params![id, caminho],
            )?;
            tx.execute("DELETE FROM faixas_saidas WHERE caminho = ?1", [&caminho])?;
            ids.insert(antigo, id);
        }
        for c in &r.creditos {
            let mut c = c.clone();
            let novo = ids.get(&c.inteiro("faixa_id")).copied();
            if let (Some(i), Some(id)) = (c.colunas.iter().position(|x| x == "faixa_id"), novo) {
                c.valores[i] = Value::Integer(id);
                inserir(&tx, "creditos", &c)?;
            }
        }
        for e in r.playlists.iter().rev() {
            let existe: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM playlists WHERE id = ?1)",
                [e.playlist],
                |r| r.get(0),
            )?;
            if !existe {
                continue;
            }
            let mut itens = ler_playlist(&tx, e.playlist)?;
            if e.trocada {
                // a pessoa pode ter tirado a música da playlist depois: aí ela não volta
                let Some(i) = itens.iter().position(|(x, _)| *x == r.fica) else {
                    continue;
                };
                itens[i].0.clone_from(&e.de);
            } else {
                let i = e
                    .anterior
                    .as_ref()
                    .and_then(|a| itens.iter().position(|(x, _)| x == a))
                    .map_or(e.posicao, |i| i + 1)
                    .min(itens.len());
                itens.insert(i, (e.de.clone(), e.adicionada));
            }
            gravar_playlist(&tx, e.playlist, &itens)?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// O tamanho em bytes de cada faixa (as que não existem ficam de fora).
    pub fn tamanhos(&self, ids: &[i64]) -> Res<HashMap<i64, u64>> {
        let mut st = self.conn.prepare_cached("SELECT tamanho FROM faixas WHERE id = ?1")?;
        let mut m = HashMap::with_capacity(ids.len());
        for id in ids {
            if let Some(n) = st.query_row([id], |r| r.get::<_, i64>(0)).optional()? {
                m.insert(*id, n.max(0) as u64);
            }
        }
        Ok(m)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Faixa;

    fn faixa(caminho: &str, titulo: &str) -> Faixa {
        Faixa {
            caminho: caminho.into(),
            nome_arquivo: caminho.into(),
            tamanho: 7,
            titulo: titulo.into(),
            artistas: ";A;".into(),
            album: "X".into(),
            duracao_ms: 1000,
            leitura_ok: true,
            ..Default::default()
        }
    }

    fn preparar() -> Banco {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("C:/m").unwrap();
        let v: Vec<Faixa> = ["fica", "b", "c", "z"].iter().map(|c| faixa(c, "T")).collect();
        b.gravar_faixas(p, &v).unwrap();
        b.definir_nota(&["b".into()], 4).unwrap();
        b.definir_amada(&["c".into()], true).unwrap();
        b.contar_reproducao("b", 99).unwrap();
        b
    }

    fn estado(b: &Banco) -> Vec<Linha> {
        let tx = b.conn.unchecked_transaction().unwrap();
        linhas(&tx, "SELECT * FROM faixas WHERE id > ?1 ORDER BY id", &0i64).unwrap()
    }

    #[test]
    fn devolver_poe_tudo_como_estava() {
        let mut b = preparar();
        let (so_b, com_as_duas) = (
            b.criar_playlist("so b", None, "").unwrap(),
            b.criar_playlist("duas", None, "").unwrap(),
        );
        let l1: Vec<String> = ["z", "b"].map(String::from).to_vec();
        let l2: Vec<String> = ["b", "z", "fica", "c", "b"].map(String::from).to_vec();
        b.definir_faixas_da_playlist(so_b, &l1).unwrap();
        b.definir_faixas_da_playlist(com_as_duas, &l2).unwrap();
        let antes = estado(&b);

        let r = b.retirar_faixas("fica", &["b".into(), "c".into()]).unwrap();
        assert_eq!(b.faixas_da_playlist(so_b).unwrap(), ["z", "fica"]);
        assert_eq!(b.faixas_da_playlist(com_as_duas).unwrap(), ["z", "fica"]);
        assert_eq!(estado(&b).len(), 2);
        assert_eq!(b.buscar("T00", 9).unwrap().len(), 0);

        assert_eq!(b.devolver_faixas(&r).unwrap(), 2);
        assert_eq!(estado(&b), antes, "mesmo id, nota, amei e contagens");
        assert_eq!(b.faixas_da_playlist(so_b).unwrap(), l1);
        assert_eq!(b.faixas_da_playlist(com_as_duas).unwrap(), l2);
        // de novo não duplica nada
        b.devolver_faixas(&Retirada {
            playlists: Vec::new(),
            ..r
        })
        .unwrap();
        assert_eq!(estado(&b), antes);
    }

    #[test]
    fn devolver_fora_de_ordem_e_com_a_playlist_mudada() {
        let mut b = preparar();
        let pl = b.criar_playlist("p", None, "").unwrap();
        let l: Vec<String> = ["fica", "b", "z", "c"].map(String::from).to_vec();
        b.definir_faixas_da_playlist(pl, &l).unwrap();
        let r1 = b.retirar_faixas("fica", &["b".into()]).unwrap();
        let r2 = b.retirar_faixas("fica", &["c".into()]).unwrap();
        assert_eq!(b.faixas_da_playlist(pl).unwrap(), ["fica", "z"]);
        b.devolver_faixas(&r1).unwrap();
        b.devolver_faixas(&r2).unwrap();
        assert_eq!(b.faixas_da_playlist(pl).unwrap(), l);
        // a playlist apagada no meio não atrapalha
        let r = b.retirar_faixas("fica", &["b".into()]).unwrap();
        b.apagar_playlist(pl).unwrap();
        assert_eq!(b.devolver_faixas(&r).unwrap(), 1);
    }

    #[test]
    fn a_capa_volta_mesmo_depois_de_uma_limpeza() {
        let mut b = preparar();
        b.conn
            .execute(
                "INSERT INTO capas (hash, mime, largura, altura, bytes) VALUES ('h', 'x', 1, 1, 1)",
                [],
            )
            .unwrap();
        b.conn
            .execute("UPDATE faixas SET capa = 'h' WHERE caminho = 'b'", [])
            .unwrap();
        let r = b.retirar_faixas("fica", &["b".into()]).unwrap();
        b.apagar_faixas(&["nada".into()]).unwrap(); // tira as capas sem dono
        assert_eq!(b.devolver_faixas(&r).unwrap(), 1);
        assert_eq!(b.tamanhos(&[1, 2, 99]).unwrap().len(), 2);
    }
}
