//! O que o banco prova para o tutorial: música baixada pelo app que já tocou, e aparelho que já sincronizou.

use std::collections::HashMap;

use rusqlite::params;

use crate::migracao::chave_caminho;
use crate::{Banco, Res};

/// Os downloads feitos pelo app que já chegaram à coleção.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Baixadas {
    /// Pedidos da rede que já têm pasta na coleção.
    pub pedidos: usize,
    /// Uma delas já tocou (no PC ou num aparelho) depois de baixada.
    pub tocou: bool,
    /// Uma faixa do pedido mais recente, para tocar agora (id em `faixas`).
    pub uma: Option<i64>,
}

/// A coleção, para o tutorial: quantas faixas, uma para tocar agora, e se alguma já tocou.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Colecao {
    pub faixas: usize,
    /// A primeira faixa do primeiro disco (id em `faixas`).
    pub uma: Option<i64>,
    /// Alguma faixa já tocou, no PC ou num aparelho.
    pub tocou: bool,
}

/// Quantos pedidos olhar: os mais recentes bastam para saber se algo tocou.
const OLHAR: i64 = 500;

impl Banco {
    /// Só conta o que veio da rede: pasta que a pessoa já tinha (vigia, linha de comando) fica de fora.
    pub fn baixadas_pelo_app(&self) -> Res<Baixadas> {
        let mut st = self.conn.prepare(
            "SELECT tipo, pasta_album, arquivos, criado FROM pedidos
             WHERE pasta_album IS NOT NULL AND pasta_album <> ''
               AND (origem = 'soulseek' OR consulta IS NOT NULL OR candidato NOT IN ('', '{}'))
             ORDER BY criado DESC LIMIT ?1",
        )?;
        let pedidos = st
            .query_map([OLHAR], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? / 1000,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut r = Baixadas {
            pedidos: pedidos.len(),
            ..Default::default()
        };
        if pedidos.is_empty() {
            return Ok(r);
        }
        // arquivo ou pasta → quando foi pedido (o mais antigo vale)
        let mut alvos: HashMap<String, i64> = HashMap::new();
        for (tipo, pasta, arquivos, criado) in &pedidos {
            let soltos: Vec<String> = if tipo == "faixas" {
                serde_json::from_str(arquivos).unwrap_or_default()
            } else {
                Vec::new()
            };
            // faixas soltas numa pasta que já existia: só elas contam, não a pasta toda
            let nomes = if soltos.is_empty() { vec![pasta.clone()] } else { soltos };
            for n in nomes {
                let e = alvos.entry(chave_caminho(&n)).or_insert(*criado);
                *e = (*e).min(*criado);
            }
        }
        let pedida = |caminho: &str| -> Option<i64> {
            let c = chave_caminho(caminho);
            let mut t = c.as_str();
            loop {
                if let Some(q) = alvos.get(t) {
                    return Some(*q);
                }
                t = &t[..t.rfind(['/', '\\'])?];
            }
        };
        let mut st = self.conn.prepare(
            "SELECT caminho, tocada_em FROM faixas WHERE tocada_em > 0
             UNION ALL SELECT caminho, ultima FROM aparelho_tocadas WHERE vezes > 0",
        )?;
        let mut linhas = st.query([])?;
        while let Some(l) = linhas.next()? {
            let (c, quando): (String, i64) = (l.get(0)?, l.get(1)?);
            if pedida(&c).is_some_and(|q| quando >= q) {
                r.tocou = true;
                break;
            }
        }
        if !r.tocou {
            let mut st = self.conn.prepare("SELECT id, caminho FROM faixas ORDER BY id DESC")?;
            let mut linhas = st.query([])?;
            while let Some(l) = linhas.next()? {
                let c: String = l.get(1)?;
                if pedida(&c).is_some() {
                    r.uma = Some(l.get(0)?);
                    break;
                }
            }
        }
        Ok(r)
    }

    pub fn guia_colecao(&self) -> Res<Colecao> {
        let faixas: i64 = self.conn.query_row("SELECT COUNT(*) FROM faixas", [], |r| r.get(0))?;
        let uma: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM faixas ORDER BY artistas_album, album, disco_numero, faixa_numero, nome_arquivo LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok();
        let tocou: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM faixas WHERE tocada_em > 0)
                 OR EXISTS(SELECT 1 FROM aparelho_tocadas WHERE vezes > 0)",
            [],
            |r| r.get(0),
        )?;
        Ok(Colecao {
            faixas: faixas as usize,
            uma,
            tocou,
        })
    }

    /// Aparelhos permitidos: (quantos, quantos já terminaram uma sincronização com músicas).
    pub fn aparelhos_sincronizados(&self) -> Res<(usize, usize)> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*), COUNT(rodada) FROM aparelhos WHERE estado = 'permitido'",
            params![],
            |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)),
        )?)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Faixa;
    use crate::esteira::{Alteracao, NovoPedido};

    fn faixa(b: &mut Banco, caminho: &str) {
        let p = b.adicionar_pasta("D:\\m").unwrap();
        b.gravar_faixas(
            p,
            &[Faixa {
                caminho: caminho.into(),
                nome_arquivo: "x.flac".into(),
                titulo: caminho.into(),
                leitura_ok: true,
                ..Default::default()
            }],
        )
        .unwrap();
    }

    fn pedido(b: &mut Banco, tipo: &str, origem: &str, pasta: &str, arquivos: &str) -> i64 {
        let (p, _) = b
            .criar_pedido(&NovoPedido {
                tipo,
                origem,
                estado: "pronto",
                titulo: pasta,
                arquivos,
                ..Default::default()
            })
            .unwrap();
        b.alterar_pedido(
            &p.id,
            &Alteracao {
                pasta_album: Some(Some(pasta)),
                ..Default::default()
            },
        )
        .unwrap();
        p.criado / 1000
    }

    #[test]
    fn so_conta_o_que_o_app_baixou_e_tocou_depois() {
        let mut b = Banco::em_memoria().unwrap();
        faixa(&mut b, "D:\\m\\Meu\\1.flac");
        faixa(&mut b, "D:\\m\\Novo\\CD 1\\1.flac");
        b.contar_reproducao("D:\\m\\Meu\\1.flac", 4_000_000_000).unwrap();
        assert_eq!(b.baixadas_pelo_app().unwrap(), Baixadas::default());
        // pasta que a pessoa já tinha, posta à mão na esteira
        pedido(&mut b, "pasta", "manual", "D:\\m\\Meu", "[]");
        assert_eq!(b.baixadas_pelo_app().unwrap().pedidos, 0);

        // a mesma pasta escrita de outro jeito
        let pasta = if core_model::chaves::CAIXA_NAO_CONTA {
            "d:/m/novo"
        } else {
            "D:/m/Novo"
        };
        let quando = pedido(&mut b, "pasta", "soulseek", pasta, "[]");
        let r = b.baixadas_pelo_app().unwrap();
        assert_eq!((r.pedidos, r.tocou), (1, false));
        assert!(r.uma.is_some());
        // tocada antes do pedido (a cópia antiga): não prova nada
        b.contar_reproducao("D:\\m\\Novo\\CD 1\\1.flac", quando - 10).unwrap();
        assert!(!b.baixadas_pelo_app().unwrap().tocou);
        b.contar_reproducao("D:\\m\\Novo\\CD 1\\1.flac", quando + 5).unwrap();
        assert!(b.baixadas_pelo_app().unwrap().tocou);
    }

    #[test]
    fn faixa_solta_nao_leva_a_pasta_junto() {
        let mut b = Banco::em_memoria().unwrap();
        faixa(&mut b, "D:\\m\\A\\antiga.flac");
        faixa(&mut b, "D:\\m\\A\\nova.flac");
        let q = pedido(&mut b, "faixas", "soulseek", "D:\\m\\A", r#"["D:\\m\\A\\nova.flac"]"#);
        b.contar_reproducao("D:\\m\\A\\antiga.flac", q + 5).unwrap();
        assert!(!b.baixadas_pelo_app().unwrap().tocou);
        b.contar_reproducao("D:\\m\\A\\nova.flac", q + 5).unwrap();
        assert!(b.baixadas_pelo_app().unwrap().tocou);
    }

    #[test]
    fn celular_conta_so_com_a_rodada_inteira() {
        let mut b = Banco::em_memoria().unwrap();
        let um = |c: &str| vec![(c.to_owned(), "h".to_owned())];
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (0, 0));
        b.aparelho_parear("k", "Celular", "celular", "pendente", "").unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (0, 0));
        b.aparelho_estado("k", "permitido").unwrap();
        // a primeira música chegou, a rodada ainda não acabou
        b.sync_entregues_marcar("k", &um("A/1.opus"), false).unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (1, 0));
        // rodada sem nada para mandar
        b.sync_entregues_marcar("k", &[], true).unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (1, 0));
        // só os arquivos internos e uma playlist: ainda não chegou música
        let interno = [um(".audiofilo/biblioteca.json"), um("Playlists/Amei.m3u8")].concat();
        b.sync_entregues_marcar("k", &interno, true).unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (1, 0));
        b.sync_entregues_marcar("k", &um("A/1.opus"), true).unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (1, 1));
        // uma rodada vazia depois não apaga a que deu certo; revogar, sim, tira o aparelho da conta
        b.sync_entregues_marcar("k", &[], true).unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (1, 1));
        b.aparelho_estado("k", "revogado").unwrap();
        assert_eq!(b.aparelhos_sincronizados().unwrap(), (0, 0));
    }
}
