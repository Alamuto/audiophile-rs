//! Relatos ao desenvolvedor (AFAZERES, item 2): montar sem dados pessoais, mostrar o que vai sair, guardar numa
//! fila e entregar ao receptor (`tools/receptor-feedback`), que os transforma em issues num repositório privado.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use core_model::trava::Trava as _;
use serde::{Deserialize, Serialize};

use crate::anonimo::{Anonimo, Conhecidos, conferir};
use crate::trilha;

/// O receptor do projeto. Vazio enquanto ele não estiver no ar: aí a tela oferece salvar o relato num arquivo.
pub const RECEPTOR: &str = "https://audiophile-feedback.audiophiliac.workers.dev";
/// Do registro vai o fim, até este tamanho (o receptor gratuito tem pouco tempo de processador por pedido).
const REGISTRO_MAX: usize = 400 * 1024;
const CAMPO_MAX: usize = 4000;
/// Campos do retrato que o receptor aceita.
const RETRATO_MAX: usize = 40;
/// Relatos por dia, desta instalação (o receptor também conta).
const POR_DIA: usize = 10;
/// Quantos envios a lista "Meus envios" lembra.
const LEMBRAR: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    Problema,
    Ideia,
    Opiniao,
    Queda,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gravidade {
    Impede,
    Incomoda,
    Detalhe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Campo {
    pub nome: String,
    pub texto: String,
}

/// O que sai do computador, inteiro: não há campo aqui que a [`Relato::previa`] não mostre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relato {
    pub formato: u32,
    /// Aleatório: só quem mandou consegue perguntar pelo andamento.
    pub id: String,
    pub tipo: Tipo,
    /// Código aleatório desta instalação, que a pessoa pode trocar.
    pub instalacao: String,
    pub versao: String,
    pub sistema: String,
    pub idioma: String,
    /// Segundos desde 1970.
    pub criado: i64,
    pub gravidade: Option<Gravidade>,
    /// De 1 a 5.
    pub nota: Option<u8>,
    /// E-mail, só se a pessoa quiser resposta.
    pub contato: String,
    pub campos: Vec<Campo>,
    pub retrato: Vec<Campo>,
    /// O caminho até o problema, numa linha.
    pub passos: String,
    pub registro: String,
}

/// O que a pessoa preencheu.
#[derive(Debug, Clone)]
pub struct Rascunho {
    pub tipo: Tipo,
    pub gravidade: Option<Gravidade>,
    pub nota: Option<u8>,
    pub contato: String,
    /// Pergunta (em português, quem lê é o desenvolvedor) e resposta.
    pub campos: Vec<(Cow<'static, str>, String)>,
    /// Os dados anônimos (o registro e o estado do app) vão junto: a chave única da pessoa, ou o "Mandar" dela no
    /// aviso de uma queda. Sem isto, sai só o que ela escreveu.
    pub com_dados: bool,
    /// Deixar os nomes das músicas no registro (problema com uma faixa específica).
    pub com_musicas: bool,
    /// O registro de uma queda; `None` = a trilha desta sessão.
    pub registro: Option<String>,
    /// Estado das partes do app que só a interface conhece.
    pub retrato: Vec<(Cow<'static, str>, String)>,
    /// O estado inteiro (configurações diferentes do padrão, serviços, filas), no começo do registro.
    pub detalhe: Vec<(String, String)>,
    /// Código → música, para quem deixou os nomes irem: só os códigos que aparecem no registro saem.
    pub legenda: Vec<(String, String)>,
    /// Sistema e aparelho, quando quem chama sabe melhor (o celular). Vazio = o deste computador.
    pub sistema: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Andamento {
    NaFila,
    Recebido,
    Andamento,
    Resolvido,
    Recusado,
}

/// Uma linha de "Meus envios".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envio {
    pub id: String,
    pub tipo: Tipo,
    pub titulo: String,
    pub criado: i64,
    pub andamento: Andamento,
    /// O número de acompanhamento, depois de recebido.
    pub numero: Option<u64>,
    /// A versão em que foi resolvido.
    #[serde(default)]
    pub versao: String,
}

/// `feedback/estado.json`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EstadoFeedback {
    pub instalacao: String,
    /// Quando o app foi aberto com isto pela primeira vez (o cartão do Início aparece sete dias depois).
    pub desde: i64,
    /// O cartão do Início já foi respondido (aparece uma vez só).
    pub cartao_visto: bool,
    pub envios: Vec<Envio>,
}

#[derive(Debug, thiserror::Error)]
pub enum ErroRelato {
    /// A conferência final achou algo pessoal: nada foi guardado nem enviado.
    #[error("{0}")]
    Pessoal(String),
    #[error("disco: {0}")]
    Disco(#[from] std::io::Error),
    #[error("{0}")]
    Rede(String),
}

/// `https://` sempre; `http://` só para este computador (testes). Nunca com usuário ou senha: em
/// `http://localhost@outro.example/`, quem responde é o outro. Lido com o mesmo tipo com que o `ureq` se conecta.
pub fn endereco_valido(url: &str) -> bool {
    let Ok(u) = url.trim().to_lowercase().parse::<ureq::http::Uri>() else {
        return false;
    };
    let Some(host) = u
        .authority()
        .filter(|a| !a.as_str().contains('@'))
        .map(|a| a.host())
        .filter(|h| !h.is_empty())
    else {
        return false;
    };
    match u.scheme_str() {
        Some("https") => true,
        Some("http") => matches!(host, "127.0.0.1" | "localhost" | "[::1]"),
        _ => false,
    }
}

/// O segredo dos códigos antes da última troca, para o "Desfazer" (só nesta sessão).
static ANTES: Mutex<Option<[u8; 32]>> = Mutex::new(None);

fn agora() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// `n` bytes aleatórios em hexadecimal.
fn aleatorio(n: usize) -> String {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("o sistema sempre tem números aleatórios");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Sistema e versão, sem o nome do computador.
fn sistema() -> String {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Versao {
            tamanho: u32,
            maior: u32,
            menor: u32,
            compilacao: u32,
            plataforma: u32,
            pacote: [u16; 128],
        }
        #[link(name = "ntdll", kind = "raw-dylib")]
        unsafe extern "system" {
            fn RtlGetVersion(v: *mut Versao) -> i32;
        }
        let mut v = Versao {
            tamanho: size_of::<Versao>() as u32,
            maior: 0,
            menor: 0,
            compilacao: 0,
            plataforma: 0,
            pacote: [0; 128],
        };
        // SAFETY: a estrutura tem o formato do OSVERSIONINFOW e o tamanho preenchido
        unsafe { RtlGetVersion(&mut v) };
        let nome = if v.compilacao >= 22000 { 11 } else { v.maior };
        format!("Windows {nome} ({}) {}", v.compilacao, std::env::consts::ARCH)
    }
    #[cfg(not(windows))]
    {
        let nome = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|n| n.trim_matches('"').to_owned()))
            })
            .unwrap_or_else(|| std::env::consts::OS.to_owned());
        format!("{nome} {}", std::env::consts::ARCH)
    }
}

/// O fim do texto, a partir de uma linha inteira.
fn fim_de(t: &str, max: usize) -> &str {
    if t.len() <= max {
        return t;
    }
    let mut i = t.len() - max;
    while !t.is_char_boundary(i) {
        i += 1;
    }
    let r = &t[i..];
    r.find('\n').map_or(r, |n| &r[n + 1..])
}

/// O registro que vai: o estado do app, os erros agrupados e a trilha, no limite do receptor.
fn montar_registro(
    a: &mut Anonimo,
    queda: Option<&str>,
    detalhe: &[(String, String)],
    legenda: &[(String, String)],
) -> String {
    use std::fmt::Write as _;
    // a limpeza do envio troca nomes por códigos e pode aumentar um pouco o texto
    let folga = REGISTRO_MAX / 20;
    let mut topo = String::new();
    for (n, t) in detalhe {
        let _ = writeln!(topo, "# {n}: {}", t.replace('\n', " "));
    }
    let topo = &topo[..topo.floor_char_boundary(REGISTRO_MAX / 6)];
    let bruto = trilha::para_relato(REGISTRO_MAX - folga - topo.len() - 8 * 1024, queda);
    let mut s = topo.to_owned();
    for l in trilha::resumo_dos_erros(&bruto, 30) {
        let _ = writeln!(s, "# {l}");
    }
    // com os nomes das músicas liberados, caminhos, contas e segredos continuam saindo
    let mut nomes = 0;
    for (c, n) in legenda.iter().filter(|(c, _)| bruto.contains(c.as_str())) {
        let _ = writeln!(s, "# {c} = {}", n.replace('\n', " "));
        nomes += 1;
        if nomes >= 60 {
            break;
        }
    }
    s.push_str(&bruto);
    let s = a.registro(&s);
    if s.len() <= REGISTRO_MAX {
        return s;
    }
    fim_de(&s, REGISTRO_MAX).to_owned()
}

impl Relato {
    /// Monta, já sem dados pessoais. `Err` se a conferência final ainda achar algum.
    pub fn montar(r: Rascunho, c: &Conhecidos, instalacao: &str, idioma: &str) -> Result<Self, ErroRelato> {
        let mut todos = c.clone();
        if r.com_musicas {
            todos.musicas.clear();
        }
        let mut a = Anonimo::novo(&todos);
        let campos = |a: &mut Anonimo, v: Vec<(Cow<'static, str>, String)>| -> Vec<Campo> {
            v.into_iter()
                .filter(|(_, t)| !t.trim().is_empty())
                .map(|(n, t)| Campo {
                    nome: n.into_owned(),
                    texto: a.escrito(&t.trim().chars().take(CAMPO_MAX).collect::<String>()),
                })
                .collect()
        };
        let cp = campos(&mut a, r.campos);
        let mut detalhe = r.detalhe;
        let mut retrato = if r.com_dados { r.retrato } else { Vec::new() };
        // o receptor aceita até 40: o que passa disso vai no começo do registro
        if retrato.len() > RETRATO_MAX {
            let sobra = retrato.split_off(RETRATO_MAX);
            detalhe.splice(0..0, sobra.into_iter().map(|(n, t)| (n.into_owned(), t)));
        }
        let rt = campos(&mut a, retrato);
        let registro = if r.com_dados && matches!(r.tipo, Tipo::Problema | Tipo::Queda) {
            montar_registro(
                &mut a,
                r.registro.as_deref(),
                &detalhe,
                if r.com_musicas { &r.legenda } else { &[] },
            )
        } else {
            String::new()
        };
        let rel = Self {
            formato: 1,
            id: aleatorio(16),
            tipo: r.tipo,
            instalacao: instalacao.to_owned(),
            versao: env!("CARGO_PKG_VERSION").into(),
            sistema: if r.sistema.is_empty() {
                sistema()
            } else {
                r.sistema.chars().take(120).collect()
            },
            idioma: idioma.to_owned(),
            criado: agora(),
            gravidade: r.gravidade,
            nota: r.nota.map(|n| n.clamp(1, 5)),
            contato: r.contato.trim().chars().take(200).collect(),
            campos: cp,
            retrato: rt,
            passos: trilha::linha_do_tempo(&registro, 50),
            registro,
        };
        // a última porta, com o texto pronto
        let textos = rel
            .campos
            .iter()
            .chain(&rel.retrato)
            .map(|c| c.texto.as_str())
            .chain([rel.passos.as_str(), rel.registro.as_str()]);
        let mut achou: Vec<&str> = textos.flat_map(|t| conferir(t, c)).collect();
        achou.sort_unstable();
        achou.dedup();
        if achou.is_empty() {
            Ok(rel)
        } else {
            Err(ErroRelato::Pessoal(achou.join(", ")))
        }
    }

    /// Exatamente o que vai sair, para a pessoa ler antes.
    pub fn previa(&self) -> String {
        let mut s = String::new();
        let mut linha = |n: &str, v: &str| {
            s.push_str(n);
            s.push_str(": ");
            s.push_str(v);
            s.push('\n');
        };
        linha("tipo", &chave(&self.tipo));
        for c in &self.campos {
            linha(&c.nome, &c.texto);
        }
        if let Some(g) = &self.gravidade {
            linha("gravidade", &chave(g));
        }
        if let Some(n) = self.nota {
            linha("nota", &n.to_string());
        }
        if !self.contato.is_empty() {
            linha("contato", &self.contato);
        }
        linha("versão", &self.versao);
        linha("sistema", &self.sistema);
        linha("idioma", &self.idioma);
        linha("criado", &self.criado.to_string());
        linha("instalação", &self.instalacao);
        linha("relato", &self.id);
        linha("formato", &self.formato.to_string());
        for c in &self.retrato {
            linha(&c.nome, &c.texto);
        }
        if !self.passos.is_empty() {
            linha("passos", &self.passos);
        }
        if !self.registro.is_empty() {
            linha("registro", "");
            s.push_str(&self.registro);
        }
        s
    }

    fn titulo(&self) -> String {
        let t = self.campos.first().map_or("", |c| c.texto.as_str());
        let l = t.lines().next().unwrap_or_default();
        l.chars().take(80).collect()
    }
}

/// O nome com que o valor vai no JSON.
fn chave(v: &impl Serialize) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// A pasta dos relatos e o endereço do receptor. Tudo que fala com a rede bloqueia: chame fora da interface.
#[derive(Clone)]
pub struct Correio {
    pasta: PathBuf,
    endereco: String,
}

/// Um envio tirado da lista, para o "Desfazer".
#[derive(Debug, Clone)]
pub struct Tirado {
    lugar: usize,
    envio: Envio,
    relato: Option<Relato>,
}

/// Uma entrega por vez (a interface e o fundo podem pedir juntas) e uma escrita do estado por vez.
static ENTREGA: Mutex<()> = Mutex::new(());
static ESTADO: Mutex<()> = Mutex::new(());

enum Falha {
    /// Tentar de novo mais tarde.
    Depois(String),
    /// O receptor não quis este relato: repetir não adianta.
    Recusado(String),
}

impl Correio {
    pub fn novo(dados: &Path, endereco: &str) -> Self {
        let e = endereco.trim();
        let e = if e.is_empty() { RECEPTOR } else { e };
        Self {
            pasta: dados.join("feedback"),
            endereco: if endereco_valido(e) {
                e.trim_end_matches('/').to_owned()
            } else {
                String::new()
            },
        }
    }

    /// Há para onde mandar.
    pub fn ligado(&self) -> bool {
        !self.endereco.is_empty()
    }

    fn arquivo(&self, id: &str) -> PathBuf {
        self.pasta.join("envios").join(format!("{id}.json"))
    }

    pub fn estado(&self) -> EstadoFeedback {
        std::fs::read_to_string(self.pasta.join("estado.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn mudar<R>(&self, f: impl FnOnce(&mut EstadoFeedback) -> R) -> std::io::Result<R> {
        let _uma = ESTADO.trava();
        let mut e = self.estado();
        let r = f(&mut e);
        std::fs::create_dir_all(&self.pasta)?;
        let tmp = self.pasta.join("estado.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&e).unwrap_or_default())?;
        std::fs::rename(&tmp, self.pasta.join("estado.json"))?;
        Ok(r)
    }

    /// O estado, com o código da instalação e a data da primeira vez já criados.
    pub fn comecar(&self) -> EstadoFeedback {
        let e = self.estado();
        if !e.instalacao.is_empty() {
            return e;
        }
        let _ = self.mudar(|e| {
            e.instalacao = aleatorio(8);
            e.desde = agora();
        });
        self.estado()
    }

    /// O código de antes de um [`novo_codigo`](Self::novo_codigo) desfeito.
    pub fn voltar_codigo(&self, antes: &str) {
        let _ = self.mudar(|e| antes.clone_into(&mut e.instalacao));
        if let Some(s) = ANTES.trava().take() {
            crate::codigo::voltar(s);
            trilha::descortar();
        }
    }

    /// Troca o código desta instalação: os próximos relatos não se ligam aos de antes, nem pelos códigos das músicas
    /// nem pelo registro, que recomeça.
    pub fn novo_codigo(&self) {
        let _ = self.mudar(|e| e.instalacao = aleatorio(8));
        trilha::cortar();
        *ANTES.trava() = Some(crate::codigo::trocar());
    }

    pub fn cartao_visto(&self) {
        let _ = self.mudar(|e| e.cartao_visto = true);
    }

    /// Guarda o relato na fila; [`entregar`](Self::entregar) manda.
    pub fn guardar(&self, r: &Relato) -> Result<(), ErroRelato> {
        let p = self.arquivo(&r.id);
        std::fs::create_dir_all(p.parent().expect("dentro de feedback/envios"))?;
        std::fs::write(&p, serde_json::to_string(r).unwrap_or_default())?;
        let sobras = self.mudar(|e| {
            e.envios.insert(
                0,
                Envio {
                    id: r.id.clone(),
                    tipo: r.tipo,
                    titulo: r.titulo(),
                    criado: r.criado,
                    andamento: Andamento::NaFila,
                    numero: None,
                    versao: String::new(),
                },
            );
            // os mais antigos já entregues dão lugar; um na fila nunca é esquecido
            let mut n = 0;
            let mut fora = Vec::new();
            e.envios.retain(|x| {
                n += 1;
                let fica = n <= LEMBRAR || x.andamento == Andamento::NaFila;
                if !fica {
                    fora.push(x.id.clone());
                }
                fica
            });
            fora
        })?;
        for id in sobras {
            let _ = std::fs::remove_file(self.arquivo(&id));
        }
        Ok(())
    }

    /// Esquece um envio da lista (e tira da fila, se ainda não saiu).
    pub fn esquecer(&self, id: &str) {
        self.tirar(id);
    }

    /// O mesmo, devolvendo o que saiu, para [`devolver`](Self::devolver).
    pub fn tirar(&self, id: &str) -> Option<Tirado> {
        let relato = self.ler(id);
        let saiu = self
            .mudar(|e| {
                let i = e.envios.iter().position(|x| x.id == id)?;
                Some((i, e.envios.remove(i)))
            })
            .ok()
            .flatten();
        if id.bytes().all(|c| c.is_ascii_hexdigit()) {
            let _ = std::fs::remove_file(self.arquivo(id));
        }
        let (lugar, envio) = saiu?;
        Some(Tirado { lugar, envio, relato })
    }

    /// Põe de volta um envio tirado da lista, no mesmo lugar (e na fila, se ainda não tinha saído).
    pub fn devolver(&self, t: &Tirado) -> std::io::Result<()> {
        if let Some(r) = &t.relato {
            std::fs::write(self.arquivo(&r.id), serde_json::to_string(r).unwrap_or_default())?;
        }
        self.mudar(|e| {
            if !e.envios.iter().any(|x| x.id == t.envio.id) {
                e.envios.insert(t.lugar.min(e.envios.len()), t.envio.clone());
            }
        })
    }

    /// O relato de um envio, como saiu.
    pub fn ler(&self, id: &str) -> Option<Relato> {
        serde_json::from_str(&std::fs::read_to_string(self.arquivo(id)).ok()?).ok()
    }

    fn marcar(&self, id: &str, f: impl FnOnce(&mut Envio)) {
        let _ = self.mudar(|e| {
            if let Some(x) = e.envios.iter_mut().find(|x| x.id == id) {
                f(x);
            }
        });
    }

    /// Manda o que está na fila, do mais antigo ao mais novo. Para na primeira falha de rede (o resto fica para
    /// depois). Devolve quantos saíram.
    pub fn entregar(&self) -> Result<usize, ErroRelato> {
        if !self.ligado() {
            return Ok(0);
        }
        let _uma = ENTREGA.trava();
        let e = self.estado();
        let ontem = agora() - 24 * 3600;
        let mut hoje = e
            .envios
            .iter()
            .filter(|x| x.andamento != Andamento::NaFila && x.criado > ontem)
            .count();
        let fila: Vec<String> = e
            .envios
            .iter()
            .rev()
            .filter(|x| x.andamento == Andamento::NaFila)
            .map(|x| x.id.clone())
            .collect();
        let mut n = 0;
        for id in fila {
            if hoje >= POR_DIA {
                tracing::info!("feedback: limite do dia; o resto sai amanhã");
                break;
            }
            let Some(r) = self.ler(&id) else {
                self.esquecer(&id);
                continue;
            };
            match self.mandar(&r) {
                Ok(numero) => {
                    self.marcar(&id, |x| {
                        x.andamento = Andamento::Recebido;
                        x.numero = Some(numero);
                    });
                    n += 1;
                    hoje += 1;
                }
                Err(Falha::Recusado(m)) => {
                    tracing::warn!("feedback: o receptor recusou um relato: {m}");
                    self.marcar(&id, |x| x.andamento = Andamento::Recusado);
                }
                Err(Falha::Depois(m)) => {
                    tracing::info!("feedback: fica na fila: {m}");
                    return if n > 0 { Ok(n) } else { Err(ErroRelato::Rede(m)) };
                }
            }
        }
        Ok(n)
    }

    const MODO: core_meta::http::Modo = core_meta::http::Modo {
        total: Some(Duration::from_secs(60)),
        conectar: Some(Duration::from_secs(15)),
        resposta: None,
        corpo: None,
        // um receptor não redireciona: seguir levaria o relato a outro lugar
        desvios: 0,
        so_https: false,
    };

    fn mandar(&self, r: &Relato) -> Result<u64, Falha> {
        let mut resp = Self::MODO
            .post(&format!("{}/v1/relatos", self.endereco))
            .header("content-type", "application/json; charset=utf-8")
            .send(serde_json::to_string(r).unwrap_or_default())
            .map_err(|e| Falha::Depois(e.to_string()))?;
        let cod = resp.status().as_u16();
        let corpo = corpo(&mut resp);
        match cod {
            200 | 201 => corpo
                .get("numero")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| Falha::Depois("resposta sem número".into())),
            400 | 413 | 415 | 422 => Err(Falha::Recusado(format!(
                "{cod} {}",
                corpo.get("erro").and_then(|v| v.as_str()).unwrap_or_default()
            ))),
            _ => Err(Falha::Depois(format!("resposta {cod}"))),
        }
    }

    /// Pergunta o andamento dos que ainda não foram resolvidos (os 10 mais recentes).
    pub fn atualizar(&self) {
        if !self.ligado() {
            return;
        }
        let abertos: Vec<(String, u64)> = self
            .estado()
            .envios
            .into_iter()
            .filter(|x| matches!(x.andamento, Andamento::Recebido | Andamento::Andamento))
            .filter_map(|x| Some((x.id, x.numero?)))
            .take(10)
            .collect();
        for (id, numero) in abertos {
            let Ok(mut resp) = Self::MODO
                .get(&format!("{}/v1/relatos/{numero}", self.endereco))
                .header("x-relato", &id)
                .call()
            else {
                return;
            };
            if resp.status().as_u16() != 200 {
                continue;
            }
            let c = corpo(&mut resp);
            let novo = match c.get("estado").and_then(|v| v.as_str()) {
                Some("resolvido") => Andamento::Resolvido,
                Some("andamento") => Andamento::Andamento,
                _ => Andamento::Recebido,
            };
            let versao: String = c
                .get("versao")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .chars()
                .take(20)
                .collect();
            self.marcar(&id, |x| {
                x.andamento = novo;
                x.versao = versao;
            });
        }
    }
}

fn corpo(r: &mut ureq::http::Response<ureq::Body>) -> serde_json::Value {
    r.body_mut()
        .with_config()
        .limit(16 * 1024)
        .read_to_string()
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod testes {
    use std::io::{Read, Write};

    use super::*;

    fn rascunho(tipo: Tipo) -> Rascunho {
        Rascunho {
            tipo,
            gravidade: Some(Gravidade::Incomoda),
            nota: Some(9),
            contato: "ana@exemplo.com".into(),
            campos: vec![
                ("O que aconteceu".into(), "Parou em C:\\Users\\Beltrana\\a.flac".into()),
                ("O que esperava".into(), "  ".into()),
            ],
            com_dados: true,
            com_musicas: false,
            registro: Some(
                "18/12 10:02:11.001 PASSO abriu Soulseek\n18/12 10:02:12.000 app [engine] conta beltrana de \
                 10.0.0.7 tocando Elis senha s3nh4!\n18/12 10:02:13.000 AVISO [sync] falhou\n"
                    .into(),
            ),
            detalhe: vec![],
            legenda: vec![],
            retrato: vec![("Soulseek".into(), "conectado como beltrana".into())],
            sistema: String::new(),
        }
    }

    fn semeados() -> Conhecidos {
        Conhecidos {
            nomes: vec!["Beltrana".into()],
            segredos: vec!["s3nh4!".into()],
            musicas: vec!["Elis".into()],
        }
    }

    #[test]
    fn nada_pessoal_sai_e_a_previa_mostra_tudo() {
        let _um = crate::trilha::UM.trava();
        let r = Relato::montar(rascunho(Tipo::Problema), &semeados(), "abc", "pt-BR").unwrap();
        let mut sem_contato = r.clone();
        sem_contato.contato.clear();
        let j = serde_json::to_string(&sem_contato).unwrap().to_lowercase();
        for x in ["beltrana", "users", "10.0.0.7", "elis", "s3nh4", "ana@"] {
            assert!(!j.contains(x), "{x} em {j}");
        }
        assert_eq!(r.campos.len(), 1, "o campo vazio não vai");
        assert_eq!(r.nota, Some(5));
        assert_eq!(r.contato, "ana@exemplo.com", "o contato é a pessoa que dá");
        assert_eq!(r.passos, "10:02:11 abriu Soulseek › 10:02:13 AVISO [sync] falhou");
        // todo valor do que sai aparece na prévia
        fn valores(v: &serde_json::Value, s: &mut Vec<String>) {
            match v {
                serde_json::Value::String(t) => s.push(t.clone()),
                serde_json::Value::Number(n) => s.push(n.to_string()),
                serde_json::Value::Array(a) => a.iter().for_each(|x| valores(x, s)),
                serde_json::Value::Object(o) => o.values().for_each(|x| valores(x, s)),
                _ => {}
            }
        }
        let mut v = Vec::new();
        valores(&serde_json::to_value(&r).unwrap(), &mut v);
        let p = r.previa();
        for x in v {
            assert!(p.contains(&x), "a prévia não mostra {x}");
        }
    }

    #[test]
    fn musicas_so_com_a_caixa_marcada() {
        let _um = crate::trilha::UM.trava();
        let mut r = rascunho(Tipo::Problema);
        r.com_musicas = true;
        let r = Relato::montar(r, &semeados(), "abc", "pt-BR").unwrap();
        assert!(r.registro.contains("Elis") && !r.registro.contains("beltrana"));
    }

    /// A chave única: desligada, nem o registro nem o estado do app saem, seja qual for o relato.
    #[test]
    fn sem_a_chave_so_vai_o_que_a_pessoa_escreveu() {
        let _um = crate::trilha::UM.trava();
        for tipo in [Tipo::Problema, Tipo::Ideia, Tipo::Opiniao] {
            let mut r = rascunho(tipo);
            r.com_dados = false;
            let r = Relato::montar(r, &semeados(), "abc", "pt-BR").unwrap();
            assert!(r.registro.is_empty() && r.passos.is_empty() && r.retrato.is_empty());
            assert_eq!(r.campos.len(), 1);
        }
        let r = Relato::montar(rascunho(Tipo::Ideia), &semeados(), "abc", "pt-BR").unwrap();
        assert!(
            r.registro.is_empty() && !r.retrato.is_empty(),
            "o registro é só de problemas"
        );
    }

    #[test]
    fn registro_grande_perde_o_comeco() {
        let _um = crate::trilha::UM.trava();
        let t = "linha de teste é\n".repeat(60_000);
        let f = fim_de(&t, 1000);
        assert!(f.len() <= 1000 && f.starts_with("linha"));
        assert_eq!(fim_de("curto", 1000), "curto");
    }

    /// Um receptor de mentira: responde cada pedido com o próximo da lista e devolve o que recebeu.
    fn receptor(respostas: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let e = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let mut vistos = Vec::new();
            for (cod, corpo) in respostas {
                let (mut s, _) = l.accept().unwrap();
                let mut b = Vec::new();
                let mut t = [0u8; 4096];
                loop {
                    let n = s.read(&mut t).unwrap();
                    b.extend_from_slice(&t[..n]);
                    let txt = String::from_utf8_lossy(&b).to_lowercase();
                    if let Some(i) = txt.find("\r\n\r\n") {
                        let len = txt
                            .split("content-length: ")
                            .nth(1)
                            .and_then(|x| x.lines().next()?.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if b.len() >= i + 4 + len {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                vistos.push(String::from_utf8_lossy(&b).into_owned());
                write!(
                    s,
                    "HTTP/1.1 {cod} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corpo}",
                    corpo.len()
                )
                .unwrap();
            }
            vistos
        });
        (e, h)
    }

    #[test]
    fn fila_sem_internet_entrega_e_andamento() {
        let _um = crate::trilha::UM.trava();
        let d = std::env::temp_dir().join(format!("relato_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(!Correio::novo(&d, "http://exemplo.com").ligado(), "só https fora daqui");
        // ninguém escuta nesta porta: fica na fila
        let parado = Correio::novo(&d, "http://127.0.0.1:9");
        let inst = parado.comecar().instalacao;
        assert_eq!(inst.len(), 16);
        let rs: Vec<Relato> = (0..3)
            .map(|_| Relato::montar(rascunho(Tipo::Problema), &semeados(), &inst, "pt-BR").unwrap())
            .collect();
        for r in &rs {
            parado.guardar(r).unwrap();
        }
        assert!(matches!(parado.entregar(), Err(ErroRelato::Rede(_))));
        assert!(
            parado
                .estado()
                .envios
                .iter()
                .all(|e| e.andamento == Andamento::NaFila && e.numero.is_none())
        );

        // o primeiro entra, o segundo é recusado de vez e o terceiro espera (receptor cheio)
        let (url, h) = receptor(vec![
            (201, r#"{"numero":7}"#),
            (422, r#"{"erro":"formato"}"#),
            (429, "{}"),
            (200, r#"{"estado":"resolvido","versao":"1.0.11"}"#),
        ]);
        let c = Correio::novo(&d, &format!("{url}/"));
        assert_eq!(c.entregar().unwrap(), 1);
        let de = |id: &str| c.estado().envios.into_iter().find(|e| e.id == id).unwrap();
        assert_eq!(
            (de(&rs[0].id).andamento, de(&rs[0].id).numero),
            (Andamento::Recebido, Some(7))
        );
        assert_eq!(de(&rs[1].id).andamento, Andamento::Recusado);
        assert_eq!(de(&rs[2].id).andamento, Andamento::NaFila);
        c.atualizar();
        assert_eq!(de(&rs[0].id).andamento, Andamento::Resolvido);
        assert_eq!(de(&rs[0].id).versao, "1.0.11");
        let v = h.join().unwrap();
        assert!(v[0].starts_with("POST /v1/relatos ") && v[0].contains(&rs[0].id));
        assert!(v[3].starts_with("GET /v1/relatos/7 ") && v[3].contains(&rs[0].id));
        assert_eq!(c.ler(&rs[2].id).as_ref(), Some(&rs[2]));
        let antes = c.estado().envios;
        let t = c.tirar(&rs[2].id).unwrap();
        assert!(c.ler(&rs[2].id).is_none() && c.estado().envios.len() == antes.len() - 1);
        c.devolver(&t).unwrap();
        c.devolver(&t).unwrap();
        assert_eq!((c.estado().envios, c.ler(&rs[2].id).as_ref()), (antes, Some(&rs[2])));
        let _ = std::fs::remove_dir_all(&d);
    }
}
