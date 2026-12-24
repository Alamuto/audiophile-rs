//! SQLite (WAL, migrações) e busca de texto (FTS5 trigram) da biblioteca.
//!
//! Um arquivo só para biblioteca, pedidos, Soulseek e sincronização (plano, A14). Nesta fase entra a
//! biblioteca; as outras áreas chegam como migrações novas.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use core_model::trava::Trava as _;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

pub mod aparelhos;
pub mod catalogo;
pub mod consultas;
pub mod copias;
pub mod diretorios;
pub mod estatisticas;
pub mod esteira;
pub mod guia;
pub mod imagens;
pub mod migracao;
pub mod notificacoes;
pub mod populares;
pub mod religar;
pub mod remoto;
pub mod retiradas;
pub mod servicos;
pub mod sincronia;
pub mod spotify;
pub mod substitutas;

pub use core_model::texto::dobrar;

/// Nome do módulo, usado no diagnóstico.
pub const MODULE: &str = "core-store";

/// Migrações em ordem. A posição + 1 é a versão gravada em `PRAGMA user_version`.
const MIGRACOES: &[&str] = &[
    include_str!("../migracoes/0001_biblioteca.sql"),
    include_str!("../migracoes/0002_alicerces.sql"),
    include_str!("../migracoes/0003_playlists.sql"),
    include_str!("../migracoes/0004_servicos.sql"),
    include_str!("../migracoes/0005_esteira.sql"),
    include_str!("../migracoes/0006_aparelhos.sql"),
    include_str!("../migracoes/0007_sincronia.sql"),
    include_str!("../migracoes/0008_aparelho_tocadas.sql"),
    include_str!("../migracoes/0009_migracao.sql"),
    include_str!("../migracoes/0010_faixas_saidas.sql"),
    include_str!("../migracoes/0011_spotify.sql"),
    include_str!("../migracoes/0012_rodada.sql"),
    include_str!("../migracoes/0013_streaming.sql"),
    include_str!("../migracoes/0014_imagens.sql"),
    include_str!("../migracoes/0015_trocas.sql"),
    include_str!("../migracoes/0016_populares.sql"),
    include_str!("../migracoes/0017_indices_do_historico.sql"),
    include_str!("../migracoes/0018_notificacoes.sql"),
    include_str!("../migracoes/0019_letras_palavras.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    #[error("banco: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("o banco é da versão {banco}, mais nova que este programa ({programa})")]
    VersaoFutura { banco: u32, programa: u32 },
    /// Não deu para copiar o banco antes de migrar: nada foi mudado.
    #[error("não deu para guardar uma cópia da biblioteca antes de atualizar ({0}); nada foi mudado")]
    SemCopia(String),
}

pub type Res<T> = Result<T, Erro>;

/// Uma faixa como o núcleo a grava. Campos de várias vozes já vêm delimitados (`;a;;b;`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Faixa {
    pub caminho: String,
    pub nome_arquivo: String,
    pub tamanho: u64,
    pub modificado_ns: i64,
    pub criado_ns: i64,
    pub titulo: String,
    pub artistas: String,
    pub artistas_album: String,
    pub album: String,
    pub generos: String,
    pub compositores: String,
    pub regente: String,
    pub faixa_numero: u32,
    pub faixa_total: u32,
    pub disco_numero: u32,
    pub disco_total: u32,
    pub ano: u32,
    pub bpm: u32,
    pub tem_letra: bool,
    pub nota: u32,
    pub formato: String,
    pub duracao_ms: u64,
    pub kbps: u32,
    pub taxa: u32,
    pub bits: u32,
    pub canais: u32,
    pub rg_faixa_ganho: Option<f64>,
    pub rg_faixa_pico: Option<f64>,
    pub rg_album_ganho: Option<f64>,
    pub rg_album_pico: Option<f64>,
    pub chave_album: String,
    pub chave_album2: String,
    pub chave_album3: String,
    pub chave_artistas: String,
    pub capa: Option<Capa>,
    pub capa_origem: String,
    pub leitura_ok: bool,
    pub leitura_erro: String,
    pub edicao: String,
    pub mb_gravacao: String,
    pub mb_lancamento: String,
    pub mb_grupo: String,
    pub creditos: Vec<Credito>,
}

/// Quem fez o quê numa faixa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credito {
    pub papel: String,
    pub nome: String,
}

/// Uma reprodução para o histórico.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reproducao {
    pub faixa_id: Option<i64>,
    pub caminho: String,
    pub titulo: String,
    pub artistas: String,
    pub album: String,
    pub duracao_ms: u64,
    pub quando: i64,
    pub tocado_ms: u64,
    pub aparelho: String,
}

impl Reproducao {
    /// As colunas na ordem do `SELECT` de `historico`.
    fn da_linha(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            faixa_id: r.get(0)?,
            caminho: r.get(1)?,
            titulo: r.get(2)?,
            artistas: r.get(3)?,
            album: r.get(4)?,
            duracao_ms: r.get::<_, i64>(5)? as u64,
            quando: r.get(6)?,
            tocado_ms: r.get::<_, i64>(7)? as u64,
            aparelho: r.get(8)?,
        })
    }
}

/// Arquivo que acompanha o álbum na pasta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    pub caminho: String,
    pub diretorio: String,
    pub tipo: String,
    pub tamanho: u64,
    pub modificado_ns: i64,
}

/// Capa já guardada em disco pelo chamador; o banco registra só os dados dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capa {
    pub hash: String,
    pub mime: String,
    pub largura: u32,
    pub altura: u32,
    pub bytes: u64,
}

/// Tamanho e data de modificação: o que decide se um arquivo precisa ser relido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assinatura {
    pub tamanho: u64,
    pub modificado_ns: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pasta {
    pub id: i64,
    pub caminho: String,
    pub na_colecao: bool,
}

/// Resultado de busca: o bastante para uma linha de lista.
#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    pub id: i64,
    pub caminho: String,
    pub titulo: String,
    pub artistas: String,
    pub album: String,
    pub ano: u32,
    pub formato: String,
}

/// O que a interface precisa para tocar e mostrar uma faixa.
#[derive(Debug, Clone, PartialEq)]
pub struct ParaTocar {
    pub id: i64,
    pub caminho: String,
    pub titulo: String,
    pub artistas: String,
    pub album: String,
    pub ano: u32,
    pub formato: String,
    pub duracao_ms: u64,
    pub taxa: u32,
    pub bits: u32,
    /// hash da capa (o arquivo fica na pasta de capas)
    pub capa: Option<String>,
    pub rg_faixa_ganho: Option<f64>,
    pub rg_faixa_pico: Option<f64>,
    pub rg_album_ganho: Option<f64>,
    pub rg_album_pico: Option<f64>,
}

const COLUNAS_PARA_TOCAR: &str = "id, caminho, titulo, artistas, album, ano, formato, duracao_ms, taxa, bits, COALESCE(capa_vista, capa),      rg_faixa_ganho, rg_faixa_pico, rg_album_ganho, rg_album_pico";

fn para_tocar(r: &rusqlite::Row) -> rusqlite::Result<ParaTocar> {
    Ok(ParaTocar {
        id: r.get(0)?,
        caminho: r.get(1)?,
        titulo: r.get(2)?,
        artistas: r.get(3)?,
        album: r.get(4)?,
        ano: r.get(5)?,
        formato: r.get(6)?,
        duracao_ms: r.get::<_, i64>(7)? as u64,
        taxa: r.get(8)?,
        bits: r.get(9)?,
        capa: r.get(10)?,
        rg_faixa_ganho: r.get(11)?,
        rg_faixa_pico: r.get(12)?,
        rg_album_ganho: r.get(13)?,
        rg_album_pico: r.get(14)?,
    })
}

/// Uma faixa como as telas da coleção a usam: leve, com os campos de várias vozes ainda delimitados.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinhaColecao {
    pub id: i64,
    pub caminho: String,
    pub titulo: String,
    pub artistas: String,
    pub artistas_album: String,
    pub album: String,
    pub chave_album: String,
    pub generos: String,
    pub ano: u32,
    pub faixa: u32,
    pub disco: u32,
    pub duracao_ms: u64,
    pub formato: String,
    pub taxa: u32,
    pub bits: u32,
    pub kbps: u32,
    pub capa: Option<String>,
    pub adicionada_em: i64,
    pub tocada_vezes: u32,
    pub tocada_em: i64,
    pub amada: bool,
    pub nota: u32,
    /// FLAC falso (o Verificador): os kbps prováveis de onde veio. 0: não é falso, ou não se sabe. Não está no
    /// banco: o motor preenche.
    pub fonte_kbps: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contagens {
    pub pastas: u64,
    pub faixas: u64,
    pub albuns: u64,
    pub artistas: u64,
    pub capas: u64,
    pub sem_capa: u64,
    pub com_erro: u64,
    pub bytes: u64,
    pub duracao_ms: u64,
}

/// Uma pasta de playlists (pode estar dentro de outra).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastaPlaylist {
    pub id: i64,
    pub nome: String,
    pub pai: Option<i64>,
}

/// Uma playlist; `regras` não vazio marca uma lista inteligente (JSON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: i64,
    pub nome: String,
    pub pasta: Option<i64>,
    pub regras: String,
    pub criada: i64,
    pub modificada: i64,
    /// faixas guardadas (0 nas inteligentes, que são calculadas)
    pub faixas: usize,
}

/// A avaliação e o "amei" de uma faixa, para o backup das avaliações.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AvaliacaoSalva {
    pub caminho: String,
    pub nota: u32,
    pub amada: bool,
}

pub struct Banco {
    conn: Connection,
}

pub(crate) fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Banco {
    /// Abre (ou cria) o banco e aplica as migrações pendentes. Antes de migrar um banco que já existia, guarda
    /// uma cópia dele ([`copias`]); sem a cópia, não migra. Uma volta pedida a uma cópia acontece aqui.
    pub fn abrir(caminho: &Path) -> Res<Self> {
        // só na primeira abertura do processo: com outra conexão viva, trocar o arquivo estragaria o banco
        if copias::primeira_abertura(caminho) && copias::atender_volta(caminho).is_err() {
            // o banco de agora vale; sem isto a mesma falha se repetiria a cada abertura
            let _ = copias::pedir_volta(caminho, None);
        }
        // uma abertura por vez neste processo: a troca para WAL, a cópia e a migração não podem se cruzar
        static ABRINDO: Mutex<()> = Mutex::new(());
        let _vez = ABRINDO.trava();
        let conn = Connection::open(caminho)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let atual: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if atual > 0
            && atual < MIGRACOES.len() as u32
            && let Err(e) = copias::fazer(&conn, caminho, atual)
        {
            // outro processo pode ter migrado (com a cópia dele) no meio desta cópia
            let agora: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
            if agora < MIGRACOES.len() as u32 {
                return Err(e);
            }
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let b = Self::preparar(conn)?;
        #[cfg(feature = "bancada")]
        let b = {
            let mut b = b;
            b.disco_da_bancada()?;
            b
        };
        Ok(b)
    }

    /// A bancada de testes (docs/BANCADA.md) simula o disco: `AUDIOPHILE_BANCADA_DISCO=lento` deixa cada
    /// consulta mais lenta, `cheio` não deixa o banco crescer mais (o SQLite responde como num disco cheio).
    /// Sem a variável (o normal), não faz nada.
    #[cfg(feature = "bancada")]
    fn disco_da_bancada(&mut self) -> Res<()> {
        match std::env::var("AUDIOPHILE_BANCADA_DISCO").as_deref() {
            Ok("lento") => {
                let _ = self.conn.progress_handler(
                    400,
                    Some(|| {
                        std::thread::sleep(Duration::from_micros(150));
                        false
                    }),
                );
            }
            Ok("cheio") => {
                let n: i64 = self.conn.pragma_query_value(None, "page_count", |r| r.get(0))?;
                self.conn.pragma_update(None, "max_page_count", n + 4)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Banco temporário, para testes.
    pub fn em_memoria() -> Res<Self> {
        Self::preparar(Connection::open_in_memory()?)
    }

    fn preparar(mut conn: Connection) -> Res<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(Duration::from_secs(5))?;
        // Toda transação daqui grava. A comum (DEFERRED) que lê primeiro e outra conexão grava no meio falha na
        // hora com "database is locked", sem esperar o `busy_timeout`; a IMMEDIATE pega a vez de gravar já no
        // começo, esperando se preciso.
        conn.set_transaction_behavior(TransactionBehavior::Immediate);
        migrar(&mut conn)?;
        Ok(Self { conn })
    }

    pub fn versao(&self) -> Res<u32> {
        Ok(self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn adicionar_pasta(&self, caminho: &str) -> Res<i64> {
        self.conn.execute(
            "INSERT INTO pastas (caminho, adicionada_em) VALUES (?1, ?2) ON CONFLICT(caminho) DO NOTHING",
            params![caminho, agora_s()],
        )?;
        Ok(self
            .conn
            .query_row("SELECT id FROM pastas WHERE caminho = ?1", [caminho], |r| r.get(0))?)
    }

    pub fn pastas(&self) -> Res<Vec<Pasta>> {
        let mut st = self
            .conn
            .prepare("SELECT id, caminho, na_colecao FROM pastas ORDER BY caminho")?;
        let v = st
            .query_map([], |r| {
                Ok(Pasta {
                    id: r.get(0)?,
                    caminho: r.get(1)?,
                    na_colecao: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Remove a pasta e, em cascata, as faixas dela.
    pub fn remover_pasta(&mut self, id: i64) -> Res<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM faixas_busca WHERE rowid IN (SELECT id FROM faixas WHERE pasta_id = ?1)",
            [id],
        )?;
        tx.execute("DELETE FROM pastas WHERE id = ?1", [id])?;
        tx.commit()?;
        self.esquecer_diretorios(id)
    }

    /// Assinatura de cada faixa já indexada da pasta, para a varredura incremental.
    pub fn assinaturas(&self, pasta_id: i64) -> Res<HashMap<String, Assinatura>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, tamanho, modificado_ns FROM faixas WHERE pasta_id = ?1")?;
        let v = st
            .query_map([pasta_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Assinatura {
                        tamanho: r.get::<_, i64>(1)? as u64,
                        modificado_ns: r.get(2)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Grava (ou regrava) faixas numa transação só, junto com a busca e as capas.
    pub fn gravar_faixas(&mut self, pasta_id: i64, faixas: &[Faixa]) -> Res<()> {
        let tx = self.conn.transaction()?;
        for f in faixas {
            gravar(&tx, pasta_id, f)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Tira faixas do banco (arquivo apagado ou movido para fora das pastas).
    pub fn apagar_faixas(&mut self, caminhos: &[String]) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut id_de = tx.prepare_cached("SELECT id FROM faixas WHERE caminho = ?1")?;
            let mut busca = tx.prepare_cached("DELETE FROM faixas_busca WHERE rowid = ?1")?;
            let mut faixa = tx.prepare_cached("DELETE FROM faixas WHERE id = ?1")?;
            for c in caminhos {
                if let Some(id) = id_de.query_row([c], |r| r.get::<_, i64>(0)).optional()? {
                    busca.execute([id])?;
                    n += faixa.execute([id])?;
                }
            }
        }
        tx.execute(
            "DELETE FROM capas WHERE hash NOT IN (SELECT capa FROM faixas WHERE capa IS NOT NULL)
                AND hash NOT IN (SELECT escolhida FROM capas_album UNION SELECT online FROM capas_album)",
            [],
        )?;
        tx.commit()?;
        Ok(n)
    }

    /// Busca por pedaços de palavra, sem acento e sem diferenciar maiúsculas. Todas as palavras têm
    /// de aparecer em algum campo (título, artistas, álbum, gêneros, nome do arquivo).
    pub fn buscar(&self, consulta: &str, limite: usize) -> Res<Vec<Achado>> {
        let palavras: Vec<String> = dobrar(consulta).split_whitespace().map(str::to_owned).collect();
        if palavras.is_empty() {
            return Ok(Vec::new());
        }
        // o trigram precisa de 3 letras; palavras menores filtram por LIKE sobre o mesmo texto
        let (longas, curtas): (Vec<_>, Vec<_>) = palavras.into_iter().partition(|p| p.chars().count() >= 3);
        let mut sql =
            String::from("SELECT f.id, f.caminho, f.titulo, f.artistas, f.album, f.ano, f.formato FROM faixas f");
        let mut args: Vec<String> = Vec::new();
        if !longas.is_empty() {
            sql.push_str(" JOIN faixas_busca b ON b.rowid = f.id WHERE faixas_busca MATCH ?");
            args.push(
                longas
                    .iter()
                    .map(|p| format!("\"{}\"", p.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(" AND "),
            );
        } else {
            sql.push_str(" WHERE 1");
        }
        for c in curtas {
            sql.push_str(" AND f.busca LIKE ? ESCAPE '\\'");
            let c = c.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            args.push(format!("%{c}%"));
        }
        sql.push_str(" ORDER BY f.artistas_album, f.album, f.disco_numero, f.faixa_numero, f.nome_arquivo LIMIT ?");
        let mut st = self.conn.prepare(&sql)?;
        let mut valores: Vec<&dyn rusqlite::ToSql> = args.iter().map(|a| a as &dyn rusqlite::ToSql).collect();
        let lim = limite as i64;
        valores.push(&lim);
        let v = st
            .query_map(valores.as_slice(), |r| {
                Ok(Achado {
                    id: r.get(0)?,
                    caminho: r.get(1)?,
                    titulo: r.get(2)?,
                    artistas: r.get(3)?,
                    album: r.get(4)?,
                    ano: r.get(5)?,
                    formato: r.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// As faixas dos `ids`, na ordem dada (os que não existem mais ficam de fora).
    pub fn para_tocar(&self, ids: &[i64]) -> Res<Vec<ParaTocar>> {
        let mut st = self
            .conn
            .prepare_cached(&format!("SELECT {COLUNAS_PARA_TOCAR} FROM faixas WHERE id = ?"))?;
        let mut v = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(f) = st.query_row([id], para_tocar).optional()? {
                v.push(f);
            }
        }
        Ok(v)
    }

    pub fn para_tocar_caminho(&self, caminho: &str) -> Res<Option<ParaTocar>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLUNAS_PARA_TOCAR} FROM faixas WHERE caminho = ?"),
                [caminho],
                para_tocar,
            )
            .optional()?)
    }

    /// A coleção inteira para as telas (só pastas que estão na coleção). ~5 mil linhas em dezenas de ms.
    pub fn linhas_colecao(&self) -> Res<Vec<LinhaColecao>> {
        self.linhas_colecao_por("titulo_artista")
    }

    /// Como `linhas_colecao`, escolhendo o que define um álbum (Dopamine: `albumsDefinedBy*`):
    /// "titulo_artista" (título + artistas do álbum), "titulo" (só o título) ou "pasta".
    pub fn linhas_colecao_por(&self, albuns_por: &str) -> Res<Vec<LinhaColecao>> {
        let chave = match albuns_por {
            "titulo" => "f.chave_album2",
            "pasta" => "f.chave_album3",
            _ => "f.chave_album",
        };
        let mut st = self.conn.prepare(&format!(
            "SELECT f.id, f.caminho, f.titulo, f.artistas, f.artistas_album, f.album, {chave}, f.generos,
                    f.ano, f.faixa_numero, f.disco_numero, f.duracao_ms, f.formato, f.taxa, f.bits, f.kbps, f.capa,
                    f.adicionada_em, f.tocada_vezes, f.tocada_em, f.amada, f.nota
               FROM faixas f JOIN pastas p ON p.id = f.pasta_id
              WHERE p.na_colecao = 1"
        ))?;
        let v = st
            .query_map([], |r| {
                Ok(LinhaColecao {
                    id: r.get(0)?,
                    caminho: r.get(1)?,
                    titulo: r.get(2)?,
                    artistas: r.get(3)?,
                    artistas_album: r.get(4)?,
                    album: r.get(5)?,
                    chave_album: r.get(6)?,
                    generos: r.get(7)?,
                    ano: r.get(8)?,
                    faixa: r.get(9)?,
                    disco: r.get(10)?,
                    duracao_ms: r.get::<_, i64>(11)? as u64,
                    formato: r.get(12)?,
                    taxa: r.get(13)?,
                    bits: r.get(14)?,
                    kbps: r.get(15)?,
                    capa: r.get(16)?,
                    adicionada_em: r.get(17)?,
                    tocada_vezes: r.get(18)?,
                    tocada_em: r.get(19)?,
                    amada: r.get::<_, i64>(20)? != 0,
                    nota: r.get(21)?,
                    fonte_kbps: 0,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Até `limite` faixas legíveis da coleção, sorteadas.
    pub fn ids_sorteados(&self, limite: usize) -> Res<Vec<i64>> {
        let mut st = self
            .conn
            .prepare("SELECT id FROM faixas WHERE leitura_ok = 1 ORDER BY random() LIMIT ?")?;
        let v = st.query_map([limite as i64], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn contagens(&self) -> Res<Contagens> {
        let um = |sql: &str| -> Res<u64> { Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as u64) };
        Ok(Contagens {
            pastas: um("SELECT COUNT(*) FROM pastas")?,
            faixas: um("SELECT COUNT(*) FROM faixas")?,
            albuns: um("SELECT COUNT(DISTINCT chave_album) FROM faixas WHERE chave_album <> ''")?,
            artistas: um("SELECT COUNT(DISTINCT chave_artistas) FROM faixas WHERE chave_artistas <> ''")?,
            capas: um("SELECT COUNT(*) FROM capas")?,
            sem_capa: um("SELECT COUNT(*) FROM faixas WHERE capa IS NULL")?,
            com_erro: um("SELECT COUNT(*) FROM faixas WHERE leitura_ok = 0")?,
            bytes: um("SELECT COALESCE(SUM(tamanho), 0) FROM faixas")?,
            duracao_ms: um("SELECT COALESCE(SUM(duracao_ms), 0) FROM faixas")?,
        })
    }

    /// Caminhos que o usuário tirou da coleção; a varredura não os traz de volta.
    pub fn removidas(&self) -> Res<HashSet<String>> {
        let mut st = self.conn.prepare("SELECT caminho FROM faixas_removidas")?;
        let v = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Tira faixas da coleção sem apagar os arquivos (Dopamine: "remover da coleção").
    pub fn remover_da_colecao(&mut self, caminhos: &[String], agora_ns: i64) -> Res<usize> {
        {
            let tx = self.conn.transaction()?;
            {
                let mut st = tx
                    .prepare_cached("INSERT OR REPLACE INTO faixas_removidas (caminho, removida_em) VALUES (?1, ?2)")?;
                for c in caminhos {
                    st.execute(params![c, agora_ns])?;
                }
            }
            tx.commit()?;
        }
        self.apagar_faixas(caminhos)
    }

    /// Uma pasta inteira mudou de lugar (a da sincronização do celular saiu da pasta privada do app para
    /// a Música): troca o começo do caminho em tudo o que guarda caminho, para as faixas manterem
    /// contagens, notas, histórico e playlists. Devolve quantas faixas mudaram.
    pub fn mover_pasta(&mut self, antiga: &str, nova: &str) -> Res<usize> {
        let (a, n) = (
            format!("{}/", antiga.trim_end_matches('/')),
            format!("{}/", nova.trim_end_matches('/')),
        );
        let tx = self.conn.transaction()?;
        let mut faixas = 0;
        for t in [
            "faixas",
            "historico",
            "playlist_faixas",
            "letras_online",
            "letras_palavras",
            "sync_hashes",
            "aparelho_tocadas",
        ] {
            // tabela que este banco não tem (de outra parte do app): nada a trocar
            let tem = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [t],
                |l| l.get::<_, bool>(0),
            )?;
            if !tem {
                continue;
            }
            let sql = format!(
                "UPDATE OR IGNORE {t} SET caminho = ?2 || substr(caminho, length(?1) + 1) WHERE substr(caminho, 1, length(?1)) = ?1"
            );
            let k = tx.execute(&sql, params![a, n])?;
            if t == "faixas" {
                faixas = k;
            }
        }
        tx.execute(
            "UPDATE remoto SET local = ?2 || substr(local, length(?1) + 1) WHERE substr(local, 1, length(?1)) = ?1",
            params![a, n],
        )?;
        tx.commit()?;
        Ok(faixas)
    }

    /// Guarda uma reprodução no histórico unificado e devolve o id dela.
    pub fn registrar_reproducao(&self, r: &Reproducao) -> Res<i64> {
        self.conn.execute(
            "INSERT INTO historico (faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![r.faixa_id, r.caminho, r.titulo, r.artistas, r.album, r.duracao_ms as i64, r.quando, r.tocado_ms as i64, r.aparelho],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// As reproduções depois de `desde` (de qualquer origem), da mais velha para a mais nova, até `limite`.
    pub fn historico_desde(&self, desde: i64, limite: usize) -> Res<Vec<Reproducao>> {
        let mut st = self.conn.prepare(
            "SELECT faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho
             FROM historico WHERE quando > ?1 ORDER BY quando, id LIMIT ?2",
        )?;
        let v = st
            .query_map(params![desde, limite as i64], Reproducao::da_linha)?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// A reprodução mais nova de um aparelho (0 sem nenhuma).
    pub fn historico_ultimo(&self, aparelho: &str) -> Res<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(MAX(quando), 0) FROM historico WHERE aparelho = ?1",
            [aparelho],
            |r| r.get(0),
        )?)
    }

    /// A última reprodução de um aparelho.
    pub fn historico_ultima_de(&self, aparelho: &str) -> Res<Option<Reproducao>> {
        Ok(self
            .conn
            .query_row(HISTORICO_ULTIMA_DE, [aparelho], Reproducao::da_linha)
            .optional()?)
    }

    /// As últimas reproduções, da mais nova para a mais velha.
    pub fn historico(&self, limite: usize) -> Res<Vec<Reproducao>> {
        let mut st = self.conn.prepare(
            "SELECT faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho
             FROM historico ORDER BY quando DESC, id DESC LIMIT ?1",
        )?;
        let v = st
            .query_map([limite as i64], Reproducao::da_linha)?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Troca os extras de um pedaço da pasta (`escopo`, um diretório) pelos achados agora.
    pub fn gravar_extras(&mut self, pasta_id: i64, escopo: &str, extras: &[Extra]) -> Res<()> {
        let tx = self.conn.transaction()?;
        // o escopo e tudo abaixo dele (o separador evita pegar "D:\m\ab" ao rever "D:\m\a")
        let sep = if escopo.contains('\\') { '\\' } else { '/' };
        let abaixo = format!("{}{sep}%", escopo.trim_end_matches(sep));
        tx.execute(
            "DELETE FROM extras WHERE pasta_id = ?1 AND (diretorio = ?2 OR diretorio LIKE ?3)",
            params![pasta_id, escopo.trim_end_matches(sep), abaixo],
        )?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR REPLACE INTO extras (pasta_id, caminho, diretorio, tipo, tamanho, modificado_ns)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for e in extras {
                st.execute(params![
                    pasta_id,
                    e.caminho,
                    e.diretorio,
                    e.tipo,
                    e.tamanho as i64,
                    e.modificado_ns
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Extras de uma pasta de álbum.
    pub fn extras_de(&self, diretorio: &str) -> Res<Vec<Extra>> {
        let mut st = self.conn.prepare(
            "SELECT caminho, diretorio, tipo, tamanho, modificado_ns FROM extras WHERE diretorio = ?1 ORDER BY tipo, caminho",
        )?;
        let v = st
            .query_map([diretorio], |r| {
                Ok(Extra {
                    caminho: r.get(0)?,
                    diretorio: r.get(1)?,
                    tipo: r.get(2)?,
                    tamanho: r.get::<_, i64>(3)? as u64,
                    modificado_ns: r.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Créditos de uma faixa, pelo caminho.
    pub fn creditos(&self, caminho: &str) -> Res<Vec<Credito>> {
        let mut st = self.conn.prepare(
            "SELECT c.papel, c.nome FROM creditos c JOIN faixas f ON f.id = c.faixa_id WHERE f.caminho = ?1 ORDER BY c.papel, c.nome",
        )?;
        let v = st
            .query_map([caminho], |r| {
                Ok(Credito {
                    papel: r.get(0)?,
                    nome: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Faixas com erro de leitura, para o diagnóstico.
    pub fn erros(&self, limite: usize) -> Res<Vec<(String, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, leitura_erro FROM faixas WHERE leitura_ok = 0 ORDER BY caminho LIMIT ?1")?;
        let v = st
            .query_map([limite as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    // ------------------------------------------------------------------ avaliação e uso

    /// Muda as estrelas (0 a 5) das faixas; devolve quantas mudaram.
    pub fn definir_nota(&mut self, caminhos: &[String], nota: u32) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare_cached("UPDATE faixas SET nota = ?1 WHERE caminho = ?2")?;
            for c in caminhos {
                n += st.execute(params![nota.min(5), c])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Marca ou desmarca o "amei".
    pub fn definir_amada(&mut self, caminhos: &[String], amada: bool) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare_cached("UPDATE faixas SET amada = ?1 WHERE caminho = ?2")?;
            for c in caminhos {
                n += st.execute(params![amada as i64, c])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Conta uma reprodução completa (metade da faixa ou 4 minutos, a regra do scrobbling).
    pub fn contar_reproducao(&self, caminho: &str, quando_s: i64) -> Res<()> {
        self.conn.execute(
            "UPDATE faixas SET tocada_vezes = tocada_vezes + 1, tocada_em = ?2 WHERE caminho = ?1",
            params![caminho, quando_s],
        )?;
        Ok(())
    }

    /// Conta um pulo (a faixa trocada antes de contar como ouvida).
    pub fn contar_pulo(&self, caminho: &str) -> Res<()> {
        self.conn.execute(
            "UPDATE faixas SET pulada_vezes = pulada_vezes + 1 WHERE caminho = ?1",
            [caminho],
        )?;
        Ok(())
    }

    /// Todas as faixas com estrelas ou "amei" (backup das avaliações).
    pub fn avaliacoes(&self) -> Res<Vec<AvaliacaoSalva>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, nota, amada FROM faixas WHERE nota > 0 OR amada <> 0 ORDER BY caminho")?;
        let v = st
            .query_map([], |r| {
                Ok(AvaliacaoSalva {
                    caminho: r.get(0)?,
                    nota: r.get(1)?,
                    amada: r.get::<_, i64>(2)? != 0,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Restaura um backup: só faixas que existem no banco mudam; devolve quantas.
    pub fn restaurar_avaliacoes(&mut self, v: &[AvaliacaoSalva]) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare_cached("UPDATE faixas SET nota = ?1, amada = ?2 WHERE caminho = ?3")?;
            for a in v {
                n += st.execute(params![a.nota.min(5), a.amada as i64, a.caminho])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    // ------------------------------------------------------------------ playlists

    pub fn pastas_playlist(&self) -> Res<Vec<PastaPlaylist>> {
        let mut st = self
            .conn
            .prepare("SELECT id, nome, pai FROM pastas_playlist ORDER BY nome COLLATE NOCASE")?;
        let v = st
            .query_map([], |r| {
                Ok(PastaPlaylist {
                    id: r.get(0)?,
                    nome: r.get(1)?,
                    pai: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn criar_pasta_playlist(&self, nome: &str, pai: Option<i64>) -> Res<i64> {
        self.conn.execute(
            "INSERT INTO pastas_playlist (nome, pai, criada) VALUES (?1, ?2, ?3)",
            params![nome, pai, agora_s()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn renomear_pasta_playlist(&self, id: i64, nome: &str) -> Res<()> {
        self.conn
            .execute("UPDATE pastas_playlist SET nome = ?1 WHERE id = ?2", params![nome, id])?;
        Ok(())
    }

    /// Apaga a pasta com tudo dentro (subpastas e playlists).
    pub fn apagar_pasta_playlist(&self, id: i64) -> Res<()> {
        self.conn.execute("DELETE FROM pastas_playlist WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn playlists(&self) -> Res<Vec<Playlist>> {
        let mut st = self.conn.prepare(
            "SELECT p.id, p.nome, p.pasta, p.regras, p.criada, p.modificada,
                    (SELECT COUNT(*) FROM playlist_faixas f WHERE f.playlist = p.id)
               FROM playlists p ORDER BY p.nome COLLATE NOCASE",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(Playlist {
                    id: r.get(0)?,
                    nome: r.get(1)?,
                    pasta: r.get(2)?,
                    regras: r.get(3)?,
                    criada: r.get(4)?,
                    modificada: r.get(5)?,
                    faixas: r.get::<_, i64>(6)? as usize,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Cria uma playlist (com `regras` não vazio, uma lista inteligente) e devolve o id.
    /// Uma playlist comum com o mesmo nome (sem caixa nem acento) e exatamente estas faixas, na ordem.
    /// Importar de novo o mesmo arquivo cai nela em vez de criar outra (retorno R9, item 11).
    pub fn playlist_igual(&self, nome: &str, caminhos: &[String]) -> Res<Option<i64>> {
        let chave = dobrar(nome.trim());
        for p in self.playlists()? {
            if p.regras.is_empty() && dobrar(p.nome.trim()) == chave && self.faixas_da_playlist(p.id)? == caminhos {
                return Ok(Some(p.id));
            }
        }
        Ok(None)
    }

    /// Grupos de playlists comuns repetidas (mesmo nome e mesmas faixas): a primeira criada de cada
    /// grupo e as que sobram.
    pub fn playlists_repetidas(&self) -> Res<Vec<(i64, Vec<i64>)>> {
        let mut vistas: Vec<(String, Vec<String>, i64, Vec<i64>)> = Vec::new();
        let mut ps = self.playlists()?;
        ps.sort_by_key(|p| (p.criada, p.id));
        for p in ps.into_iter().filter(|p| p.regras.is_empty()) {
            let chave = dobrar(p.nome.trim());
            let faixas = self.faixas_da_playlist(p.id)?;
            match vistas.iter_mut().find(|(n, f, _, _)| *n == chave && *f == faixas) {
                Some(v) => v.3.push(p.id),
                None => vistas.push((chave, faixas, p.id, Vec::new())),
            }
        }
        Ok(vistas
            .into_iter()
            .filter(|v| !v.3.is_empty())
            .map(|v| (v.2, v.3))
            .collect())
    }

    pub fn criar_playlist(&self, nome: &str, pasta: Option<i64>, regras: &str) -> Res<i64> {
        let agora = agora_s();
        self.conn.execute(
            "INSERT INTO playlists (nome, pasta, regras, criada, modificada) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![nome, pasta, regras, agora],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn renomear_playlist(&self, id: i64, nome: &str) -> Res<()> {
        self.conn.execute(
            "UPDATE playlists SET nome = ?1, modificada = ?3 WHERE id = ?2",
            params![nome, id, agora_s()],
        )?;
        Ok(())
    }

    pub fn mover_playlist(&self, id: i64, pasta: Option<i64>) -> Res<()> {
        self.conn
            .execute("UPDATE playlists SET pasta = ?1 WHERE id = ?2", params![pasta, id])?;
        Ok(())
    }

    pub fn definir_regras(&self, id: i64, regras: &str) -> Res<()> {
        self.conn.execute(
            "UPDATE playlists SET regras = ?1, modificada = ?3 WHERE id = ?2",
            params![regras, id, agora_s()],
        )?;
        Ok(())
    }

    pub fn apagar_playlist(&self, id: i64) -> Res<()> {
        self.conn.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Os caminhos da playlist, na ordem dela.
    pub fn faixas_da_playlist(&self, id: i64) -> Res<Vec<String>> {
        ler_faixas(&self.conn, id)
    }

    /// Troca todas as faixas da playlist (reordenar, remover, importar: tudo passa por aqui).
    pub fn definir_faixas_da_playlist(&mut self, id: i64, caminhos: &[String]) -> Res<()> {
        let tx = self.conn.transaction()?;
        definir_faixas(&tx, id, caminhos)?;
        tx.commit()?;
        Ok(())
    }

    /// Põe faixas no fim da playlist; devolve quantas entraram (as repetidas também entram, como no
    /// Dopamine, a menos que `sem_repetir`).
    pub fn adicionar_a_playlist(&mut self, id: i64, caminhos: &[String], sem_repetir: bool) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut atuais = ler_faixas(&tx, id)?;
        let ja: HashSet<String> = if sem_repetir {
            atuais.iter().cloned().collect()
        } else {
            HashSet::new()
        };
        let novos: Vec<String> = caminhos.iter().filter(|c| !ja.contains(*c)).cloned().collect();
        let n = novos.len();
        atuais.extend(novos);
        definir_faixas(&tx, id, &atuais)?;
        tx.commit()?;
        Ok(n)
    }

    /// Tira uma faixa da playlist (todas as vezes que ela aparece); devolve quantas entradas saíram. Lê e grava
    /// na mesma transação: se a leitura falhar, a playlist fica como estava.
    pub fn tirar_da_playlist(&mut self, id: i64, caminho: &str) -> Res<usize> {
        let tx = self.conn.transaction()?;
        let mut faixas = ler_faixas(&tx, id)?;
        let antes = faixas.len();
        faixas.retain(|c| c != caminho);
        let n = antes - faixas.len();
        if n > 0 {
            definir_faixas(&tx, id, &faixas)?;
            tx.commit()?;
        }
        Ok(n)
    }
}

const HISTORICO_ULTIMA_DE: &str =
    "SELECT faixa_id, caminho, titulo, artistas, album, duracao_ms, quando, tocado_ms, aparelho
       FROM historico WHERE aparelho = ?1 ORDER BY quando DESC, id DESC LIMIT 1";

fn ler_faixas(conn: &Connection, playlist: i64) -> Res<Vec<String>> {
    let mut st = conn.prepare("SELECT caminho FROM playlist_faixas WHERE playlist = ?1 ORDER BY posicao")?;
    let v = st.query_map([playlist], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(v)
}

fn definir_faixas(tx: &Transaction, id: i64, caminhos: &[String]) -> Res<()> {
    let agora = agora_s();
    // guarda quando cada caminho entrou, para não perder a data ao reordenar
    let antigas: HashMap<String, i64> = {
        let mut st = tx.prepare("SELECT caminho, adicionada FROM playlist_faixas WHERE playlist = ?1")?;
        st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    tx.execute("DELETE FROM playlist_faixas WHERE playlist = ?1", [id])?;
    {
        let mut st = tx.prepare_cached(
            "INSERT INTO playlist_faixas (playlist, posicao, caminho, adicionada) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (i, c) in caminhos.iter().enumerate() {
            st.execute(params![id, i as i64, c, antigas.get(c).copied().unwrap_or(agora)])?;
        }
    }
    tx.execute("UPDATE playlists SET modificada = ?2 WHERE id = ?1", params![id, agora])?;
    Ok(())
}

fn migrar(conn: &mut Connection) -> Res<()> {
    let atual: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let programa = MIGRACOES.len() as u32;
    if atual > programa {
        return Err(Erro::VersaoFutura { banco: atual, programa });
    }
    for (i, sql) in MIGRACOES.iter().enumerate().skip(atual as usize) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // relida já com a vez de gravar: outro processo pode ter feito este passo enquanto se esperava
        let feita: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if feita as usize > i {
            continue;
        }
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as u32)?;
        tx.commit()?;
    }
    // e pode ser um programa mais novo
    let banco: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if banco > programa {
        return Err(Erro::VersaoFutura { banco, programa });
    }
    Ok(())
}

fn texto_de_busca(f: &Faixa) -> String {
    let campos = [
        &f.titulo,
        &f.artistas,
        &f.artistas_album,
        &f.album,
        &f.generos,
        &f.compositores,
        &f.nome_arquivo,
    ];
    dobrar(&campos.iter().map(|c| c.replace(';', " ")).collect::<Vec<_>>().join(" "))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn gravar(tx: &Transaction, pasta_id: i64, f: &Faixa) -> Res<()> {
    if let Some(c) = &f.capa {
        tx.prepare_cached(
            "INSERT INTO capas (hash, mime, largura, altura, bytes) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(hash) DO NOTHING",
        )?
        .execute(params![c.hash, c.mime, c.largura, c.altura, c.bytes as i64])?;
    }
    let busca = texto_de_busca(f);
    let id: i64 = tx
        .prepare_cached(
            "INSERT INTO faixas (
                caminho, pasta_id, nome_arquivo, tamanho, modificado_ns, criado_ns, adicionada_em,
                titulo, artistas, artistas_album, album, generos, compositores, regente,
                faixa_numero, faixa_total, disco_numero, disco_total, ano, bpm, tem_letra, nota,
                formato, duracao_ms, kbps, taxa, bits, canais,
                rg_faixa_ganho, rg_faixa_pico, rg_album_ganho, rg_album_pico,
                chave_album, chave_album2, chave_album3, chave_artistas, capa, capa_origem,
                leitura_ok, leitura_erro, busca)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,
                     ?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36,?37,?38,?39,?40,?41)
             ON CONFLICT(caminho) DO UPDATE SET
                pasta_id=excluded.pasta_id, nome_arquivo=excluded.nome_arquivo, tamanho=excluded.tamanho,
                modificado_ns=excluded.modificado_ns, criado_ns=excluded.criado_ns,
                titulo=excluded.titulo, artistas=excluded.artistas, artistas_album=excluded.artistas_album,
                album=excluded.album, generos=excluded.generos, compositores=excluded.compositores,
                regente=excluded.regente, faixa_numero=excluded.faixa_numero, faixa_total=excluded.faixa_total,
                disco_numero=excluded.disco_numero, disco_total=excluded.disco_total, ano=excluded.ano,
                bpm=excluded.bpm, tem_letra=excluded.tem_letra, nota=CASE WHEN excluded.nota > 0 THEN excluded.nota ELSE faixas.nota END, formato=excluded.formato,
                duracao_ms=excluded.duracao_ms, kbps=excluded.kbps, taxa=excluded.taxa, bits=excluded.bits,
                canais=excluded.canais, rg_faixa_ganho=excluded.rg_faixa_ganho,
                rg_faixa_pico=excluded.rg_faixa_pico, rg_album_ganho=excluded.rg_album_ganho,
                rg_album_pico=excluded.rg_album_pico, chave_album=excluded.chave_album,
                chave_album2=excluded.chave_album2, chave_album3=excluded.chave_album3,
                chave_artistas=excluded.chave_artistas,
                capa=CASE WHEN excluded.capa IS NULL AND faixas.capa_origem = 'online' THEN faixas.capa ELSE excluded.capa END,
                capa_origem=CASE WHEN excluded.capa IS NULL AND faixas.capa_origem = 'online' THEN 'online' ELSE excluded.capa_origem END,
                leitura_ok=excluded.leitura_ok, leitura_erro=excluded.leitura_erro, busca=excluded.busca
             RETURNING id",
        )?
        .query_row(
            params![
                f.caminho,
                pasta_id,
                f.nome_arquivo,
                f.tamanho as i64,
                f.modificado_ns,
                f.criado_ns,
                agora_s(),
                f.titulo,
                f.artistas,
                f.artistas_album,
                f.album,
                f.generos,
                f.compositores,
                f.regente,
                f.faixa_numero,
                f.faixa_total,
                f.disco_numero,
                f.disco_total,
                f.ano,
                f.bpm,
                f.tem_letra,
                f.nota,
                f.formato,
                f.duracao_ms as i64,
                f.kbps,
                f.taxa,
                f.bits,
                f.canais,
                f.rg_faixa_ganho,
                f.rg_faixa_pico,
                f.rg_album_ganho,
                f.rg_album_pico,
                f.chave_album,
                f.chave_album2,
                f.chave_album3,
                f.chave_artistas,
                f.capa.as_ref().map(|c| c.hash.as_str()),
                f.capa_origem,
                f.leitura_ok,
                f.leitura_erro,
                busca,
            ],
            |r| r.get(0),
        )?;
    tx.prepare_cached(
        "UPDATE faixas SET edicao = ?1, mb_gravacao = ?2, mb_lancamento = ?3, mb_grupo = ?4 WHERE id = ?5",
    )?
    .execute(params![f.edicao, f.mb_gravacao, f.mb_lancamento, f.mb_grupo, id])?;
    tx.prepare_cached("DELETE FROM creditos WHERE faixa_id = ?1")?
        .execute([id])?;
    {
        let mut st = tx.prepare_cached("INSERT OR IGNORE INTO creditos (faixa_id, papel, nome) VALUES (?1, ?2, ?3)")?;
        for c in &f.creditos {
            st.execute(params![id, c.papel, c.nome])?;
        }
    }
    tx.prepare_cached("DELETE FROM faixas_busca WHERE rowid = ?1")?
        .execute([id])?;
    tx.prepare_cached("INSERT INTO faixas_busca (rowid, texto) VALUES (?1, ?2)")?
        .execute(params![id, busca])?;
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn faixa(caminho: &str, titulo: &str, artista: &str, album: &str) -> Faixa {
        Faixa {
            caminho: caminho.into(),
            nome_arquivo: caminho.rsplit(['/', '\\']).next().unwrap().into(),
            tamanho: 100,
            modificado_ns: 1,
            titulo: titulo.into(),
            artistas: format!(";{artista};"),
            artistas_album: format!(";{artista};"),
            album: album.into(),
            chave_album: format!(";{album};;{};", artista.to_lowercase()),
            chave_artistas: format!(";{};", artista.to_lowercase()),
            chave_album2: format!(";{album};"),
            chave_album3: format!(";{};", caminho.rsplit_once('\\').map_or("", |(d, _)| d)),
            formato: "flac".into(),
            leitura_ok: true,
            ..Default::default()
        }
    }

    fn banco_com_tres() -> (Banco, i64) {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[
                faixa("D:\\m\\a\\01.flac", "Airbag", "Radiohead", "OK Computer"),
                faixa("D:\\m\\a\\02.flac", "Paranoid Android", "Radiohead", "OK Computer"),
                faixa("D:\\m\\b\\01.flac", "Águas de Março", "Elis Regina", "Elis & Tom"),
            ],
        )
        .unwrap();
        (b, p)
    }

    #[test]
    fn faixas_sob_a_pasta_sem_pegar_a_vizinha() {
        let (mut b, p) = banco_com_tres();
        b.gravar_faixas(p, &[faixa(r"D:\mais\x.flac", "X", "Y", "Z")]).unwrap();
        let v = b.faixas_sob(r"d:\M\").unwrap();
        assert_eq!(v.len(), 3, r"maiúsculas não importam; D:\mais não é D:\m");
        assert_eq!(v[0].artistas_album, ";Radiohead;");
        assert_eq!(b.faixas_sob(r"D:\m\a").unwrap().len(), 2);
        assert!(b.faixas_sob(r"D:\nada").unwrap().is_empty());
        assert_eq!(
            b.faixas_sob("D:/m/a/").unwrap().len(),
            2,
            "a configuração usa / e o banco \\"
        );
    }

    #[test]
    fn o_que_define_um_album_escolhe_a_chave() {
        let (b, _) = banco_com_tres();
        let chave = |modo: &str, c: &str| {
            b.linhas_colecao_por(modo)
                .unwrap()
                .into_iter()
                .find(|l| l.caminho == c)
                .unwrap()
                .chave_album
        };
        assert_eq!(chave("titulo_artista", "D:\\m\\a\\01.flac"), ";OK Computer;;radiohead;");
        assert_eq!(chave("titulo", "D:\\m\\a\\01.flac"), ";OK Computer;");
        assert_eq!(chave("pasta", "D:\\m\\b\\01.flac"), ";D:\\m\\b;");
        // modo desconhecido cai no padrão
        assert_eq!(chave("??", "D:\\m\\a\\01.flac"), ";OK Computer;;radiohead;");
    }

    #[test]
    fn playlists_repetidas_achadas() {
        let (mut b, _) = banco_com_tres();
        let c = |s: &str| vec![s.to_owned(), "D:\\m\\b\\01.flac".to_owned()];
        let a = b.criar_playlist("Rumours 1", None, "").unwrap();
        b.definir_faixas_da_playlist(a, &c("D:\\m\\a\\01.flac")).unwrap();
        let x = b.criar_playlist("rumours 1", None, "").unwrap();
        b.definir_faixas_da_playlist(x, &c("D:\\m\\a\\01.flac")).unwrap();
        // mesmo nome, faixas diferentes: não é repetida
        let y = b.criar_playlist("Rumours 1", None, "").unwrap();
        b.definir_faixas_da_playlist(y, &c("D:\\m\\c\\01.flac")).unwrap();
        assert_eq!(b.playlist_igual("RUMOURS 1", &c("D:\\m\\a\\01.flac")).unwrap(), Some(a));
        assert_eq!(b.playlists_repetidas().unwrap(), vec![(a, vec![x])]);
    }

    #[test]
    fn playlists_e_pastas() {
        let (mut b, _) = banco_com_tres();
        let pasta = b.criar_pasta_playlist("Estudo", None).unwrap();
        let id = b.criar_playlist("Foco", Some(pasta), "").unwrap();
        let c = |s: &str| s.to_owned();
        b.adicionar_a_playlist(id, &[c("D:\\m\\a\\01.flac"), c("D:\\m\\b\\01.flac")], false)
            .unwrap();
        // repetida entra por padrão; com sem_repetir não
        assert_eq!(b.adicionar_a_playlist(id, &[c("D:\\m\\a\\01.flac")], true).unwrap(), 0);
        assert_eq!(b.adicionar_a_playlist(id, &[c("D:\\m\\a\\01.flac")], false).unwrap(), 1);
        let mut f = b.faixas_da_playlist(id).unwrap();
        assert_eq!(f.len(), 3);
        f.swap(0, 1);
        b.definir_faixas_da_playlist(id, &f).unwrap();
        assert_eq!(b.faixas_da_playlist(id).unwrap()[0], "D:\\m\\b\\01.flac");
        let ps = b.playlists().unwrap();
        assert_eq!(
            (ps[0].nome.as_str(), ps[0].pasta, ps[0].faixas),
            ("Foco", Some(pasta), 3)
        );
        // apagar a pasta leva a playlist e as faixas dela
        b.apagar_pasta_playlist(pasta).unwrap();
        assert!(b.playlists().unwrap().is_empty());
        assert!(b.faixas_da_playlist(id).unwrap().is_empty());
    }

    #[test]
    fn notas_amei_backup_e_varredura_que_nao_apaga_a_nota() {
        let (mut b, p) = banco_com_tres();
        let a = "D:\\m\\a\\01.flac".to_owned();
        assert_eq!(b.definir_nota(std::slice::from_ref(&a), 4).unwrap(), 1);
        b.definir_amada(std::slice::from_ref(&a), true).unwrap();
        // o arquivo mudou e foi relido sem nota nas tags: a nota do banco fica
        let mut f = faixa(&a, "Airbag", "Radiohead", "OK Computer");
        f.modificado_ns = 2;
        b.gravar_faixas(p, &[f]).unwrap();
        let backup = b.avaliacoes().unwrap();
        assert_eq!(
            backup,
            vec![AvaliacaoSalva {
                caminho: a.clone(),
                nota: 4,
                amada: true
            }]
        );
        b.definir_nota(std::slice::from_ref(&a), 0).unwrap();
        b.definir_amada(std::slice::from_ref(&a), false).unwrap();
        assert!(b.avaliacoes().unwrap().is_empty());
        assert_eq!(b.restaurar_avaliacoes(&backup).unwrap(), 1);
        assert_eq!(b.avaliacoes().unwrap(), backup);
        b.contar_reproducao(&a, 1_000).unwrap();
        b.contar_reproducao(&a, 2_000).unwrap();
        let l = b.linhas_colecao().unwrap();
        let x = l.iter().find(|x| x.caminho == a).unwrap();
        assert_eq!((x.tocada_vezes, x.tocada_em, x.nota, x.amada), (2, 2_000, 4, true));
    }

    #[test]
    fn migracoes_rodam_uma_vez_e_versao_fica_gravada() {
        let dir = std::env::temp_dir().join(format!("audiophile-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("t.db");
        let _ = std::fs::remove_file(&arq);
        assert_eq!(Banco::abrir(&arq).unwrap().versao().unwrap(), MIGRACOES.len() as u32);
        // reabrir não reaplica nada
        assert_eq!(Banco::abrir(&arq).unwrap().versao().unwrap(), MIGRACOES.len() as u32);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pasta_de_teste(nome: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("audiophile-store-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Como no app: a varredura, o servidor do sync e as telas, cada um com a sua conexão, gravando ao mesmo tempo.
    /// Transação comum que lê e depois grava falhava aqui com "database is locked".
    #[test]
    fn varias_conexoes_leem_e_gravam_sem_banco_travado() {
        const VEZES: usize = 120;
        let d = pasta_de_teste("concorrencia");
        let arq = d.join("t.db");
        let lista = Banco::abrir(&arq).unwrap().criar_playlist("p", None, "").unwrap();
        let largada = std::sync::Barrier::new(4);
        let abrir = || {
            let b = Banco::abrir(&arq).unwrap();
            largada.wait();
            b
        };
        std::thread::scope(|s| {
            for t in 0..2 {
                s.spawn(move || {
                    let mut b = abrir();
                    for i in 0..VEZES {
                        b.adicionar_a_playlist(lista, &[format!("{t}/{i}")], true).unwrap();
                    }
                });
            }
            s.spawn(|| {
                let mut b = abrir();
                for i in 0..VEZES {
                    let l = catalogo::LinhaCatalogo {
                        caminho: "a.flac".into(),
                        chave: "a".into(),
                        dados: i.to_string(),
                    };
                    b.catalogo_atualizar(&[l]).unwrap();
                }
            });
            s.spawn(|| {
                let mut b = abrir();
                for i in 0..VEZES {
                    b.remoto_evento("{}").unwrap();
                    b.remoto_marcar("ap", &i.to_string(), "ok").unwrap();
                }
            });
        });
        let b = Banco::abrir(&arq).unwrap();
        assert_eq!(
            b.faixas_da_playlist(lista).unwrap().len(),
            2 * VEZES,
            "uma conexão não apaga o que a outra pôs"
        );
        assert_eq!(b.catalogo_versao().unwrap(), VEZES as i64);
        drop(b);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Conexões cruas, sem a vez de abrir do processo: é o que dois processos (o app e a linha de comando) fazem.
    #[test]
    fn dois_programas_migram_o_mesmo_banco_sem_repetir_passo() {
        let d = pasta_de_teste("migrar");
        for rodada in 0..5 {
            let arq = d.join(format!("{rodada}.db"));
            let c = Connection::open(&arq).unwrap();
            c.pragma_update(None, "journal_mode", "WAL").unwrap();
            let largada = std::sync::Barrier::new(4);
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        let c = Connection::open(&arq).unwrap();
                        largada.wait();
                        let b = Banco::preparar(c).unwrap();
                        assert_eq!(b.versao().unwrap(), MIGRACOES.len() as u32);
                    });
                }
            });
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Várias linhas do app abrem um banco velho juntas: uma cópia só, e todas abrem.
    #[test]
    fn abrir_junto_um_banco_velho_faz_uma_copia() {
        let d = pasta_de_teste("abrir-junto");
        let arq = d.join("t.db");
        {
            let c = Connection::open(&arq).unwrap();
            for sql in &MIGRACOES[..16] {
                c.execute_batch(sql).unwrap();
            }
            c.pragma_update(None, "user_version", 16).unwrap();
        }
        let largada = std::sync::Barrier::new(4);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    largada.wait();
                    Banco::abrir(&arq).unwrap();
                });
            }
        });
        assert_eq!(copias::listar(&arq).len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tirar_da_playlist_so_tira_a_faixa_e_nao_esvazia_com_erro_de_leitura() {
        let mut b = Banco::em_memoria().unwrap();
        let id = b.criar_playlist("Salvos", None, "").unwrap();
        let v: Vec<String> = ["a", "b", "a", "c"].map(String::from).to_vec();
        b.definir_faixas_da_playlist(id, &v).unwrap();
        assert_eq!(b.tirar_da_playlist(id, "x").unwrap(), 0);
        assert_eq!(b.tirar_da_playlist(id, "a").unwrap(), 2);
        assert_eq!(b.faixas_da_playlist(id).unwrap(), ["b", "c"]);
        // uma linha que não se lê (o caminho não é texto): nada é gravado
        b.conn
            .execute(
                "UPDATE playlist_faixas SET caminho = x'ff' WHERE playlist = ?1 AND posicao = 0",
                [id],
            )
            .unwrap();
        assert!(b.tirar_da_playlist(id, "c").is_err());
        let n: i64 = b
            .conn
            .query_row("SELECT COUNT(*) FROM playlist_faixas", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }

    /// Nenhuma destas consultas pode voltar a ler o histórico inteiro (são as do app, com os mesmos filtros).
    #[test]
    fn consultas_do_historico_usam_indice() {
        let b = Banco::em_memoria().unwrap();
        let plano = |sql: &str| -> String {
            let mut st = b.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let n = st.parameter_count();
            let v: Vec<String> = st
                .query_map(rusqlite::params_from_iter(vec![1; n]), |r| r.get(3))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            v.join(" | ")
        };
        for (sql, indice) in [
            (HISTORICO_ULTIMA_DE.to_owned(), "historico_aparelho"),
            (servicos::sql_pendentes("lastfm"), "historico_lastfm"),
            (servicos::sql_pendentes("listenbrainz"), "historico_listenbrainz"),
            (remoto::OUVIDAS_PARA_MANDAR.to_owned(), "historico_lastfm"),
            (
                "UPDATE historico SET caminho = ?2, faixa_id = ?3 WHERE caminho = ?1".to_owned(),
                "historico_caminho",
            ),
        ] {
            let p = plano(&sql);
            assert!(p.contains(indice), "{sql}\n{p}");
        }
    }

    #[test]
    fn banco_de_versao_futura_e_recusado() {
        let mut c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(migrar(&mut c), Err(Erro::VersaoFutura { banco: 99, .. })));
    }

    #[test]
    fn busca_por_pedaco_sem_acento_e_por_varias_palavras() {
        let (b, _) = banco_com_tres();
        let t = |q: &str| -> Vec<String> { b.buscar(q, 10).unwrap().into_iter().map(|a| a.titulo).collect() };
        assert_eq!(t("radiohead"), ["Airbag", "Paranoid Android"]);
        assert_eq!(t("HEAD para"), ["Paranoid Android"]);
        assert_eq!(t("aguas marco"), ["Águas de Março"]);
        assert_eq!(t("elis & tom"), ["Águas de Março"]); // "&" e "tom" curtos filtram por LIKE
        assert_eq!(t("ok"), ["Airbag", "Paranoid Android"]);
        assert!(t("radiohead elis").is_empty());
        assert!(t("   ").is_empty());
        assert!(t("\"%_").is_empty()); // aspas e curingas não quebram nem casam tudo
    }

    #[test]
    fn regravar_atualiza_e_apagar_tira_da_busca() {
        let (mut b, p) = banco_com_tres();
        let mut f = faixa("D:\\m\\a\\01.flac", "Airbag (remaster)", "Radiohead", "OK Computer");
        f.tamanho = 200;
        b.gravar_faixas(p, &[f]).unwrap();
        assert_eq!(b.contagens().unwrap().faixas, 3);
        assert_eq!(b.buscar("remaster", 5).unwrap().len(), 1);
        assert_eq!(b.assinaturas(p).unwrap()["D:\\m\\a\\01.flac"].tamanho, 200);
        assert_eq!(
            b.apagar_faixas(&["D:\\m\\a\\01.flac".into(), "nao-existe".into()])
                .unwrap(),
            1
        );
        assert!(b.buscar("airbag", 5).unwrap().is_empty());
        let c = b.contagens().unwrap();
        assert_eq!((c.faixas, c.albuns, c.artistas), (2, 2, 2));
    }

    #[test]
    fn capa_compartilhada_e_limpa_quando_ninguem_usa() {
        let (mut b, p) = banco_com_tres();
        let capa = Capa {
            hash: "abc".into(),
            mime: "image/jpeg".into(),
            largura: 600,
            altura: 600,
            bytes: 1000,
        };
        let mut f1 = faixa("D:\\m\\c\\1.flac", "x", "Y", "Z");
        f1.capa = Some(capa.clone());
        let mut f2 = faixa("D:\\m\\c\\2.flac", "w", "Y", "Z");
        f2.capa = Some(capa);
        b.gravar_faixas(p, &[f1, f2]).unwrap();
        assert_eq!(b.contagens().unwrap().capas, 1);
        b.apagar_faixas(&["D:\\m\\c\\1.flac".into()]).unwrap();
        assert_eq!(b.contagens().unwrap().capas, 1);
        b.apagar_faixas(&["D:\\m\\c\\2.flac".into()]).unwrap();
        assert_eq!(b.contagens().unwrap().capas, 0);
    }

    #[test]
    fn remover_pasta_leva_as_faixas_e_a_busca() {
        let (mut b, p) = banco_com_tres();
        b.remover_pasta(p).unwrap();
        assert_eq!(b.contagens().unwrap().faixas, 0);
        assert!(b.buscar("radiohead", 5).unwrap().is_empty());
        assert!(b.pastas().unwrap().is_empty());
    }

    #[test]
    fn removida_da_colecao_fica_lembrada() {
        let (mut b, _) = banco_com_tres();
        let c = vec![r"D:\m\a\01.flac".to_string()];
        assert_eq!(b.remover_da_colecao(&c, 1).unwrap(), 1);
        assert!(b.removidas().unwrap().contains(&c[0]));
        assert_eq!(b.contagens().unwrap().faixas, 2);
    }

    #[test]
    fn para_tocar_na_ordem_e_sorteio() {
        let (b, _) = banco_com_tres();
        let ids = b.ids_sorteados(10).unwrap();
        assert_eq!(ids.len(), 3);
        let mut ao_contrario = ids.clone();
        ao_contrario.reverse();
        ao_contrario.push(9999);
        let v = b.para_tocar(&ao_contrario).unwrap();
        assert_eq!(v.iter().map(|f| f.id).collect::<Vec<_>>(), &ao_contrario[..3]);
        let um = b.para_tocar_caminho(&v[0].caminho).unwrap().unwrap();
        assert_eq!(um, v[0]);
        assert!(b.para_tocar_caminho("nada").unwrap().is_none());
    }

    #[test]
    fn linhas_da_colecao_so_das_pastas_na_colecao() {
        let (b, p) = banco_com_tres();
        let v = b.linhas_colecao().unwrap();
        assert_eq!(v.len(), 3);
        assert!(v.iter().any(|l| l.titulo == "Airbag" && l.album == "OK Computer"));
        b.conn
            .execute("UPDATE pastas SET na_colecao = 0 WHERE id = ?", [p])
            .unwrap();
        assert!(b.linhas_colecao().unwrap().is_empty());
    }

    #[test]
    fn mover_pasta_leva_nota_e_historico_sem_pegar_a_vizinha() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("/x").unwrap();
        let (dentro, vizinha) = ("/x/sync/A/01.flac", "/x/syncado/02.flac");
        b.gravar_faixas(p, &[faixa(dentro, "Um", "A", "Al"), faixa(vizinha, "Dois", "B", "Bl")])
            .unwrap();
        b.definir_nota(&[dentro.to_owned()], 5).unwrap();
        b.registrar_reproducao(&Reproducao {
            caminho: dentro.into(),
            quando: 1,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(b.mover_pasta("/x/sync/", "/m/Audiophile").unwrap(), 1);
        let novas = b.faixas_sob("/m/Audiophile").unwrap();
        assert_eq!(novas.len(), 1);
        assert_eq!(novas[0].caminho, "/m/Audiophile/A/01.flac");

        assert_eq!(b.faixas_sob("/x/syncado").unwrap().len(), 1);
        assert_eq!(b.historico(5).unwrap()[0].caminho, "/m/Audiophile/A/01.flac");
    }

    #[test]
    fn alicerces_creditos_historico_e_extras() {
        let (mut b, p) = banco_com_tres();
        assert_eq!(b.versao().unwrap(), MIGRACOES.len() as u32);
        let mut f = faixa(r"D:\m\c\01.flac", "Teo", "Miles Davis", "Someday");
        f.creditos = vec![
            Credito {
                papel: "produtor".into(),
                nome: "Teo Macero".into(),
            },
            Credito {
                papel: "engenheiro".into(),
                nome: "Fred Plaut".into(),
            },
        ];
        f.mb_grupo = "abc".into();
        b.gravar_faixas(p, &[f.clone()]).unwrap();
        assert_eq!(b.creditos(&f.caminho).unwrap().len(), 2);
        // regravar troca os créditos, não acumula
        f.creditos.truncate(1);
        b.gravar_faixas(p, &[f.clone()]).unwrap();
        assert_eq!(
            b.creditos(&f.caminho).unwrap(),
            [Credito {
                papel: "produtor".into(),
                nome: "Teo Macero".into()
            }]
        );

        for (q, ap) in [(10, "pc"), (20, "celular")] {
            b.registrar_reproducao(&Reproducao {
                caminho: f.caminho.clone(),
                titulo: "Teo".into(),
                quando: q,
                tocado_ms: 1000,
                aparelho: ap.into(),
                ..Default::default()
            })
            .unwrap();
        }
        let h = b.historico(10).unwrap();
        assert_eq!(
            h.iter().map(|r| r.aparelho.as_str()).collect::<Vec<_>>(),
            ["celular", "pc"]
        );

        let ex = |c: &str, d: &str, t: &str| Extra {
            caminho: c.into(),
            diretorio: d.into(),
            tipo: t.into(),
            tamanho: 1,
            modificado_ns: 0,
        };
        b.gravar_extras(
            p,
            r"D:\m",
            &[
                ex(r"D:\m\a\encarte.pdf", r"D:\m\a", "encarte"),
                ex(r"D:\m\ab\x.log", r"D:\m\ab", "log"),
            ],
        )
        .unwrap();
        // rever só "a" não apaga os extras de "ab"
        b.gravar_extras(p, r"D:\m\a", &[ex(r"D:\m\a\rip.cue", r"D:\m\a", "cue")])
            .unwrap();
        assert_eq!(
            b.extras_de(r"D:\m\a")
                .unwrap()
                .iter()
                .map(|e| e.tipo.as_str())
                .collect::<Vec<_>>(),
            ["cue"]
        );
        assert_eq!(b.extras_de(r"D:\m\ab").unwrap().len(), 1);
    }

    /// Quem recupera o banco depois de um pânico conta com isto: a gravação cortada no meio não fica.
    #[test]
    fn panico_no_meio_de_uma_gravacao_a_desfaz() {
        use core_model::trava::Trava as _;
        let m = std::sync::Arc::new(std::sync::Mutex::new(banco_com_tres().0));
        let m2 = m.clone();
        let r = std::thread::spawn(move || {
            let mut b = m2.lock().unwrap();
            let tx = b.conn.transaction().unwrap();
            tx.execute("DELETE FROM faixas", []).unwrap();
            panic!("no meio da gravação");
        });
        assert!(r.join().is_err());
        let mut b = m.trava();
        assert_eq!(b.linhas_colecao().unwrap().len(), 3);
        assert_eq!(b.definir_amada(&["D:\\m\\a\\01.flac".into()], true).unwrap(), 1);
    }
}
