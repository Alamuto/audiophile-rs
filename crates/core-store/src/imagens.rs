//! A capa de cada álbum (a que a pessoa escolheu, a oficial baixada) e a foto escolhida de cada artista.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use crate::{Banco, Capa, Res};

/// O que se guarda de um álbum, além das capas das faixas dele. Vazios: não há.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapaDoAlbum {
    pub escolhida: String,
    pub online: String,
    /// Quando a oficial foi procurada pela última vez (segundos).
    pub tentada: i64,
}

/// Uma imagem da pasta de capas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinhaCapa {
    pub assinatura: String,
    pub largura: u32,
    pub altura: u32,
}

impl Banco {
    pub fn capas_dos_albuns(&self) -> Res<HashMap<String, CapaDoAlbum>> {
        let mut st = self
            .conn
            .prepare("SELECT chave, escolhida, online, tentada FROM capas_album")?;
        let v = st
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    CapaDoAlbum {
                        escolhida: r.get(1)?,
                        online: r.get(2)?,
                        tentada: r.get(3)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn linhas_de_capas(&self) -> Res<HashMap<String, LinhaCapa>> {
        let mut st = self
            .conn
            .prepare("SELECT hash, assinatura, largura, altura FROM capas")?;
        let v = st
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    LinhaCapa {
                        assinatura: r.get(1)?,
                        largura: r.get(2)?,
                        altura: r.get(3)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn gravar_assinaturas(&mut self, v: &[(String, String)]) -> Res<()> {
        let tx = self.conn.transaction()?;
        for (hash, a) in v {
            tx.prepare_cached("UPDATE capas SET assinatura = ?2 WHERE hash = ?1")?
                .execute([hash, a])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn guardar_capa(&self, c: &Capa) -> Res<()> {
        self.conn.execute(
            "INSERT INTO capas (hash, mime, largura, altura, bytes) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(hash) DO NOTHING",
            params![c.hash, c.mime, c.largura, c.altura, c.bytes as i64],
        )?;
        Ok(())
    }

    /// A capa que a pessoa escolheu para o álbum; `None` volta ao automático.
    pub fn escolher_capa_do_album(&self, chave: &str, c: Option<&Capa>) -> Res<()> {
        if let Some(c) = c {
            self.guardar_capa(c)?;
        }
        self.conn.execute(
            "INSERT INTO capas_album (chave, escolhida) VALUES (?1, ?2)
             ON CONFLICT(chave) DO UPDATE SET escolhida = excluded.escolhida",
            params![chave, c.map_or("", |c| c.hash.as_str())],
        )?;
        Ok(())
    }

    /// O resultado da busca da capa oficial (`None`: não achou; a que já havia fica).
    pub fn gravar_capa_oficial(&self, chave: &str, c: Option<&Capa>, quando: i64) -> Res<()> {
        if let Some(c) = c {
            self.guardar_capa(c)?;
        }
        self.conn.execute(
            "INSERT INTO capas_album (chave, online, tentada) VALUES (?1, ?2, ?3)
             ON CONFLICT(chave) DO UPDATE SET tentada = excluded.tentada,
                online = CASE WHEN excluded.online = '' THEN capas_album.online ELSE excluded.online END",
            params![chave, c.map_or("", |c| c.hash.as_str()), quando],
        )?;
        Ok(())
    }

    /// Acerta a capa que cada faixa mostra (as que não estão no mapa mostram a do arquivo). Devolve quantas mudaram.
    pub fn acertar_capas_vistas(&mut self, vistas: &HashMap<i64, String>) -> Res<usize> {
        let antes: HashMap<i64, String> = self
            .conn
            .prepare("SELECT id, capa_vista FROM faixas WHERE capa_vista IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        if antes == *vistas {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare("UPDATE faixas SET capa_vista = ?2 WHERE id = ?1")?;
            for id in antes.keys().filter(|id| !vistas.contains_key(id)) {
                n += st.execute(params![id, None::<String>])?;
            }
            for (id, c) in vistas.iter().filter(|(id, c)| antes.get(id) != Some(c)) {
                n += st.execute(params![id, c])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// As capas dos álbuns com mais de uma imagem que ainda não têm assinatura.
    pub fn capas_a_comparar(&self) -> Res<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT DISTINCT c.hash FROM capas c JOIN faixas f ON f.capa = c.hash
              WHERE c.assinatura = '' AND f.chave_album IN (
                    SELECT chave_album FROM faixas WHERE capa IS NOT NULL
                     GROUP BY chave_album HAVING COUNT(DISTINCT capa) > 1)",
        )?;
        let v = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// (caminho, capa do arquivo, ID do lançamento no MusicBrainz) das faixas.
    pub fn capas_das_faixas(&self, ids: &[i64]) -> Res<Vec<(String, Option<String>, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT caminho, capa, mb_lancamento FROM faixas WHERE id = ?1")?;
        let mut v = Vec::with_capacity(ids.len());
        for id in ids {
            let linha = st.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)));
            v.extend(linha.optional()?);
        }
        Ok(v)
    }

    /// A foto que o app achou sozinho (arquivo, crédito), haja ou não uma escolhida.
    pub fn foto_automatica(&self, chave: &str) -> Res<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT imagem, imagem_credito FROM artistas_info WHERE chave = ?1",
                [chave],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    pub fn foto_escolhida(&self, chave: &str) -> Res<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM fotos_artista WHERE chave = ?1 AND imagem <> '')",
            [chave],
            |r| r.get(0),
        )?)
    }

    /// A foto que a pessoa escolheu (arquivo da pasta de artistas e crédito); vazia volta à automática.
    pub fn escolher_foto_do_artista(&self, chave: &str, imagem: &str, credito: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO fotos_artista (chave, imagem, credito) VALUES (?1, ?2, ?3)
             ON CONFLICT(chave) DO UPDATE SET imagem = excluded.imagem, credito = excluded.credito",
            [chave, imagem, credito],
        )?;
        Ok(())
    }

    /// chave do artista → (hash da foto quadrada, arquivo de onde ela saiu).
    pub fn minis_dos_artistas(&self) -> Res<HashMap<String, (String, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT chave, mini, mini_de FROM fotos_artista WHERE mini <> ''")?;
        let v = st
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    pub fn gravar_mini_do_artista(&self, chave: &str, mini: &str, de: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO fotos_artista (chave, mini, mini_de) VALUES (?1, ?2, ?3)
             ON CONFLICT(chave) DO UPDATE SET mini = excluded.mini, mini_de = excluded.mini_de",
            [chave, mini, de],
        )?;
        Ok(())
    }

    /// No celular: nome do artista principal (o do álbum, ou o da faixa), ainda delimitado → hash da foto.
    pub fn remoto_fotos(&self) -> Res<Vec<(String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT DISTINCT CASE WHEN f.artistas_album <> '' THEN f.artistas_album ELSE f.artistas END, r.foto
               FROM remoto r JOIN faixas f ON f.caminho = ?1 || r.id WHERE r.foto <> ''",
        )?;
        let v = st
            .query_map([crate::remoto::PREFIXO], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Faixa;

    fn capa(h: &str) -> Capa {
        Capa {
            hash: h.into(),
            mime: "image/jpeg".into(),
            largura: 500,
            altura: 500,
            bytes: 1,
        }
    }

    #[test]
    fn a_escolha_e_a_oficial_nao_se_atropelam_nem_somem_na_limpeza() {
        let mut b = Banco::em_memoria().unwrap();
        b.gravar_capa_oficial("k", Some(&capa("of")), 10).unwrap();
        b.escolher_capa_do_album("k", Some(&capa("es"))).unwrap();
        b.gravar_capa_oficial("k", None, 20).unwrap();
        // apagar faixas limpa as capas sem uso, mas não estas
        b.remover_da_colecao(&["nada".to_owned()], 0).unwrap();
        assert_eq!(b.linhas_de_capas().unwrap().len(), 2);
        let c = b.capas_dos_albuns().unwrap()["k"].clone();
        assert_eq!((c.escolhida.as_str(), c.online.as_str(), c.tentada), ("es", "of", 20));
        b.escolher_capa_do_album("k", None).unwrap();
        assert_eq!(b.capas_dos_albuns().unwrap()["k"].escolhida, "");
    }

    #[test]
    fn a_capa_vista_vale_onde_a_faixa_aparece_e_a_do_arquivo_fica() {
        let mut b = Banco::em_memoria().unwrap();
        let p = b.adicionar_pasta("D:/m").unwrap();
        b.gravar_faixas(
            p,
            &[Faixa {
                caminho: "D:/m/a.flac".into(),
                leitura_ok: true,
                capa: Some(capa("do_arquivo")),
                ..Default::default()
            }],
        )
        .unwrap();
        let id = b.linhas_colecao().unwrap()[0].id;
        let v = HashMap::from([(id, "certa".to_owned())]);
        assert_eq!(b.acertar_capas_vistas(&v).unwrap(), 1);
        assert_eq!(b.acertar_capas_vistas(&v).unwrap(), 0, "sem mudança não grava");
        assert_eq!(b.faixas_do_pc().unwrap()[0].capa.as_deref(), Some("certa"));
        assert_eq!(b.linhas_colecao().unwrap()[0].capa.as_deref(), Some("do_arquivo"));
        assert_eq!(b.acertar_capas_vistas(&HashMap::new()).unwrap(), 1);
        assert_eq!(b.faixas_do_pc().unwrap()[0].capa.as_deref(), Some("do_arquivo"));
    }

    #[test]
    fn a_foto_escolhida_sobrevive_a_uma_busca_nova() {
        let b = Banco::em_memoria().unwrap();
        let mut a = crate::servicos::ArtistaInfo {
            chave: "x".into(),
            nome: "X".into(),
            imagem: "auto.jpg".into(),
            achou: true,
            ..Default::default()
        };
        b.gravar_artista_info(&a).unwrap();
        b.escolher_foto_do_artista("x", "minha.jpg", "").unwrap();
        a.imagem = "outra.jpg".into();
        b.gravar_artista_info(&a).unwrap();
        assert_eq!(b.artista_info("x").unwrap().unwrap().imagem, "minha.jpg");
        assert_eq!(b.artistas_info().unwrap()[0].imagem, "minha.jpg");
        // sem dados na internet, a foto da pessoa aparece do mesmo jeito
        b.escolher_foto_do_artista("so_meu", "s.jpg", "").unwrap();
        assert_eq!(b.artista_info("so_meu").unwrap().unwrap().imagem, "s.jpg");
        b.escolher_foto_do_artista("x", "", "").unwrap();
        assert_eq!(b.artista_info("x").unwrap().unwrap().imagem, "outra.jpg");
    }
}
