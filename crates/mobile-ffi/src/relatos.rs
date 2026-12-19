//! O Feedback do celular (AFAZERES, item 2): a mesma trilha, a mesma limpeza e o mesmo envio do PC (crate
//! `feedback`), direto ao receptor. Tudo do [`Correio`] toca disco ou rede: o Kotlin chama fora da linha da tela.

use std::path::Path;
use std::sync::{Arc, Once};

use feedback::anonimo::Conhecidos;
use feedback::{relato, trilha};
use tracing_subscriber::Layer as _;
use tracing_subscriber::prelude::*;

#[derive(Debug, Clone, uniffi::Record)]
pub struct SessaoAnterior {
    /// A trilha e o rastro de uma falha do Kotlin.
    pub queda: Option<String>,
    /// A trilha inteira: para um travamento ou uma falha nativa, que só o Android conta.
    pub trilha: String,
}

/// Liga a trilha deste processo (uma vez, o quanto antes) e devolve o que a sessão anterior deixou.
#[uniffi::export]
pub fn trilha_ligar(pasta: String) -> SessaoAnterior {
    static UMA: Once = Once::new();
    UMA.call_once(|| {
        let _ = tracing_subscriber::registry()
            .with(trilha::Camada.with_filter(trilha::filtro()))
            .try_init();
    });
    let (queda, trilha) = trilha::ligar_no_celular(Path::new(&pasta));
    SessaoAnterior { queda, trilha }
}

/// Uma tela ou ação da pessoa: só o nome, nunca o conteúdo.
#[uniffi::export]
pub fn trilha_passo(texto: String) {
    trilha::passo(&texto);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NivelTrilha {
    Detalhe,
    Aviso,
    Erro,
}

/// O que o app anota sobre si.
#[uniffi::export]
pub fn trilha_anotar(nivel: NivelTrilha, texto: String) {
    match nivel {
        NivelTrilha::Detalhe => tracing::info!(target: "celular", "{texto}"),
        NivelTrilha::Aviso => tracing::warn!(target: "celular", "{texto}"),
        NivelTrilha::Erro => tracing::error!(target: "celular", "{texto}"),
    }
}

/// O app vai fechar por esta falha: a trilha e o rastro ficam para a próxima abertura.
#[uniffi::export]
pub fn trilha_queda(rastro: String) {
    trilha::registrar_queda(&rastro);
}

/// Grava a trilha já (o app saiu da frente e o Android pode encerrá-lo).
#[uniffi::export]
pub fn trilha_gravar() {
    trilha::gravar_ja();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TipoRelato {
    Problema,
    Ideia,
    Opiniao,
    Queda,
}

impl From<TipoRelato> for relato::Tipo {
    fn from(t: TipoRelato) -> Self {
        match t {
            TipoRelato::Problema => Self::Problema,
            TipoRelato::Ideia => Self::Ideia,
            TipoRelato::Opiniao => Self::Opiniao,
            TipoRelato::Queda => Self::Queda,
        }
    }
}

impl From<relato::Tipo> for TipoRelato {
    fn from(t: relato::Tipo) -> Self {
        match t {
            relato::Tipo::Problema => Self::Problema,
            relato::Tipo::Ideia => Self::Ideia,
            relato::Tipo::Opiniao => Self::Opiniao,
            relato::Tipo::Queda => Self::Queda,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GravidadeRelato {
    Impede,
    Incomoda,
    Detalhe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AndamentoRelato {
    NaFila,
    Recebido,
    EmAndamento,
    Resolvido,
    Recusado,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CampoRelato {
    pub nome: String,
    pub texto: String,
}

/// O que a pessoa preencheu e o que o app sabe do momento.
#[derive(Debug, Clone, uniffi::Record)]
pub struct RascunhoRelato {
    pub tipo: TipoRelato,
    pub gravidade: Option<GravidadeRelato>,
    pub nota: Option<u8>,
    pub contato: String,
    pub campos: Vec<CampoRelato>,
    /// A chave única dos dados anônimos.
    pub com_dados: bool,
    pub com_musicas: bool,
    /// O registro de uma queda; vazio = a trilha desta sessão.
    pub registro: Option<String>,
    pub retrato: Vec<CampoRelato>,
    pub sistema: String,
    pub idioma: String,
    /// O que não pode sair: nomes de aparelhos e pessoas, e faixas, álbuns e artistas.
    pub nomes: Vec<String>,
    pub musicas: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EnvioRelato {
    pub id: String,
    pub tipo: TipoRelato,
    pub titulo: String,
    pub criado: i64,
    pub andamento: AndamentoRelato,
    pub numero: Option<u64>,
    pub versao: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EstadoRelatos {
    pub instalacao: String,
    pub desde: i64,
    pub cartao_visto: bool,
    pub envios: Vec<EnvioRelato>,
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum ErroRelato {
    /// A conferência final achou algo pessoal: nada foi guardado nem enviado.
    #[error("{o_que}")]
    Pessoal { o_que: String },
    #[error("{detalhe}")]
    Falhou { detalhe: String },
}

impl From<relato::ErroRelato> for ErroRelato {
    fn from(e: relato::ErroRelato) -> Self {
        match e {
            relato::ErroRelato::Pessoal(o_que) => Self::Pessoal { o_que },
            e => Self::Falhou { detalhe: e.to_string() },
        }
    }
}

/// Um relato montado, já sem dados pessoais: a prévia é exatamente o que sai.
#[derive(uniffi::Object)]
pub struct RelatoPronto(relato::Relato);

#[uniffi::export]
impl RelatoPronto {
    pub fn id(&self) -> String {
        self.0.id.clone()
    }

    pub fn tipo(&self) -> TipoRelato {
        self.0.tipo.into()
    }

    pub fn previa(&self) -> String {
        self.0.previa()
    }
}

#[derive(uniffi::Object)]
pub struct Correio(relato::Correio);

#[uniffi::export]
impl Correio {
    /// `endereco` vazio = o receptor do projeto.
    #[uniffi::constructor]
    pub fn novo(pasta: String, endereco: String) -> Arc<Self> {
        Arc::new(Self(relato::Correio::novo(Path::new(&pasta), &endereco)))
    }

    pub fn ligado(&self) -> bool {
        self.0.ligado()
    }

    /// O estado, com o código da instalação já criado.
    pub fn estado(&self) -> EstadoRelatos {
        let e = self.0.comecar();
        EstadoRelatos {
            instalacao: e.instalacao,
            desde: e.desde,
            cartao_visto: e.cartao_visto,
            envios: e
                .envios
                .into_iter()
                .map(|x| EnvioRelato {
                    id: x.id,
                    tipo: x.tipo.into(),
                    titulo: x.titulo,
                    criado: x.criado,
                    andamento: match x.andamento {
                        relato::Andamento::NaFila => AndamentoRelato::NaFila,
                        relato::Andamento::Recebido => AndamentoRelato::Recebido,
                        relato::Andamento::Andamento => AndamentoRelato::EmAndamento,
                        relato::Andamento::Resolvido => AndamentoRelato::Resolvido,
                        relato::Andamento::Recusado => AndamentoRelato::Recusado,
                    },
                    numero: x.numero,
                    versao: x.versao,
                })
                .collect(),
        }
    }

    pub fn montar(&self, r: RascunhoRelato) -> Result<Arc<RelatoPronto>, ErroRelato> {
        let campos = |v: Vec<CampoRelato>| v.into_iter().map(|c| (c.nome.into(), c.texto)).collect();
        let rascunho = relato::Rascunho {
            tipo: r.tipo.into(),
            gravidade: r.gravidade.map(|g| match g {
                GravidadeRelato::Impede => relato::Gravidade::Impede,
                GravidadeRelato::Incomoda => relato::Gravidade::Incomoda,
                GravidadeRelato::Detalhe => relato::Gravidade::Detalhe,
            }),
            nota: r.nota,
            contato: r.contato,
            campos: campos(r.campos),
            com_dados: r.com_dados,
            com_musicas: r.com_musicas,
            registro: r.registro,
            retrato: campos(r.retrato),
            sistema: r.sistema,
        };
        let c = Conhecidos {
            nomes: r.nomes,
            segredos: Vec::new(),
            musicas: r.musicas,
        };
        let inst = self.0.comecar().instalacao;
        Ok(Arc::new(RelatoPronto(relato::Relato::montar(
            rascunho, &c, &inst, &r.idioma,
        )?)))
    }

    /// Guarda na fila; [`Self::entregar`] manda.
    pub fn guardar(&self, r: Arc<RelatoPronto>) -> Result<(), ErroRelato> {
        Ok(self.0.guardar(&r.0)?)
    }

    /// Manda o que está na fila e pergunta o andamento dos outros. Sem internet, tudo fica para depois.
    pub fn entregar(&self) {
        let _ = self.0.entregar();
        self.0.atualizar();
    }

    pub fn ler(&self, id: String) -> Option<Arc<RelatoPronto>> {
        self.0.ler(&id).map(|r| Arc::new(RelatoPronto(r)))
    }

    pub fn esquecer(&self, id: String) {
        self.0.esquecer(&id);
    }

    pub fn novo_codigo(&self) {
        self.0.novo_codigo();
    }

    pub fn cartao_visto(&self) {
        self.0.cartao_visto();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn do_rascunho_a_fila_sem_nada_pessoal() {
        let d = std::env::temp_dir().join(format!("relato_cel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        // ninguém escuta nesta porta: fica na fila
        let c = Correio::novo(d.to_string_lossy().into_owned(), "http://127.0.0.1:9".into());
        let campo = |n: &str, t: &str| CampoRelato {
            nome: n.into(),
            texto: t.into(),
        };
        let r = RascunhoRelato {
            tipo: TipoRelato::Queda,
            gravidade: None,
            nota: None,
            contato: String::new(),
            campos: vec![],
            com_dados: true,
            com_musicas: false,
            registro: Some(
                "18/12 10:02:11.001 PASSO tela Pc\n18/12 10:02:12.000 AVISO [celular] PC-SALA em 10.0.0.7 sumiu ao \
                 tocar Elis de /storage/emulated/0/Music/Elis/a.opus\n18/12 10:02:13.000 QUEDA \
                 java.lang.IllegalStateException\n"
                    .into(),
            ),
            retrato: vec![campo("ligação com o PC", "conectando a PC-SALA")],
            sistema: "Android 15 (API 35) Pixel".into(),
            idioma: "pt-BR".into(),
            nomes: vec!["PC-SALA".into()],
            musicas: vec!["Elis".into()],
        };
        let p = c.montar(r).unwrap();
        let t = p.previa();
        for x in ["SALA", "10.0.0.7", "Elis", "storage"] {
            assert!(!t.contains(x), "{x} em {t}");
        }
        assert!(
            t.contains("Android 15 (API 35) Pixel") && t.contains("10:02:11 tela Pc"),
            "{t}"
        );
        c.guardar(p.clone()).unwrap();
        c.entregar();
        let e = c.estado();
        assert_eq!(e.envios[0].andamento, AndamentoRelato::NaFila);
        assert_eq!(c.ler(p.id()).unwrap().previa(), t);
        c.esquecer(p.id());
        assert!(c.estado().envios.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
