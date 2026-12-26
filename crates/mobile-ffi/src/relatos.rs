//! O Feedback do celular (AFAZERES, item 2): a mesma trilha, a mesma limpeza e o mesmo envio do PC (crate
//! `feedback`), direto ao receptor. Tudo do [`Correio`] toca disco ou rede: o Kotlin chama fora da linha da tela.

use std::path::Path;
use std::sync::{Arc, Once};

use feedback::anonimo::Conhecidos;
use feedback::trilha::Valor;
use feedback::{codigo, relato, trilha};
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

/// Os campos de uma linha, numa string só (uma chamada ao núcleo por linha): `nome␞T␞valor`, separados por `␟`.
/// `T`: `n` número; `d` com casas; `f` texto do programa (o Kotlin só o monta de constantes, e a checagem de código
/// confere); `t` texto da pessoa, de que só fica o tamanho; `l` texto de fora, que passa pela limpeza; `m` pilha do
/// app; `cTIPO` vira o código daquele tipo.
fn campos(t: &str) -> Vec<(String, Valor)> {
    /// Os tipos de código que o celular usa.
    const TIPOS: [&str; 12] = [
        "faixa", "album", "artista", "playlist", "genero", "pasta", "pedido", "aparelho", "tag", "plugin", "item",
        "texto",
    ];
    t.split('\u{1f}')
        .filter_map(|c| {
            let mut p = c.splitn(3, '\u{1e}');
            let (k, tipo, v) = (p.next()?, p.next()?, p.next()?);
            let v = match tipo {
                "n" => Valor::Num(v.parse().ok()?),
                "d" => Valor::Dec(v.parse().ok()?),
                "f" => Valor::Limpo(
                    v.chars()
                        .take(80)
                        .map(|c| if c.is_whitespace() { '_' } else { c })
                        .collect(),
                ),
                "m" => Valor::Limpo(quadros(v)),
                "t" => Valor::tamanho(v),
                "k" => Valor::chave(v),
                "l" => Valor::de_fora(v),
                c => {
                    let tipo = TIPOS.iter().find(|t| Some(**t) == c.strip_prefix('c'))?;
                    // uma faixa do PC tem no celular o mesmo código que tem lá
                    match *tipo {
                        _ if v.is_empty() => Valor::Fixo("-"),
                        "faixa" => codigo::faixa(v).into(),
                        t => codigo::de(t, v).into(),
                    }
                }
            };
            Some((k.to_owned(), v))
        })
        .collect()
}

/// Uma pilha do Kotlin: ficam as linhas de quadro (`at pacote.Classe.metodo(Arquivo.kt:12)`) e as classes das
/// exceções; as mensagens delas passam pela limpeza.
fn quadros(t: &str) -> String {
    let nome = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._$<>-/ ".contains(&c));
    let mut s = String::new();
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty()).take(60) {
        let quadro = l.strip_prefix("at ").and_then(|q| {
            let (metodo, onde) = q.trim_end_matches(')').split_once('(')?;
            let onde_bom = onde
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-: $".contains(&c));
            (nome(metodo) && onde_bom).then_some(q)
        });
        if !s.is_empty() {
            s.push_str(" | ");
        }
        if let Some(q) = quadro {
            s.push_str(q);
            continue;
        }
        let (antes, l) = match l.strip_prefix("Caused by: ") {
            Some(r) => ("Caused by: ", r),
            None => ("", l),
        };
        let (classe, resto) = l.split_once(": ").unwrap_or((l, ""));
        s.push_str(antes);
        // sem a classe na frente, a linha inteira é a mensagem
        if !classe.contains('.') || classe.contains(' ') || !nome(classe) {
            s.push_str(&feedback::limpo::erro(l));
            continue;
        }
        s.push_str(classe);
        if !resto.is_empty() {
            s.push_str(": ");
            s.push_str(&feedback::limpo::erro(resto));
        }
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TipoLinha {
    Passo,
    Feito,
    App,
    Aviso,
    Erro,
}

/// Uma linha do registro (docs/REGISTRO.md). `op`: a ação a que ela pertence, ou 0.
#[uniffi::export]
pub fn trilha_linha(tipo: TipoLinha, nome: String, dados: String, op: u32) {
    let _d = trilha::Dentro::de((op > 0).then_some(op));
    let tipo = match tipo {
        TipoLinha::Passo => trilha::Tipo::Passo,
        TipoLinha::Feito => trilha::Tipo::Feito,
        TipoLinha::App => trilha::Tipo::App,
        TipoLinha::Aviso => trilha::Tipo::Aviso,
        TipoLinha::Erro => trilha::Tipo::Erro,
    };
    trilha::registrar_de_fora(tipo, &nome, &campos(&dados));
}

/// Começa uma ação da pessoa; o número liga o resultado a ela.
#[uniffi::export]
pub fn trilha_comecar(nome: String, dados: String) -> u32 {
    trilha::comecar_de_fora(&nome, &campos(&dados))
}

/// O fim: `res` vazio é "ok" ou o que [`trilha_marcar`] disse.
#[uniffi::export]
pub fn trilha_terminar(op: u32, res: String, dados: String) {
    trilha::terminar_de_fora(op, &res, &campos(&dados));
}

/// A ação não deu no que a pessoa queria (`cancelada`, ou falhou).
#[uniffi::export]
pub fn trilha_marcar(op: u32, cancelada: bool, dados: String) {
    let motivo = campos(&dados).into_iter().next().map_or(Valor::Fixo("-"), |c| c.1);
    trilha::marcar_de_fora(op, if cancelada { "cancelada" } else { "falhou" }, motivo);
}

/// Uma tarefa em segundo plano da ação: ela só termina quando a tarefa soltar.
#[uniffi::export]
pub fn trilha_segurar(op: u32) {
    trilha::segurar_de_fora(op);
}

#[uniffi::export]
pub fn trilha_soltar(op: u32) {
    trilha::soltar_de_fora(op);
}

/// O que se repete depressa (rolar, arrastar, volume): o começo e o resumo.
#[uniffi::export]
pub fn trilha_continuo(nome: String, dados: String) {
    trilha::continuo_de_fora(&nome, &campos(&dados));
}

/// O momento (tela, o que toca, memória), refeito de vez em quando: vai junto numa queda.
#[uniffi::export]
pub fn trilha_momento(dados: String) {
    trilha::momento_de_fora(&campos(&dados));
}

/// O código de uma faixa, para a legenda de quem deixou os nomes irem.
#[uniffi::export]
pub fn codigo_da_faixa(caminho: String) -> String {
    codigo::faixa(&caminho).to_string()
}

/// O app vai fechar por esta falha: a trilha e o rastro ficam para a próxima abertura.
#[uniffi::export]
pub fn trilha_queda(linha: String, rastro: String) {
    trilha::registrar_queda(&format!(
        "linha={} {}",
        trilha::Valor::chave(&linha.to_lowercase()),
        quadros(&rastro).replace(" | ", "\n")
    ));
}

/// O que o Android diz do fim do processo anterior, com a pilha: a mesma limpeza das linhas do registro.
#[uniffi::export]
pub fn trilha_limpar(texto: String) -> String {
    quadros(&texto).replace(" | ", "\n")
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
    /// O estado inteiro, no começo do registro.
    pub detalhe: Vec<CampoRelato>,
    /// Código → música, só com `com_musicas`.
    pub legenda: Vec<CampoRelato>,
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
        let pares = |v: Vec<CampoRelato>| v.into_iter().map(|c| (c.nome, c.texto)).collect();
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
            detalhe: pares(r.detalhe),
            legenda: pares(r.legenda),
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
    fn campos_do_kotlin_sem_nada_pessoal() {
        let t = |c: &str| {
            let c = c.to_owned();
            campos(&c)
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let s = t(
            "n\u{1e}n\u{1e}12\u{1f}b\u{1e}t\u{1e}Elis Regina\u{1f}de\u{1e}f\u{1e}menu\u{1f}a\u{1e}cfaixa\u{1e}pc:/ab12\u{1f}e\u{1e}l\u{1e}Elis 22",
        );
        assert!(s.starts_with("n=12 b=11l/2p de=menu a=faixa:"), "{s}");
        assert!(
            s.contains(&codigo_da_faixa("pc:/ab12".into())) && !s.contains("Elis"),
            "{s}"
        );
        let q = quadros(&String::from(
            "java.lang.IllegalStateException: Elis Regina em /storage/x.mp3\n\tat app.audiophile.Tocador.tocar(Tocador.kt:12)\n\
             \tat Elis Regina\nCaused by: java.io.IOException: connection reset",
        ));
        assert!(
            q.contains("java.lang.IllegalStateException: ") && q.contains("app.audiophile.Tocador.tocar(Tocador.kt:12")
        );
        assert!(
            q.contains("Caused by: java.io.IOException") && !q.contains("Elis") && !q.contains("storage"),
            "{q}"
        );
    }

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
            detalhe: vec![],
            legenda: vec![],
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
