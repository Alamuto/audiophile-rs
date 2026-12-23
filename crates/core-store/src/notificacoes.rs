//! A central de notificações do PC (o sino): o que fica guardado entre uma abertura e outra.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{Banco, Res};

/// Quantos dias uma notificação fica guardada, contados da última mudança dela.
pub const DIAS: i64 = 30;
/// Quantas ficam guardadas, no máximo.
pub const MAXIMO: usize = 500;

/// O que entrou numa série: a mesma música não conta duas vezes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub nome: String,
    /// quantas músicas (ou downloads, ou mensagens) ele vale
    pub peso: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notificacao {
    pub id: i64,
    /// a série; duas com a mesma chave podem virar uma
    pub chave: String,
    pub tipo: String,
    pub tom: String,
    /// vazio nas séries: o título sai da chave e de `quantos`, no idioma de agora
    pub titulo: String,
    pub texto: String,
    pub alvo: String,
    pub quantos: u32,
    pub itens: Vec<Item>,
    /// segundos desde 1970
    pub criada: i64,
    pub atualizada: i64,
    pub lida: bool,
}

impl Banco {
    /// As guardadas, da mais nova para a mais velha.
    pub fn notificacoes(&self) -> Res<Vec<Notificacao>> {
        let mut st = self.conn.prepare(
            "SELECT id, chave, tipo, tom, titulo, texto, alvo, quantos, itens, criada, atualizada, lida
             FROM notificacoes ORDER BY atualizada DESC, id DESC LIMIT ?1",
        )?;
        let v = st
            .query_map([MAXIMO as i64], |r| {
                Ok(Notificacao {
                    id: r.get(0)?,
                    chave: r.get(1)?,
                    tipo: r.get(2)?,
                    tom: r.get(3)?,
                    titulo: r.get(4)?,
                    texto: r.get(5)?,
                    alvo: r.get(6)?,
                    quantos: r.get(7)?,
                    itens: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
                    criada: r.get(9)?,
                    atualizada: r.get(10)?,
                    lida: r.get(11)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Grava as que mudaram, tira as dispensadas e corta o que passou do limite. Tudo numa transação.
    pub fn notificacoes_gravar(&mut self, mudaram: &[Notificacao], sairam: &[i64], agora: i64) -> Res<()> {
        let tx = self.conn.transaction()?;
        {
            let mut tirar = tx.prepare("DELETE FROM notificacoes WHERE id = ?1")?;
            for id in sairam {
                tirar.execute([id])?;
            }
            let mut por = tx.prepare(
                "INSERT OR REPLACE INTO notificacoes
                 (id, chave, tipo, tom, titulo, texto, alvo, quantos, itens, criada, atualizada, lida)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            for n in mudaram {
                por.execute(params![
                    n.id,
                    n.chave,
                    n.tipo,
                    n.tom,
                    n.titulo,
                    n.texto,
                    n.alvo,
                    n.quantos,
                    serde_json::to_string(&n.itens).unwrap_or_else(|_| "[]".into()),
                    n.criada,
                    n.atualizada,
                    n.lida,
                ])?;
            }
        }
        tx.execute(
            "DELETE FROM notificacoes WHERE atualizada < ?1",
            [agora - DIAS * 86_400],
        )?;
        tx.execute(
            "DELETE FROM notificacoes WHERE id NOT IN
             (SELECT id FROM notificacoes ORDER BY atualizada DESC, id DESC LIMIT ?1)",
            [MAXIMO as i64],
        )?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn n(id: i64, atualizada: i64) -> Notificacao {
        Notificacao {
            id,
            chave: "musicas.chegaram".into(),
            tipo: "musicas".into(),
            tom: "bom".into(),
            titulo: String::new(),
            texto: "Disco".into(),
            alvo: "pedido:1".into(),
            quantos: 12,
            itens: vec![Item {
                id: "1".into(),
                nome: "Disco".into(),
                peso: 12,
            }],
            criada: atualizada,
            atualizada,
            lida: false,
        }
    }

    #[test]
    fn ficam_entre_aberturas_e_as_dispensadas_saem() {
        let dir = std::env::temp_dir().join(format!("notif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("b.db");
        let agora = 1_800_000_000;
        Banco::abrir(&arq)
            .unwrap()
            .notificacoes_gravar(&[n(1, agora - 5), n(2, agora)], &[], agora)
            .unwrap();
        let mut b = Banco::abrir(&arq).unwrap();
        assert_eq!(b.notificacoes().unwrap(), [n(2, agora), n(1, agora - 5)]);
        let lida = Notificacao {
            lida: true,
            ..n(1, agora)
        };
        b.notificacoes_gravar(std::slice::from_ref(&lida), &[2], agora).unwrap();
        assert_eq!(b.notificacoes().unwrap(), [lida]);
        drop(b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn o_limite_e_de_30_dias_e_500() {
        let mut b = Banco::em_memoria().unwrap();
        let agora = 1_800_000_000;
        let velha = n(1, agora - DIAS * 86_400 - 1);
        let muitas: Vec<_> = (0..MAXIMO as i64 + 20).map(|i| n(10 + i, agora - 1000 + i)).collect();
        b.notificacoes_gravar(&[velha], &[], agora).unwrap();
        assert!(b.notificacoes().unwrap().is_empty());
        b.notificacoes_gravar(&muitas, &[], agora).unwrap();
        let total: i64 = b
            .conn
            .query_row("SELECT COUNT(*) FROM notificacoes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, MAXIMO as i64);
        // as que saem são as mais velhas
        assert_eq!(b.notificacoes().unwrap().last().unwrap().id, 30);
    }
}
