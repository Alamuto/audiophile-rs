//! As estatísticas: o período escolhido, a conta feita fora da linha da interface e o que cada linha abre.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::rc::Rc;
use std::sync::Arc;

use core_library::colecao::{Colecao, TipoArtista};
use core_store::estatisticas::Contagem;
use engine::estatisticas::{Painel, Periodo};
use gpui_kit::{Context, ScrollHandle};

use crate::app::Casca;
use crate::mola::Mola;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcaoEstatisticas {
    Periodo(Periodo),
}

/// O que o clique numa linha faz.
#[derive(Debug, Clone, PartialEq)]
pub enum Destino {
    Artista,
    /// A chave do álbum na coleção.
    Album(String),
    Faixa(i64),
    /// Não está na coleção (o que veio do Spotify, ou saiu dela).
    Nenhum,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub nome: String,
    pub vezes: u32,
    pub ms: u64,
    pub capa: Option<String>,
    pub destino: Destino,
}

pub struct Vista {
    pub painel: Painel,
    pub artistas: Vec<Linha>,
    pub albuns: Vec<Linha>,
    pub faixas: Vec<Linha>,
}

/// O que, mudando, pede a conta de novo: o período, as reproduções novas, a coleção e a hora (o começo do
/// período anda com o relógio).
type Chave = (Periodo, u64, usize, i64);

#[derive(Default)]
pub struct EstatisticasUi {
    periodo: Periodo,
    pub vista: Option<Rc<Vista>>,
    pub falhou: bool,
    pub(crate) feita: Option<Chave>,
    contando: bool,
    versao: u64,
    pub rolagem: ScrollHandle,
}

fn montar(painel: Painel, c: Option<&Colecao>) -> Vista {
    let linha = |k: &Contagem, nome: Option<String>, capa, destino| Linha {
        nome: nome.unwrap_or_else(|| k.nome.clone()),
        vezes: k.vezes,
        ms: k.ms,
        capa,
        destino,
    };
    let artistas = painel
        .conta
        .artistas
        .iter()
        .map(|k| {
            let alvo = crate::telas::playlists::dobrar_busca(&k.nome);
            let tem = c.is_some_and(|c| {
                [TipoArtista::Album, TipoArtista::Faixa].into_iter().any(|t| {
                    c.artistas(t)
                        .iter()
                        .any(|a| crate::telas::playlists::dobrar_busca(&a.nome) == alvo)
                })
            });
            linha(k, None, None, if tem { Destino::Artista } else { Destino::Nenhum })
        })
        .collect();
    let albuns = painel
        .conta
        .albuns
        .iter()
        .map(|k| {
            // há discos diferentes com o mesmo nome ("Greatest Hits"): o mais tocado deles
            let a = c.and_then(|c| {
                c.albuns
                    .iter()
                    .filter(|a| a.titulo == k.chave)
                    .max_by_key(|a| a.tocadas)
            });
            match a {
                Some(a) => linha(k, None, a.capa.clone(), Destino::Album(a.chave.clone())),
                None => linha(k, None, None, Destino::Nenhum),
            }
        })
        .collect();
    let faixas = painel
        .conta
        .faixas
        .iter()
        .map(
            |k| match c.and_then(|c| c.faixas.iter().find(|f| f.caminho == k.chave)) {
                Some(f) => linha(
                    k,
                    Some(f.titulo_ou_arquivo().to_owned()),
                    f.capa.clone(),
                    Destino::Faixa(f.id),
                ),
                None => linha(k, None, None, Destino::Nenhum),
            },
        )
        .collect();
    Vista {
        artistas,
        albuns,
        faixas,
        painel,
    }
}

impl Casca {
    /// Uma reprodução entrou no histórico.
    pub fn estatisticas_mudaram(&mut self) {
        self.estatisticas.versao += 1;
    }

    pub fn executar_estatisticas(&mut self, a: AcaoEstatisticas, cx: &mut Context<Self>) {
        match a {
            AcaoEstatisticas::Periodo(p) => self.estatisticas.periodo = p,
        }
        cx.notify();
    }

    /// Refaz a conta se algo mudou. Chamado ao desenhar a tela; uma conta por vez.
    fn estatisticas_reler(&mut self, cx: &mut Context<Self>) {
        let colecao = self.colecao.clone();
        let e = &mut self.estatisticas;
        let chave: Chave = (
            e.periodo,
            e.versao,
            colecao.as_ref().map_or(0, |c| Arc::as_ptr(c) as usize),
            crate::telas::playlists::agora_s() / 3600,
        );
        if e.contando || e.feita == Some(chave) {
            return;
        }
        e.contando = true;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    let p = motor.estatisticas(chave.0, colecao.as_deref())?;
                    Ok::<_, engine::Erro>(montar(p, colecao.as_deref()))
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.estatisticas.contando = false;
                me.estatisticas.feita = Some(chave);
                me.estatisticas.falhou = r.is_err();
                if let Ok(v) = r {
                    me.estatisticas_animar(&v);
                    me.estatisticas.vista = Some(Rc::new(v));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// As barras crescem do zero na primeira vez e andam de um valor ao outro nas seguintes.
    fn estatisticas_animar(&mut self, v: &Vista) {
        let conta = &v.painel.conta;
        let vezes = |l: &[Linha]| l.iter().map(|x| x.vezes).collect::<Vec<u32>>();
        for (g, l) in [
            ("ar", vezes(&v.artistas)),
            ("al", vezes(&v.albuns)),
            ("fx", vezes(&v.faixas)),
            ("h", conta.por_hora.to_vec()),
            ("d", conta.por_dia.to_vec()),
        ] {
            let max = l.iter().copied().max().unwrap_or(0).max(1) as f32;
            for (i, x) in l.into_iter().enumerate() {
                let k = format!("est_{g}{i}");
                self.mola(&k, || Mola::de("smooth", 0.0));
                self.alvo(&k, "smooth", x as f32 / max);
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn k(chave: &str) -> Contagem {
        Contagem {
            nome: chave.into(),
            chave: chave.into(),
            vezes: 2,
            ms: 60_000,
        }
    }

    /// Sem coleção (ou com o que saiu dela), as linhas aparecem e não abrem nada.
    #[test]
    fn fora_da_colecao_aparece_sem_abrir() {
        let mut conta = core_store::estatisticas::contar(&[], std::iter::empty(), |_| 0, 5);
        conta.artistas = vec![k("A")];
        conta.albuns = vec![k("B")];
        conta.faixas = vec![k("C")];
        let v = montar(
            Painel {
                conta,
                celular_de_fora: false,
            },
            Some(&Colecao::default()),
        );
        for (l, nome) in [(&v.artistas, "A"), (&v.albuns, "B"), (&v.faixas, "C")] {
            assert_eq!((l[0].nome.as_str(), &l[0].destino), (nome, &Destino::Nenhum));
        }
    }
}
