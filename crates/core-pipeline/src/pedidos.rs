//! Pedidos com tipos: o estado como [`Estado`], listas e laudos como JSON de verdade, e a regra das
//! transições aplicada antes de gravar.

use std::path::{Path, PathBuf};

use core_store::Banco;
use core_store::esteira::{Alteracao, Mudanca, NovoPedido, PedidoSalvo};
use serde_json::Value;

use crate::estados::{Estado, TransicaoInvalida};

#[derive(Debug, thiserror::Error)]
pub enum ErroPedido {
    #[error(transparent)]
    Banco(#[from] core_store::Erro),
    #[error(transparent)]
    Transicao(#[from] TransicaoInvalida),
    #[error("pedido não encontrado: {0}")]
    NaoExiste(String),
    #[error("estado desconhecido no banco: {0}")]
    EstadoDesconhecido(String),
}

pub type Res<T> = Result<T, ErroPedido>;

/// Pasta inteira (um álbum) ou faixas soltas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Pasta,
    Faixas,
}

impl Tipo {
    pub fn chave(self) -> &'static str {
        match self {
            Tipo::Pasta => "pasta",
            Tipo::Faixas => "faixas",
        }
    }
}

/// Um pedido da esteira.
#[derive(Debug, Clone, PartialEq)]
pub struct Pedido {
    pub id: String,
    pub tipo: Tipo,
    pub origem: String,
    pub estado: Estado,
    pub titulo: String,
    pub pasta_fonte: Option<PathBuf>,
    pub pasta_album: Option<PathBuf>,
    /// Destino decidido antes de renomear a pasta montada (retomar sem duplicar).
    pub destino: Option<PathBuf>,
    pub arquivos: Vec<PathBuf>,
    pub saidas: Vec<PathBuf>,
    pub laudo: Value,
    pub erro: String,
    pub tentativas: u32,
    pub consulta: Option<String>,
    pub candidato: Value,
    pub criado: i64,
    pub atualizado: i64,
}

impl Pedido {
    /// O id como número, para o contrato com o celular (`Event::RequestChanged`).
    pub fn id_numerico(&self) -> u64 {
        u64::from_str_radix(&self.id, 16).unwrap_or(0)
    }

    /// Converte o que o banco guardou.
    pub fn de(s: PedidoSalvo) -> Res<Self> {
        let estado = Estado::da_chave(&s.estado).ok_or_else(|| ErroPedido::EstadoDesconhecido(s.estado.clone()))?;
        let lista = |t: &str| -> Vec<PathBuf> {
            serde_json::from_str::<Vec<String>>(t)
                .unwrap_or_default()
                .into_iter()
                .map(PathBuf::from)
                .collect()
        };
        Ok(Pedido {
            tipo: if s.tipo == "faixas" { Tipo::Faixas } else { Tipo::Pasta },
            estado,
            pasta_fonte: s.pasta_fonte.map(PathBuf::from),
            pasta_album: s.pasta_album.map(PathBuf::from),
            destino: s.destino.map(PathBuf::from),
            arquivos: lista(&s.arquivos),
            saidas: lista(&s.saidas),
            laudo: serde_json::from_str(&s.laudo).unwrap_or(Value::Null),
            candidato: serde_json::from_str(&s.candidato).unwrap_or(Value::Null),
            id: s.id,
            origem: s.origem,
            titulo: s.titulo,
            erro: s.erro,
            tentativas: s.tentativas,
            consulta: s.consulta,
            criado: s.criado,
            atualizado: s.atualizado,
        })
    }
}

/// Um evento da linha do tempo.
#[derive(Debug, Clone, PartialEq)]
pub struct Evento {
    pub quando: i64,
    pub de: Option<Estado>,
    pub para: Estado,
    pub motivo: String,
    pub dados: Value,
}

/// Quem quer saber de cada mudança (a interface, as notificações).
pub type Ouvinte = Box<dyn Fn(&Pedido, Option<Estado>) + Send>;

/// O que entra num pedido novo.
#[derive(Debug, Clone)]
pub struct Novo<'a> {
    pub tipo: Tipo,
    pub origem: &'a str,
    pub titulo: &'a str,
    pub estado: Estado,
    pub pasta_fonte: Option<&'a Path>,
    pub arquivos: &'a [PathBuf],
    pub consulta: Option<&'a str>,
    pub chave_idem: Option<&'a str>,
    pub motivo: &'a str,
}

impl<'a> Novo<'a> {
    pub fn pasta(origem: &'a str, titulo: &'a str, pasta: &'a Path) -> Self {
        Novo {
            tipo: Tipo::Pasta,
            origem,
            titulo,
            estado: Estado::Novo,
            pasta_fonte: Some(pasta),
            arquivos: &[],
            consulta: None,
            chave_idem: None,
            motivo: "",
        }
    }
}

fn caminhos_json(v: &[PathBuf]) -> String {
    serde_json::to_string(&v.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}

/// Os pedidos, sobre uma conexão própria com o banco da biblioteca.
pub struct Pedidos {
    banco: Banco,
    ouvintes: Vec<Ouvinte>,
}

impl Pedidos {
    pub fn new(banco: Banco) -> Self {
        Pedidos {
            banco,
            ouvintes: Vec::new(),
        }
    }

    pub fn banco(&self) -> &Banco {
        &self.banco
    }

    pub fn ouvir(&mut self, o: Ouvinte) {
        self.ouvintes.push(o);
    }

    fn avisar(&self, p: &Pedido, de: Option<Estado>) {
        for o in &self.ouvintes {
            o(p, de);
        }
    }

    pub fn criar(&mut self, n: &Novo<'_>) -> Res<Pedido> {
        let fonte = n.pasta_fonte.map(|p| p.to_string_lossy().into_owned());
        let arquivos = caminhos_json(n.arquivos);
        let (s, criou) = self.banco.criar_pedido(&NovoPedido {
            tipo: n.tipo.chave(),
            origem: n.origem,
            estado: n.estado.chave(),
            titulo: n.titulo,
            pasta_fonte: fonte.as_deref(),
            arquivos: &arquivos,
            consulta: n.consulta,
            candidato: "",
            chave_idem: n.chave_idem,
            motivo: n.motivo,
        })?;
        let p = Pedido::de(s)?;
        if criou {
            self.avisar(&p, None);
        }
        Ok(p)
    }

    pub fn obter(&self, id: &str) -> Res<Option<Pedido>> {
        self.banco.pedido(id)?.map(Pedido::de).transpose()
    }

    fn exigir(&self, id: &str) -> Res<Pedido> {
        self.obter(id)?.ok_or_else(|| ErroPedido::NaoExiste(id.into()))
    }

    /// Nos estados dados (todos, se vazio), os mais recentes primeiro.
    pub fn listar(&self, estados: &[Estado], limite: usize) -> Res<Vec<Pedido>> {
        let chaves: Vec<&str> = estados.iter().map(|e| e.chave()).collect();
        self.banco
            .pedidos(&chaves, limite)?
            .into_iter()
            .map(Pedido::de)
            .collect()
    }

    /// Os que estavam no meio do caminho quando o app fechou, mais antigos primeiro.
    pub fn retomaveis(&self) -> Res<Vec<Pedido>> {
        let estados: Vec<Estado> = Estado::TODOS.into_iter().filter(|e| e.retomavel()).collect();
        let mut v = self.listar(&estados, 100_000)?;
        v.sort_by_key(|p| p.criado);
        Ok(v)
    }

    /// Pedido não terminado para esta pasta.
    pub fn ativo_para(&self, pasta: &Path) -> Res<Option<Pedido>> {
        for s in self.banco.pedidos_da_pasta(&pasta.to_string_lossy())? {
            let p = Pedido::de(s)?;
            if !p.estado.terminal() {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }

    /// Esta pasta já passou pela esteira alguma vez.
    pub fn ja_passou(&self, pasta: &Path) -> Res<bool> {
        Ok(!self.banco.pedidos_da_pasta(&pasta.to_string_lossy())?.is_empty())
    }

    /// Muda o estado (se a transição valer) e grava o evento.
    pub fn mover(&mut self, id: &str, para: Estado, motivo: &str) -> Res<Pedido> {
        self.mover_com(id, para, motivo, &Value::Null, None)
    }

    pub fn mover_com(
        &mut self,
        id: &str,
        para: Estado,
        motivo: &str,
        dados: &Value,
        erro: Option<&str>,
    ) -> Res<Pedido> {
        let dados = if dados.is_null() {
            String::new()
        } else {
            dados.to_string()
        };
        let mut de_estado = None;
        let r = self
            .banco
            .mover_pedido(id, para.chave(), motivo, &dados, erro, Estado::Erro.chave(), |atual| {
                de_estado = Estado::da_chave(atual);
                de_estado.is_some_and(|d| d.pode_ir(para))
            })?;
        match r {
            Mudanca::NaoExiste => Err(ErroPedido::NaoExiste(id.into())),
            Mudanca::Recusada(atual) => Err(match Estado::da_chave(&atual) {
                Some(de) => TransicaoInvalida { de, para }.into(),
                None => ErroPedido::EstadoDesconhecido(atual),
            }),
            Mudanca::Feita(_) => {
                let p = self.exigir(id)?;
                self.avisar(&p, de_estado);
                Ok(p)
            }
        }
    }

    /// Vai para Erro se ainda puder (pedido cancelado no meio do trabalho fica cancelado).
    pub fn falhar(&mut self, id: &str, motivo: &str) -> Res<()> {
        if let Some(p) = self.obter(id)?
            && p.estado.pode_ir(Estado::Erro)
        {
            self.mover(id, Estado::Erro, motivo)?;
        }
        Ok(())
    }

    pub fn alterar(&self, id: &str, a: &Mudar) -> Res<Pedido> {
        let arquivos = a.arquivos.as_deref().map(caminhos_json);
        let saidas = a.saidas.as_deref().map(caminhos_json);
        let laudo = a.laudo.as_ref().map(Value::to_string);
        let candidato = a.candidato.as_ref().map(Value::to_string);
        let album = a
            .pasta_album
            .as_ref()
            .map(|o| o.as_ref().map(|p| p.to_string_lossy().into_owned()));
        let destino = a
            .destino
            .as_ref()
            .map(|o| o.as_ref().map(|p| p.to_string_lossy().into_owned()));
        let fonte = a.pasta_fonte.as_ref().map(|p| p.to_string_lossy().into_owned());
        let ok = self.banco.alterar_pedido(
            id,
            &Alteracao {
                titulo: a.titulo.as_deref(),
                pasta_fonte: fonte.as_deref(),
                pasta_album: album.as_ref().map(|o| o.as_deref()),
                destino: destino.as_ref().map(|o| o.as_deref()),
                arquivos: arquivos.as_deref(),
                saidas: saidas.as_deref(),
                laudo: laudo.as_deref(),
                tentativas: a.tentativas,
                consulta: a.consulta.as_deref().map(Some),
                candidato: candidato.as_deref(),
            },
        )?;
        if !ok {
            return Err(ErroPedido::NaoExiste(id.into()));
        }
        self.exigir(id)
    }

    /// Avisa quem ouve que o pedido mudou sem mudar de estado (o progresso, o título).
    pub fn contar(&self, id: &str) -> Res<()> {
        let p = self.exigir(id)?;
        self.avisar(&p, Some(p.estado));
        Ok(())
    }

    pub fn linha_do_tempo(&self, id: &str) -> Res<Vec<Evento>> {
        Ok(self
            .banco
            .linha_do_tempo(id)?
            .into_iter()
            .filter_map(|e| {
                Some(Evento {
                    quando: e.quando,
                    de: e.de.as_deref().and_then(Estado::da_chave),
                    para: Estado::da_chave(&e.para)?,
                    motivo: e.motivo,
                    dados: serde_json::from_str(&e.dados).unwrap_or(Value::Null),
                })
            })
            .collect())
    }
}

/// Campos que mudam sem mudar o estado (`None`: fica como está).
#[derive(Debug, Clone, Default)]
pub struct Mudar {
    pub titulo: Option<String>,
    pub consulta: Option<String>,
    pub pasta_fonte: Option<PathBuf>,
    pub pasta_album: Option<Option<PathBuf>>,
    pub destino: Option<Option<PathBuf>>,
    pub arquivos: Option<Vec<PathBuf>>,
    pub saidas: Option<Vec<PathBuf>>,
    pub laudo: Option<Value>,
    pub tentativas: Option<u32>,
    pub candidato: Option<Value>,
}

#[cfg(test)]
mod testes {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn pedidos() -> Pedidos {
        Pedidos::new(Banco::em_memoria().unwrap())
    }

    #[test]
    fn cria_move_avisa_e_linha_do_tempo() {
        let mut p = pedidos();
        let visto = Arc::new(Mutex::new(Vec::new()));
        let v2 = visto.clone();
        p.ouvir(Box::new(move |r, de| v2.lock().unwrap().push((de, r.estado))));
        let r = p.criar(&Novo::pasta("t", "A", Path::new(r"C:\X\Alb"))).unwrap();
        p.mover(&r.id, Estado::Verificando, "ok").unwrap();
        p.mover(&r.id, Estado::Erro, "quebrou").unwrap();
        let r = p.obter(&r.id).unwrap().unwrap();
        assert_eq!((r.estado, r.erro.as_str()), (Estado::Erro, "quebrou"));
        let t: Vec<_> = p.linha_do_tempo(&r.id).unwrap().into_iter().map(|e| e.para).collect();
        assert_eq!(t, [Estado::Novo, Estado::Verificando, Estado::Erro]);
        assert_eq!(
            *visto.lock().unwrap(),
            [
                (None, Estado::Novo),
                (Some(Estado::Novo), Estado::Verificando),
                (Some(Estado::Verificando), Estado::Erro)
            ]
        );
    }

    #[test]
    fn transicao_invalida_nao_muda_nada() {
        let mut p = pedidos();
        let r = p.criar(&Novo::pasta("t", "A", Path::new("x"))).unwrap();
        let e = p.mover(&r.id, Estado::Convertendo, "").unwrap_err();
        assert!(matches!(
            e,
            ErroPedido::Transicao(TransicaoInvalida {
                de: Estado::Novo,
                para: Estado::Convertendo
            })
        ));
        assert_eq!(p.obter(&r.id).unwrap().unwrap().estado, Estado::Novo);
        assert_eq!(p.linha_do_tempo(&r.id).unwrap().len(), 1);
    }

    #[test]
    fn ativo_para_pasta_e_retomaveis() {
        let mut p = pedidos();
        let a = p.criar(&Novo::pasta("t", "A", Path::new(r"D:\M\Alb"))).unwrap();
        assert_eq!(p.ativo_para(Path::new(r"d:\m\ALB")).unwrap().unwrap().id, a.id);
        p.mover(&a.id, Estado::Cancelado, "").unwrap();
        assert!(p.ativo_para(Path::new(r"D:\M\Alb")).unwrap().is_none());
        assert!(p.ja_passou(Path::new(r"D:\M\Alb")).unwrap());
        let b = p.criar(&Novo::pasta("t", "B", Path::new("y"))).unwrap();
        p.mover(&b.id, Estado::Verificando, "").unwrap();
        let ids: Vec<_> = p.retomaveis().unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(ids, [b.id]);
    }

    #[test]
    fn altera_listas_e_laudo() {
        let mut p = pedidos();
        let arquivos = [PathBuf::from("x.flac")];
        let r = p
            .criar(&Novo {
                tipo: Tipo::Faixas,
                arquivos: &arquivos,
                ..Novo::pasta("t", "A", Path::new("s"))
            })
            .unwrap();
        assert_eq!(r.arquivos, arquivos);
        let r = p
            .alterar(
                &r.id,
                &Mudar {
                    saidas: Some(vec!["a/b.opus".into()]),
                    laudo: Some(serde_json::json!({"k": 1})),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(r.saidas, [PathBuf::from("a/b.opus")]);
        assert_eq!(r.laudo["k"], 1);
        assert!(matches!(
            p.alterar("nada", &Mudar::default()),
            Err(ErroPedido::NaoExiste(_))
        ));
    }
}
