//! No celular: as faixas do PC como linhas comuns de `faixas` (R11.4). O caminho delas é `pc:/<id>`, na pasta virtual
//! `pc:`, e por isso a busca, os artistas, as playlists, as contagens e a fila não precisam saber que elas são do PC.
//!
//! O arquivo que está no celular (baixado, ou do próprio usuário) é um atributo da faixa: enquanto o par existe, a
//! linha do arquivo fica escondida e o uso dela (vezes, "Amei", histórico, playlists, letra) mora na do PC. Se o par
//! acaba, o uso volta para o arquivo. Nada se perde nos dois sentidos.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, params};

use crate::{Banco, Faixa, Res, agora_s, gravar};

/// A pasta das faixas do PC, e a das que saíram da coleção dele (guardadas pelo histórico e pelas playlists).
pub const PASTA_PC: &str = "pc:";
pub const PASTA_SUMIU: &str = "pc:sumiu";
/// O começo do caminho de uma faixa do PC.
pub const PREFIXO: &str = "pc:/";

/// O caminho de uma faixa do PC pelo ID.
pub fn caminho_de(id: &str) -> String {
    format!("{PREFIXO}{id}")
}

/// O ID de um caminho `pc:/<id>`.
pub fn id_de(caminho: &str) -> Option<&str> {
    caminho.strip_prefix(PREFIXO)
}

/// Uma faixa do PC para gravar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Remota {
    pub id: String,
    /// O caminho nela é trocado por `pc:/<id>`.
    pub faixa: Faixa,
    pub amada: bool,
    pub adicionada_em: i64,
    /// O arquivo pronto, relativo à pasta da sincronização.
    pub rel: String,
    pub rev: String,
    pub chave: String,
    /// O celular toca o original.
    pub original: bool,
    /// Hash da foto do artista principal.
    pub foto: String,
}

/// O que se sabe de uma faixa do PC, para achar o par dela no celular.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinhaRemota {
    pub id: String,
    pub rel: String,
    pub rev: String,
    pub chave: String,
    pub duracao_ms: u64,
    pub local: Option<String>,
    pub proprio: bool,
    pub original: bool,
}

/// Um par achado: a faixa do PC e o arquivo deste celular. `proprio`: o arquivo não veio do PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Par {
    pub id: String,
    pub local: String,
    pub proprio: bool,
}

fn pasta(tx: &Transaction, caminho: &str, na_colecao: bool) -> Res<i64> {
    tx.execute(
        "INSERT OR IGNORE INTO pastas (caminho, na_colecao, adicionada_em) VALUES (?1, ?2, ?3)",
        params![caminho, na_colecao, agora_s()],
    )?;
    Ok(tx.query_row("SELECT id FROM pastas WHERE caminho = ?1", [caminho], |r| r.get(0))?)
}

/// Passa o uso de uma faixa para outra: vezes, notas, "Amei", histórico, playlists e letra guardada. A de origem fica
/// zerada, para uma segunda passagem não somar de novo. Devolve se a de origem era amada e a de destino não.
fn passar_uso(tx: &Transaction, de: &str, para: &str) -> Res<bool> {
    let antes: Option<(i64, bool)> = tx
        .prepare_cached("SELECT id, amada FROM faixas WHERE caminho = ?1")?
        .query_row([para], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)))
        .optional()?;
    let Some((id, ja_amada)) = antes else { return Ok(false) };
    let amou = tx
        .prepare_cached("SELECT amada FROM faixas WHERE caminho = ?1")?
        .query_row([de], |r| r.get::<_, i64>(0))
        .optional()?
        .unwrap_or(0)
        != 0;
    tx.prepare_cached(
        "UPDATE faixas SET
            tocada_vezes = faixas.tocada_vezes + o.tocada_vezes,
            pulada_vezes = faixas.pulada_vezes + o.pulada_vezes,
            tocada_em = max(faixas.tocada_em, o.tocada_em),
            amada = max(faixas.amada, o.amada),
            nota = CASE WHEN faixas.nota > 0 THEN faixas.nota ELSE o.nota END
           FROM faixas AS o WHERE faixas.caminho = ?2 AND o.caminho = ?1",
    )?
    .execute([de, para])?;
    tx.prepare_cached(
        "UPDATE faixas SET tocada_vezes = 0, pulada_vezes = 0, tocada_em = 0, amada = 0, nota = 0 WHERE caminho = ?1",
    )?
    .execute([de])?;
    tx.prepare_cached("UPDATE historico SET caminho = ?2, faixa_id = ?3 WHERE caminho = ?1")?
        .execute(params![de, para, id])?;
    tx.prepare_cached("UPDATE playlist_faixas SET caminho = ?2 WHERE caminho = ?1")?
        .execute([de, para])?;
    tx.prepare_cached("UPDATE OR IGNORE letras_online SET caminho = ?2 WHERE caminho = ?1")?
        .execute([de, para])?;
    tx.prepare_cached("UPDATE OR IGNORE letras_palavras SET caminho = ?2 WHERE caminho = ?1")?
        .execute([de, para])?;
    Ok(amou && !ja_amada)
}

/// O índice vai escolhido: sozinho, o SQLite prefere o do aparelho ou a tabela inteira, e no celular quase todas as
/// linhas são dele; as que faltam mandar são poucas.
pub(crate) const OUVIDAS_PARA_MANDAR: &str = "SELECT id, substr(caminho, 5), quando, tocado_ms
       FROM historico INDEXED BY historico_lastfm
      WHERE lastfm = 0 AND aparelho = 'celular' AND substr(caminho, 1, 4) = ?1 ORDER BY id LIMIT ?2";

impl Banco {
    /// Grava as faixas do PC que chegaram. O "Amei" é o do PC, menos nas de `minhas` (mudadas aqui e ainda não
    /// mandadas).
    pub fn remoto_gravar(&mut self, v: &[Remota], minhas: &HashSet<String>) -> Res<()> {
        let tx = self.conn.transaction()?;
        let p = pasta(&tx, PASTA_PC, true)?;
        for r in v {
            let mut f = r.faixa.clone();
            f.caminho = caminho_de(&r.id);
            gravar(&tx, p, &f)?;
            tx.prepare_cached("UPDATE faixas SET adicionada_em = ?2 WHERE caminho = ?1")?
                .execute(params![f.caminho, r.adicionada_em])?;
            if !minhas.contains(&r.id) {
                tx.prepare_cached("UPDATE faixas SET amada = ?2 WHERE caminho = ?1")?
                    .execute(params![f.caminho, r.amada])?;
            }
            tx.prepare_cached(
                "INSERT INTO remoto (id, rel, rev, chave, mapa, foto) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET rel = excluded.rel, rev = excluded.rev, chave = excluded.chave,
                    mapa = excluded.mapa, foto = excluded.foto",
            )?
            .execute(params![
                r.id,
                r.rel,
                r.rev,
                r.chave,
                if r.original { "o" } else { "" },
                r.foto
            ])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// As faixas do PC que estão na coleção dele.
    pub fn remoto_linhas(&self) -> Res<Vec<LinhaRemota>> {
        let mut st = self.conn.prepare(
            "SELECT r.id, r.rel, r.rev, r.chave, f.duracao_ms, r.local, r.proprio, r.mapa
               FROM remoto r JOIN faixas f ON f.caminho = ?1 || r.id JOIN pastas p ON p.id = f.pasta_id
              WHERE p.caminho = ?2 ORDER BY r.id",
        )?;
        let v = st
            .query_map([PREFIXO, PASTA_PC], |r| {
                Ok(LinhaRemota {
                    id: r.get(0)?,
                    rel: r.get(1)?,
                    rev: r.get(2)?,
                    chave: r.get(3)?,
                    duracao_ms: r.get::<_, i64>(4)? as u64,
                    local: r.get(5)?,
                    proprio: r.get::<_, i64>(6)? != 0,
                    original: r.get::<_, String>(7)? == "o",
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Estas saíram da coleção do PC. A que tem o arquivo aqui devolve o uso a ele; a que tem uma irmã na coleção (o
    /// PC trocou de banco) passa o uso a ela; as outras ficam guardadas fora da coleção.
    pub fn remoto_sumiram(&mut self, ids: &[String]) -> Res<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        let fora = pasta(&tx, PASTA_SUMIU, false)?;
        let dentro = pasta(&tx, PASTA_PC, true)?;
        for id in ids {
            tx.prepare_cached("UPDATE faixas SET pasta_id = ?2 WHERE caminho = ?1")?
                .execute(params![caminho_de(id), fora])?;
        }
        for id in ids {
            let c = caminho_de(id);
            let r: Option<(Option<String>, String)> = tx
                .prepare_cached("SELECT local, chave FROM remoto WHERE id = ?1")?
                .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            let Some((local, chave)) = r else { continue };
            if let Some(l) = local {
                passar_uso(&tx, &c, &l)?;
            } else if !chave.is_empty() {
                let irma: Option<String> = tx
                    .prepare_cached(
                        "SELECT f.caminho FROM remoto r JOIN faixas f ON f.caminho = ?1 || r.id
                          WHERE r.chave = ?2 AND f.pasta_id = ?3 LIMIT 1",
                    )?
                    .query_row(params![PREFIXO, chave, dentro], |r| r.get(0))
                    .optional()?;
                if let Some(i) = irma {
                    passar_uso(&tx, &c, &i)?;
                }
            }
            tx.prepare_cached("UPDATE remoto SET local = NULL, proprio = 0, rel = '' WHERE id = ?1")?
                .execute([id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Grava os pares novos (o uso do arquivo passa para a faixa) e desfaz os de `separar` (o arquivo saiu do celular:
    /// o uso já mora na faixa). Devolve as que viraram "Amei" por causa do arquivo, para contar ao PC.
    pub fn remoto_casar(&mut self, pares: &[Par], separar: &[String]) -> Res<Vec<String>> {
        let tx = self.conn.transaction()?;
        for id in separar {
            tx.prepare_cached("UPDATE remoto SET local = NULL, proprio = 0 WHERE id = ?1")?
                .execute([id])?;
        }
        let mut amadas = Vec::new();
        for p in pares {
            if passar_uso(&tx, &p.local, &caminho_de(&p.id))? {
                amadas.push(p.id.clone());
            }
            tx.prepare_cached("UPDATE remoto SET local = ?2, proprio = ?3 WHERE id = ?1")?
                .execute(params![p.id, p.local, p.proprio])?;
        }
        tx.commit()?;
        Ok(amadas)
    }

    /// Arquivo deste celular → (ID da faixa do PC, é do próprio usuário).
    pub fn remoto_locais(&self) -> Res<HashMap<String, (String, bool)>> {
        let mut st = self
            .conn
            .prepare("SELECT local, id, proprio FROM remoto WHERE local IS NOT NULL")?;
        let v = st
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get::<_, i64>(2)? != 0))))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Uma faixa do PC pelo ID.
    pub fn remoto_faixa(&self, id: &str) -> Res<Option<LinhaRemota>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT r.rel, r.rev, r.chave, f.duracao_ms, r.local, r.proprio, r.mapa
                   FROM remoto r JOIN faixas f ON f.caminho = ?1 || r.id WHERE r.id = ?2",
            )?
            .query_row([PREFIXO, id], |r| {
                Ok(LinhaRemota {
                    id: id.to_owned(),
                    rel: r.get(0)?,
                    rev: r.get(1)?,
                    chave: r.get(2)?,
                    duracao_ms: r.get::<_, i64>(3)? as u64,
                    local: r.get(4)?,
                    proprio: r.get::<_, i64>(5)? != 0,
                    original: r.get::<_, String>(6)? == "o",
                })
            })
            .optional()?)
    }

    /// O PC foi esquecido: o uso volta para os arquivos que existem aqui, e as faixas dele saem. As das playlists sem
    /// arquivo aqui saem delas também (não há mais de onde tocar).
    pub fn remoto_esquecer(&mut self) -> Res<()> {
        let locais = self.remoto_locais()?;
        let tx = self.conn.transaction()?;
        for (local, (id, _)) in &locais {
            passar_uso(&tx, &caminho_de(id), local)?;
        }
        tx.execute(
            "DELETE FROM faixas_busca WHERE rowid IN (SELECT id FROM faixas WHERE substr(caminho, 1, 4) = ?1)",
            [PREFIXO],
        )?;
        tx.execute("DELETE FROM faixas WHERE substr(caminho, 1, 4) = ?1", [PREFIXO])?;
        tx.execute(
            "DELETE FROM playlist_faixas WHERE substr(caminho, 1, 4) = ?1",
            [PREFIXO],
        )?;
        tx.execute("DELETE FROM pastas WHERE caminho IN (?1, ?2)", [PASTA_PC, PASTA_SUMIU])?;
        tx.execute("DELETE FROM remoto", [])?;
        tx.execute("DELETE FROM ajustes WHERE chave LIKE 'pc.%'", [])?;
        tx.commit()?;
        Ok(())
    }

    /// As reproduções daqui de faixas do PC que ele ainda não sabe: (linha, ID da faixa, começo, ms). A coluna
    /// `lastfm`, sem uso no celular, marca as mandadas.
    pub fn ouvidas_para_mandar(&self, limite: usize) -> Res<Vec<(i64, String, i64, u64)>> {
        let mut st = self.conn.prepare(OUVIDAS_PARA_MANDAR)?;
        let v = st
            .query_map(params![PREFIXO, limite as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn ouvidas_mandadas(&mut self, linhas: &[i64]) -> Res<()> {
        let tx = self.conn.transaction()?;
        for l in linhas {
            tx.prepare_cached("UPDATE historico SET lastfm = 1 WHERE id = ?1")?
                .execute([l])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Reproducao;

    fn faixa(titulo: &str, caminho: &str) -> Faixa {
        Faixa {
            caminho: caminho.into(),
            nome_arquivo: format!("{titulo}.opus"),
            titulo: titulo.into(),
            artistas: ";A;".into(),
            album: "D".into(),
            duracao_ms: 1000,
            leitura_ok: true,
            ..Default::default()
        }
    }

    fn remota(id: &str, titulo: &str) -> Remota {
        Remota {
            id: id.into(),
            faixa: faixa(titulo, ""),
            rel: format!("A/D/{titulo}.opus"),
            chave: titulo.into(),
            adicionada_em: 5,
            ..Default::default()
        }
    }

    fn vezes(b: &Banco, c: &str) -> (u32, bool) {
        b.linhas_colecao()
            .unwrap()
            .into_iter()
            .find(|l| l.caminho == c)
            .map(|l| (l.tocada_vezes, l.amada))
            .unwrap()
    }

    fn banco_com_local() -> Banco {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("/m").unwrap();
        b.gravar_faixas(p, &[faixa("um", "/m/A/D/um.opus")]).unwrap();
        b.contar_reproducao("/m/A/D/um.opus", 10).unwrap();
        b.definir_amada(&["/m/A/D/um.opus".into()], true).unwrap();
        b.registrar_reproducao(&Reproducao {
            caminho: "/m/A/D/um.opus".into(),
            titulo: "um".into(),
            quando: 10,
            tocado_ms: 900,
            aparelho: "celular".into(),
            ..Default::default()
        })
        .unwrap();
        let l = b.criar_playlist("L", None, "").unwrap();
        b.definir_faixas_da_playlist(l, &["/m/A/D/um.opus".into()]).unwrap();
        b
    }

    fn par(id: &str) -> Par {
        Par {
            id: id.into(),
            local: "/m/A/D/um.opus".into(),
            proprio: false,
        }
    }

    #[test]
    fn o_uso_vai_com_o_par_e_volta_quando_ele_acaba() {
        let mut b = banco_com_local();
        b.remoto_gravar(&[remota("1", "um"), remota("2", "dois")], &HashSet::new())
            .unwrap();
        assert_eq!(b.remoto_casar(&[par("1")], &[]).unwrap(), vec!["1".to_owned()]);
        assert_eq!(vezes(&b, "pc:/1"), (1, true));
        assert_eq!(b.playlists().unwrap().len(), 1);
        let l = b.playlists().unwrap()[0].id;
        assert_eq!(b.faixas_da_playlist(l).unwrap(), vec!["pc:/1".to_owned()]);
        let o = b.ouvidas_para_mandar(10).unwrap();
        assert_eq!((o.len(), o[0].1.as_str(), o[0].2), (1, "1", 10));
        b.ouvidas_mandadas(&[o[0].0]).unwrap();
        assert!(b.ouvidas_para_mandar(10).unwrap().is_empty());
        // casar de novo não soma de novo, e o catálogo do PC não apaga as vezes daqui
        b.remoto_casar(&[par("1")], &[]).unwrap();
        b.remoto_gravar(&[remota("1", "um")], &HashSet::from(["1".to_owned()]))
            .unwrap();
        assert_eq!(vezes(&b, "pc:/1"), (1, true));
        // o PC desmarcou o "Amei"
        b.remoto_gravar(&[remota("1", "um")], &HashSet::new()).unwrap();
        assert_eq!(vezes(&b, "pc:/1"), (1, false));
        // o arquivo sai do celular: a faixa e o uso ficam
        b.remoto_casar(&[], &["1".into()]).unwrap();
        assert!(b.remoto_locais().unwrap().is_empty());
        assert_eq!(vezes(&b, "pc:/1").0, 1);
        // casa outra vez e sai da coleção do PC: o uso volta para o arquivo
        b.remoto_casar(&[par("1")], &[]).unwrap();
        b.remoto_sumiram(&["1".into(), "2".into()]).unwrap();
        assert_eq!(vezes(&b, "/m/A/D/um.opus").0, 1);
        assert_eq!(b.faixas_da_playlist(l).unwrap(), vec!["/m/A/D/um.opus".to_owned()]);
        assert!(b.remoto_linhas().unwrap().is_empty() && b.linhas_colecao().unwrap().len() == 1);
    }

    #[test]
    fn outro_banco_no_pc_nao_perde_o_uso() {
        let mut b = Banco::em_memoria().unwrap();
        b.remoto_gravar(&[remota("1", "um")], &HashSet::new()).unwrap();
        b.contar_reproducao("pc:/1", 10).unwrap();
        // a mesma música com outro ID
        b.remoto_gravar(&[remota("9", "um")], &HashSet::new()).unwrap();
        b.remoto_sumiram(&["1".into()]).unwrap();
        assert_eq!(vezes(&b, "pc:/9").0, 1);
        // a que volta com o ID de antes volta à coleção
        b.remoto_gravar(&[remota("1", "um")], &HashSet::new()).unwrap();
        assert_eq!(b.remoto_linhas().unwrap().len(), 2);
    }

    #[test]
    fn esquecer_o_pc_devolve_tudo_aos_arquivos() {
        let mut b = banco_com_local();
        b.remoto_gravar(&[remota("1", "um"), remota("2", "dois")], &HashSet::new())
            .unwrap();
        b.remoto_casar(&[par("1")], &[]).unwrap();
        b.definir_ajuste("pc.versao", "3").unwrap();
        b.remoto_esquecer().unwrap();
        let l = b.linhas_colecao().unwrap();
        assert_eq!((l.len(), l[0].tocada_vezes, l[0].amada), (1, 1, true));
        assert_eq!(b.historico(10).unwrap()[0].caminho, "/m/A/D/um.opus");
        assert_eq!(b.ajuste("pc.versao").unwrap(), None);
        assert!(b.buscar("dois", 10).unwrap().is_empty());
    }
}
