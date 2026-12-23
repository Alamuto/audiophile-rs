//! R8: o que a migração dos apps antigos precisa do banco: juntar o uso das faixas, trazer pedidos e
//! reputação, marcar o que já foi trazido e tirar uma cópia consistente do banco (o ponto de volta).
//!
//! Regras de junção (as mesmas em toda origem): estrelas ficam com a maior; "amei" com o verdadeiro;
//! tocadas e puladas somam (as origens contam reproduções diferentes); a última vez fica com a mais nova;
//! a data em que entrou fica com a mais antiga.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{OptionalExtension, params};

use crate::esteira::{EventoSalvo, PedidoSalvo};
use crate::{Banco, Res};

/// O uso de uma faixa trazido de outro app.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UsoImportado {
    pub caminho: String,
    /// 0 a 5
    pub nota: u32,
    pub amada: bool,
    pub tocadas: u32,
    pub puladas: u32,
    /// segundos Unix (0: nunca)
    pub tocada_em: i64,
    /// segundos Unix (0: não sabe)
    pub adicionada_em: i64,
}

/// O que aconteceu ao juntar o uso.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResumoUso {
    /// faixas da origem com algum uso
    pub com_uso: usize,
    /// achadas no banco e mudadas
    pub mudaram: usize,
    /// achadas, mas o banco já tinha tudo (nada a mudar)
    pub iguais: usize,
    /// caminhos que o banco não tem (fora da coleção ou apagados)
    pub nao_achadas: Vec<String>,
}

/// Uma linha da tabela `migracao`.
#[derive(Debug, Clone, PartialEq)]
pub struct MigracaoFeita {
    pub origem: String,
    pub area: String,
    pub quando: i64,
    pub resumo: String,
}

fn tem_uso(u: &UsoImportado) -> bool {
    u.nota > 0 || u.amada || u.tocadas > 0 || u.puladas > 0 || u.tocada_em > 0
}

impl Banco {
    /// Copia o banco inteiro, consistente, para `destino` (que não pode existir): `VACUUM INTO`.
    pub fn copiar_para(&self, destino: &Path) -> Res<()> {
        self.conn.execute("VACUUM INTO ?1", [destino.to_string_lossy()])?;
        Ok(())
    }

    /// Caminho como está no banco, achado sem diferença de maiúsculas (o Windows não distingue).
    pub fn mapa_caminhos(&self) -> Res<HashMap<String, String>> {
        let mut st = self.conn.prepare("SELECT caminho FROM faixas")?;
        let v = st
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v.into_iter().map(|c| (chave_caminho(&c), c)).collect())
    }

    /// Junta o uso trazido de outro app (regras no topo do módulo), numa transação.
    pub fn juntar_uso(&mut self, v: &[UsoImportado]) -> Res<ResumoUso> {
        let mapa = self.mapa_caminhos()?;
        let mut r = ResumoUso::default();
        let tx = self.conn.transaction()?;
        {
            let mut ler = tx.prepare_cached("SELECT nota, amada, adicionada_em FROM faixas WHERE caminho = ?1")?;
            let mut gravar = tx.prepare_cached(
                "UPDATE faixas SET
                    nota = MAX(nota, ?2),
                    amada = MAX(amada, ?3),
                    tocada_vezes = tocada_vezes + ?4,
                    pulada_vezes = pulada_vezes + ?5,
                    tocada_em = MAX(tocada_em, ?6),
                    adicionada_em = CASE WHEN ?7 > 0 AND ?7 < adicionada_em THEN ?7 ELSE adicionada_em END
                 WHERE caminho = ?1",
            )?;
            for u in v {
                let entrou_antes = u.adicionada_em > 0;
                if !tem_uso(u) && !entrou_antes {
                    continue;
                }
                let conta = tem_uso(u);
                if conta {
                    r.com_uso += 1;
                }
                let Some(c) = mapa.get(&chave_caminho(&u.caminho)) else {
                    if conta {
                        r.nao_achadas.push(u.caminho.clone());
                    }
                    continue;
                };
                let (nota, amada, adicionada): (u32, i64, i64) =
                    ler.query_row([c], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)))?;
                let muda = u.nota.min(5) > nota
                    || (u.amada && amada == 0)
                    || u.tocadas > 0
                    || u.puladas > 0
                    || u.tocada_em > 0
                    || (entrou_antes && u.adicionada_em < adicionada);
                if !muda {
                    if conta {
                        r.iguais += 1;
                    }
                    continue;
                }
                gravar.execute(params![
                    c,
                    u.nota.min(5),
                    u.amada as i64,
                    u.tocadas,
                    u.puladas,
                    u.tocada_em,
                    u.adicionada_em
                ])?;
                if conta {
                    r.mudaram += 1;
                }
            }
        }
        tx.commit()?;
        Ok(r)
    }

    /// Traz um pedido de outro app com a linha do tempo. Não mexe num pedido que já exista (mesmo id ou
    /// mesma chave de idempotência); devolve se entrou.
    pub fn importar_pedido(&mut self, p: &PedidoSalvo, eventos: &[EventoSalvo]) -> Res<bool> {
        let tx = self.conn.transaction()?;
        let existe: bool = tx
            .query_row(
                "SELECT 1 FROM pedidos WHERE id = ?1 OR (?2 IS NOT NULL AND chave_idem = ?2)",
                params![p.id, p.chave_idem],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        if existe {
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO pedidos (id, tipo, origem, estado, titulo, pasta_fonte, pasta_album, destino,
                arquivos, saidas, laudo, erro, tentativas, consulta, candidato, chave_idem, criado, atualizado)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
            params![
                p.id,
                p.tipo,
                p.origem,
                p.estado,
                p.titulo,
                p.pasta_fonte,
                p.pasta_album,
                p.destino,
                p.arquivos,
                p.saidas,
                p.laudo,
                p.erro,
                p.tentativas,
                p.consulta,
                p.candidato,
                p.chave_idem,
                p.criado,
                p.atualizado
            ],
        )?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO pedido_eventos (pedido_id, quando, de, para, motivo, dados)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for e in eventos {
                st.execute(params![p.id, e.quando, e.de, e.para, e.motivo, e.dados])?;
            }
        }
        tx.commit()?;
        Ok(true)
    }

    /// Soma a reputação de um par trazida de outro app.
    pub fn juntar_reputacao(&self, usuario: &str, entregas: u32, falhas: u32, atualizado: i64) -> Res<()> {
        self.conn.execute(
            "INSERT INTO reputacao_pares (usuario, entregas, falhas, atualizado) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(usuario) DO UPDATE SET entregas = entregas + excluded.entregas,
                falhas = falhas + excluded.falhas, atualizado = MAX(atualizado, excluded.atualizado)",
            params![usuario, entregas, falhas, atualizado],
        )?;
        Ok(())
    }

    /// Se esta parte desta origem já foi trazida (e quando).
    pub fn migracao_feita(&self, origem: &str, area: &str) -> Res<Option<MigracaoFeita>> {
        Ok(self
            .conn
            .query_row(
                "SELECT origem, area, quando, resumo FROM migracao WHERE origem = ?1 AND area = ?2",
                params![origem, area],
                |r| {
                    Ok(MigracaoFeita {
                        origem: r.get(0)?,
                        area: r.get(1)?,
                        quando: r.get(2)?,
                        resumo: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn marcar_migracao(&self, origem: &str, area: &str, quando: i64, resumo: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO migracao (origem, area, quando, resumo) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(origem, area) DO UPDATE SET quando = excluded.quando, resumo = excluded.resumo",
            params![origem, area, quando, resumo],
        )?;
        Ok(())
    }

    pub fn migracoes(&self) -> Res<Vec<MigracaoFeita>> {
        let mut st = self
            .conn
            .prepare("SELECT origem, area, quando, resumo FROM migracao ORDER BY quando, origem, area")?;
        let v = st
            .query_map([], |r| {
                Ok(MigracaoFeita {
                    origem: r.get(0)?,
                    area: r.get(1)?,
                    quando: r.get(2)?,
                    resumo: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }
}

/// Copia o banco que está em `origem` para `destino` abrindo só para leitura: não aplica migração nem
/// grava nada na origem (serve para simular a migração sobre uma cópia, com o app aberto ou não).
pub fn copiar_banco(origem: &Path, destino: &Path) -> Res<()> {
    let c = rusqlite::Connection::open_with_flags(
        origem,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute("VACUUM INTO ?1", [destino.to_string_lossy()])?;
    Ok(())
}

pub use core_model::chaves::caminho as chave_caminho;

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Faixa;

    fn banco_com(caminhos: &[&str]) -> Banco {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        let faixas: Vec<Faixa> = caminhos
            .iter()
            .map(|c| Faixa {
                caminho: (*c).into(),
                nome_arquivo: "x.flac".into(),
                ..Default::default()
            })
            .collect();
        b.gravar_faixas(p, &faixas).unwrap();
        b
    }

    #[test]
    fn juntar_uso_segue_as_regras() {
        let mut b = banco_com(&["D:\\m\\a.flac", "D:\\m\\b.flac"]);
        b.definir_nota(&["D:\\m\\a.flac".into()], 4).unwrap();
        b.contar_reproducao("D:\\m\\a.flac", 500).unwrap();
        let outro_jeito = if core_model::chaves::CAIXA_NAO_CONTA {
            "d:/M/A.flac"
        } else {
            "D:/m/a.flac"
        };
        let r = b
            .juntar_uso(&[
                UsoImportado {
                    caminho: outro_jeito.into(),
                    nota: 3,
                    amada: true,
                    tocadas: 2,
                    puladas: 1,
                    tocada_em: 400,
                    adicionada_em: 1_000,
                },
                UsoImportado {
                    caminho: "D:\\m\\sumiu.flac".into(),
                    tocadas: 1,
                    ..Default::default()
                },
                UsoImportado {
                    caminho: "D:\\m\\b.flac".into(),
                    ..Default::default()
                },
            ])
            .unwrap();
        assert_eq!(r.com_uso, 2);
        assert_eq!(r.mudaram, 1);
        assert_eq!(r.nao_achadas, vec!["D:\\m\\sumiu.flac".to_string()]);
        let (nota, amada, tocadas, puladas, quando, entrou): (u32, i64, u32, u32, i64, i64) = b
            .conn
            .query_row(
                "SELECT nota, amada, tocada_vezes, pulada_vezes, tocada_em, adicionada_em FROM faixas
                 WHERE caminho = 'D:\\m\\a.flac'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(
            (nota, amada, tocadas, puladas, quando, entrou),
            (4, 1, 3, 1, 500, 1_000)
        );
    }

    #[test]
    fn pedido_importado_uma_vez() {
        let mut b = Banco::em_memoria().unwrap();
        let p = PedidoSalvo {
            id: "abc".into(),
            tipo: "pasta".into(),
            origem: "soulseek".into(),
            estado: "Pronto".into(),
            titulo: "Álbum".into(),
            arquivos: "[]".into(),
            saidas: "[]".into(),
            laudo: "{}".into(),
            candidato: "{}".into(),
            criado: 1,
            atualizado: 2,
            ..Default::default()
        };
        let ev = EventoSalvo {
            quando: 1,
            de: None,
            para: "Pedido".into(),
            motivo: String::new(),
            dados: "{}".into(),
        };
        assert!(b.importar_pedido(&p, std::slice::from_ref(&ev)).unwrap());
        assert!(!b.importar_pedido(&p, &[ev]).unwrap());
        assert_eq!(b.linha_do_tempo("abc").unwrap().len(), 1);
        b.juntar_reputacao("fulano", 2, 1, 10).unwrap();
        b.juntar_reputacao("fulano", 1, 0, 5).unwrap();
        let r = b.reputacao("fulano").unwrap();
        assert_eq!((r.entregas, r.falhas), (3, 1));
    }

    #[test]
    fn copia_e_marca() {
        let b = banco_com(&["D:\\m\\a.flac"]);
        assert!(b.migracao_feita("dopamine", "uso").unwrap().is_none());
        b.marcar_migracao("dopamine", "uso", 7, "1 faixa").unwrap();
        assert_eq!(b.migracao_feita("dopamine", "uso").unwrap().unwrap().quando, 7);
        let dir = std::env::temp_dir().join(format!("audiophile-migra-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let destino = dir.join("copia.db");
        b.copiar_para(&destino).unwrap();
        let c = Banco::abrir(&destino).unwrap();
        assert_eq!(c.migracoes().unwrap().len(), 1);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
