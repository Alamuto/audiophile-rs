//! Aparelhos pareados (R5): o celular e outros PCs que falam com o motor pelo canal iroh.
//!
//! O que cada estado e cada permissão quer dizer fica na crate `sync`; aqui só o armazenamento, com
//! as mesmas regras do `pairing.py`: um aparelho novo entra **pendente**, só passa a valer depois de
//! "Permitir" no PC, e revogar é para sempre (parear de novo cria outro registro com outro estado).

use rusqlite::{OptionalExtension, Row, params};

use crate::{Banco, Res, agora_s};

/// Um aparelho como está no banco.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AparelhoSalvo {
    pub id: String,
    pub nome: String,
    pub tipo: String,
    pub estado: String,
    pub permissoes: String,
    pub criado: i64,
    pub visto: Option<i64>,
    pub caminho: String,
    pub selecao: String,
    pub cursor: i64,
}

fn aparelho(r: &Row<'_>) -> rusqlite::Result<AparelhoSalvo> {
    Ok(AparelhoSalvo {
        id: r.get(0)?,
        nome: r.get(1)?,
        tipo: r.get(2)?,
        estado: r.get(3)?,
        permissoes: r.get(4)?,
        criado: r.get(5)?,
        visto: r.get(6)?,
        caminho: r.get(7)?,
        selecao: r.get(8)?,
        cursor: r.get(9)?,
    })
}

const COLUNAS: &str = "id, nome, tipo, estado, permissoes, criado, visto, caminho, selecao, cursor";

/// Quanto tempo um ID da fila sem rede fica lembrado (como `SEEN_TTL` da caixa postal).
pub const VISTOS_DIAS: i64 = 30;

/// Quantos eventos ficam guardados para os aparelhos retomarem.
pub const EVENTOS_GUARDADOS: i64 = 2000;

impl Banco {
    /// Cria ou recria (ao parear de novo) um aparelho. Um aparelho revogado que pareia de novo volta
    /// como pendente: a revogação vale para aquele pareamento.
    pub fn aparelho_parear(&mut self, id: &str, nome: &str, tipo: &str, estado: &str, permissoes: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO aparelhos (id, nome, tipo, estado, permissoes, criado, visto)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT(id) DO UPDATE SET nome = ?2, tipo = ?3, estado = ?4, permissoes = ?5, visto = ?6",
            params![id, nome, tipo, estado, permissoes, agora_s()],
        )?;
        Ok(())
    }

    pub fn aparelho(&self, id: &str) -> Res<Option<AparelhoSalvo>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLUNAS} FROM aparelhos WHERE id = ?1"),
                [id],
                aparelho,
            )
            .optional()?)
    }

    /// Todos, do mais recente para o mais antigo.
    pub fn aparelhos(&self) -> Res<Vec<AparelhoSalvo>> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT {COLUNAS} FROM aparelhos ORDER BY criado DESC, id"))?;
        let v = st.query_map([], aparelho)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Muda o estado (permitir, revogar). Devolve se o aparelho existia.
    pub fn aparelho_estado(&mut self, id: &str, estado: &str) -> Res<bool> {
        Ok(self
            .conn
            .execute("UPDATE aparelhos SET estado = ?2 WHERE id = ?1", params![id, estado])?
            > 0)
    }

    pub fn aparelho_permissoes(&mut self, id: &str, permissoes: &str) -> Res<bool> {
        Ok(self.conn.execute(
            "UPDATE aparelhos SET permissoes = ?2 WHERE id = ?1",
            params![id, permissoes],
        )? > 0)
    }

    pub fn aparelho_renomear(&mut self, id: &str, nome: &str) -> Res<bool> {
        Ok(self
            .conn
            .execute("UPDATE aparelhos SET nome = ?2 WHERE id = ?1", params![id, nome])?
            > 0)
    }

    pub fn aparelho_selecao(&mut self, id: &str, selecao: &str) -> Res<bool> {
        Ok(self
            .conn
            .execute("UPDATE aparelhos SET selecao = ?2 WHERE id = ?1", params![id, selecao])?
            > 0)
    }

    /// Troca a escolha só se a guardada ainda é `era` (o PC e o celular editam a mesma).
    pub fn aparelho_selecao_se(&mut self, id: &str, selecao: &str, era: &str) -> Res<bool> {
        Ok(self.conn.execute(
            "UPDATE aparelhos SET selecao = ?2 WHERE id = ?1 AND selecao = ?3",
            params![id, selecao, era],
        )? > 0)
    }

    /// Último contato e por onde (direto ou relay).
    pub fn aparelho_visto(&mut self, id: &str, caminho: &str) -> Res<()> {
        self.conn.execute(
            "UPDATE aparelhos SET visto = ?2, caminho = ?3 WHERE id = ?1",
            params![id, agora_s(), caminho],
        )?;
        Ok(())
    }

    pub fn aparelho_cursor(&mut self, id: &str, cursor: i64) -> Res<()> {
        self.conn
            .execute("UPDATE aparelhos SET cursor = ?2 WHERE id = ?1", params![id, cursor])?;
        Ok(())
    }

    /// Esquece o aparelho de vez (some da lista). Revogar é o normal; isto é a limpeza da lista.
    pub fn aparelho_esquecer(&mut self, id: &str) -> Res<bool> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM remoto_vistos WHERE aparelho = ?1", [id])?;
        let n = tx.execute("DELETE FROM aparelhos WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// A resposta guardada para um pedido da fila sem rede, se esse ID já foi processado.
    pub fn remoto_visto(&self, aparelho: &str, id: &str) -> Res<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT resposta FROM remoto_vistos WHERE aparelho = ?1 AND id = ?2",
                params![aparelho, id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Marca o ID como processado e guarda a resposta (o aparelho pode pedir de novo e recebe a mesma).
    /// Aproveita para esquecer os vencidos.
    pub fn remoto_marcar(&mut self, aparelho: &str, id: &str, resposta: &str) -> Res<()> {
        let agora = agora_s();
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM remoto_vistos WHERE em < ?1",
            [agora - VISTOS_DIAS * 86_400],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO remoto_vistos (id, aparelho, em, resposta) VALUES (?1, ?2, ?3, ?4)",
            params![id, aparelho, agora, resposta],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Guarda um evento para os aparelhos e devolve o número dele. Mantém só os últimos.
    pub fn remoto_evento(&mut self, dados: &str) -> Res<i64> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO remoto_eventos (em, dados) VALUES (?1, ?2)",
            params![agora_s(), dados],
        )?;
        let seq = tx.last_insert_rowid();
        tx.execute("DELETE FROM remoto_eventos WHERE seq <= ?1", [seq - EVENTOS_GUARDADOS])?;
        tx.commit()?;
        Ok(seq)
    }

    /// Eventos depois de `desde` (no máximo `limite`), em ordem. `None` se `desde` é antigo demais
    /// (já foi apagado): o aparelho tem de recarregar tudo.
    pub fn remoto_eventos_desde(&self, desde: i64, limite: usize) -> Res<Option<Vec<(i64, String)>>> {
        let menor: Option<i64> = self
            .conn
            .query_row("SELECT MIN(seq) FROM remoto_eventos", [], |r| r.get(0))?;
        if let Some(m) = menor
            && desde > 0
            && desde + 1 < m
        {
            return Ok(None);
        }
        let mut st = self
            .conn
            .prepare("SELECT seq, dados FROM remoto_eventos WHERE seq > ?1 ORDER BY seq LIMIT ?2")?;
        let v = st
            .query_map(params![desde, limite as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(v))
    }

    /// O número do último evento (0 sem nenhum).
    pub fn remoto_ultimo_evento(&self) -> Res<i64> {
        Ok(self
            .conn
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM remoto_eventos", [], |r| r.get(0))?)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn parear_permitir_revogar_e_parear_de_novo() {
        let mut b = Banco::em_memoria().unwrap();
        b.aparelho_parear("k1", "Pixel", "celular", "pendente", "pedir,receber")
            .unwrap();
        let a = b.aparelho("k1").unwrap().unwrap();
        assert_eq!((a.estado.as_str(), a.nome.as_str()), ("pendente", "Pixel"));
        assert!(a.visto.is_some());
        assert!(b.aparelho_estado("k1", "permitido").unwrap());
        assert!(!b.aparelho_estado("zz", "permitido").unwrap());
        b.aparelho_estado("k1", "revogado").unwrap();
        b.aparelho_parear("k1", "Pixel 9", "celular", "pendente", "pedir")
            .unwrap();
        let a = b.aparelho("k1").unwrap().unwrap();
        assert_eq!(
            (a.estado.as_str(), a.nome.as_str(), a.permissoes.as_str()),
            ("pendente", "Pixel 9", "pedir")
        );
        assert_eq!(b.aparelhos().unwrap().len(), 1);
        b.aparelho_visto("k1", "relay").unwrap();
        assert_eq!(b.aparelho("k1").unwrap().unwrap().caminho, "relay");
        assert!(b.aparelho_esquecer("k1").unwrap());
        assert!(b.aparelho("k1").unwrap().is_none());
    }

    #[test]
    fn fila_sem_rede_processa_cada_id_uma_vez() {
        let mut b = Banco::em_memoria().unwrap();
        assert_eq!(b.remoto_visto("k1", "p1").unwrap(), None);
        b.remoto_marcar("k1", "p1", "{\"ok\":true}").unwrap();
        assert_eq!(b.remoto_visto("k1", "p1").unwrap().as_deref(), Some("{\"ok\":true}"));
        // o mesmo ID de outro aparelho é outro pedido
        assert_eq!(b.remoto_visto("k2", "p1").unwrap(), None);
    }

    #[test]
    fn eventos_numerados_e_retomada() {
        let mut b = Banco::em_memoria().unwrap();
        assert_eq!(b.remoto_ultimo_evento().unwrap(), 0);
        let a = b.remoto_evento("a").unwrap();
        let c = b.remoto_evento("c").unwrap();
        assert!(c > a);
        let v = b.remoto_eventos_desde(a, 10).unwrap().unwrap();
        assert_eq!(v, vec![(c, "c".to_string())]);
        assert_eq!(b.remoto_eventos_desde(0, 10).unwrap().unwrap().len(), 2);
        assert_eq!(b.remoto_ultimo_evento().unwrap(), c);
    }

    #[test]
    fn evento_antigo_demais_pede_recarga() {
        let mut b = Banco::em_memoria().unwrap();
        for i in 0..(EVENTOS_GUARDADOS + 5) {
            b.remoto_evento(&i.to_string()).unwrap();
        }
        assert_eq!(b.remoto_eventos_desde(1, 10).unwrap(), None);
        let ultimo = b.remoto_ultimo_evento().unwrap();
        assert_eq!(b.remoto_eventos_desde(ultimo - 1, 10).unwrap().unwrap().len(), 1);
    }
}
