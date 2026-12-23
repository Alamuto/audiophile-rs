//! O que veio do Spotify (tabelas `spotify_*`): guardar sem duplicar, completar as playlists e as curtidas
//! conforme as faixas chegam, e a fila do que falta pedir.
//!
//! Duas marcas respeitam o que a pessoa fez depois: `aplicado` (a faixa já entrou na lista uma vez; tirada,
//! não volta) e a playlist vazia na lista (apagada, só volta se a pessoa marcar de novo).

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{OptionalExtension, Row, Transaction, params};

use crate::{Banco, Reproducao, Res, agora_s};

/// O nome de aparelho das reproduções trazidas do Spotify.
pub const APARELHO: &str = "spotify";

/// Um item como era antes da resposta.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ItemAntes {
    id: i64,
    situacao: String,
    caminho: String,
    decidido: bool,
    baixar: bool,
}

/// O que as respostas da conferência mudaram, para o "Desfazer" ([`Banco::spotify_desdecidir`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decidido {
    itens: Vec<ItemAntes>,
    /// (lista, item) que passaram a valer.
    aplicados: Vec<(i64, i64)>,
    /// (playlist, caminho) que entraram.
    entraram: Vec<(i64, String)>,
    /// Caminhos que viraram "Amei".
    amadas: Vec<String>,
}

impl Decidido {
    pub fn quantas(&self) -> usize {
        self.itens.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Situacao {
    #[default]
    Falta,
    Tem,
    Conferir,
    /// A pessoa não quer.
    Fora,
}

impl Situacao {
    pub fn chave(self) -> &'static str {
        match self {
            Situacao::Falta => "falta",
            Situacao::Tem => "tem",
            Situacao::Conferir => "conferir",
            Situacao::Fora => "fora",
        }
    }

    fn de(s: &str) -> Self {
        match s {
            "tem" => Situacao::Tem,
            "conferir" => Situacao::Conferir,
            "fora" => Situacao::Fora,
            _ => Situacao::Falta,
        }
    }
}

/// Uma faixa (ou um álbum salvo inteiro) do Spotify.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub id: i64,
    pub chave: String,
    pub album_todo: bool,
    pub isrc: String,
    pub titulo: String,
    pub artistas: Vec<String>,
    pub album: String,
    pub duracao_ms: u64,
    /// faixas do álbum (0: não sabe)
    pub faixas: u32,
    pub situacao: Situacao,
    pub caminho: String,
    pub candidatos: Vec<String>,
    pub decidido: bool,
    /// 0 curtidas, 1 playlists, 2 álbuns: a vez na fila
    pub ordem: u32,
    pub baixar: bool,
    pub pedido: String,
    pub tentativas: u32,
}

/// Uma lista para aplicar; os itens são índices do vetor passado junto.
#[derive(Debug, Clone, Default)]
pub struct ListaNova {
    pub chave: String,
    pub nome: String,
    pub curtidas: bool,
    pub itens: Vec<usize>,
    /// Cria de novo a playlist que a pessoa apagou no app.
    pub recriar: bool,
}

/// Uma lista já trazida.
#[derive(Debug, Clone, PartialEq)]
pub struct Lista {
    pub chave: String,
    pub nome: String,
    pub curtidas: bool,
    pub playlist: Option<i64>,
}

/// O andamento, para a tela.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Andamento {
    /// itens trazidos (faixas e álbuns)
    pub total: usize,
    pub tem: usize,
    pub conferir: usize,
    /// escolhidos para baixar que ainda não foram pedidos
    pub na_fila: usize,
    /// pedidos andando na esteira (buscando, baixando, conferindo)
    pub andando: usize,
    /// desses, os que ainda vão buscar ou estão buscando
    pub buscando: usize,
    /// a esteira achou mais de um resultado e espera a pessoa
    pub escolher: usize,
    /// álbuns na lista de desejos
    pub desejos: usize,
    /// pedidos sem resultado, com erro ou cancelados
    pub nao_achados: usize,
    /// faixas pedidas hoje
    pub hoje: usize,
    /// buscas que a fila ainda vai fazer (um álbum é uma busca só; faixa sem álbum, uma cada)
    pub buscas_na_fila: usize,
}

const COLUNAS: &str = "i.id, i.chave, i.album_todo, i.isrc, i.titulo, i.artistas, i.album, i.duracao_ms, i.faixas, \
                       i.situacao, i.caminho, i.candidatos, i.decidido, i.ordem, i.baixar, i.pedido, i.tentativas";

fn item(r: &Row) -> rusqlite::Result<Item> {
    let json = |s: String| serde_json::from_str(&s).unwrap_or_default();
    Ok(Item {
        id: r.get(0)?,
        chave: r.get(1)?,
        album_todo: r.get(2)?,
        isrc: r.get(3)?,
        titulo: r.get(4)?,
        artistas: json(r.get(5)?),
        album: r.get(6)?,
        duracao_ms: r.get::<_, i64>(7)? as u64,
        faixas: r.get(8)?,
        situacao: Situacao::de(&r.get::<_, String>(9)?),
        caminho: r.get(10)?,
        candidatos: json(r.get(11)?),
        decidido: r.get(12)?,
        ordem: r.get(13)?,
        baixar: r.get(14)?,
        pedido: r.get(15)?,
        tentativas: r.get(16)?,
    })
}

fn em_json(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

/// Quanto o item pesa no limite do dia: um álbum conta pelas faixas dele.
const PESO: &str = "CASE WHEN album_todo = 0 THEN 1 WHEN faixas > 0 THEN faixas ELSE 10 END";

impl Banco {
    fn spotify_consulta(&self, resto: &str, p: impl rusqlite::Params) -> Res<Vec<Item>> {
        let mut st = self
            .conn
            .prepare(&format!("SELECT {COLUNAS} FROM spotify_itens i {resto}"))?;
        Ok(st.query_map(p, item)?.collect::<Result<_, _>>()?)
    }

    pub fn spotify_itens(&self) -> Res<Vec<Item>> {
        self.spotify_consulta("ORDER BY i.id", [])
    }

    pub fn spotify_listas(&self) -> Res<Vec<Lista>> {
        let mut st = self
            .conn
            .prepare("SELECT chave, nome, curtidas, playlist FROM spotify_listas ORDER BY id")?;
        Ok(st
            .query_map([], |r| {
                Ok(Lista {
                    chave: r.get(0)?,
                    nome: r.get(1)?,
                    curtidas: r.get(2)?,
                    playlist: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Grava tudo numa transação: itens novos entram, os conhecidos só melhoram (uma resposta da pessoa
    /// nunca é desfeita), as playlists nascem na pasta `pasta` e recebem o que a coleção já tem. Devolve
    /// quantas faixas entraram em listas.
    pub fn spotify_aplicar(&mut self, itens: &[Item], listas: &[ListaNova], pasta: &str) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut ids = Vec::with_capacity(itens.len());
        {
            let mut por = tx.prepare(
                "INSERT INTO spotify_itens (chave, album_todo, isrc, titulo, artistas, album, duracao_ms, faixas,
                                            situacao, caminho, candidatos, ordem, baixar)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(chave) DO UPDATE SET
                    isrc = CASE WHEN excluded.isrc <> '' THEN excluded.isrc ELSE isrc END,
                    duracao_ms = MAX(duracao_ms, excluded.duracao_ms),
                    faixas = MAX(faixas, excluded.faixas),
                    ordem = excluded.ordem,
                    baixar = CASE WHEN pedido = '' THEN excluded.baixar ELSE baixar END,
                    caminho = CASE WHEN situacao IN ('falta', 'conferir') AND excluded.situacao = 'tem'
                                   THEN excluded.caminho ELSE caminho END,
                    candidatos = CASE WHEN decidido = 0 THEN excluded.candidatos ELSE candidatos END,
                    situacao = CASE
                        WHEN situacao IN ('tem', 'fora') THEN situacao
                        WHEN excluded.situacao = 'tem' THEN 'tem'
                        WHEN decidido = 1 THEN situacao
                        ELSE excluded.situacao END
                 RETURNING id",
            )?;
            for i in itens {
                ids.push(por.query_row(
                    params![
                        i.chave,
                        i.album_todo,
                        i.isrc,
                        i.titulo,
                        em_json(&i.artistas),
                        i.album,
                        i.duracao_ms as i64,
                        i.faixas,
                        i.situacao.chave(),
                        i.caminho,
                        em_json(&i.candidatos),
                        i.ordem,
                        i.baixar
                    ],
                    |r| r.get::<_, i64>(0),
                )?);
            }
        }
        let agora = agora_s();
        let mut na_pasta: Option<i64> = None;
        for l in listas {
            let antes: Option<(i64, Option<i64>)> = tx
                .query_row(
                    "SELECT id, playlist FROM spotify_listas WHERE chave = ?1",
                    [&l.chave],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let criar = !l.curtidas
                && match antes {
                    None => true,
                    Some((_, p)) => p.is_none() && l.recriar,
                };
            let playlist = if criar {
                let dir = match na_pasta {
                    Some(d) => d,
                    None => {
                        let achada: Option<i64> = tx
                            .query_row(
                                "SELECT id FROM pastas_playlist WHERE nome = ?1 ORDER BY id LIMIT 1",
                                [pasta],
                                |r| r.get(0),
                            )
                            .optional()?;
                        match achada {
                            Some(d) => d,
                            None => {
                                tx.execute(
                                    "INSERT INTO pastas_playlist (nome, pai, criada) VALUES (?1, NULL, ?2)",
                                    params![pasta, agora],
                                )?;
                                tx.last_insert_rowid()
                            }
                        }
                    }
                };
                na_pasta = Some(dir);
                tx.execute(
                    "INSERT INTO playlists (nome, pasta, regras, criada, modificada) VALUES (?1, ?2, '', ?3, ?3)",
                    params![l.nome, dir, agora],
                )?;
                Some(tx.last_insert_rowid())
            } else {
                antes.and_then(|(_, p)| p)
            };
            let id = match antes {
                Some((id, _)) => {
                    tx.execute(
                        "UPDATE spotify_listas SET playlist = ?2 WHERE id = ?1",
                        params![id, playlist],
                    )?;
                    if criar {
                        tx.execute("UPDATE spotify_lista_itens SET aplicado = 0 WHERE lista = ?1", [id])?;
                    }
                    id
                }
                None => {
                    tx.execute(
                        "INSERT INTO spotify_listas (chave, nome, curtidas, playlist) VALUES (?1, ?2, ?3, ?4)",
                        params![l.chave, l.nome, l.curtidas, playlist],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            // o que saiu da lista lá e ainda não tinha entrado aqui deixa de ser esperado
            let novos: HashSet<i64> = l.itens.iter().map(|&i| ids[i]).collect();
            let velhos: Vec<i64> = tx
                .prepare_cached("SELECT item FROM spotify_lista_itens WHERE lista = ?1 AND aplicado = 0")?
                .query_map([id], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            for v in velhos.iter().filter(|v| !novos.contains(v)) {
                tx.execute(
                    "DELETE FROM spotify_lista_itens WHERE lista = ?1 AND item = ?2",
                    params![id, v],
                )?;
            }
            let mut por = tx.prepare_cached(
                "INSERT INTO spotify_lista_itens (lista, item, posicao) VALUES (?1, ?2, ?3)
                 ON CONFLICT(lista, item) DO UPDATE SET posicao = excluded.posicao",
            )?;
            let mut vistos = HashSet::new();
            for (pos, &i) in l.itens.iter().enumerate() {
                if vistos.insert(ids[i]) {
                    por.execute(params![id, ids[i], pos as i64])?;
                }
            }
        }
        let n = completar(&tx)?;
        tx.commit()?;
        Ok(n)
    }

    /// Há o que associar (faltando ou por conferir)?
    pub fn spotify_tem_abertos(&self) -> Res<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM spotify_itens WHERE situacao IN ('falta', 'conferir'))",
            [],
            |r| r.get(0),
        )?)
    }

    /// Os que ainda não têm arquivo na coleção.
    pub fn spotify_abertos(&self) -> Res<Vec<Item>> {
        self.spotify_consulta("WHERE i.situacao IN ('falta', 'conferir') ORDER BY i.id", [])
    }

    /// Grava o que a associação achou para itens abertos (situação, caminho e candidatos) e completa as
    /// listas. Devolve quantas faixas entraram.
    pub fn spotify_resolver(&mut self, v: &[Item]) -> Res<usize> {
        let tx = self.conn.transaction()?;
        for i in v {
            tx.prepare_cached(
                "UPDATE spotify_itens SET situacao = ?2, caminho = ?3, candidatos = ?4
                  WHERE id = ?1 AND situacao IN ('falta', 'conferir') AND (decidido = 0 OR ?2 = 'tem')",
            )?
            .execute(params![i.id, i.situacao.chave(), i.caminho, em_json(&i.candidatos)])?;
            if i.situacao == Situacao::Tem && !i.album_todo {
                religar_historico(&tx, &i.titulo, &i.artistas, &i.caminho)?;
            }
        }
        let n = completar(&tx)?;
        tx.commit()?;
        Ok(n)
    }

    /// A resposta da conferência: é esta faixa da coleção (`Some`), ou não é nenhuma e então `baixar`
    /// diz se entra na fila ou fica de fora.
    pub fn spotify_decidir(&mut self, id: i64, caminho: Option<&str>, baixar: bool) -> Res<Decidido> {
        self.spotify_decidir_varias(&[(id, caminho.map(str::to_owned), baixar)])
    }

    /// Várias respostas de uma vez. O que volta serve a [`Self::spotify_desdecidir`].
    pub fn spotify_decidir_varias(&mut self, v: &[(i64, Option<String>, bool)]) -> Res<Decidido> {
        let tx = self.conn.transaction()?;
        let mut d = Decidido::default();
        // o que as listas ainda não tinham, para saber depois o que entrou por causa destas respostas
        let mut esperando = Vec::new();
        for (id, caminho, baixar) in v {
            let s = match (caminho, baixar) {
                (Some(_), _) => Situacao::Tem,
                (None, true) => Situacao::Falta,
                (None, false) => Situacao::Fora,
            };
            let antes = tx
                .prepare_cached("SELECT situacao, caminho, decidido, baixar FROM spotify_itens WHERE id = ?1")?
                .query_row([id], |r| {
                    Ok(ItemAntes {
                        id: *id,
                        situacao: r.get(0)?,
                        caminho: r.get(1)?,
                        decidido: r.get(2)?,
                        baixar: r.get(3)?,
                    })
                })
                .optional()?;
            let Some(antes) = antes else { continue };
            d.itens.push(antes);
            tx.prepare_cached(
                "UPDATE spotify_itens SET situacao = ?2, caminho = ?3, decidido = 1, baixar = MAX(baixar, ?4)
                  WHERE id = ?1",
            )?
            .execute(params![id, s.chave(), caminho.as_deref().unwrap_or(""), baixar])?;
            let Some(c) = caminho else { continue };
            let listas: Vec<(i64, bool, Option<i64>, bool)> = tx
                .prepare_cached(
                    "SELECT l.id, l.curtidas, l.playlist,
                            CASE WHEN l.curtidas = 1 THEN EXISTS (SELECT 1 FROM faixas WHERE caminho = ?2 AND amada = 1)
                                 ELSE EXISTS (SELECT 1 FROM playlist_faixas WHERE playlist = l.playlist AND caminho = ?2) END
                       FROM spotify_lista_itens li JOIN spotify_listas l ON l.id = li.lista
                      WHERE li.item = ?1 AND li.aplicado = 0",
                )?
                .query_map(params![id, c], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<Result<_, _>>()?;
            esperando.extend(listas.into_iter().map(|l| (*id, c.clone(), l)));
        }
        completar(&tx)?;
        for (item, caminho, (lista, curtidas, playlist, ja)) in esperando {
            let aplicou: bool = tx
                .prepare_cached("SELECT aplicado FROM spotify_lista_itens WHERE lista = ?1 AND item = ?2")?
                .query_row([lista, item], |r| r.get(0))?;
            if !aplicou {
                continue;
            }
            d.aplicados.push((lista, item));
            if ja {
                continue;
            }
            if curtidas {
                d.amadas.push(caminho);
            } else if let Some(p) = playlist {
                d.entraram.push((p, caminho));
            }
        }
        tx.commit()?;
        Ok(d)
    }

    /// Desfaz as respostas: as dúvidas voltam a ser perguntadas, e o que entrou nas playlists e nas "Amei"
    /// por causa delas sai. O que a pessoa mudou depois fica.
    pub fn spotify_desdecidir(&mut self, d: &Decidido) -> Res<()> {
        let tx = self.conn.transaction()?;
        for i in &d.itens {
            tx.prepare_cached(
                "UPDATE spotify_itens SET situacao = ?2, caminho = ?3, decidido = ?4, baixar = ?5 WHERE id = ?1",
            )?
            .execute(params![i.id, i.situacao, i.caminho, i.decidido, i.baixar])?;
        }
        for (lista, item) in &d.aplicados {
            tx.prepare_cached("UPDATE spotify_lista_itens SET aplicado = 0 WHERE lista = ?1 AND item = ?2")?
                .execute([lista, item])?;
        }
        for (p, c) in &d.entraram {
            tx.prepare_cached("DELETE FROM playlist_faixas WHERE playlist = ?1 AND caminho = ?2")?
                .execute(params![p, c])?;
        }
        for c in &d.amadas {
            tx.prepare_cached("UPDATE faixas SET amada = 0 WHERE caminho = ?1")?
                .execute([c])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn spotify_a_conferir(&self, limite: usize) -> Res<Vec<Item>> {
        self.spotify_consulta(
            "WHERE i.situacao = 'conferir' AND i.decidido = 0 ORDER BY i.ordem, i.id LIMIT ?1",
            [limite as i64],
        )
    }

    /// O que falta numa playlist trazida do Spotify, na ordem de lá.
    pub fn spotify_faltam(&self, playlist: i64) -> Res<Vec<Item>> {
        self.spotify_consulta(
            "JOIN spotify_lista_itens li ON li.item = i.id JOIN spotify_listas l ON l.id = li.lista
              WHERE l.playlist = ?1 AND li.aplicado = 0 AND i.situacao IN ('falta', 'conferir')
              ORDER BY li.posicao",
            [playlist],
        )
    }

    // ------------------------------------------------------------------ a fila

    /// O que não foi achado há mais de `antes` (segundos Unix) volta para a fila, se foi pedido menos de
    /// `max_tentativas` vezes. Devolve quantos.
    pub fn spotify_devolver_vencidos(&self, antes: i64, max_tentativas: u32) -> Res<usize> {
        Ok(self.conn.execute(
            "UPDATE spotify_itens SET pedido = '' WHERE situacao = 'falta' AND baixar = 1 AND pedido <> ''
                AND pedido_em < ?1 AND tentativas < ?2
                AND pedido IN (SELECT id FROM pedidos WHERE estado IN ('sem_resultado', 'erro'))",
            params![antes, max_tentativas],
        )?)
    }

    /// Os próximos a pedir: curtidas, depois playlists, depois álbuns.
    pub fn spotify_proximos(&self, limite: usize) -> Res<Vec<Item>> {
        self.spotify_consulta(
            "WHERE i.situacao = 'falta' AND i.baixar = 1 AND i.pedido = '' ORDER BY i.ordem, i.id LIMIT ?1",
            [limite as i64],
        )
    }

    pub fn spotify_pedido(&self, id: i64, pedido: &str, quando: i64) -> Res<()> {
        self.conn.execute(
            "UPDATE spotify_itens SET pedido = ?2, pedido_em = ?3, tentativas = tentativas + 1 WHERE id = ?1",
            params![id, pedido, quando],
        )?;
        Ok(())
    }

    /// Devolve à fila o que a esteira não achou. Devolve quantos.
    pub fn spotify_tentar_de_novo(&self) -> Res<usize> {
        Ok(self.conn.execute(
            "UPDATE spotify_itens SET pedido = '' WHERE situacao = 'falta' AND pedido <> ''
                AND pedido NOT IN (SELECT id FROM pedidos WHERE estado NOT IN ('sem_resultado', 'erro', 'cancelado'))",
            [],
        )?)
    }

    /// `hoje_desde`: o começo do dia local, em segundos Unix.
    pub fn spotify_andamento(&self, hoje_desde: i64) -> Res<Andamento> {
        let um = |sql: &str| -> Res<usize> { Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as usize) };
        let no_estado = |lista: &str| {
            um(&format!(
                "SELECT COUNT(*) FROM spotify_itens i JOIN pedidos p ON p.id = i.pedido
                  WHERE i.situacao = 'falta' AND p.estado IN ({lista})"
            ))
        };
        Ok(Andamento {
            total: um("SELECT COUNT(*) FROM spotify_itens")?,
            tem: um("SELECT COUNT(*) FROM spotify_itens WHERE situacao = 'tem'")?,
            conferir: um("SELECT COUNT(*) FROM spotify_itens WHERE situacao = 'conferir' AND decidido = 0")?,
            na_fila: um("SELECT COUNT(*) FROM spotify_itens WHERE situacao = 'falta' AND baixar = 1 AND pedido = ''")?,
            andando: no_estado(
                "'novo', 'buscando', 'na_fila', 'baixando', 'verificando', 'importando', 'convertendo'",
            )?,
            buscando: um(
                "SELECT COUNT(DISTINCT p.id) FROM spotify_itens i JOIN pedidos p ON p.id = i.pedido
                  WHERE i.situacao = 'falta' AND p.estado IN ('novo', 'buscando')",
            )?,
            escolher: no_estado("'escolhendo', 'quarentena'")?,
            desejos: no_estado("'na_wishlist'")?,
            nao_achados: no_estado("'sem_resultado', 'erro', 'cancelado'")?,
            buscas_na_fila: um(
                "SELECT COUNT(DISTINCT CASE WHEN album_todo = 1 OR TRIM(album) = '' THEN 'i' || id
                        ELSE LOWER(COALESCE(json_extract(artistas, '$[0]'), '')) || char(0) || LOWER(album) END)
                   FROM spotify_itens WHERE situacao = 'falta' AND baixar = 1 AND pedido = ''",
            )?,
            hoje: self.conn.query_row(
                &format!("SELECT COALESCE(SUM({PESO}), 0) FROM spotify_itens WHERE pedido_em >= ?1"),
                [hoje_desde],
                |r| r.get::<_, i64>(0),
            )? as usize,
        })
    }

    // ------------------------------------------------------------------ ISRC das etiquetas

    /// caminho → (modificado, ISRC); vazio quando o arquivo não traz.
    pub fn isrcs(&self) -> Res<HashMap<String, (i64, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, modificado_ns, isrc FROM faixa_isrc")?;
        Ok(st
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<Result<_, _>>()?)
    }

    pub fn gravar_isrcs(&mut self, v: &[(String, i64, String)]) -> Res<()> {
        let tx = self.conn.transaction()?;
        for (c, m, i) in v {
            tx.prepare_cached("INSERT OR REPLACE INTO faixa_isrc (caminho, modificado_ns, isrc) VALUES (?1, ?2, ?3)")?
                .execute(params![c, m, i])?;
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------------ histórico

    /// Põe reproduções do Spotify no histórico, sem repetir as que já vieram (o arquivo comum e o estendido
    /// trazem as mesmas, um com minutos e o outro com segundos). Nunca vão para o Last.fm nem para o
    /// ListenBrainz. As de faixas da coleção contam nas tocadas. Devolve quantas entraram.
    pub fn spotify_historico(&mut self, v: &[Reproducao]) -> Res<usize> {
        let chave = |t: &str, a: &str| crate::dobrar(&format!("{t}\n{a}"));
        let fim = |quando: i64, ms: u64| quando + (ms / 1000) as i64;
        let mut vistas: HashMap<String, BTreeMap<i64, u64>> = HashMap::new();
        {
            let mut st = self
                .conn
                .prepare("SELECT titulo, artistas, quando, tocado_ms FROM historico WHERE aparelho = ?1")?;
            let mut linhas = st.query([APARELHO])?;
            while let Some(r) = linhas.next()? {
                let ms = r.get::<_, i64>(3)? as u64;
                vistas
                    .entry(chave(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?))
                    .or_default()
                    .insert(fim(r.get(2)?, ms), ms);
            }
        }
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut por = tx.prepare(
                "INSERT INTO historico (faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms,
                                        aparelho, lastfm, listenbrainz)
                 VALUES ((SELECT id FROM faixas WHERE caminho = ?1), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 2, 2)",
            )?;
            let mut contar = tx.prepare(
                "UPDATE faixas SET tocada_vezes = tocada_vezes + 1, tocada_em = MAX(tocada_em, ?2) WHERE caminho = ?1",
            )?;
            for r in v {
                let f = fim(r.quando, r.tocado_ms);
                let ja = vistas.entry(chave(&r.titulo, &r.artistas)).or_default();
                if ja
                    .range(f - 60..=f + 60)
                    .any(|(_, ms)| ms.abs_diff(r.tocado_ms) <= 1000)
                {
                    continue;
                }
                ja.insert(f, r.tocado_ms);
                por.execute(params![
                    r.caminho,
                    r.titulo,
                    r.artistas,
                    r.album,
                    r.duracao_ms as i64,
                    r.quando,
                    r.tocado_ms as i64,
                    APARELHO
                ])?;
                if !r.caminho.is_empty() {
                    contar.execute(params![r.caminho, r.quando])?;
                }
                n += 1;
            }
        }
        tx.commit()?;
        Ok(n)
    }
}

/// A faixa chegou: as reproduções antigas dela no Spotify passam a contar.
fn religar_historico(tx: &Transaction, titulo: &str, artistas: &[String], caminho: &str) -> Res<()> {
    for a in artistas {
        let (n, ultima): (i64, i64) = tx
            .prepare_cached(
                "SELECT COUNT(*), COALESCE(MAX(quando), 0) FROM historico
                  WHERE aparelho = ?1 AND caminho = '' AND titulo = ?2 AND artistas = ?3",
            )?
            .query_row(params![APARELHO, titulo, a], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if n == 0 {
            continue;
        }
        tx.execute(
            "UPDATE historico SET caminho = ?4, faixa_id = (SELECT id FROM faixas WHERE caminho = ?4)
              WHERE aparelho = ?1 AND caminho = '' AND titulo = ?2 AND artistas = ?3",
            params![APARELHO, titulo, a, caminho],
        )?;
        tx.execute(
            "UPDATE faixas SET tocada_vezes = tocada_vezes + ?2, tocada_em = MAX(tocada_em, ?3) WHERE caminho = ?1",
            params![caminho, n, ultima],
        )?;
    }
    Ok(())
}

/// Leva às listas os itens que a coleção passou a ter: curtida vira "Amei"; faixa de playlist entra perto
/// da vizinha que veio antes dela no Spotify. Cada uma só uma vez.
fn completar(tx: &Transaction) -> Res<usize> {
    let mut n = 0;
    let listas: Vec<(i64, bool, Option<i64>)> = tx
        .prepare("SELECT id, curtidas, playlist FROM spotify_listas")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let agora = agora_s();
    for (lista, curtidas, playlist) in listas {
        if !curtidas && playlist.is_none() {
            continue;
        }
        // (item, caminho, aplicado), na ordem do Spotify
        let itens: Vec<(i64, String, bool)> = tx
            .prepare_cached(
                "SELECT li.item, i.caminho, li.aplicado FROM spotify_lista_itens li
                   JOIN spotify_itens i ON i.id = li.item
                  WHERE li.lista = ?1 AND i.situacao = 'tem' ORDER BY li.posicao",
            )?
            .query_map([lista], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        if itens.iter().all(|i| i.2) {
            continue;
        }
        if curtidas {
            for (_, c, _) in itens.iter().filter(|i| !i.2) {
                n += tx
                    .prepare_cached("UPDATE faixas SET amada = 1 WHERE caminho = ?1 AND amada = 0")?
                    .execute([c])?;
            }
        } else if let Some(pl) = playlist {
            let atuais: Vec<(String, i64)> = tx
                .prepare_cached("SELECT caminho, adicionada FROM playlist_faixas WHERE playlist = ?1 ORDER BY posicao")?
                .query_map([pl], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            let estavam: HashSet<&str> = atuais.iter().map(|(c, _)| c.as_str()).collect();
            let mut ja: HashSet<String> = estavam.iter().map(|c| (*c).to_owned()).collect();
            // as novas, agrupadas pela que fica logo antes ("" = no começo, se havia alguma depois)
            let mut depois_de: HashMap<String, Vec<String>> = HashMap::new();
            let mut ancora = String::new();
            for (_, c, aplicado) in &itens {
                if estavam.contains(c.as_str()) {
                    ancora = c.clone();
                }
                if *aplicado || ja.contains(c) {
                    continue;
                }
                ja.insert(c.clone());
                depois_de.entry(ancora.clone()).or_default().push(c.clone());
                n += 1;
            }
            let mut nova: Vec<(String, i64)> = Vec::with_capacity(ja.len());
            let por = |v: Option<Vec<String>>, nova: &mut Vec<(String, i64)>| {
                nova.extend(v.unwrap_or_default().into_iter().map(|c| (c, agora)));
            };
            por(depois_de.remove(""), &mut nova);
            for (c, quando) in &atuais {
                let seguem = depois_de.remove(c);
                nova.push((c.clone(), *quando));
                por(seguem, &mut nova);
            }
            tx.execute("DELETE FROM playlist_faixas WHERE playlist = ?1", [pl])?;
            for (i, (c, quando)) in nova.iter().enumerate() {
                tx.prepare_cached(
                    "INSERT INTO playlist_faixas (playlist, posicao, caminho, adicionada) VALUES (?1, ?2, ?3, ?4)",
                )?
                .execute(params![pl, i as i64, c, quando])?;
            }
            tx.execute("UPDATE playlists SET modificada = ?2 WHERE id = ?1", params![pl, agora])?;
        }
        for (i, _, _) in itens.iter().filter(|i| !i.2) {
            tx.prepare_cached("UPDATE spotify_lista_itens SET aplicado = 1 WHERE lista = ?1 AND item = ?2")?
                .execute(params![lista, i])?;
        }
    }
    Ok(n)
}
