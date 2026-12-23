//! O catálogo que o PC mostra ao celular (R11.1): cada faixa da coleção com um ID que não muda, e a versão em que
//! ela mudou pela última vez, para mandar só a diferença. E a tabela `ajustes`, de valores soltos.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, params};

use crate::{Banco, Res, agora_s};

const ERA: &str = "catalogo.era";
const VERSAO: &str = "catalogo.versao";
/// Por quanto tempo o ID de uma faixa que saiu é lembrado (o celular que ficou longe disso recomeça do zero).
const LEMBRAR_S: i64 = 180 * 86_400;

/// O que a montagem do catálogo lê de cada faixa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FaixaDoPc {
    pub caminho: String,
    pub tamanho: u64,
    pub modificado_ns: i64,
    pub titulo: String,
    pub artistas: String,
    pub artistas_album: String,
    pub album: String,
    pub generos: String,
    pub ano: u32,
    pub disco: u32,
    pub faixa: u32,
    pub duracao_ms: u64,
    pub formato: String,
    pub taxa: u32,
    pub bits: u32,
    pub kbps: u32,
    pub capa: Option<String>,
    pub rg_faixa_ganho: Option<f64>,
    pub rg_faixa_pico: Option<f64>,
    pub rg_album_ganho: Option<f64>,
    pub rg_album_pico: Option<f64>,
    pub adicionada_em: i64,
    pub amada: bool,
    pub nota: u32,
}

/// Uma linha para gravar no catálogo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinhaCatalogo {
    pub caminho: String,
    /// Quem é a música: acha a dona do ID quando o arquivo muda de lugar ou de formato.
    pub chave: String,
    /// O JSON que vai para o celular, sem o ID.
    pub dados: String,
}

/// Uma linha lida: o ID, os dados e se saiu da coleção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mudou {
    pub id: String,
    pub dados: String,
    pub sumiu: bool,
}

/// Quanto um arquivo foi ouvido ([`Banco::historico_pesado`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ouvido {
    pub peso: f64,
    pub no_pc: u64,
    pub no_aparelho: u64,
}

impl Banco {
    /// Um valor solto.
    pub fn ajuste(&self, chave: &str) -> Res<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT valor FROM ajustes WHERE chave = ?1", [chave], |r| r.get(0))
            .optional()?)
    }

    pub fn definir_ajuste(&self, chave: &str, valor: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO ajustes (chave, valor) VALUES (?1, ?2)
             ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
            params![chave, valor],
        )?;
        Ok(())
    }

    /// As faixas da coleção com o que o catálogo do celular mostra (as que não deu para ler ficam de fora).
    pub fn faixas_do_pc(&self) -> Res<Vec<FaixaDoPc>> {
        let mut st = self.conn.prepare(
            "SELECT f.caminho, f.tamanho, f.modificado_ns, f.titulo, f.artistas, f.artistas_album, f.album, f.generos,
                    f.ano, f.disco_numero, f.faixa_numero, f.duracao_ms, f.formato, f.taxa, f.bits, f.kbps,
                    COALESCE(f.capa_vista, f.capa),
                    f.rg_faixa_ganho, f.rg_faixa_pico, f.rg_album_ganho, f.rg_album_pico, f.adicionada_em, f.amada,
                    f.nota
               FROM faixas f JOIN pastas p ON p.id = f.pasta_id
              WHERE p.na_colecao = 1 AND f.leitura_ok = 1
              ORDER BY f.caminho",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(FaixaDoPc {
                    caminho: r.get(0)?,
                    tamanho: r.get::<_, i64>(1)? as u64,
                    modificado_ns: r.get(2)?,
                    titulo: r.get(3)?,
                    artistas: r.get(4)?,
                    artistas_album: r.get(5)?,
                    album: r.get(6)?,
                    generos: r.get(7)?,
                    ano: r.get(8)?,
                    disco: r.get(9)?,
                    faixa: r.get(10)?,
                    duracao_ms: r.get::<_, i64>(11)? as u64,
                    formato: r.get(12)?,
                    taxa: r.get(13)?,
                    bits: r.get(14)?,
                    kbps: r.get(15)?,
                    capa: r.get(16)?,
                    rg_faixa_ganho: r.get(17)?,
                    rg_faixa_pico: r.get(18)?,
                    rg_album_ganho: r.get(19)?,
                    rg_album_pico: r.get(20)?,
                    adicionada_em: r.get(21)?,
                    amada: r.get::<_, i64>(22)? != 0,
                    nota: r.get(23)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// De qual banco é a versão: outro valor diz ao celular para recomeçar do zero.
    pub fn catalogo_era(&self) -> Res<String> {
        self.conn.execute(
            "INSERT OR IGNORE INTO ajustes (chave, valor) VALUES (?1, lower(hex(randomblob(8))))",
            [ERA],
        )?;
        Ok(self.ajuste(ERA)?.unwrap_or_default())
    }

    /// Alguma faixa do catálogo tem arquivo pronto (o campo `r` da linha).
    pub fn catalogo_com_prontos(&self) -> Res<bool> {
        Ok(self.conn.query_row(
            r#"SELECT EXISTS(SELECT 1 FROM catalogo WHERE sumiu = 0 AND dados LIKE '%"r":"%')"#,
            [],
            |r| r.get(0),
        )?)
    }

    pub fn catalogo_versao(&self) -> Res<i64> {
        Ok(self.ajuste(VERSAO)?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    /// Acerta o catálogo com a coleção de agora. Só as linhas que mudaram ganham a versão nova; as que saíram ficam
    /// marcadas. Devolve a versão (a mesma de antes, se nada mudou).
    pub fn catalogo_atualizar(&mut self, linhas: &[LinhaCatalogo]) -> Res<i64> {
        struct Antes {
            id: String,
            chave: String,
            dados: String,
            sumiu: i64,
        }
        let agora = agora_s();
        let tx = self.conn.transaction()?;
        // dentro da transação: duas conexões não podem dar o mesmo número a mudanças diferentes
        let versao = tx
            .query_row("SELECT valor FROM ajustes WHERE chave = ?1", [VERSAO], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
            + 1;
        let mut mudou = false;
        {
            let mut por_caminho: HashMap<String, Antes> = HashMap::new();
            // as que saíram, para a música que mudou de lugar achar o ID que tinha
            let mut orfas: HashMap<String, Vec<String>> = HashMap::new();
            let agora_ha: HashSet<&str> = linhas.iter().map(|l| l.caminho.as_str()).collect();
            let mut st = tx.prepare("SELECT id, caminho, chave, dados, sumiu FROM catalogo ORDER BY sumiu DESC, id")?;
            let mut r = st.query([])?;
            while let Some(r) = r.next()? {
                let caminho: String = r.get(1)?;
                let a = Antes {
                    id: r.get(0)?,
                    chave: r.get(2)?,
                    dados: r.get(3)?,
                    sumiu: r.get(4)?,
                };
                if a.sumiu != 0 || !agora_ha.contains(caminho.as_str()) {
                    if !a.chave.is_empty() {
                        orfas.entry(a.chave.clone()).or_default().push(a.id.clone());
                    }
                    if a.sumiu != 0 {
                        continue;
                    }
                }
                por_caminho.insert(caminho, a);
            }
            let mut novo = tx.prepare(
                "INSERT INTO catalogo (id, caminho, chave, dados, versao) VALUES (lower(hex(randomblob(8))), ?1, ?2, ?3, ?4)",
            )?;
            let mut troca = tx.prepare(
                "UPDATE catalogo SET caminho = ?2, chave = ?3, dados = ?4, versao = ?5, sumiu = 0 WHERE id = ?1",
            )?;
            let mut usados: HashSet<String> = HashSet::new();
            for l in linhas {
                if let Some(a) = por_caminho.get(&l.caminho) {
                    usados.insert(a.id.clone());
                    if a.dados != l.dados || a.chave != l.chave {
                        troca.execute(params![a.id, l.caminho, l.chave, l.dados, versao])?;
                        mudou = true;
                    }
                    continue;
                }
                mudou = true;
                let dona = orfas
                    .get_mut(&l.chave)
                    .filter(|_| !l.chave.is_empty())
                    .and_then(Vec::pop);
                match dona {
                    Some(id) => {
                        troca.execute(params![id, l.caminho, l.chave, l.dados, versao])?;
                        usados.insert(id);
                    }
                    None => {
                        novo.execute(params![l.caminho, l.chave, l.dados, versao])?;
                    }
                }
            }
            let mut sai = tx.prepare("UPDATE catalogo SET sumiu = ?2, versao = ?3 WHERE id = ?1")?;
            for a in por_caminho.values().filter(|a| !usados.contains(&a.id)) {
                sai.execute(params![a.id, agora, versao])?;
                mudou = true;
            }
        }
        if !mudou {
            return Ok(versao - 1);
        }
        tx.execute(
            "DELETE FROM catalogo WHERE sumiu > 0 AND sumiu < ?1",
            [agora - LEMBRAR_S],
        )?;
        tx.execute(
            "INSERT INTO ajustes (chave, valor) VALUES (?1, ?2) ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
            params![VERSAO, versao.to_string()],
        )?;
        tx.commit()?;
        Ok(versao)
    }

    /// O que mudou depois de `versao`, em ordem de ID, a partir de `depois`. Com `versao` 0, só o que está na
    /// coleção (não há o que tirar de um celular vazio).
    pub fn catalogo_desde(&self, versao: i64, depois: &str, limite: usize) -> Res<Vec<Mudou>> {
        let mut st = self.conn.prepare(
            "SELECT id, dados, sumiu FROM catalogo
              WHERE id > ?2 AND versao > ?1 AND (?1 > 0 OR sumiu = 0) ORDER BY id LIMIT ?3",
        )?;
        let v = st
            .query_map(params![versao, depois, limite as i64], |r| {
                Ok(Mudou {
                    id: r.get(0)?,
                    dados: r.get(1)?,
                    sumiu: r.get::<_, i64>(2)? != 0,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn catalogo_total(&self) -> Res<u64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM catalogo WHERE sumiu = 0", [], |r| {
                r.get::<_, i64>(0)
            })? as u64)
    }

    /// O arquivo e os dados de um ID, se ele está na coleção.
    pub fn catalogo_faixa(&self, id: &str) -> Res<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT caminho, dados FROM catalogo WHERE id = ?1 AND sumiu = 0",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Esta reprodução do aparelho já está no histórico?
    pub fn historico_tem(&self, aparelho: &str, quando: i64, caminho: &str) -> Res<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM historico WHERE quando = ?2 AND aparelho = ?1 AND caminho = ?3)",
            params![aparelho, quando, caminho],
            |r| r.get(0),
        )?)
    }

    /// O histórico de todos os aparelhos somado por arquivo, cada vez valendo metade a cada `meia_vida` segundos; e
    /// quantas foram neste PC e no aparelho `nome`.
    pub fn historico_pesado(&self, nome: &str, agora: i64, meia_vida: f64) -> Res<HashMap<String, Ouvido>> {
        let mut st = self.conn.prepare("SELECT caminho, quando, aparelho FROM historico")?;
        let mut r: HashMap<String, Ouvido> = HashMap::new();
        let mut linhas = st.query([])?;
        while let Some(l) = linhas.next()? {
            let caminho: String = l.get(0)?;
            let quando: i64 = l.get(1)?;
            let aparelho: String = l.get(2)?;
            let o = r.entry(caminho).or_default();
            o.peso += 0.5f64.powf((agora - quando).max(0) as f64 / meia_vida);
            o.no_pc += u64::from(aparelho == "pc");
            o.no_aparelho += u64::from(aparelho == nome);
        }
        Ok(r)
    }

    /// Caminho → ID, de tudo o que está na coleção.
    pub fn catalogo_ids(&self) -> Res<HashMap<String, String>> {
        let mut st = self.conn.prepare("SELECT caminho, id FROM catalogo WHERE sumiu = 0")?;
        let v = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn l(caminho: &str, chave: &str, dados: &str) -> LinhaCatalogo {
        LinhaCatalogo {
            caminho: caminho.into(),
            chave: chave.into(),
            dados: dados.into(),
        }
    }

    #[test]
    fn historico_perde_metade_a_cada_meia_vida() {
        let b = Banco::em_memoria().unwrap();
        for (c, q, ap) in [
            ("a", 1000, "pc"),
            ("a", 900, "Celular"),
            ("b", 800, "Outro"),
            ("c", 2000, "pc"),
        ] {
            b.conn
                .execute(
                    "INSERT INTO historico (caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho)
                     VALUES (?1, '', '', '', 1, ?2, 1, ?3)",
                    params![c, q, ap],
                )
                .unwrap();
        }
        let h = b.historico_pesado("Celular", 1000, 100.0).unwrap();
        assert!((h["a"].peso - 1.5).abs() < 1e-9 && (h["b"].peso - 0.25).abs() < 1e-9);
        assert_eq!((h["a"].no_pc, h["a"].no_aparelho), (1, 1));
        assert_eq!((h["b"].no_pc, h["b"].no_aparelho), (0, 0));
        // uma data no futuro (relógio torto) vale como agora, não mais
        assert!((h["c"].peso - 1.0).abs() < 1e-9);
    }

    #[test]
    fn so_a_diferenca_e_o_id_sobrevive_a_mudanca_de_lugar() {
        let mut b = Banco::em_memoria().unwrap();
        let era = b.catalogo_era().unwrap();
        assert_eq!((era.len(), b.catalogo_era().unwrap()), (16, era));
        let v1 = b
            .catalogo_atualizar(&[l("a.flac", "a", "1"), l("b.flac", "b", "1"), l("c.flac", "c", "1")])
            .unwrap();
        assert_eq!(b.catalogo_desde(0, "", 10).unwrap().len(), 3);
        let ids = b.catalogo_ids().unwrap();
        // nada mudou: a mesma versão, nada para mandar
        let iguais = [l("a.flac", "a", "1"), l("b.flac", "b", "1"), l("c.flac", "c", "1")];
        assert_eq!(b.catalogo_atualizar(&iguais).unwrap(), v1);
        assert!(b.catalogo_desde(v1, "", 10).unwrap().is_empty());
        // a mudou os dados; b mudou de pasta e de formato; c saiu; d é nova
        let v2 = b
            .catalogo_atualizar(&[l("a.flac", "a", "2"), l("x/b.mp3", "b", "1"), l("d.flac", "d", "1")])
            .unwrap();
        let m = b.catalogo_desde(v1, "", 10).unwrap();
        assert_eq!(m.len(), 4);
        assert_eq!(b.catalogo_ids().unwrap()["x/b.mp3"], ids["b.flac"]);
        assert!(m.iter().any(|x| x.id == ids["c.flac"] && x.sumiu));
        assert_eq!(b.catalogo_faixa(&ids["c.flac"]).unwrap(), None);
        assert_eq!(b.catalogo_total().unwrap(), 3);
        // c volta com o ID que tinha
        let v3 = b
            .catalogo_atualizar(&[
                l("a.flac", "a", "2"),
                l("x/b.mp3", "b", "1"),
                l("d.flac", "d", "1"),
                l("c.flac", "c", "1"),
            ])
            .unwrap();
        assert_eq!(b.catalogo_ids().unwrap()["c.flac"], ids["c.flac"]);
        assert!(v3 > v2 && v2 > v1);
        // páginas
        let p1 = b.catalogo_desde(0, "", 3).unwrap();
        let p2 = b.catalogo_desde(0, &p1[2].id, 3).unwrap();
        assert_eq!((p1.len(), p2.len()), (3, 1));
    }

    /// Duas faixas iguais (edições diferentes com as mesmas tags): dois IDs, e um sai sem levar o outro.
    #[test]
    fn repetidas_tem_ids_proprios() {
        let mut b = Banco::em_memoria().unwrap();
        b.catalogo_atualizar(&[l("1.flac", "k", "x"), l("2.flac", "k", "x")])
            .unwrap();
        let ids = b.catalogo_ids().unwrap();
        assert_ne!(ids["1.flac"], ids["2.flac"]);
        b.catalogo_atualizar(&[l("2.flac", "k", "x")]).unwrap();
        assert_eq!(b.catalogo_ids().unwrap()["2.flac"], ids["2.flac"]);
        // as duas mudam de lugar juntas: dois IDs, nenhum repetido
        b.catalogo_atualizar(&[l("n/1.flac", "k", "x"), l("n/2.flac", "k", "x")])
            .unwrap();
        assert_eq!(b.catalogo_ids().unwrap().values().collect::<HashSet<_>>().len(), 2);
    }
}
