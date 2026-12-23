//! Pedidos que nascem de uma busca (porte do `hub/downloads.py` e do `hub/searches.py`): buscar no
//! Soulseek, ranquear, escolher a fonte (sozinho só com confiança alta), baixar, acompanhar, trocar de
//! fonte se ela falhar, wishlist e discografia. Quando o download termina, o pedido segue pela mesma
//! esteira dos downloads manuais (verificação → importação → conversão).
//!
//! ```text
//! NOVO → BUSCANDO → ESCOLHENDO → NA_FILA → BAIXANDO → VERIFICANDO …
//!           ↘ SEM_RESULTADO ⇄ NA_WISHLIST      ↑ (troca de fonte: a mesma pasta em outro usuário)
//! ```
//!
//! A rede entra por [`Rede`]: buscas e transferências são conferidas pelo relógio ([`Esteira::tique`]),
//! como o hub fazia com a ponte do Nicotine+.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{ErroAcao, Esteira, vem_direto};
use crate::arquivos::{self, dentro_de, mesmo_lugar};
use crate::busca::discografia;
use crate::busca::faltando::{self, Catalogo};
use crate::busca::qualidade::{self, Qualidade};
use crate::busca::ranqueamento::{self, ArquivoFonte, Candidato, Confianca, Opcoes, Resposta, Tipo, partes};
use crate::busca::{Situacao, Transf};
use crate::estados::Estado;
use crate::pedidos::{Mudar, Novo, Pedido, Res, Tipo as TipoPedido};
use crate::texto::tokens;

/// Segundos juntando respostas de uma busca da pessoa.
pub const JANELA_S: f64 = 12.0;
/// Segundos juntando respostas de uma busca automática: é uma a cada 12 minutos, então cada uma
/// espera as respostas lentas também.
pub const JANELA_AUTO_S: f64 = 40.0;
/// De quanto em quanto tempo o relógio tenta de novo as buscas que esperam a vez.
pub const TENTAR_VEZ_S: f64 = 15.0;
/// Origens de pedido feitas pela pessoa (no PC ou no celular): a primeira busca sai na hora.
pub const ORIGENS_DA_PESSOA: [&str; 2] = ["app", "celular"];
pub const MAX_RESPOSTAS: usize = 300;
/// Marca no laudo do pedido que espera a conta do Soulseek ser configurada (`{"plugins": bool}`).
pub const ESPERA_SOULSEEK: &str = "espera_soulseek";
/// Limites das buscas comuns que a esteira faz pela pessoa (o servidor do Soulseek para de passar
/// adiante as buscas de quem busca em rajada). As automáticas não passam por aqui: vão pela wishlist
/// do servidor, uma por intervalo dele ([`crate::busca::Rede::buscar_automatica`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimitesBusca {
    /// segundos entre o começo de uma busca e o da próxima
    pub intervalo_s: f64,
    /// buscas juntando respostas ao mesmo tempo
    pub juntas: usize,
    /// buscas por hora (janela corrida)
    pub por_hora: usize,
}

impl LimitesBusca {
    /// Até a 1.1.0: 1 a cada 5 s, 4 juntas, 60 por hora. Uma lista grande levava o dia inteiro.
    pub const ANTES: LimitesBusca = LimitesBusca {
        intervalo_s: 5.0,
        juntas: 4,
        por_hora: 60,
    };
    /// Desde a 1.1.1, só para pedidos feitos pela pessoa: no ritmo de quem busca à mão (1 a cada
    /// 10 s, 3 juntas, 20 por hora). O que passar disso vai pela vez das automáticas.
    pub const PESSOA: LimitesBusca = LimitesBusca {
        intervalo_s: 10.0,
        juntas: 3,
        por_hora: 20,
    };

    /// Pode começar mais uma busca agora? `recentes`: começos da última hora, do mais antigo ao mais novo.
    pub fn pode(&self, agora: f64, ativas: usize, recentes: &VecDeque<f64>) -> Result<(), String> {
        if ativas >= self.juntas {
            return Err("muitas buscas ao mesmo tempo; espere uma terminar".into());
        }
        if recentes.back().is_some_and(|t| agora - t < self.intervalo_s) {
            return Err("busca muito seguida; espere uns segundos".into());
        }
        if recentes.iter().filter(|t| agora - **t <= 3600.0).count() >= self.por_hora {
            return Err("limite de buscas por hora atingido".into());
        }
        Ok(())
    }
}

#[cfg(test)]
pub const INTERVALO_MIN_S: f64 = LimitesBusca::PESSOA.intervalo_s;
/// Downloads falhando há tanto tempo trocam de fonte (o cliente tenta de novo sozinho em várias falhas).
pub const CARENCIA_FALHA_S: f64 = 120.0;
/// Transferências que sumiram da lista (tiradas pelo usuário) há tanto tempo trocam de fonte.
pub const CARENCIA_SUMIU_S: f64 = 90.0;
/// De quanto em quanto tempo o relógio confere downloads e buscas paradas.
pub const CONFERIR_S: f64 = 20.0;
/// Faixas pedidas de uma vez ao completar um álbum.
pub const MAX_FAIXAS_COMPLETAR: usize = 40;

/// Uma busca juntando respostas.
pub(super) struct Coleta {
    pedido: String,
    inicio: f64,
    /// pela vez das automáticas (junta respostas por mais tempo)
    automatica: bool,
    respostas: Vec<Resposta>,
    /// quantas respostas havia na última vez que os candidatos parciais foram publicados, e quando
    publicadas: usize,
    publicada_em: f64,
}

/// De quanto em quanto tempo, durante a busca, os candidatos até ali são publicados no pedido (quem
/// olha de fora, como o celular, vê os resultados chegando em vez de esperar a janela inteira).
pub const PARCIAL_S: f64 = 2.0;

/// As buscas da esteira (em memória: ao reabrir, o relógio busca de novo o que estava buscando).
#[derive(Default)]
pub(super) struct Buscas {
    ativas: HashMap<u32, Coleta>,
    recentes: VecDeque<f64>,
    /// Algum pedido ficou esperando a vez de buscar (limite de buscas): o relógio tenta assim que der,
    /// não só na conferência de 20 em 20 s (com 8 pedidos de uma vez o último esperava minutos).
    esperando: bool,
    /// a última tentativa de começar as que esperam
    tentou_em: f64,
    /// pedidos que já tiveram a busca da pessoa (as seguintes são automáticas)
    pela_pessoa: std::collections::HashSet<String>,
}

impl Buscas {
    fn de(&self, pedido: &str) -> Option<u32> {
        self.ativas.iter().find(|(_, c)| c.pedido == pedido).map(|(t, _)| *t)
    }

    fn pode(&mut self, agora: f64) -> Result<(), String> {
        while self.recentes.front().is_some_and(|t| agora - t > 3600.0) {
            self.recentes.pop_front();
        }
        let da_pessoa = self.ativas.values().filter(|c| !c.automatica).count();
        LimitesBusca::PESSOA.pode(agora, da_pessoa, &self.recentes)
    }
}

/// O que pedir.
#[derive(Debug, Clone, Default)]
pub struct PedidoDeBusca<'a> {
    pub consulta: &'a str,
    pub tipo: Tipo,
    /// Baixar sozinho se houver candidato de confiança alta.
    pub auto: bool,
    /// Sem resultado agora: fica na wishlist e busca de novo a cada `wishlist_horas`.
    pub wishlist: bool,
    pub com_perdas: bool,
    pub origem: &'a str,
    pub chave_idem: Option<&'a str>,
    /// Campos a mais no laudo (versão melhor, completar álbum).
    pub extra: Map<String, Value>,
}

/// Progresso de um download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct Progresso {
    pub bytes: u64,
    pub total: u64,
    pub arquivos_feitos: usize,
    pub arquivos: usize,
    pub velocidade: u64,
}

/// Resultado de "completar álbum".
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Completar {
    pub artista: String,
    pub album: String,
    pub lancamento: String,
    pub tem: usize,
    pub faltando: Vec<faltando::Faixa>,
    pub pedidos: Vec<String>,
}

/// Uma faixa de um álbum da coleção.
#[derive(Debug, Clone, PartialEq)]
pub struct FaixaDoAlbum {
    pub caminho: PathBuf,
    pub titulo: String,
    /// o artista do álbum (o da faixa, sem ele)
    pub artista: String,
    /// o artista da faixa (o do álbum, sem ele): é quem se busca ao pedir só a faixa
    pub artista_faixa: String,
    pub album: String,
    pub ext: String,
    pub bits: Option<u32>,
    pub taxa: Option<u32>,
}

/// Um álbum da coleção (para versão melhor e completar).
#[derive(Debug, Clone, PartialEq)]
pub struct AlbumDaColecao {
    pub pasta: PathBuf,
    pub artista: String,
    pub album: String,
    pub faixas: Vec<FaixaDoAlbum>,
}

/// O que vira um pedido "completar o álbum" (pelo botão da coleção, ou pelo álbum que os plugins trouxeram em parte).
pub(crate) struct PedidoCompletar<'a> {
    /// as palavras da busca do álbum
    pub consulta: &'a str,
    /// "Artista - Álbum", para o laudo
    pub album_de: &'a str,
    /// como o pedido aparece na tela
    pub nome: &'a str,
    /// a pasta do álbum na coleção
    pub pasta: &'a Path,
    /// `{"titulo", "numero", "disco"}` de cada faixa
    pub faltam: Vec<Value>,
    pub origem: &'a str,
}

/// As faixas que faltam de um pedido "completar o álbum": (título, número).
fn faltam_de(p: &Pedido) -> Vec<(String, String)> {
    p.laudo
        .get("faltam")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .map(|t| {
                    (
                        t.get("titulo").and_then(Value::as_str).unwrap_or("").to_owned(),
                        t.get("numero").and_then(Value::as_str).unwrap_or("").to_owned(),
                    )
                })
                .filter(|(t, _)| !t.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Qual das faixas que faltam este nome de arquivo é (todas as palavras do título nele; o título mais
/// longo ganha, para "Love" não roubar "Real Love").
fn melhor_faltante(faltam: &[(String, String)], nome: &str) -> Option<usize> {
    let no_nome: HashSet<String> = tokens(nome).into_iter().collect();
    faltam
        .iter()
        .enumerate()
        .filter_map(|(i, (titulo, _))| {
            let t = tokens(titulo);
            (!t.is_empty() && t.iter().all(|x| no_nome.contains(x))).then_some((t.len(), i))
        })
        .max()
        .map(|(_, i)| i)
}

/// Os arquivos de áudio de uma fonte que são faixas que faltam (um por faixa, o de nome mais curto).
fn casar_faltantes(faltam: &[(String, String)], arqs: &[ArquivoFonte]) -> Vec<ArquivoFonte> {
    let mut escolhido: HashMap<usize, &ArquivoFonte> = HashMap::new();
    for a in arqs.iter().filter(|f| ranqueamento::e_audio(&f.ext)) {
        if let Some(i) = melhor_faltante(faltam, a.nome()) {
            let fica = escolhido.get(&i).is_none_or(|b| a.nome().len() < b.nome().len());
            if fica {
                escolhido.insert(i, a);
            }
        }
    }
    let mut v: Vec<(usize, ArquivoFonte)> = escolhido.into_iter().map(|(i, a)| (i, a.clone())).collect();
    v.sort_by_key(|(i, _)| *i);
    v.into_iter().map(|(_, a)| a).collect()
}

fn mais_comum(v: impl Iterator<Item = String>) -> Option<String> {
    let mut conta: Vec<(String, usize)> = Vec::new();
    for x in v.filter(|x| !x.trim().is_empty()) {
        match conta.iter_mut().find(|(k, _)| *k == x) {
            Some((_, n)) => *n += 1,
            None => conta.push((x, 1)),
        }
    }
    let max = conta.iter().map(|(_, n)| *n).max()?;
    conta.into_iter().find(|(_, n)| *n == max).map(|(k, _)| k)
}

/// Lê o álbum de uma pasta da coleção pelas tags. Numa pasta com vários álbuns, `album` escolhe as faixas.
/// Lê uma faixa pelas tags e pelas propriedades do áudio (sem título, o nome do arquivo).
pub fn faixa_do_arquivo(f: &Path) -> FaixaDoAlbum {
    use lofty::file::AudioFile;
    let t = crate::metadados::tags::ler(f);
    let (bits, taxa) = lofty::read_from_path(f)
        .map(|a| {
            let p = a.properties();
            (p.bit_depth().map(u32::from), p.sample_rate())
        })
        .unwrap_or((None, None));
    let titulo = t.title.clone().filter(|x| !x.trim().is_empty()).unwrap_or_else(|| {
        f.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    FaixaDoAlbum {
        ext: arquivos::extensao(f),
        caminho: f.to_path_buf(),
        titulo,
        artista: t.albumartist.clone().or(t.artist.clone()).unwrap_or_default(),
        artista_faixa: t.artist.or(t.albumartist).unwrap_or_default(),
        album: t.album.unwrap_or_default(),
        bits,
        taxa,
    }
}

/// O que pedir para trocar arquivos de qualidade ruim (a conferência de "sem perda de verdade").
#[derive(Debug, Clone, PartialEq)]
pub enum AlvoMelhoria {
    /// todas as faixas do álbum (na pasta dele) estão ruins: pede o álbum inteiro
    Album(AlbumDaColecao),
    /// só esta faixa (as outras do álbum estão boas, ou ela está solta numa pasta de avulsas)
    Faixa(FaixaDoAlbum),
}

/// Agrupa os arquivos ruins: o álbum inteiro quando todas as faixas dele estão na lista, senão faixa por
/// faixa. Mantém a ordem em que chegaram.
pub fn alvos_de_melhoria(arquivos: &[PathBuf]) -> Vec<AlvoMelhoria> {
    let mut grupos: Vec<((PathBuf, String), Vec<FaixaDoAlbum>)> = Vec::new();
    for c in arquivos {
        let f = faixa_do_arquivo(c);
        let k = (
            c.parent().map(Path::to_path_buf).unwrap_or_default(),
            f.album.trim().to_lowercase(),
        );
        match grupos.iter_mut().find(|(g, _)| *g == k) {
            Some((_, v)) => v.push(f),
            None => grupos.push((k, vec![f])),
        }
    }
    let mut alvos = Vec::new();
    for ((pasta, album), faixas) in grupos {
        let inteiro = (faixas.len() >= 2 && !album.is_empty())
            .then(|| album_da_pasta(&pasta, Some(&faixas[0].album)))
            .flatten()
            .filter(|a| {
                a.faixas.len() == faixas.len()
                    && a.faixas
                        .iter()
                        .all(|x| faixas.iter().any(|f| mesmo_lugar(&f.caminho, &x.caminho)))
            });
        match inteiro {
            Some(a) => alvos.push(AlvoMelhoria::Album(a)),
            None => alvos.extend(faixas.into_iter().map(AlvoMelhoria::Faixa)),
        }
    }
    alvos
}

pub fn album_da_pasta(pasta: &Path, album: Option<&str>) -> Option<AlbumDaColecao> {
    let mut faixas = Vec::new();
    for f in arquivos::audio_em(pasta) {
        if f.parent()
            .is_some_and(|p| !mesmo_lugar(p, pasta) && !dentro_de(p, pasta))
        {
            continue;
        }
        faixas.push(faixa_do_arquivo(&f));
    }
    if let Some(a) = album.filter(|a| !a.trim().is_empty())
        && faixas.iter().map(|f| f.album.as_str()).collect::<HashSet<_>>().len() > 1
    {
        let mesmas: Vec<FaixaDoAlbum> = faixas
            .iter()
            .filter(|f| faltando::mesmo_titulo(&f.album, a))
            .cloned()
            .collect();
        if !mesmas.is_empty() {
            faixas = mesmas;
        }
    }
    if faixas.is_empty() {
        return None;
    }
    let nome = pasta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(AlbumDaColecao {
        pasta: pasta.to_path_buf(),
        artista: mais_comum(faixas.iter().map(|f| f.artista.clone())).unwrap_or_default(),
        album: album
            .map(str::to_owned)
            .filter(|a| !a.trim().is_empty())
            .or_else(|| mais_comum(faixas.iter().map(|f| f.album.clone())))
            .unwrap_or(nome),
        faixas,
    })
}

/// Título para a busca no Soulseek, sem "(Deluxe Edition)", "[FLAC]" e afins.
pub fn titulo_de_busca(album: &str) -> String {
    let mut s = String::new();
    let mut fundo = 0usize;
    for c in album.chars() {
        match c {
            '(' | '[' | '{' => {
                fundo += 1;
                s.push(' ');
            }
            ')' | ']' | '}' if fundo > 0 => fundo -= 1,
            _ if fundo == 0 => s.push(c),
            _ => {}
        }
    }
    let curto = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if curto.is_empty() { album.to_owned() } else { curto }
}

/// Nome com que o cliente Soulseek grava um arquivo remoto (o `clean_file` do Nicotine+).
pub fn nome_baixado(caminho_virtual: &str) -> String {
    let nome = caminho_virtual.rsplit(['\\', '/']).next().unwrap_or("");
    let trocado: String = nome
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | '?' | ':' | '>' | '<' | '|' | '*' | '"') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let aparado = trocado.trim_start_matches(' ').trim_end_matches(['.', ' ']);
    if aparado.is_empty() {
        "_".repeat(trocado.chars().count().max(1))
    } else {
        aparado.to_owned()
    }
}

/// Todos os tamanhos esperados estão na pasta (nome diferente, mas é o álbum).
fn tamanhos_presentes(destino: &Path, tamanhos: &[u64]) -> bool {
    if tamanhos.is_empty() || !destino.is_dir() {
        return false;
    }
    let mut achados: HashMap<u64, usize> = HashMap::new();
    for e in walkdir::WalkDir::new(destino).into_iter().flatten() {
        if e.file_type().is_file()
            && let Ok(m) = e.metadata()
        {
            *achados.entry(m.len()).or_default() += 1;
        }
    }
    let mut precisa: HashMap<u64, usize> = HashMap::new();
    for t in tamanhos {
        *precisa.entry(*t).or_default() += 1;
    }
    precisa.iter().all(|(t, n)| achados.get(t).copied().unwrap_or(0) >= *n)
}

/// Pedido feito pela pessoa (não filho de outro nem nova tentativa da wishlist): a primeira busca
/// dele sai na hora, no limite [`LimitesBusca::PESSOA`].
fn da_pessoa(p: &Pedido) -> bool {
    ORIGENS_DA_PESSOA.contains(&p.origem.as_str())
        && p.laudo.get("pai").is_none()
        && p.laudo.get("wishlist_desde").is_none()
}

/// Ordem na fila das automáticas (menor primeiro): o que tem mais chance de achar vai antes. Pedido
/// da pessoa; depois álbum (pasta inteira, muita gente tem) antes de faixa solta; por último o que já
/// buscou sem achar (nova tentativa da wishlist).
fn prioridade(p: &Pedido) -> u8 {
    let faixa = u8::from(p.laudo.pointer("/busca/tipo").and_then(Value::as_str) == Some("faixa"));
    let de_novo = u8::from(p.laudo.get("wishlist_desde").is_some());
    if da_pessoa(p) { 0 } else { 1 + faixa + 2 * de_novo }
}

fn agora_unix() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub(super) fn relogio_padrao() -> super::Relogio {
    std::sync::Arc::new(agora_unix)
}

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn busca_de(p: &Pedido) -> Map<String, Value> {
    p.laudo.get("busca").map(obj).unwrap_or_default()
}

fn sim(m: &Map<String, Value>, k: &str) -> bool {
    m.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn tipo_de(m: &Map<String, Value>) -> Tipo {
    match m.get("tipo").and_then(Value::as_str) {
        Some("faixa") => Tipo::Faixa,
        Some("artista") => Tipo::Artista,
        _ => Tipo::Album,
    }
}

fn candidato_de(v: &Value) -> Option<Candidato> {
    serde_json::from_value(v.clone())
        .ok()
        .filter(|c: &Candidato| !c.id.is_empty())
}

impl Esteira {
    fn agora(&self) -> f64 {
        (self.relogio)()
    }

    pub(super) fn mexer_laudo(&self, id: &str, f: impl FnOnce(&mut Map<String, Value>)) -> Res<Pedido> {
        let p = self.exigir(id)?;
        let mut m = obj(&p.laudo);
        f(&mut m);
        self.pedidos.alterar(
            id,
            &Mudar {
                laudo: Some(Value::Object(m)),
                ..Default::default()
            },
        )
    }

    // Criação ---------------------------------------------------------------------------------

    /// Cria um pedido de busca e já começa a buscar. Com `chave_idem` repetida, devolve o que já existe.
    pub fn pedir(&mut self, b: &PedidoDeBusca<'_>) -> Res<Pedido> {
        let consulta = b.consulta.split_whitespace().collect::<Vec<_>>().join(" ");
        let curto: String = consulta.chars().take(120).collect();
        let titulo = if b.tipo == Tipo::Artista {
            format!("Discografia: {curto}")
        } else {
            curto
        };
        // a mesma busca já andando (toque duplo, o celular e o PC pedindo juntos): é o mesmo pedido. Dois
        // baixavam para a mesma pasta, e o segundo achava a pasta vazia depois que o primeiro importava.
        if b.extra.is_empty() {
            let andando = [
                Estado::Novo,
                Estado::Buscando,
                Estado::Escolhendo,
                Estado::NaFila,
                Estado::Baixando,
                Estado::Verificando,
                Estado::Importando,
                Estado::Convertendo,
            ];
            let igual = self.pedidos.listar(&andando, 500)?.into_iter().find(|p| {
                p.laudo.get("faltam").is_none()
                    && p.laudo.pointer("/busca/tipo").and_then(Value::as_str) == Some(b.tipo.chave())
                    && p.consulta.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&consulta))
            });
            if let Some(p) = igual {
                self.log(format!("{}: pedido repetido, fica o que já anda", p.titulo));
                return Ok(p);
            }
        }
        let motivo = format!("pedido ({}){}", b.origem, if b.auto { " automático" } else { "" });
        let p = self.pedidos.criar(&Novo {
            // completar o álbum busca como álbum, mas o que chega são faixas soltas para a pasta que existe
            tipo: if b.tipo == Tipo::Faixa || b.extra.contains_key("faltam") {
                TipoPedido::Faixas
            } else {
                TipoPedido::Pasta
            },
            origem: b.origem,
            titulo: &titulo,
            estado: Estado::Novo,
            pasta_fonte: None,
            arquivos: &[],
            consulta: Some(&consulta),
            chave_idem: b.chave_idem,
            motivo: &motivo,
        })?;
        if p.estado != Estado::Novo || p.laudo.get("busca").is_some() {
            return Ok(p); // idempotência: já existia
        }
        let (tipo, auto, wishlist, com_perdas) = (b.tipo, b.auto, b.wishlist, b.com_perdas);
        let extra = b.extra.clone();
        let p = self.mexer_laudo(&p.id, |m| {
            m.extend(extra);
            m.insert(
                "busca".into(),
                json!({"tipo": tipo.chave(), "auto": auto, "wishlist": wishlist, "com_perdas": com_perdas}),
            );
        })?;
        self.iniciar_busca(&p)?;
        self.exigir(&p.id)
    }

    /// Tem uma busca na rede juntando respostas para este pedido.
    pub(super) fn buscando_na_rede(&self, id: &str) -> bool {
        self.buscas.ativas.values().any(|c| c.pedido == id)
    }

    /// Começa (ou recomeça) a busca do pedido. Sem rede ou no limite, espera em Buscando: o relógio tenta
    /// de novo.
    pub(super) fn iniciar_busca(&mut self, p: &Pedido) -> Res<()> {
        if self.tentar_direta(p)? {
            return Ok(());
        }
        if super::direta::so_plugins(p) {
            // a troca das verificações: sem plugin que a traga, para aqui (nunca o Soulseek)
            let motivo = "nenhum plugin trouxe esta versão";
            if p.estado != Estado::Buscando {
                self.pedidos.mover(&p.id, Estado::Buscando, motivo)?;
            }
            return self.pedidos.mover(&p.id, Estado::SemResultado, motivo).map(drop);
        }
        if !self.soulseek_configurado() {
            return self.esperar_soulseek(p, None).map(drop);
        }
        if p.laudo.get(ESPERA_SOULSEEK).is_some() {
            self.mexer_laudo(&p.id, |m| {
                m.remove(ESPERA_SOULSEEK);
            })?;
        }
        let termo = p.consulta.clone().unwrap_or_else(|| p.titulo.clone());
        let agora = self.agora();
        let pessoa = da_pessoa(p) && !self.buscas.pela_pessoa.contains(&p.id);
        let tentativa = match &self.rede {
            None => Err("Soulseek desligado".to_owned()),
            Some(r) => {
                let ja = if pessoa {
                    self.buscas
                        .pode(agora)
                        .and_then(|()| r.buscar(&termo))
                        .map(|t| (t, false))
                } else {
                    Err(String::new())
                };
                ja.or_else(|_| r.buscar_automatica(&termo).map(|t| (t, true)))
            }
        };
        match tentativa {
            Err(e) => {
                self.buscas.esperando = true;
                if p.estado != Estado::Buscando {
                    self.pedidos
                        .mover(&p.id, Estado::Buscando, &format!("esperando para buscar ({e})"))?;
                }
            }
            Ok((token, automatica)) => {
                if !automatica {
                    self.buscas.recentes.push_back(agora);
                    self.buscas.pela_pessoa.insert(p.id.clone());
                }
                self.buscas.ativas.insert(
                    token,
                    Coleta {
                        pedido: p.id.clone(),
                        inicio: agora,
                        automatica,
                        respostas: Vec::new(),
                        publicadas: 0,
                        publicada_em: agora,
                    },
                );
                if p.estado != Estado::Buscando {
                    self.pedidos.mover_com(
                        &p.id,
                        Estado::Buscando,
                        if automatica {
                            "buscando no Soulseek (vez das automáticas)"
                        } else {
                            "buscando no Soulseek"
                        },
                        &json!({"termo": termo}),
                        None,
                    )?;
                }
                self.log(format!("{}: buscando \"{termo}\"", p.titulo));
            }
        }
        Ok(())
    }

    /// A conta do Soulseek está pronta para buscar? A mesma pergunta para todo pedido: o da Esteira, o da
    /// wishlist, o do celular, o do Spotify e o "Baixar" das mais tocadas, todos passam por aqui.
    pub fn soulseek_configurado(&self) -> bool {
        self.rede.as_ref().is_some_and(|r| r.configurada())
    }

    /// Sem Soulseek configurado: o pedido fica "esperando o Soulseek" (em Buscando, com a marca no laudo), a
    /// pessoa é avisada uma vez, e o relógio retoma sozinho quando a conta for ligada. `plugins`: por que os
    /// plugins não trouxeram, quando foram tentados.
    pub(super) fn esperar_soulseek(&mut self, p: &Pedido, plugins: Option<&str>) -> Res<Pedido> {
        self.buscas.esperando = true;
        if p.laudo.get(ESPERA_SOULSEEK).is_some() && p.estado == Estado::Buscando {
            return Ok(p.clone());
        }
        let tentou = plugins.is_some();
        self.mexer_laudo(&p.id, |m| {
            m.insert(ESPERA_SOULSEEK.into(), json!({ "plugins": tentou }));
        })?;
        let texto = match plugins {
            Some(m) => i18n::trf!(
                "não deu pelos plugins ({motivo}), e o Soulseek não está configurado: esperando o Soulseek",
                motivo = m
            ),
            None => i18n::tr!("o Soulseek não está configurado: esperando o Soulseek").to_owned(),
        };
        self.log(format!("{}: {texto}", p.titulo));
        let aviso = if tentou {
            i18n::tr!(
                "Não deu pelos plugins, e o Soulseek não está configurado. Configure a conta e o pedido continua sozinho."
            )
        } else {
            i18n::tr!("O Soulseek não está configurado. Configure a conta e o pedido continua sozinho.")
        };
        self.informar(i18n::tr!("Esperando o Soulseek"), &format!("{}: {aviso}", p.titulo));
        self.pedidos.mover(&p.id, Estado::Buscando, &texto)
    }

    /// Passo de Buscando (retomada): busca de novo se não há busca ativa.
    pub(super) fn passo_buscar(&mut self, p: &Pedido) -> Res<()> {
        if self.buscas.de(&p.id).is_none() {
            self.iniciar_busca(p)?;
        }
        Ok(())
    }

    // Relógio ---------------------------------------------------------------------------------

    /// Chamado de segundo em segundo: junta respostas, fecha buscas, confere downloads e a wishlist.
    pub fn tique(&mut self) {
        let agora = self.agora();
        if let Err(e) = self.conferir_direta() {
            tracing::warn!("esteira: plugins: {e}");
        }
        if let Err(e) = self.coletar(agora, false) {
            tracing::warn!("esteira: buscas: {e}");
        }
        if self.buscas.esperando && (self.buscas.pode(agora).is_ok() || agora - self.buscas.tentou_em >= TENTAR_VEZ_S) {
            self.buscas.esperando = false;
            self.buscas.tentou_em = agora;
            if let Err(e) = self.retomar_buscas_esperando() {
                tracing::warn!("esteira: buscas esperando: {e}");
            }
        }
        if agora - self.ultima_conferida >= CONFERIR_S {
            self.ultima_conferida = agora;
            if let Err(e) = self.conferir_downloads() {
                tracing::warn!("esteira: downloads: {e}");
            }
            if let Err(e) = self.conferir_wishlist() {
                tracing::warn!("esteira: wishlist: {e}");
            }
        }
    }

    /// Começa as buscas que esperavam a vez, do pedido mais antigo para o mais novo (as que ainda não
    /// couberem voltam a esperar).
    fn retomar_buscas_esperando(&mut self) -> Res<()> {
        let mut esperando: Vec<Pedido> = self
            .pedidos
            .listar(&[Estado::Buscando], 500)?
            .into_iter()
            .filter(|p| self.buscas.de(&p.id).is_none() && p.laudo.get("busca").is_some())
            .collect();
        // o banco devolve do mais recente para o mais antigo; no mesmo milissegundo, vale essa ordem
        esperando.reverse();
        esperando.sort_by_key(|p| (prioridade(p), p.criado));
        for p in esperando {
            // a vez das automáticas é uma por intervalo: as outras tentam de novo daqui a pouco
            self.iniciar_busca(&p)?;
        }
        Ok(())
    }

    /// Junta as respostas novas e fecha as buscas que deram o tempo (ou todas, com `fechar`).
    pub fn coletar(&mut self, agora: f64, fechar: bool) -> Res<()> {
        let tokens_: Vec<u32> = self.buscas.ativas.keys().copied().collect();
        let mut prontas = Vec::new();
        let mut parciais = Vec::new();
        for t in tokens_ {
            let novas = match (&self.rede, self.buscas.ativas.get(&t)) {
                (Some(r), Some(c)) => r.respostas(t, c.respostas.len()),
                _ => Vec::new(),
            };
            if let Some(c) = self.buscas.ativas.get_mut(&t) {
                c.respostas.extend(novas);
                let janela = if c.automatica { JANELA_AUTO_S } else { JANELA_S };
                if fechar || c.respostas.len() >= MAX_RESPOSTAS || agora - c.inicio >= janela {
                    prontas.push(t);
                } else if c.respostas.len() > c.publicadas && agora - c.publicada_em >= PARCIAL_S {
                    c.publicadas = c.respostas.len();
                    c.publicada_em = agora;
                    parciais.push(t);
                }
            }
        }
        for t in parciais {
            if let Err(e) = self.publicar_parcial(t) {
                tracing::warn!("esteira: resultados parciais: {e}");
            }
        }
        for t in prontas {
            if let Some(c) = self.buscas.ativas.remove(&t) {
                if let Some(r) = &self.rede {
                    r.encerrar(t);
                }
                self.terminar_busca(c)?;
            }
        }
        Ok(())
    }

    fn confiabilidade(&self, respostas: &[Resposta]) -> HashMap<String, f64> {
        let mut m = HashMap::new();
        for u in respostas.iter().map(|r| r.usuario.as_str()).collect::<HashSet<_>>() {
            if let Ok(r) = self.pedidos.banco().reputacao(u)
                && r.entregas + r.falhas > 0
            {
                m.insert(
                    u.to_owned(),
                    f64::from(r.entregas + 1) / f64::from(r.entregas + r.falhas + 2),
                );
            }
        }
        m
    }

    /// Os candidatos até aqui de uma busca ainda aberta, gravados no pedido (o estado não muda; ao fechar
    /// a janela, `terminar_busca` decide como sempre).
    fn publicar_parcial(&mut self, token: u32) -> Res<()> {
        let Some(c) = self.buscas.ativas.get(&token) else {
            return Ok(());
        };
        let Some(p) = self.pedidos.obter(&c.pedido)? else {
            return Ok(());
        };
        if p.estado != Estado::Buscando || tipo_de(&busca_de(&p)) == Tipo::Artista {
            return Ok(());
        }
        let cands = self.ranquear_coleta(&p, &c.respostas);
        self.guardar_candidatos(&p.id, &cands)
    }

    fn ranquear_coleta(&self, p: &Pedido, respostas: &[Resposta]) -> Vec<Candidato> {
        let b = busca_de(p);
        let tipo = tipo_de(&b);
        let op = Opcoes {
            tipo: if tipo == Tipo::Faixa { Tipo::Faixa } else { Tipo::Album },
            com_perdas: sim(&b, "com_perdas"),
            confiabilidade: self.confiabilidade(respostas),
            ..Default::default()
        };
        let consulta = p.consulta.clone().unwrap_or_else(|| p.titulo.clone());
        let mut cands = ranqueamento::ranquear(&consulta, respostas, &op);
        if let Some(f) = &self.ja_tenho {
            for x in &mut cands {
                x.na_colecao = (!x.artista.is_empty() || !x.album.is_empty()) && f(&x.artista, &x.album);
            }
        }
        cands
    }

    fn terminar_busca(&mut self, c: Coleta) -> Res<()> {
        let Some(p) = self.pedidos.obter(&c.pedido)? else {
            return Ok(());
        };
        if p.estado != Estado::Buscando {
            return Ok(());
        }
        let cands = self.ranquear_coleta(&p, &c.respostas);
        let n = c.respostas.len();
        self.mexer_laudo(&p.id, |m| {
            m.insert("respostas".into(), json!(n));
        })?;
        self.busca_terminou(&p, cands)
    }

    fn busca_terminou(&mut self, p: &Pedido, mut cands: Vec<Candidato>) -> Res<()> {
        let b = busca_de(p);
        if tipo_de(&b) == Tipo::Artista && !cands.is_empty() {
            return self.discografia(p, &cands);
        }
        let atual: Option<Qualidade> = p
            .laudo
            .get("qualidade_atual")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        if sim(&obj(&p.laudo), "melhorar")
            && let Some(atual) = atual
        {
            // versão melhor: só ficam os candidatos de qualidade maior que a do álbum que já existe
            cands.retain(|c| qualidade::melhor(c, atual));
            if cands.is_empty() {
                self.guardar_candidatos(&p.id, &cands)?;
                let motivo = format!("nenhuma versão melhor que a sua ({})", qualidade::descrever(atual));
                let p = self.pedidos.mover(&p.id, Estado::SemResultado, &motivo)?;
                if sim(&b, "wishlist") {
                    self.a_wishlist(&p, "na wishlist: procuro uma versão melhor de novo sozinho")?;
                }
                return Ok(());
            }
        }
        // completar o álbum: só servem as pastas com alguma das faixas que faltam; as que têm todas
        // primeiro (o ranqueamento decide o empate), e só essas podem ir sozinhas
        let faltam = faltam_de(p);
        let mut cobre_tudo = true;
        if !faltam.is_empty() {
            let mut com: Vec<(usize, Candidato)> = cands
                .into_iter()
                .map(|c| (casar_faltantes(&faltam, &c.fonte.arquivos).len(), c))
                .filter(|(n, _)| *n > 0)
                .collect();
            com.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
            cobre_tudo = com.first().is_some_and(|(n, _)| *n >= faltam.len());
            cands = com.into_iter().map(|(_, c)| c).collect();
        }
        self.guardar_candidatos(&p.id, &cands)?;
        if cands.is_empty() {
            let p = self
                .pedidos
                .mover(&p.id, Estado::SemResultado, "nada encontrado no Soulseek")?;
            if sim(&b, "wishlist") {
                self.a_wishlist(&p, "na wishlist: procuro de novo sozinho")?;
            }
            return Ok(());
        }
        if p.laudo.get("wishlist_desde").is_some() {
            self.notificar("Achei um pedido da wishlist", &p.titulo);
        }
        let n = cands.len();
        if sim(&b, "auto") && cands[0].confianca == Confianca::Alta && cobre_tudo {
            let p = self.pedidos.mover(
                &p.id,
                Estado::Escolhendo,
                &format!("{n} candidato(s); escolhido o melhor"),
            )?;
            return self.escolher_interno(&p, &cands[0], "escolha automática (confiança alta)");
        }
        let mut motivo = format!("{n} candidato(s): escolha um");
        if sim(&b, "auto") {
            motivo.push_str(" (nenhum com confiança alta para baixar sozinho)");
        }
        self.pedidos.mover(&p.id, Estado::Escolhendo, &motivo)?;
        Ok(())
    }

    fn guardar_candidatos(&self, id: &str, cands: &[Candidato]) -> Res<()> {
        let v = json!(cands);
        self.mexer_laudo(id, |m| {
            m.insert("candidatos".into(), v);
        })?;
        Ok(())
    }

    /// Os candidatos guardados no pedido, o melhor primeiro.
    pub fn candidatos(&self, id: &str) -> Res<Vec<Candidato>> {
        let p = self.exigir(id)?;
        Ok(p.laudo
            .get("candidatos")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default())
    }

    // Wishlist e discografia ------------------------------------------------------------------

    /// O usuário põe na wishlist um pedido sem resultado.
    pub fn para_wishlist(&mut self, id: &str) -> Result<Pedido, ErroAcao> {
        let p = self.exigir(id)?;
        if p.estado == Estado::NaWishlist {
            return Ok(p);
        }
        if p.estado != Estado::SemResultado {
            return Err(ErroAcao::Conflito(
                "só vai para a wishlist um pedido sem resultado".into(),
            ));
        }
        Ok(self.a_wishlist(&p, "posto na wishlist (usuário)")?)
    }

    fn a_wishlist(&mut self, p: &Pedido, motivo: &str) -> Res<Pedido> {
        let agora = self.agora();
        let proxima = agora + self.ajustes.wishlist_horas * 3600.0;
        self.mexer_laudo(&p.id, |m| {
            let mut b = m.get("busca").map(obj).unwrap_or_default();
            b.insert("wishlist".into(), json!(true));
            m.insert("busca".into(), Value::Object(b));
            if m.get("wishlist_desde").is_none() {
                m.insert("wishlist_desde".into(), json!(agora));
            }
            m.insert("wishlist_proxima".into(), json!(proxima));
        })?;
        self.pedidos.mover(&p.id, Estado::NaWishlist, motivo)
    }

    /// Relógio: no máximo UMA busca da wishlist por vez (respeita os limites de busca).
    pub fn conferir_wishlist(&mut self) -> Res<()> {
        // sem conta, a wishlist espera quieta: nenhuma tentativa gasta, nenhum pedido sai dela à toa
        if !self.soulseek_configurado() {
            return Ok(());
        }
        let agora = self.agora();
        let vencido = self
            .pedidos
            .listar(&[Estado::NaWishlist], 500)?
            .into_iter()
            .filter(|p| num(&p.laudo, "wishlist_proxima") <= agora)
            .min_by(|a, b| num(&a.laudo, "wishlist_proxima").total_cmp(&num(&b.laudo, "wishlist_proxima")));
        let Some(p) = vencido else { return Ok(()) };
        let proxima = agora + self.ajustes.wishlist_horas * 3600.0;
        let p = self.mexer_laudo(&p.id, |m| {
            let n = m.get("wishlist_tentativas").and_then(Value::as_u64).unwrap_or(0);
            m.insert("wishlist_proxima".into(), json!(proxima));
            m.insert("wishlist_tentativas".into(), json!(n + 1));
        })?;
        self.iniciar_busca(&p)
    }

    /// Discografia: um pedido de álbum para cada álbum novo do artista (o melhor candidato de cada).
    fn discografia(&mut self, p: &Pedido, cands: &[Candidato]) -> Res<()> {
        let consulta = p.consulta.clone().unwrap_or_else(|| p.titulo.clone());
        let achados = discografia::escolhas(&consulta, cands);
        let auto = sim(&busca_de(p), "auto");
        let (mut filhos, mut pulados) = (Vec::new(), 0usize);
        for e in &achados {
            if e.na_colecao {
                pulados += 1;
                continue;
            }
            let chave_album = discografia::chave_album(&e.album);
            let idem = format!("{}:{chave_album}", p.id);
            let titulo = e.candidato.titulo();
            let motivo = format!("discografia ({})", p.titulo);
            let filho = self.pedidos.criar(&Novo {
                tipo: TipoPedido::Pasta,
                origem: &p.origem,
                titulo: &titulo,
                estado: Estado::Novo,
                pasta_fonte: None,
                arquivos: &[],
                consulta: None,
                chave_idem: Some(&idem),
                motivo: &motivo,
            })?;
            filhos.push(filho.id.clone());
            if filho.estado != Estado::Novo {
                continue;
            }
            // as outras cópias do mesmo álbum, para escolher ou trocar
            let mesmas: Vec<&Candidato> = cands
                .iter()
                .filter(|c| discografia::chave_album(&c.album) == chave_album)
                .collect();
            let pai = p.id.clone();
            self.mexer_laudo(&filho.id, |m| {
                m.insert("pai".into(), json!(pai));
                m.insert("busca".into(), json!({"tipo": "album", "auto": auto}));
                m.insert("candidatos".into(), json!(mesmas));
            })?;
            self.pedidos
                .mover(&filho.id, Estado::Buscando, "parte da discografia")?;
            if auto && discografia::automatico(e) {
                let f = self
                    .pedidos
                    .mover(&filho.id, Estado::Escolhendo, "parte da discografia")?;
                self.escolher_interno(&f, &e.candidato, "discografia: melhor cópia do álbum")?;
            } else {
                self.pedidos.mover_com(
                    &filho.id,
                    Estado::Escolhendo,
                    "parte da discografia",
                    &Value::Null,
                    Some("escolha a fonte deste álbum"),
                )?;
            }
        }
        let nota = discografia::resumo(filhos.len(), pulados);
        let albuns: Vec<Value> = achados
            .iter()
            .map(|e| json!({"album": e.album, "ano": e.ano, "na_colecao": e.na_colecao}))
            .collect();
        let f2 = filhos.clone();
        self.mexer_laudo(&p.id, |m| {
            m.insert("filhos".into(), json!(f2));
            m.insert("albuns".into(), json!(albuns));
        })?;
        self.pedidos.mover(&p.id, Estado::Escolhendo, &nota)?;
        self.pedidos.mover(&p.id, Estado::Concluido, &nota)?;
        self.log(format!("{}: {nota}", p.titulo));
        Ok(())
    }

    // Escolha e troca de fonte ----------------------------------------------------------------

    /// O usuário escolhe um candidato (também troca a fonte de um pedido na fila ou baixando).
    pub fn escolher(&mut self, id: &str, candidato: &str) -> Result<Pedido, ErroAcao> {
        let mut p = self.exigir(id)?;
        let atual = candidato_de(&p.candidato);
        let cand = self
            .candidatos(id)?
            .into_iter()
            .chain(atual)
            .find(|c| c.id == candidato)
            .ok_or_else(|| ErroAcao::Conflito(format!("candidato desconhecido: {candidato}")))?;
        match p.estado {
            Estado::NaFila | Estado::Baixando => {
                self.abandonar_fonte(&p, "trocado pelo usuário", false)?;
                p = self
                    .pedidos
                    .mover(id, Estado::Escolhendo, "trocando de fonte (usuário)")?;
            }
            Estado::SemResultado | Estado::NaWishlist => {
                self.pedidos.mover(id, Estado::Buscando, "escolha manual")?;
                p = self.pedidos.mover(id, Estado::Escolhendo, "escolha manual")?;
            }
            Estado::Escolhendo => {}
            // escolheu entre os resultados parciais, com a busca ainda aberta: ela para aqui
            Estado::Buscando => {
                if let Some(t) = self.buscas.de(id) {
                    self.buscas.ativas.remove(&t);
                    if let Some(r) = &self.rede {
                        r.encerrar(t);
                    }
                }
                p = self
                    .pedidos
                    .mover(id, Estado::Escolhendo, "escolhido durante a busca")?;
            }
            _ => {
                return Err(ErroAcao::Conflito(
                    "este pedido não está esperando uma escolha de fonte".into(),
                ));
            }
        }
        self.escolher_interno(&p, &cand, "fonte escolhida pelo usuário")?;
        Ok(self.exigir(id)?)
    }

    fn escolher_interno(&mut self, p: &Pedido, cand: &Candidato, motivo: &str) -> Res<()> {
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                candidato: Some(json!(cand)),
                titulo: Some(cand.titulo()),
                ..Default::default()
            },
        )?;
        self.mexer_laudo(&p.id, |m| {
            m.insert("download".into(), json!({}));
        })?;
        let p = self.pedidos.mover_com(
            &p.id,
            Estado::NaFila,
            motivo,
            &json!({"candidato": cand.id, "usuario": cand.fonte.usuario}),
            None,
        )?;
        self.passo_fila(&p)
    }

    fn arquivos_para_baixar(p: &Pedido, c: &Candidato) -> Vec<ArquivoFonte> {
        let arqs = c.fonte.arquivos.clone();
        // completar o álbum (retorno R9, item 18): da pasta do álbum, só as faixas que faltam
        let faltam = faltam_de(p);
        if !faltam.is_empty() {
            let achadas = casar_faltantes(&faltam, &arqs);
            if !achadas.is_empty() {
                return achadas;
            }
        }
        if p.tipo == TipoPedido::Faixas
            && let Some(q) = &p.consulta
        {
            let audio: Vec<&ArquivoFonte> = arqs.iter().filter(|f| ranqueamento::e_audio(&f.ext)).collect();
            let q: HashSet<String> = tokens(q).into_iter().collect();
            let melhor = audio.into_iter().max_by(|a, b| {
                let pontos = |f: &ArquivoFonte| tokens(f.nome()).into_iter().filter(|t| q.contains(t)).count();
                (pontos(a), std::cmp::Reverse(a.caminho.len())).cmp(&(pontos(b), std::cmp::Reverse(b.caminho.len())))
            });
            if let Some(m) = melhor {
                return vec![m.clone()];
            }
        }
        arqs
    }

    /// Passo de Na fila: manda o Soulseek baixar, uma vez (idempotente).
    pub(super) fn passo_fila(&mut self, p: &Pedido) -> Res<()> {
        if p.laudo.pointer("/download/na_fila").and_then(Value::as_bool) == Some(true) {
            return Ok(());
        }
        let Some(cand) = candidato_de(&p.candidato) else {
            self.pedidos.falhar(&p.id, "candidato sem arquivos para baixar")?;
            return Ok(());
        };
        let arqs = Self::arquivos_para_baixar(p, &cand);
        let usuario = cand.fonte.usuario.clone();
        if usuario.is_empty() || arqs.is_empty() {
            self.pedidos.falhar(&p.id, "candidato sem arquivos para baixar")?;
            return Ok(());
        }
        let Some(recebidos) = self.ajustes.recebidos.clone() else {
            self.pedidos
                .falhar(&p.id, "sem pasta de recebidos para os downloads ([esteira] recebidos)")?;
            return Ok(());
        };
        if self.rede.is_none() {
            self.log(format!("{}: Soulseek desligado; baixa quando conectar", p.titulo));
            return Ok(());
        }
        let pasta = cand.fonte.pasta.clone();
        let (_, album, ano) = ranqueamento::descrever_pasta(&pasta);
        let nome = match (ano, album.is_empty()) {
            (Some(a), false) => format!("({a}) {album}"),
            (None, false) => album,
            _ => partes(&pasta).last().map_or("pedido".into(), |s| (*s).to_owned()),
        };
        let mut destino = recebidos.join(arquivos::limpar_nome(&nome));
        let ocupada = std::fs::read_dir(&destino).is_ok_and(|mut d| d.next().is_some());
        if ocupada && p.pasta_fonte.as_deref().is_none_or(|f| !mesmo_lugar(f, &destino)) {
            let id6: String = p.id.chars().take(6).collect();
            destino = recebidos.join(format!("{} [{id6}]", arquivos::limpar_nome(&nome)));
        }
        // CD1/CD2: cada subpasta vai para a subpasta equivalente
        let mut grupos: Vec<(String, Vec<ArquivoFonte>)> = Vec::new();
        for f in arqs {
            let pr = partes(&f.caminho);
            let pai = pr[..pr.len().saturating_sub(1)].join("\\");
            let sub = if pai.to_lowercase().starts_with(&pasta.to_lowercase()) {
                // `get`: caixas diferentes podem ter tamanhos diferentes
                pai.get(pasta.len()..).unwrap_or_default().trim_matches('\\').to_owned()
            } else {
                String::new()
            };
            match grupos.iter_mut().find(|(s, _)| *s == sub) {
                Some((_, v)) => v.push(f),
                None => grupos.push((sub, vec![f])),
            }
        }
        grupos.sort_by(|a, b| a.0.cmp(&b.0));
        let alvo_de = |sub: &str| -> PathBuf {
            partes(sub)
                .into_iter()
                .fold(destino.clone(), |d, s| d.join(arquivos::limpar_nome(s)))
        };
        let mut esperados = Vec::new();
        let mut caminhos = Vec::new();
        let mut total = 0u64;
        for (sub, itens) in &grupos {
            let alvo = alvo_de(sub);
            let pedido_rede = self.rede.as_ref().expect("visto acima").baixar(&usuario, itens, &alvo);
            if let Err(e) = pedido_rede {
                self.log(format!(
                    "{}: não consegui pedir o download ({e}); tento de novo depois",
                    p.titulo
                ));
                return Ok(());
            }
            for f in itens {
                esperados.push(alvo.join(nome_baixado(&f.caminho)));
                caminhos.push(f.caminho.clone());
                total += f.tamanho;
            }
        }
        let agora = self.agora();
        let dl = json!({
            "na_fila": true, "usuario": usuario, "destino": destino, "quando": agora,
            "caminhos": caminhos, "esperados": esperados, "total": total,
        });
        self.mexer_laudo(&p.id, |m| {
            m.insert("download".into(), dl);
        })?;
        let audio: Vec<PathBuf> = esperados.iter().filter(|e| arquivos::e_fonte(e)).cloned().collect();
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                pasta_fonte: Some(destino),
                arquivos: (p.tipo == TipoPedido::Faixas).then_some(audio),
                ..Default::default()
            },
        )?;
        self.log(format!(
            "{}: {} arquivo(s) na fila (de {usuario})",
            p.titulo,
            caminhos.len()
        ));
        Ok(())
    }

    /// Larga a fonte atual: cancela as transferências, apaga o que chegou dela e anota que já foi tentada.
    fn abandonar_fonte(&mut self, p: &Pedido, motivo: &str, falhou: bool) -> Res<()> {
        if let Some(d) = &self.direta {
            d.cancelar(&p.id);
        }
        let dl = p.laudo.get("download").cloned().unwrap_or(Value::Null);
        let usuario = dl.get("usuario").and_then(Value::as_str).unwrap_or("").to_owned();
        let caminhos: Vec<String> = dl
            .get("caminhos")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        if !usuario.is_empty() && !caminhos.is_empty() {
            if let Some(r) = &self.rede {
                r.cancelar(&usuario, &caminhos);
            }
            if falhou {
                let _ = self.pedidos.banco().registrar_par(&usuario, false);
            }
        }
        // o que chegou da fonte abandonada não pode se misturar com o da próxima
        let esperados: Vec<PathBuf> = dl
            .get("esperados")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        for e in &esperados {
            let _ = std::fs::remove_file(e);
        }
        if let Some(d) = dl.get("destino").and_then(Value::as_str) {
            let mut pastas: Vec<PathBuf> = walkdir::WalkDir::new(d)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_dir())
                .map(|e| e.into_path())
                .collect();
            pastas.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
            for pasta in pastas {
                let _ = std::fs::remove_dir(pasta);
            }
        }
        let motivo = motivo.to_owned();
        self.mexer_laudo(&p.id, |m| {
            let mut tentadas: Vec<Value> = m
                .get("fontes_tentadas")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if !usuario.is_empty() && !tentadas.iter().any(|u| u.as_str() == Some(usuario.as_str())) {
                tentadas.push(json!(usuario));
            }
            m.insert("download".into(), json!({}));
            m.insert("fontes_tentadas".into(), Value::Array(tentadas));
            m.insert("ultimo_erro_fonte".into(), json!(motivo));
        })?;
        Ok(())
    }

    /// O usuário troca a fonte de um pedido na fila ou baixando: para o candidato dado, ou para a próxima
    /// cópia da mesma pasta em outro usuário (sem nenhuma: espera uma escolha). A fonte largada não perde
    /// reputação.
    pub fn trocar_fonte(&mut self, id: &str, candidato: Option<&str>) -> Result<Pedido, ErroAcao> {
        let p = self.exigir(id)?;
        if !matches!(p.estado, Estado::NaFila | Estado::Baixando) {
            return Err(ErroAcao::Conflito(
                "só dá para trocar a fonte de um pedido na fila ou baixando".into(),
            ));
        }
        if let Some(c) = candidato {
            return self.escolher(id, c);
        }
        if vem_direto(&p) {
            return self.trocar_direta(&p);
        }
        self.trocar_interno(&p, "trocado pelo usuário", false)?;
        Ok(self.exigir(id)?)
    }

    fn trocar_interno(&mut self, p: &Pedido, motivo: &str, falhou: bool) -> Res<()> {
        self.abandonar_fonte(p, motivo, falhou)?;
        let p = self.exigir(&p.id)?;
        let tentadas: HashSet<String> = p
            .laudo
            .get("fontes_tentadas")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let Some(cand) = candidato_de(&p.candidato) else {
            self.pedidos.falhar(&p.id, "o pedido perdeu o candidato")?;
            return Ok(());
        };
        let livres: Vec<_> = cand
            .alternativas
            .iter()
            .filter(|a| !tentadas.contains(&a.usuario))
            .cloned()
            .collect();
        let texto = if falhou {
            format!("fonte falhou: {motivo}")
        } else {
            motivo.to_owned()
        };
        if livres.is_empty() {
            let erro = if falhou {
                format!("todas as fontes falharam ({motivo}); escolha outra")
            } else {
                "sem outra cópia da mesma pasta; escolha outra fonte".to_owned()
            };
            self.pedidos
                .mover_com(&p.id, Estado::Escolhendo, &texto, &Value::Null, Some(&erro))?;
            if falhou {
                self.log(format!("{}: todas as fontes falharam", p.titulo));
            }
            return Ok(());
        }
        let p = self.pedidos.mover(&p.id, Estado::Escolhendo, &texto)?;
        let mut nova = cand.clone();
        nova.fonte = livres[0].clone();
        nova.alternativas = cand
            .alternativas
            .iter()
            .filter(|a| a.usuario != livres[0].usuario)
            .cloned()
            .collect();
        let motivo = format!("trocando para a fonte alternativa ({})", livres[0].usuario);
        self.escolher_interno(&p, &nova, &motivo)
    }

    // Acompanhamento --------------------------------------------------------------------------

    /// Pedido baixando para esta pasta (ou uma pasta dentro dela).
    pub(super) fn dono_do_download(&self, pasta: &Path) -> Res<Option<Pedido>> {
        for p in self.pedidos.listar(&[Estado::NaFila, Estado::Baixando], 500)? {
            let destino = p
                .laudo
                .pointer("/download/destino")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .or_else(|| p.pasta_fonte.clone());
            if let Some(d) = destino
                && (mesmo_lugar(pasta, &d) || dentro_de(pasta, &d))
            {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }

    fn download_completo(&mut self, p: &Pedido) -> Res<()> {
        let usuario = p
            .laudo
            .pointer("/download/usuario")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !usuario.is_empty() {
            let _ = self.pedidos.banco().registrar_par(usuario, true);
        }
        let n = p
            .laudo
            .pointer("/download/caminhos")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        if p.estado == Estado::NaFila {
            self.pedidos.mover(&p.id, Estado::Baixando, "download iniciado")?;
        }
        self.pedidos.mover(
            &p.id,
            Estado::Verificando,
            &format!("download concluído ({n} arquivo(s))"),
        )?;
        Ok(())
    }

    /// Confere as transferências do pedido. Devolve se o download terminou (o pedido foi para Verificando).
    pub(super) fn conferir_download(&mut self, p: &Pedido) -> Res<bool> {
        let dl = p.laudo.get("download").cloned().unwrap_or(Value::Null);
        if dl.get("na_fila").and_then(Value::as_bool) != Some(true) {
            return Ok(false);
        }
        let Some(rede) = &self.rede else { return Ok(false) };
        let usuario = dl.get("usuario").and_then(Value::as_str).unwrap_or("").to_owned();
        let queridos: HashSet<String> = dl
            .get("caminhos")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let minhas: Vec<Transf> = rede
            .transferencias(&usuario)
            .into_iter()
            .filter(|t| queridos.contains(&t.caminho))
            .collect();
        let agora = self.agora();
        let situacao: HashMap<&str, &Situacao> = minhas.iter().map(|t| (t.caminho.as_str(), &t.situacao)).collect();
        if !queridos.is_empty()
            && situacao.len() == queridos.len()
            && situacao.values().all(|s| **s == Situacao::Concluida)
        {
            self.download_completo(p)?;
            return Ok(true);
        }
        if minhas.is_empty() {
            // nada na lista: ou terminou e foi limpo, ou foi tirado
            let esperados: Vec<PathBuf> = dl
                .get("esperados")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let tamanhos: Vec<u64> = candidato_de(&p.candidato)
                .map(|c| Self::arquivos_para_baixar(p, &c).iter().map(|f| f.tamanho).collect())
                .unwrap_or_default();
            let destino = dl.get("destino").and_then(Value::as_str).map(PathBuf::from);
            if (!esperados.is_empty() && esperados.iter().all(|e| e.exists()))
                || destino.is_some_and(|d| tamanhos.iter().all(|t| *t > 0) && tamanhos_presentes(&d, &tamanhos))
            {
                self.download_completo(p)?;
                return Ok(true);
            }
            if agora - num(&dl, "quando") > CARENCIA_SUMIU_S {
                self.trocar_interno(p, "as transferências sumiram da lista", true)?;
            }
            return Ok(false);
        }
        let mut p = p.clone();
        if p.estado == Estado::NaFila && situacao.values().any(|s| **s == Situacao::Ativa) {
            p = self
                .pedidos
                .mover(&p.id, Estado::Baixando, &format!("baixando de {usuario}"))?;
        }
        let pendentes: Vec<&Situacao> = situacao
            .values()
            .copied()
            .filter(|s| **s != Situacao::Concluida)
            .collect();
        let falhas: Vec<String> = pendentes
            .iter()
            .filter_map(|s| match s {
                Situacao::Falhou(m) => Some(m.clone()),
                _ => None,
            })
            .collect();
        if !pendentes.is_empty() && falhas.len() == pendentes.len() {
            let desde = dl.get("falhando_desde").and_then(Value::as_f64);
            if desde.is_none() {
                self.mexer_laudo(&p.id, |m| {
                    if let Some(Value::Object(d)) = m.get_mut("download") {
                        d.insert("falhando_desde".into(), json!(agora));
                    }
                })?;
            }
            if agora - desde.unwrap_or(agora) >= CARENCIA_FALHA_S {
                let mut f = falhas;
                f.sort();
                self.trocar_interno(&p, &f[0], true)?;
            }
        } else if dl.get("falhando_desde").is_some_and(|v| !v.is_null()) {
            self.mexer_laudo(&p.id, |m| {
                if let Some(Value::Object(d)) = m.get_mut("download") {
                    d.remove("falhando_desde");
                }
            })?;
        }
        Ok(false)
    }

    /// Relógio: retoma o que ficou para trás (reinício, rede fora, limite de buscas) e vigia as fontes.
    pub fn conferir_downloads(&mut self) -> Res<()> {
        for p in self.pedidos.listar(&[Estado::NaFila], 500)? {
            if p.laudo.pointer("/download/na_fila").and_then(Value::as_bool) != Some(true) {
                self.passo_fila(&p)?;
            }
        }
        for p in self.pedidos.listar(&[Estado::NaFila, Estado::Baixando], 500)? {
            if self.conferir_download(&p)? {
                self.andar(&p.id);
            }
        }
        for p in self.pedidos.listar(&[Estado::Buscando], 50)? {
            if self.buscas.de(&p.id).is_none() && p.laudo.get("busca").is_some() {
                self.iniciar_busca(&p)?;
            }
        }
        Ok(())
    }

    /// Progresso do download do pedido (o total é o do álbum inteiro: o cliente abre poucas transferências
    /// por vez, e a barra chegaria perto do fim no primeiro arquivo).
    pub fn progresso(&self, id: &str) -> Res<Option<Progresso>> {
        let p = self.exigir(id)?;
        let dl = p.laudo.get("download").cloned().unwrap_or(Value::Null);
        let (Some(rede), Some(usuario)) = (&self.rede, dl.get("usuario").and_then(Value::as_str)) else {
            return Ok(None);
        };
        let queridos: HashSet<String> = dl
            .get("caminhos")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let minhas: Vec<Transf> = rede
            .transferencias(usuario)
            .into_iter()
            .filter(|t| queridos.contains(&t.caminho))
            .collect();
        let soma: u64 = minhas.iter().map(|t| t.tamanho).sum();
        Ok(Some(Progresso {
            bytes: minhas.iter().map(|t| t.feito.min(t.tamanho)).sum(),
            total: dl.get("total").and_then(Value::as_u64).unwrap_or(0).max(soma),
            arquivos_feitos: minhas.iter().filter(|t| t.situacao == Situacao::Concluida).count(),
            arquivos: if queridos.is_empty() {
                minhas.len()
            } else {
                queridos.len()
            },
            velocidade: minhas.iter().map(|t| t.velocidade).sum(),
        }))
    }

    /// Cancelar um pedido buscando ou baixando: encerra a busca e larga a fonte (sem castigo).
    pub(super) fn soltar_rede(&mut self, p: &Pedido) -> Res<()> {
        if let Some(d) = &self.direta {
            d.cancelar(&p.id);
        }
        if let Some(t) = self.buscas.de(&p.id) {
            self.buscas.ativas.remove(&t);
            if let Some(r) = &self.rede {
                r.encerrar(t);
            }
        }
        if matches!(p.estado, Estado::NaFila | Estado::Baixando) {
            self.abandonar_fonte(p, "cancelado", false)?;
        }
        Ok(())
    }

    // Biblioteca: versão melhor, completar álbum ---------------------------------------------

    fn relativo(&self, p: &Path) -> String {
        p.strip_prefix(&self.ajustes.colecao)
            .unwrap_or(p)
            .to_string_lossy()
            .into_owned()
    }

    /// Busca uma versão de qualidade maior do álbum: só ficam os candidatos melhores que a versão atual; ao
    /// importar a nova, a antiga (só as faixas dela, se a pasta tiver outras) vai para `_substituidos`.
    pub fn melhorar(&mut self, a: &AlbumDaColecao, origem: &str, wishlist: bool) -> Res<Pedido> {
        let faixas: Vec<(String, Option<u32>, Option<u32>)> =
            a.faixas.iter().map(|f| (f.ext.clone(), f.bits, f.taxa)).collect();
        self.melhorar_album(a, qualidade::do_album(&faixas), origem, wishlist)
    }

    /// Versão melhor do que a conferência de qualidade achou com perdas (FLAC falso ou suspeito). A qualidade
    /// que o arquivo diz ter não vale, então qualquer fonte sem perdas serve; a verificação de espectro da
    /// esteira confere a nova (e a quarentena de FLAC falso segura a que também for falsa). A antiga vai
    /// para `_substituidos`: só os arquivos pedidos, se a pasta tiver outros.
    pub fn melhorar_com_perdas(&mut self, alvo: &AlvoMelhoria, origem: &str, wishlist: bool) -> Res<Pedido> {
        const COM_PERDAS: Qualidade = (false, 0, 0);
        let f = match alvo {
            AlvoMelhoria::Album(a) => return self.melhorar_album(a, COM_PERDAS, origem, wishlist),
            AlvoMelhoria::Faixa(f) => f,
        };
        let artista = if f.artista_faixa.trim().is_empty() {
            &f.artista
        } else {
            &f.artista_faixa
        };
        let consulta = format!("{artista} {}", titulo_de_busca(&f.titulo)).trim().to_owned();
        let pasta = f.caminho.parent().unwrap_or(Path::new(""));
        let mut extra = Map::new();
        extra.insert("substitui".into(), json!(self.relativo(pasta)));
        extra.insert("substitui_arquivos".into(), json!([self.relativo(&f.caminho)]));
        let nome = if artista.trim().is_empty() {
            f.titulo.clone()
        } else {
            format!("{artista} - {}", f.titulo)
        };
        extra.insert("substitui_nome".into(), json!(nome));
        extra.insert("melhorar".into(), json!(true));
        extra.insert("qualidade_atual".into(), json!(COM_PERDAS));
        self.pedir(&PedidoDeBusca {
            consulta: &consulta,
            tipo: Tipo::Faixa,
            wishlist,
            origem,
            extra,
            ..Default::default()
        })
    }

    fn melhorar_album(&mut self, a: &AlbumDaColecao, atual: Qualidade, origem: &str, wishlist: bool) -> Res<Pedido> {
        let consulta = format!("{} {}", a.artista, titulo_de_busca(&a.album)).trim().to_owned();
        let mut extra = Map::new();
        extra.insert("substitui".into(), json!(self.relativo(&a.pasta)));
        extra.insert(
            "substitui_arquivos".into(),
            json!(a.faixas.iter().map(|f| self.relativo(&f.caminho)).collect::<Vec<_>>()),
        );
        extra.insert("substitui_nome".into(), json!(format!("{} - {}", a.artista, a.album)));
        extra.insert("melhorar".into(), json!(true));
        extra.insert("qualidade_atual".into(), json!(atual));
        self.pedir(&PedidoDeBusca {
            consulta: &consulta,
            tipo: Tipo::Album,
            wishlist,
            origem,
            extra,
            ..Default::default()
        })
    }

    /// Pede só as faixas que faltam no álbum (lista do MusicBrainz); cada uma, ao chegar, entra na pasta
    /// do álbum com o número na frente.
    pub fn completar_album(
        &mut self,
        a: &AlbumDaColecao,
        origem: &str,
        mb: &dyn Catalogo,
    ) -> Result<Completar, ErroAcao> {
        let mbid = a
            .faixas
            .first()
            .and_then(|f| crate::metadados::tags::ler_ids(&f.caminho).lancamento);
        let erro = |e: String| ErroAcao::Conflito(format!("MusicBrainz: {e}"));
        let mut rel =
            faltando::achar_lancamento(mb, &a.artista, &a.album, mbid.as_deref(), a.faixas.len()).map_err(erro)?;
        let curto = titulo_de_busca(&a.album);
        if rel.is_none() && curto != a.album {
            rel = faltando::achar_lancamento(mb, &a.artista, &curto, None, a.faixas.len()).map_err(erro)?;
        }
        let Some(rel) = rel else {
            return Err(ErroAcao::Conflito(format!(
                "\"{} - {}\" não foi achado no MusicBrainz",
                a.artista, a.album
            )));
        };
        let tenho: Vec<String> = a.faixas.iter().map(|f| f.titulo.clone()).collect();
        let falta = faltando::faixas_que_faltam(&rel, &tenho);
        let mut criados = Vec::new();
        // retorno R9, item 18: UM pedido, buscando o álbum (não uma busca por faixa); da pasta escolhida
        // vêm só as faixas que faltam, e cada uma entra no álbum com o número dela
        if !falta.is_empty() {
            let consulta = format!("{} {}", a.artista, curto).trim().to_owned();
            let album_de = format!("{} - {}", a.artista, a.album);
            let nome = format!("{} – {}", a.artista, a.album);
            let p = self.pedir_completar(&PedidoCompletar {
                consulta: &consulta,
                album_de: &album_de,
                nome: &nome,
                pasta: &a.pasta,
                faltam: falta
                    .iter()
                    .map(|t| json!({"titulo": t.titulo, "numero": t.numero, "disco": t.disco}))
                    .collect(),
                origem,
            })?;
            criados.push(p.id);
        }
        Ok(Completar {
            artista: a.artista.clone(),
            album: a.album.clone(),
            lancamento: rel.get("id").and_then(Value::as_str).unwrap_or("").to_owned(),
            tem: a.faixas.len(),
            faltando: falta,
            pedidos: criados,
        })
    }

    /// Um pedido "completar o álbum": busca o álbum inteiro, mas da pasta escolhida só vêm as faixas de `faltam`,
    /// e cada uma entra em `pasta` com o número dela.
    pub(super) fn pedir_completar(&mut self, c: &PedidoCompletar<'_>) -> Res<Pedido> {
        let pasta_rel = self.relativo(c.pasta);
        let idem = format!("completar:{pasta_rel}");
        let lista: Vec<Value> = c.faltam.iter().take(MAX_FAIXAS_COMPLETAR).cloned().collect();
        let nomes: Vec<&str> = lista
            .iter()
            .take(3)
            .filter_map(|t| t.get("titulo").and_then(Value::as_str))
            .collect();
        let mais = if lista.len() > 3 {
            format!(" +{}", lista.len() - 3)
        } else {
            String::new()
        };
        // na tela, o pedido diz o que é (não o texto cru da busca)
        let titulo = format!("Completar: {} (falta {}{mais})", c.nome, nomes.join(", "));
        let mut extra = Map::new();
        extra.insert("no_album".into(), json!(pasta_rel));
        extra.insert("faltam".into(), Value::Array(lista));
        extra.insert("completar_album".into(), json!(true));
        extra.insert("album_de".into(), json!(c.album_de));
        let p = self.pedir(&PedidoDeBusca {
            consulta: c.consulta,
            tipo: Tipo::Album,
            auto: true,
            origem: c.origem,
            chave_idem: Some(&idem),
            extra,
            ..Default::default()
        })?;
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                titulo: Some(titulo),
                ..Default::default()
            },
        )?;
        self.exigir(&p.id)
    }

    /// Completar álbum: as faixas baixadas entram na pasta do álbum, com o número na frente. `None`: a pasta
    /// do álbum sumiu (o pedido foi para Erro).
    pub(super) fn colocar_no_album(&mut self, p: &Pedido, faixas: &[PathBuf]) -> Res<Option<(PathBuf, Vec<PathBuf>)>> {
        let Some(rel) = p.laudo.get("no_album").and_then(Value::as_str) else {
            return Ok(None);
        };
        let album = self.ajustes.colecao.join(rel);
        if !album.is_dir() {
            self.pedidos
                .falhar(&p.id, &format!("a pasta do álbum sumiu: {}", album.display()))?;
            return Ok(None);
        }
        let numero_unico = p
            .laudo
            .get("numero")
            .and_then(Value::as_str)
            .unwrap_or("")
            .split('/')
            .next()
            .unwrap_or("")
            .to_owned();
        let faltam = faltam_de(p);
        let mut colocadas = Vec::new();
        for f in faixas {
            let mut nome = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            // pedido do álbum inteiro: o número da faixa que este arquivo é
            let numero = if faltam.is_empty() {
                numero_unico.clone()
            } else {
                melhor_faltante(&faltam, &nome)
                    .map(|i| faltam[i].1.clone())
                    .unwrap_or_default()
            };
            if let Ok(n) = numero.split('/').next().unwrap_or("").parse::<u32>()
                && !nome.starts_with(|c: char| c.is_ascii_digit())
            {
                nome = format!("{n:02} - {nome}");
            }
            let alvo = arquivos::livre(&album.join(arquivos::limpar_nome(&nome)));
            if !mesmo_lugar(f, &alvo) {
                if std::fs::rename(f, &alvo).is_err()
                    && let Err(e) = std::fs::copy(f, &alvo).and_then(|_| std::fs::remove_file(f))
                {
                    self.pedidos
                        .falhar(&p.id, &format!("não deu para pôr a faixa no álbum: {e}"))?;
                    return Ok(None);
                }
                if let Some(pai) = f.parent()
                    && !mesmo_lugar(pai, &album)
                {
                    let _ = std::fs::remove_dir(pai);
                }
            }
            colocadas.push(alvo);
        }
        self.pedidos.alterar(
            &p.id,
            &Mudar {
                pasta_album: Some(Some(album.clone())),
                arquivos: Some(colocadas.clone()),
                ..Default::default()
            },
        )?;
        Ok(Some((album, colocadas)))
    }
}

#[cfg(test)]
#[path = "pedir_testes.rs"]
mod testes;
