//! Pedidos da esteira (R4): a tabela, a linha do tempo e a reputação dos pares.
//!
//! O estado e os campos JSON chegam aqui como texto. Quem sabe o que eles querem dizer (e quais
//! transições valem) é o `core-pipeline`; este módulo só garante que a mudança de estado e o evento da
//! linha do tempo entram na mesma transação.

use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{OptionalExtension, Row, params};

use crate::{Banco, Res};

/// Um pedido como está no banco.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PedidoSalvo {
    pub id: String,
    pub tipo: String,
    pub origem: String,
    pub estado: String,
    pub titulo: String,
    pub pasta_fonte: Option<String>,
    pub pasta_album: Option<String>,
    pub destino: Option<String>,
    pub arquivos: String,
    pub saidas: String,
    pub laudo: String,
    pub erro: String,
    pub tentativas: u32,
    pub consulta: Option<String>,
    pub candidato: String,
    pub chave_idem: Option<String>,
    pub criado: i64,
    pub atualizado: i64,
}

/// O que criar.
#[derive(Debug, Clone, Default)]
pub struct NovoPedido<'a> {
    pub tipo: &'a str,
    pub origem: &'a str,
    pub estado: &'a str,
    pub titulo: &'a str,
    pub pasta_fonte: Option<&'a str>,
    pub arquivos: &'a str,
    pub consulta: Option<&'a str>,
    pub candidato: &'a str,
    pub chave_idem: Option<&'a str>,
    pub motivo: &'a str,
}

/// Campos que podem mudar sem mudar o estado.
#[derive(Debug, Clone, Default)]
pub struct Alteracao<'a> {
    pub titulo: Option<&'a str>,
    pub pasta_fonte: Option<&'a str>,
    pub pasta_album: Option<Option<&'a str>>,
    pub destino: Option<Option<&'a str>>,
    pub arquivos: Option<&'a str>,
    pub saidas: Option<&'a str>,
    pub laudo: Option<&'a str>,
    pub tentativas: Option<u32>,
    pub consulta: Option<Option<&'a str>>,
    pub candidato: Option<&'a str>,
}

/// Um evento da linha do tempo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EventoSalvo {
    pub quando: i64,
    pub de: Option<String>,
    pub para: String,
    pub motivo: String,
    pub dados: String,
}

/// Reputação de um par do Soulseek.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reputacao {
    pub entregas: u32,
    pub falhas: u32,
}

/// Resultado de [`Banco::mover_pedido`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mudanca {
    /// Feita; traz o estado de antes.
    Feita(String),
    /// A regra recusou; nada mudou. Traz o estado atual.
    Recusada(String),
    /// Não há pedido com esse id.
    NaoExiste,
}

pub(crate) fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Id curto (12 dígitos hexadecimais), único dentro do processo e quase certamente entre execuções.
fn novo_id() -> String {
    static CONTADOR: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    // splitmix64: espalha os bits, para ids seguidos não ficarem parecidos
    let mut z = nanos
        ^ CONTADOR
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    format!("{:012x}", z & 0xFFFF_FFFF_FFFF)
}

fn pedido_de(r: &Row<'_>) -> rusqlite::Result<PedidoSalvo> {
    Ok(PedidoSalvo {
        id: r.get("id")?,
        tipo: r.get("tipo")?,
        origem: r.get("origem")?,
        estado: r.get("estado")?,
        titulo: r.get("titulo")?,
        pasta_fonte: r.get("pasta_fonte")?,
        pasta_album: r.get("pasta_album")?,
        destino: r.get("destino")?,
        arquivos: r.get("arquivos")?,
        saidas: r.get("saidas")?,
        laudo: r.get("laudo")?,
        erro: r.get("erro")?,
        tentativas: r.get("tentativas")?,
        consulta: r.get("consulta")?,
        candidato: r.get("candidato")?,
        chave_idem: r.get("chave_idem")?,
        criado: r.get("criado")?,
        atualizado: r.get("atualizado")?,
    })
}

impl Banco {
    /// Cria o pedido e o primeiro evento. Com `chave_idem` repetida, devolve o pedido que já existe (o
    /// mesmo pedido mandado duas vezes) e `false`.
    pub fn criar_pedido(&mut self, n: &NovoPedido<'_>) -> Res<(PedidoSalvo, bool)> {
        let agora = agora_ms();
        let tx = self.conn.transaction()?;
        if let Some(chave) = n.chave_idem {
            let existe: Option<String> = tx
                .query_row("SELECT id FROM pedidos WHERE chave_idem = ?1", [chave], |r| r.get(0))
                .optional()?;
            if let Some(id) = existe {
                drop(tx);
                let p = self.pedido(&id)?.expect("acabou de ser lido");
                return Ok((p, false));
            }
        }
        let id = novo_id();
        tx.execute(
            "INSERT INTO pedidos (id, tipo, origem, estado, titulo, pasta_fonte, arquivos, consulta, candidato,
                                  chave_idem, criado, atualizado)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            params![
                id,
                n.tipo,
                n.origem,
                n.estado,
                n.titulo,
                n.pasta_fonte,
                if n.arquivos.is_empty() { "[]" } else { n.arquivos },
                n.consulta,
                if n.candidato.is_empty() { "{}" } else { n.candidato },
                n.chave_idem,
                agora
            ],
        )?;
        tx.execute(
            "INSERT INTO pedido_eventos (pedido_id, quando, de, para, motivo) VALUES (?1, ?2, NULL, ?3, ?4)",
            params![
                id,
                agora,
                n.estado,
                if n.motivo.is_empty() { "criado" } else { n.motivo }
            ],
        )?;
        tx.commit()?;
        Ok((self.pedido(&id)?.expect("acabou de ser criado"), true))
    }

    pub fn pedido(&self, id: &str) -> Res<Option<PedidoSalvo>> {
        Ok(self
            .conn
            .query_row("SELECT * FROM pedidos WHERE id = ?1", [id], pedido_de)
            .optional()?)
    }

    /// Pedidos nos estados dados (todos, se vazio), os mais recentes primeiro.
    pub fn pedidos(&self, estados: &[&str], limite: usize) -> Res<Vec<PedidoSalvo>> {
        let limite = limite.min(i64::MAX as usize) as i64;
        if estados.is_empty() {
            let mut st = self
                .conn
                .prepare_cached("SELECT * FROM pedidos ORDER BY atualizado DESC, rowid DESC LIMIT ?1")?;
            return Ok(st.query_map([limite], pedido_de)?.collect::<Result<_, _>>()?);
        }
        let marcas = vec!["?"; estados.len()].join(",");
        let sql =
            format!("SELECT * FROM pedidos WHERE estado IN ({marcas}) ORDER BY atualizado DESC, rowid DESC LIMIT ?");
        let mut st = self.conn.prepare(&sql)?;
        let mut valores: Vec<&dyn rusqlite::ToSql> = estados.iter().map(|e| e as &dyn rusqlite::ToSql).collect();
        valores.push(&limite);
        Ok(st.query_map(valores.as_slice(), pedido_de)?.collect::<Result<_, _>>()?)
    }

    /// Pedidos com esta pasta de origem (sem diferenciar maiúsculas), os mais antigos primeiro.
    pub fn pedidos_da_pasta(&self, pasta: &str) -> Res<Vec<PedidoSalvo>> {
        let mut st = self
            .conn
            .prepare_cached("SELECT * FROM pedidos WHERE pasta_fonte = ?1 COLLATE NOCASE ORDER BY criado, rowid")?;
        Ok(st.query_map([pasta], pedido_de)?.collect::<Result<_, _>>()?)
    }

    /// Muda campos que não são o estado.
    pub fn alterar_pedido(&self, id: &str, a: &Alteracao<'_>) -> Res<bool> {
        let mut sets: Vec<&str> = Vec::new();
        let mut vals: Vec<Box<dyn rusqlite::ToSql + '_>> = Vec::new();
        macro_rules! campo {
            ($v:expr, $sql:literal) => {
                if let Some(v) = $v {
                    sets.push($sql);
                    vals.push(Box::new(v));
                }
            };
        }
        campo!(a.titulo, "titulo = ?");
        campo!(a.pasta_fonte, "pasta_fonte = ?");
        campo!(a.pasta_album, "pasta_album = ?");
        campo!(a.destino, "destino = ?");
        campo!(a.arquivos, "arquivos = ?");
        campo!(a.saidas, "saidas = ?");
        campo!(a.laudo, "laudo = ?");
        campo!(a.tentativas, "tentativas = ?");
        campo!(a.consulta, "consulta = ?");
        campo!(a.candidato, "candidato = ?");
        if sets.is_empty() {
            return Ok(self.pedido(id)?.is_some());
        }
        let sql = format!("UPDATE pedidos SET {}, atualizado = ? WHERE id = ?", sets.join(", "));
        vals.push(Box::new(agora_ms()));
        vals.push(Box::new(id));
        let refs: Vec<&dyn rusqlite::ToSql> = vals.iter().map(|b| b.as_ref()).collect();
        Ok(self.conn.execute(&sql, refs.as_slice())? > 0)
    }

    /// Muda o estado se `pode(atual)` deixar, e grava o evento na mesma transação. `erro`: `None` limpa o
    /// erro (ou, indo para `erro_estado`, usa o motivo).
    #[allow(clippy::too_many_arguments, reason = "espelha as colunas do evento")]
    pub fn mover_pedido(
        &mut self,
        id: &str,
        para: &str,
        motivo: &str,
        dados: &str,
        erro: Option<&str>,
        erro_estado: &str,
        pode: impl FnOnce(&str) -> bool,
    ) -> Res<Mudanca> {
        let agora = agora_ms();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let atual: Option<String> = tx
            .query_row("SELECT estado FROM pedidos WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        let Some(atual) = atual else {
            return Ok(Mudanca::NaoExiste);
        };
        if !pode(&atual) {
            return Ok(Mudanca::Recusada(atual));
        }
        let erro = erro.unwrap_or(if para == erro_estado { motivo } else { "" });
        tx.execute(
            "UPDATE pedidos SET estado = ?1, erro = ?2, atualizado = ?3 WHERE id = ?4",
            params![para, erro, agora, id],
        )?;
        tx.execute(
            "INSERT INTO pedido_eventos (pedido_id, quando, de, para, motivo, dados) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                agora,
                atual,
                para,
                motivo,
                if dados.is_empty() { "{}" } else { dados }
            ],
        )?;
        tx.commit()?;
        Ok(Mudanca::Feita(atual))
    }

    /// A linha do tempo do pedido, na ordem em que aconteceu.
    pub fn linha_do_tempo(&self, id: &str) -> Res<Vec<EventoSalvo>> {
        let mut st = self.conn.prepare_cached(
            "SELECT quando, de, para, motivo, dados FROM pedido_eventos WHERE pedido_id = ?1 ORDER BY id",
        )?;
        Ok(st
            .query_map([id], |r| {
                Ok(EventoSalvo {
                    quando: r.get(0)?,
                    de: r.get(1)?,
                    para: r.get(2)?,
                    motivo: r.get(3)?,
                    dados: r.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Apaga pedidos terminados há mais de `antes_de` (milissegundos Unix), com a linha do tempo.
    pub fn podar_pedidos(&self, estados: &[&str], antes_de: i64) -> Res<usize> {
        let mut n = 0;
        for e in estados {
            n += self.conn.execute(
                "DELETE FROM pedidos WHERE estado = ?1 AND atualizado < ?2",
                params![e, antes_de],
            )?;
        }
        Ok(n)
    }

    /// Todas as consultas que a esteira já buscou (sem repetir).
    pub fn esteira_consultas(&self) -> Res<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT DISTINCT consulta FROM pedidos WHERE consulta IS NOT NULL")?;
        let v = st.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    }

    pub fn esteira_meta(&self, chave: &str) -> Res<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT valor FROM esteira_meta WHERE chave = ?1", [chave], |r| r.get(0))
            .optional()?)
    }

    pub fn definir_esteira_meta(&self, chave: &str, valor: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO esteira_meta (chave, valor) VALUES (?1, ?2)
             ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
            params![chave, valor],
        )?;
        Ok(())
    }

    /// Conta uma entrega (ou uma falha) de um par.
    pub fn registrar_par(&self, usuario: &str, entregou: bool) -> Res<()> {
        let (e, f) = if entregou { (1, 0) } else { (0, 1) };
        self.conn.execute(
            "INSERT INTO reputacao_pares (usuario, entregas, falhas, atualizado) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(usuario) DO UPDATE SET entregas = entregas + ?2, falhas = falhas + ?3, atualizado = ?4",
            params![usuario, e, f, agora_ms()],
        )?;
        Ok(())
    }

    pub fn reputacao(&self, usuario: &str) -> Res<Reputacao> {
        Ok(self
            .conn
            .query_row(
                "SELECT entregas, falhas FROM reputacao_pares WHERE usuario = ?1",
                [usuario],
                |r| {
                    Ok(Reputacao {
                        entregas: r.get(0)?,
                        falhas: r.get(1)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    /// As faixas da biblioteca dentro de `pasta` (para o "já tenho"). Comparação sem diferenciar
    /// maiúsculas, como os caminhos do Windows.
    pub fn faixas_sob(&self, pasta: &str) -> Res<Vec<FaixaColecao>> {
        let base = pasta.trim_end_matches(['/', '\\']);
        let mut st = self.conn.prepare(
            r"SELECT caminho, artistas, artistas_album, album, titulo, bits, taxa FROM faixas
             WHERE length(caminho) > ?2
               AND replace(substr(caminho, 1, ?2), '/', '\') = replace(?1, '/', '\') COLLATE NOCASE
               AND substr(caminho, ?2 + 1, 1) IN ('/', '\')",
        )?;
        let v = st
            .query_map(params![base, base.chars().count() as i64], |r| {
                Ok(FaixaColecao {
                    caminho: r.get(0)?,
                    artistas: r.get(1)?,
                    artistas_album: r.get(2)?,
                    album: r.get(3)?,
                    titulo: r.get(4)?,
                    bits: r.get(5)?,
                    taxa: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }
}

/// Uma faixa da biblioteca, só o que o "já tenho" usa.
#[derive(Debug, Clone, PartialEq)]
pub struct FaixaColecao {
    pub caminho: String,
    /// Delimitado (`;A;B;`).
    pub artistas: String,
    pub artistas_album: String,
    pub album: String,
    pub titulo: String,
    pub bits: u32,
    pub taxa: u32,
}

#[cfg(test)]
mod testes {
    use super::*;

    fn novo<'a>(titulo: &'a str, fonte: Option<&'a str>) -> NovoPedido<'a> {
        NovoPedido {
            tipo: "pasta",
            origem: "t",
            estado: "novo",
            titulo,
            pasta_fonte: fonte,
            ..Default::default()
        }
    }

    #[test]
    fn cria_move_e_linha_do_tempo() {
        let mut b = Banco::em_memoria().unwrap();
        let (p, novo_) = b.criar_pedido(&novo("A", Some(r"C:\X\Alb"))).unwrap();
        assert!(novo_);
        assert_eq!(p.arquivos, "[]");
        assert_eq!(
            b.mover_pedido(&p.id, "verificando", "ok", "", None, "erro", |_| true)
                .unwrap(),
            Mudanca::Feita("novo".into())
        );
        b.mover_pedido(&p.id, "erro", "quebrou", "", None, "erro", |_| true)
            .unwrap();
        let p = b.pedido(&p.id).unwrap().unwrap();
        assert_eq!((p.estado.as_str(), p.erro.as_str()), ("erro", "quebrou"));
        let t: Vec<_> = b.linha_do_tempo(&p.id).unwrap().into_iter().map(|e| e.para).collect();
        assert_eq!(t, ["novo", "verificando", "erro"]);
    }

    #[test]
    fn recusada_nao_muda_nada() {
        let mut b = Banco::em_memoria().unwrap();
        let (p, _) = b.criar_pedido(&novo("A", None)).unwrap();
        assert_eq!(
            b.mover_pedido(&p.id, "convertendo", "", "", None, "erro", |_| false)
                .unwrap(),
            Mudanca::Recusada("novo".into())
        );
        assert_eq!(b.pedido(&p.id).unwrap().unwrap().estado, "novo");
        assert_eq!(b.linha_do_tempo(&p.id).unwrap().len(), 1);
        assert_eq!(
            b.mover_pedido("nada", "erro", "", "", None, "erro", |_| true).unwrap(),
            Mudanca::NaoExiste
        );
    }

    #[test]
    fn idempotente_pela_chave() {
        let mut b = Banco::em_memoria().unwrap();
        let n = NovoPedido {
            chave_idem: Some("k1"),
            ..novo("A", None)
        };
        let (a, _) = b.criar_pedido(&n).unwrap();
        let (c, criou) = b.criar_pedido(&n).unwrap();
        assert!(!criou);
        assert_eq!(a.id, c.id);
        assert_eq!(b.pedidos(&[], 10).unwrap().len(), 1);
    }

    #[test]
    fn pasta_sem_diferenciar_maiusculas_e_filtro_por_estado() {
        let mut b = Banco::em_memoria().unwrap();
        let (a, _) = b.criar_pedido(&novo("A", Some(r"D:\M\Alb"))).unwrap();
        assert_eq!(b.pedidos_da_pasta(r"d:\m\ALB").unwrap()[0].id, a.id);
        let (c, _) = b.criar_pedido(&novo("B", None)).unwrap();
        b.mover_pedido(&c.id, "verificando", "", "", None, "erro", |_| true)
            .unwrap();
        let v: Vec<_> = b
            .pedidos(&["verificando"], 10)
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(v, [c.id]);
        assert_eq!(b.pedidos(&["novo", "verificando"], 10).unwrap().len(), 2);
    }

    #[test]
    fn altera_campos_e_persiste() {
        let dir = std::env::temp_dir().join(format!("esteira-{}", novo_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("b.db");
        let id = {
            let mut b = Banco::abrir(&arq).unwrap();
            let (p, _) = b
                .criar_pedido(&NovoPedido {
                    tipo: "faixas",
                    arquivos: r#"["x.flac"]"#,
                    ..novo("A", None)
                })
                .unwrap();
            assert!(
                b.alterar_pedido(
                    &p.id,
                    &Alteracao {
                        saidas: Some(r#"["a/b.opus"]"#),
                        laudo: Some(r#"{"k":1}"#),
                        destino: Some(Some("D:/x")),
                        ..Default::default()
                    }
                )
                .unwrap()
            );
            b.definir_esteira_meta("cursor", "7").unwrap();
            p.id
        };
        let b = Banco::abrir(&arq).unwrap();
        let p = b.pedido(&id).unwrap().unwrap();
        assert_eq!(
            (p.arquivos.as_str(), p.saidas.as_str(), p.laudo.as_str()),
            (r#"["x.flac"]"#, r#"["a/b.opus"]"#, r#"{"k":1}"#)
        );
        assert_eq!(p.destino.as_deref(), Some("D:/x"));
        assert_eq!(b.esteira_meta("cursor").unwrap().as_deref(), Some("7"));
        drop(b);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reputacao_soma() {
        let b = Banco::em_memoria().unwrap();
        b.registrar_par("u", true).unwrap();
        b.registrar_par("u", true).unwrap();
        b.registrar_par("u", false).unwrap();
        assert_eq!(b.reputacao("u").unwrap(), Reputacao { entregas: 2, falhas: 1 });
        assert_eq!(b.reputacao("x").unwrap(), Reputacao::default());
    }

    #[test]
    fn ids_unicos() {
        let ids: std::collections::HashSet<_> = (0..1000).map(|_| novo_id()).collect();
        assert_eq!(ids.len(), 1000);
    }
}
