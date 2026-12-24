//! As verificações automáticas da biblioteca, que perguntam SOMENTE aos plugins da pessoa (nada de Soulseek,
//! nada de fontes abertas embutidas; veja [`fontes`]):
//!
//! 1. **Versões melhores** ([`qualidade`]): a faixa tem versão de qualidade maior num plugin de baixar? O achado
//!    vira um pedido de troca pela esteira, no caminho normal; a versão antiga vai para `_substituidos` (de onde a
//!    limpeza de 30 dias a tira), e a troca pode ser desfeita ([`Motor::verificacao_desfazer`]).
//! 2. **Dados e metadados** ([`metadados`]): as tags contra os plugins de metadados, campo a campo.
//! 3. **Letras** ([`letras`]): as faixas sem letra ou com letra não sincronizada procuram uma sincronizada nos
//!    plugins de letra; instrumental puro está "ok".
//!
//! Por padrão, tudo vira sugestão para revisar na tela Verificações. Cada uma tem o seu modo automático
//! (`config.verificacoes`); o de metadados só grava sozinho com `avaliacao.gravar_nos_arquivos` ligado (é a
//! escolha da pessoa de deixar o app mexer nos arquivos). Os resultados, as trocas e o "nunca mais sugerir"
//! ficam em `verificacoes.json`, na pasta de dados.

pub mod agenda;
pub mod fontes;
pub mod letras;
pub mod metadados;
pub mod qualidade;
pub mod rodada;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_meta::http::sentinela::SoPlugins;
use core_model::trava::Trava as _;
use core_pipeline::metadados::editor::{self, Edicao, MudarCapa};
use core_store::servicos::LetraGuardada;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use self::fontes::{Fontes, FontesDePlugins};
use self::metadados::{CampoV, Diferenca};
use self::qualidade::Nivel;
use crate::Motor;

/// As três verificações.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    Versoes,
    Metadados,
    Letras,
}

impl Tipo {
    pub const TODOS: [Tipo; 3] = [Tipo::Versoes, Tipo::Metadados, Tipo::Letras];

    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Versoes => i18n::tr!("Versões melhores"),
            Tipo::Metadados => i18n::tr!("Dados e metadados"),
            Tipo::Letras => i18n::tr!("Letras"),
        }
    }

    fn letra(self) -> &'static str {
        match self {
            Tipo::Versoes => "v",
            Tipo::Metadados => "d",
            Tipo::Letras => "l",
        }
    }
}

/// O que a configuração guarda das verificações.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub agenda: agenda::Agenda,
    /// a partir de que hora (0 a 23) a agenda vale
    pub hora: u8,
    pub versoes: bool,
    pub metadados: bool,
    pub letras: bool,
    /// trocar sozinho pela versão melhor (o padrão é só sugerir)
    pub versoes_sozinho: bool,
    /// gravar sozinho os metadados (só com `avaliacao.gravar_nos_arquivos`)
    pub metadados_sozinho: bool,
    /// guardar sozinho a letra sincronizada achada
    pub letras_sozinho: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            agenda: agenda::Agenda::Desligado,
            hora: 3,
            versoes: true,
            metadados: true,
            letras: true,
            versoes_sozinho: false,
            metadados_sozinho: false,
            letras_sozinho: false,
        }
    }
}

impl Config {
    pub fn ligadas(&self) -> Vec<Tipo> {
        Tipo::TODOS
            .into_iter()
            .filter(|t| match t {
                Tipo::Versoes => self.versoes,
                Tipo::Metadados => self.metadados,
                Tipo::Letras => self.letras,
            })
            .collect()
    }
}

/// Uma faixa como as verificações a veem.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Faixa {
    pub caminho: String,
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub generos: Vec<String>,
    pub ano: u32,
    pub numero: u32,
    pub formato: String,
    pub bits: u32,
    pub taxa: u32,
    pub kbps: u32,
    pub duracao_ms: u64,
    /// FLAC falso (o Verificador): os kbps prováveis de onde veio. 0: não é falso, ou não se sabe
    pub fonte_kbps: u32,
}

impl Faixa {
    pub fn da_colecao(f: &core_library::colecao::Faixa) -> Self {
        Faixa {
            caminho: f.caminho.clone(),
            titulo: f.titulo_ou_arquivo().to_owned(),
            artista: f.artistas.join(", "),
            album: f.album.clone(),
            generos: f.generos.clone(),
            ano: f.ano,
            numero: f.numero,
            formato: f.formato.clone(),
            bits: f.bits,
            taxa: f.taxa,
            kbps: f.kbps,
            duracao_ms: f.duracao_ms,
            fonte_kbps: f.fonte_kbps,
        }
    }

    fn nivel(&self) -> Nivel {
        if self.fonte_kbps > 0 {
            // um FLAC falso vale o arquivo com perdas de onde veio
            return Nivel::do_arquivo("mp3", 0, self.taxa, self.fonte_kbps);
        }
        let formato = if self.formato.is_empty() {
            core_pipeline::arquivos::extensao(Path::new(&self.caminho))
        } else {
            self.formato.clone()
        };
        Nivel::do_arquivo(&formato, self.bits, self.taxa, self.kbps)
    }
}

/// O que uma verificação achou numa faixa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Achado {
    Versao {
        antes: Nivel,
        depois: Nivel,
        tamanho_antes: u64,
        /// estimado pela qualidade e pela duração
        tamanho_depois: u64,
        link: String,
        plugin: String,
        /// o álbum da oferta (o mesmo master, ou outro)
        album: String,
    },
    Dados {
        diferencas: Vec<Diferenca>,
        /// a capa sugerida, guardada na pasta das verificações
        #[serde(default)]
        capa: Option<String>,
    },
    Letra {
        sincronizada: bool,
        texto: String,
        plugin: String,
        /// o que a faixa tem: 2 por linha, 1 simples, 0 nada
        antes: u8,
        /// só o tempo das palavras (do LRCLIB, pela procura de letras) para a letra que a faixa já tem; `texto` é a
        /// prévia dela
        #[serde(default)]
        palavras: Option<String>,
    },
}

impl Achado {
    pub fn tipo(&self) -> Tipo {
        match self {
            Achado::Versao { .. } => Tipo::Versoes,
            Achado::Dados { .. } => Tipo::Metadados,
            Achado::Letra { .. } => Tipo::Letras,
        }
    }
}

/// Um resultado esperando a pessoa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pendente {
    pub id: String,
    pub caminho: String,
    pub titulo: String,
    pub artista: String,
    pub achado: Achado,
    pub quando: i64,
}

impl Pendente {
    fn novo(f: &Faixa, achado: Achado) -> Self {
        Pendente {
            id: id_de(achado.tipo(), &f.caminho),
            caminho: f.caminho.clone(),
            titulo: f.titulo.clone(),
            artista: f.artista.clone(),
            achado,
            quando: agora(),
        }
    }

    pub fn tipo(&self) -> Tipo {
        self.achado.tipo()
    }
}

fn id_de(t: Tipo, caminho: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    caminho.hash(&mut h);
    format!("{}{:016x}", t.letra(), h.finish())
}

/// A chave do "nunca mais sugerir": a versão melhor de uma faixa, um valor de um campo, a letra de uma faixa.
fn chave_nunca(t: Tipo, caminho: &str, extra: &str) -> String {
    format!("{}|{}|{extra}", t.letra(), core_model::chaves::caminho(caminho))
}

fn chave_campo(d: &Diferenca) -> String {
    format!("{:?}={}", d.campo, d.sugerido)
}

/// O que ignorar, nunca mais ou instrumental tiraram: o "Desfazer" devolve ([`Motor::verificacao_voltar`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Volta {
    pub pendentes: Vec<Pendente>,
    /// as recusas que entraram
    pub nunca: Vec<String>,
}

/// Uma troca de versão feita (para desfazer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Troca {
    /// o pedido da esteira
    pub pedido: String,
    pub caminho: String,
    pub titulo: String,
    pub antes: String,
    pub depois: String,
    pub quando: i64,
    #[serde(default)]
    pub desfeita: bool,
}

/// O resumo da última verificação.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Resumo {
    pub quando: i64,
    pub faixas: usize,
    pub versoes: usize,
    pub metadados: usize,
    pub letras: usize,
    pub instrumentais: usize,
    /// aplicados sozinhos (modo automático)
    pub aplicados: usize,
    pub cancelada: bool,
    /// as verificações que não rodaram por falta de plugin
    #[serde(default)]
    pub sem_plugin: Vec<Tipo>,
    /// faixas puladas por já estarem verificadas
    #[serde(default)]
    pub puladas: usize,
    /// plugins que saíram da rodada (falharam várias vezes seguidas)
    #[serde(default)]
    pub fora: Vec<String>,
}

/// O que fica em `verificacoes.json`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Estado {
    pub pendentes: Vec<Pendente>,
    pub nunca: BTreeSet<String>,
    pub trocas: Vec<Troca>,
    /// faixas que a pessoa marcou como instrumental
    pub instrumentais: BTreeSet<String>,
    /// o fim da última verificação (época)
    pub ultima: Option<i64>,
    pub resumo: Option<Resumo>,
}

/// Uma leitura-escrita do arquivo por vez.
static ARQUIVO: Mutex<()> = Mutex::new(());

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// O andamento de uma verificação (lido pela interface enquanto roda).
#[derive(Debug, Default)]
pub struct Progresso {
    pub total: AtomicUsize,
    pub feitas: AtomicUsize,
    pub versoes: AtomicUsize,
    pub metadados: AtomicUsize,
    pub letras: AtomicUsize,
    pub instrumentais: AtomicUsize,
    pub aplicados: AtomicUsize,
    pub pausar: AtomicBool,
    pub cancelar: AtomicBool,
    pub fim: AtomicBool,
    /// esperando a vez dos plugins (a mesa de vagas da esteira está cheia)
    pub esperando: AtomicBool,
    /// a faixa de agora
    pub atual: Mutex<String>,
    pub resumo: Mutex<Option<Resumo>>,
    /// faixas puladas: já verificadas com estes plugins, e o arquivo não mudou
    pub puladas: AtomicUsize,
    /// as perguntas aos plugins: quantas, e quantas já responderam
    pub trabalhos: AtomicUsize,
    pub trabalhos_feitos: AtomicUsize,
    pub comeco: Mutex<Option<Instant>>,
    /// como está cada plugin (lento, esperando, fora)
    pub plugins: Mutex<Vec<rodada::EstadoPlugin>>,
}

impl Progresso {
    /// O ritmo (verificações por minuto) e o tempo que falta, quando já dá para estimar.
    pub fn ritmo(&self) -> Option<(f64, Duration)> {
        let comeco = (*self.comeco.trava())?;
        let feitos = self.trabalhos_feitos.load(Ordering::Relaxed);
        let total = self.trabalhos.load(Ordering::Relaxed);
        let t = comeco.elapsed().as_secs_f64();
        if feitos < 3 || t < 2.0 {
            return None;
        }
        let por_seg = feitos as f64 / t;
        let falta = total.saturating_sub(feitos) as f64 / por_seg;
        Some((por_seg * 60.0, Duration::from_secs_f64(falta.min(1e7))))
    }
}

/// O que juntar até gravar (um lote).
#[derive(Default)]
struct Lote {
    remover: Vec<String>,
    novos: Vec<Pendente>,
}

/// O que aplicar de um achado.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Parte {
    /// tudo
    #[default]
    Tudo,
    /// só estes campos (metadados)
    Campos(Vec<CampoV>),
}

impl Motor {
    fn arquivo_verificacoes(&self) -> PathBuf {
        self.locais().dados.join("verificacoes.json")
    }

    fn pasta_verificacoes(&self) -> PathBuf {
        self.locais().dados.join("verificacoes")
    }

    /// O que as verificações guardaram.
    pub fn verificacoes(&self) -> Estado {
        let _g = ARQUIVO.trava();
        self.ler_verificacoes()
    }

    fn ler_verificacoes(&self) -> Estado {
        std::fs::read_to_string(self.arquivo_verificacoes())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn mexer_verificacoes<T>(&self, f: impl FnOnce(&mut Estado) -> T) -> T {
        let _g = ARQUIVO.trava();
        let caminho = self.arquivo_verificacoes();
        let mut e: Estado = match core_library::guardado::ler_para_mudar(&caminho) {
            Ok(e) => e,
            Err(err) => {
                // gravar agora apagaria o que está lá
                warn!("verificações: não deu para ler o estado, nada foi gravado: {err}");
                return f(&mut Estado::default());
            }
        };
        let r = f(&mut e);
        let tmp = caminho.with_extension("json.tmp");
        match serde_json::to_vec_pretty(&e) {
            Ok(b) => {
                if std::fs::write(&tmp, b)
                    .and_then(|()| std::fs::rename(&tmp, &caminho))
                    .is_err()
                {
                    warn!("verificações: não deu para gravar o estado");
                }
            }
            Err(err) => warn!("verificações: {err}"),
        }
        r
    }

    /// Troca quem responde às verificações (os testes e a bancada usam [`fontes::FontesFalsas`]).
    pub fn verificacoes_usar_fontes(&self, f: Option<Arc<dyn Fontes>>) {
        *self.0.verif_fontes.trava() = f;
    }

    fn fontes_das_verificacoes(&self) -> (Arc<dyn Fontes>, bool) {
        match self.0.verif_fontes.trava().clone() {
            Some(f) => (f, false),
            None => (Arc::new(FontesDePlugins::new(self.plugins())), true),
        }
    }

    /// Está na hora da verificação agendada?
    pub fn verificacoes_devida(&self, parado_min: u64) -> bool {
        let c = self.config().verificacoes.clone();
        if c.ligadas().is_empty() {
            return false;
        }
        let a = agenda::agora_local(parado_min, agenda::na_tomada());
        agenda::devida(c.agenda, c.hora, self.verificacoes().ultima, a)
    }

    /// "Verificar agora" (ou a agenda): as verificações ligadas na configuração, em toda a coleção.
    pub fn verificar(&self, p: &Progresso) {
        let quais = self.config().verificacoes.ligadas();
        let faixas: Vec<Faixa> = match self.colecao() {
            Ok(c) => c
                .faixas
                .iter()
                .filter(|f| f.copia_de.is_none())
                .map(Faixa::da_colecao)
                .collect(),
            Err(e) => {
                warn!("verificações: sem a coleção: {e}");
                Vec::new()
            }
        };
        self.verificar_faixas(&faixas, &quais, p);
    }

    /// As verificações `quais` nestas faixas, até acabar ou `p.cancelar`. A triagem local primeiro (o que não
    /// precisa de plugin, e o que já foi verificado com estes plugins, sai na hora); depois a [`rodada`], com
    /// cada plugin na sua fila. Toda linha de execução roda com a guarda do "só plugins".
    #[allow(
        clippy::too_many_lines,
        reason = "a triagem, a rodada e o que fazer com cada resposta"
    )]
    pub fn verificar_faixas(&self, faixas: &[Faixa], quais: &[Tipo], p: &Progresso) {
        let _so = SoPlugins::entrar();
        let (fontes, _) = self.fontes_das_verificacoes();
        let limites = fontes.limites();
        let cfg = self.config();
        let assinaturas: std::collections::HashMap<Tipo, String> = quais
            .iter()
            .map(|t| (*t, rodada::assinatura_dos_plugins(&fontes.fontes(*t))))
            .filter(|(_, a)| !a.is_empty())
            .collect();
        let quais: Vec<Tipo> = quais.iter().copied().filter(|t| assinaturas.contains_key(t)).collect();
        let sem_plugin: Vec<Tipo> = cfg
            .verificacoes
            .ligadas()
            .into_iter()
            .filter(|t| !quais.contains(t))
            .collect();
        let faixas = if quais.is_empty() { &[][..] } else { faixas };
        p.total.store(faixas.len(), Ordering::Relaxed);
        info!(faixas = faixas.len(), ?quais, "verificando a biblioteca pelos plugins");
        let estado = self.verificacoes();
        let mut memoria = rodada::Memoria::abrir(self.arquivo_feitas());
        let hoje = agora();
        // a triagem local: nenhuma pausa para quem não precisa de plugin
        let mut trabalhos = Vec::new();
        let mut restam = vec![0usize; faixas.len()];
        let mut graus = std::collections::HashMap::new();
        let mut lote = Lote::default();
        let mut puladas = 0;
        for (i, f) in faixas.iter().enumerate() {
            let mut pulou = false;
            for t in &quais {
                if memoria.feita(*t, &f.caminho, &assinaturas[t], hoje) {
                    pulou = true;
                    continue;
                }
                match self.triagem(*t, f, &estado, p) {
                    Some(grau) => {
                        trabalhos.push((i, *t));
                        restam[i] += 1;
                        if *t == Tipo::Letras {
                            graus.insert(i, grau);
                        }
                    }
                    None => lote.remover.push(id_de(*t, &f.caminho)),
                }
            }
            if pulou && restam[i] == 0 {
                puladas += 1;
            }
            if restam[i] == 0 {
                p.feitas.fetch_add(1, Ordering::Relaxed);
            }
        }
        p.puladas.store(puladas, Ordering::Relaxed);
        self.gravar_lote(&mut lote);
        let vagas = || self.vagas_para_verificar(limites.total);
        let contas = rodada::rodar(faixas, trabalhos, fontes.as_ref(), &limites, p, &vagas, |ev| match ev {
            rodada::Evento::Pronto(t) => {
                let f = &faixas[t.faixa];
                if !t.erro {
                    memoria.marcar(t.tipo, &f.caminho, &assinaturas[&t.tipo], hoje);
                }
                *p.atual.trava() = format!("{} — {}", f.artista, f.titulo);
                let grau = graus.get(&t.faixa).copied().unwrap_or(0);
                match self.julgar(t.tipo, f, t.respostas, grau, &estado, p) {
                    None => lote.remover.push(id_de(t.tipo, &f.caminho)),
                    Some(achado) => {
                        let n = match t.tipo {
                            Tipo::Versoes => &p.versoes,
                            Tipo::Metadados => &p.metadados,
                            Tipo::Letras => &p.letras,
                        };
                        n.fetch_add(1, Ordering::Relaxed);
                        let pend = Pendente::novo(f, achado);
                        let mut feito = false;
                        if self.sozinho(t.tipo, &cfg) {
                            match self.aplicar(&pend, &Parte::Tudo) {
                                Ok(_) => {
                                    p.aplicados.fetch_add(1, Ordering::Relaxed);
                                    lote.remover.push(pend.id.clone());
                                    feito = true;
                                }
                                Err(e) => warn!(faixa = %f.caminho, erro = %e, "verificação automática"),
                            }
                        }
                        if !feito {
                            lote.novos.push(pend);
                        }
                    }
                }
                restam[t.faixa] -= 1;
                if restam[t.faixa] == 0 {
                    p.feitas.fetch_add(1, Ordering::Relaxed);
                }
            }
            // os achados primeiro: se faltar luz entre os dois, o pior é verificar de novo
            rodada::Evento::Lote => {
                self.gravar_lote(&mut lote);
                memoria.gravar();
            }
        });
        let resumo = Resumo {
            quando: agora(),
            faixas: p.feitas.load(Ordering::Relaxed),
            versoes: p.versoes.load(Ordering::Relaxed),
            metadados: p.metadados.load(Ordering::Relaxed),
            letras: p.letras.load(Ordering::Relaxed),
            instrumentais: p.instrumentais.load(Ordering::Relaxed),
            aplicados: p.aplicados.load(Ordering::Relaxed),
            cancelada: p.cancelar.load(Ordering::Relaxed),
            sem_plugin,
            puladas,
            fora: contas.fora.clone(),
        };
        info!(
            ?resumo,
            chamadas = contas.chamadas,
            reaproveitadas = contas.reaproveitadas,
            "verificação da biblioteca"
        );
        self.mexer_verificacoes(|e| {
            e.ultima = Some(resumo.quando);
            e.resumo = Some(resumo.clone());
        });
        *p.resumo.trava() = Some(resumo);
        *self.0.verif_contas.trava() = Some(contas);
        p.fim.store(true, Ordering::Relaxed);
    }

    fn arquivo_feitas(&self) -> PathBuf {
        self.locais().dados.join("verificacoes-feitas.jsonl")
    }

    /// "Verificar tudo de novo": esquece o que já foi verificado (os achados e o "nunca mais" ficam).
    pub fn verificacoes_esquecer_feitas(&self) {
        let _g = ARQUIVO.trava();
        let _ = std::fs::remove_file(self.arquivo_feitas());
    }

    /// Os números da última rodada (os testes conferem o paralelismo e as chamadas).
    pub fn verificacoes_contas(&self) -> Option<rodada::Contas> {
        self.0.verif_contas.trava().clone()
    }

    fn gravar_lote(&self, lote: &mut Lote) {
        if lote.remover.is_empty() && lote.novos.is_empty() {
            return;
        }
        let Lote { remover, novos } = std::mem::take(lote);
        self.mexer_verificacoes(|e| {
            // o tempo das palavras veio da procura de letras: a verificação, que só pergunta aos plugins, não o tira
            let da_procura = |x: &Pendente| matches!(x.achado, Achado::Letra { palavras: Some(_), .. });
            e.pendentes
                .retain(|x| (!remover.contains(&x.id) || da_procura(x)) && !novos.iter().any(|n| n.id == x.id));
            e.pendentes.extend(novos);
        });
    }

    /// Quantas perguntas a verificação pode ter em voo agora: a mesa de vagas dos plugins menos os downloads da
    /// esteira, e sempre uma vaga livre para eles (com a mesa de um só, a verificação espera os downloads).
    fn vagas_para_verificar(&self, teto: usize) -> usize {
        let juntos = self.plugins().estado().juntos.max(1);
        let ocupadas = self.pedidos(500).map_or(0, |v| {
            v.iter()
                .filter(|x| {
                    matches!(
                        x.estado,
                        core_pipeline::estados::Estado::Buscando | core_pipeline::estados::Estado::Baixando
                    ) && core_pipeline::esteira::vem_direto(x)
                })
                .count()
        });
        let n = if ocupadas == 0 {
            juntos.saturating_sub(1).max(1)
        } else {
            juntos.saturating_sub(ocupadas).saturating_sub(1)
        };
        n.min(teto)
    }

    fn sozinho(&self, t: Tipo, c: &crate::config::Config) -> bool {
        match t {
            Tipo::Versoes => c.verificacoes.versoes_sozinho,
            Tipo::Metadados => c.verificacoes.metadados_sozinho && c.avaliacao.gravar_nos_arquivos,
            Tipo::Letras => c.verificacoes.letras_sozinho,
        }
    }

    /// A faixa precisa perguntar aos plugins? `None`: não (já está boa, ou a pessoa não quer); `Some(grau)`:
    /// sim (o grau da letra de agora, nas letras).
    fn triagem(&self, t: Tipo, f: &Faixa, e: &Estado, p: &Progresso) -> Option<u8> {
        match t {
            Tipo::Versoes => {
                if e.nunca.contains(&chave_nunca(Tipo::Versoes, &f.caminho, "")) {
                    return None;
                }
                let atual = f.nivel();
                // já no topo do que se oferece: 24 bits e 96 kHz ou mais
                if atual.sem_perdas && atual.bits >= 24 && atual.taxa >= 96_000 {
                    return None;
                }
                // uma troca desta faixa já pedida (e não desfeita) não se repete
                if e.trocas.iter().any(|t| t.caminho == f.caminho && !t.desfeita) {
                    return None;
                }
                Some(0)
            }
            Tipo::Metadados => {
                let arquivo = Path::new(&f.caminho);
                (arquivo.is_file() && editor::editavel(arquivo)).then_some(0)
            }
            Tipo::Letras => {
                if e.nunca.contains(&chave_nunca(Tipo::Letras, &f.caminho, "")) {
                    return None;
                }
                let lrc = core_meta::letras::ler(Path::new(&f.caminho))
                    .is_some_and(|(_, o)| o == core_meta::letras::Origem::ArquivoLrc);
                let grau = crate::letras::grau_atual(self, &f.caminho);
                match letras::situacao(grau, lrc, self.instrumental(f, e)) {
                    letras::Situacao::Boa => None,
                    letras::Situacao::Instrumental => {
                        p.instrumentais.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                    _ => Some(grau),
                }
            }
        }
    }

    /// O achado, com as respostas de todos os plugins do tipo.
    fn julgar(
        &self,
        t: Tipo,
        f: &Faixa,
        respostas: Vec<fontes::Resposta>,
        grau: u8,
        e: &Estado,
        p: &Progresso,
    ) -> Option<Achado> {
        use fontes::Resposta as R;
        match t {
            Tipo::Versoes => {
                let ofertas: Vec<qualidade::Oferta> = respostas
                    .into_iter()
                    .flat_map(|r| match r {
                        R::Ofertas(v) => v,
                        _ => Vec::new(),
                    })
                    .collect();
                let atual = f.nivel();
                let (o, depois) = qualidade::escolher(&ofertas, &f.titulo, &f.artista, &f.album, &atual)?;
                let tamanho_antes = std::fs::metadata(&f.caminho).map_or(0, |m| m.len());
                Some(Achado::Versao {
                    tamanho_depois: depois.tamanho_estimado(f.duracao_ms),
                    antes: atual,
                    depois,
                    tamanho_antes,
                    link: o.link.clone(),
                    plugin: o.plugin.clone(),
                    album: o.album.clone(),
                })
            }
            Tipo::Metadados => {
                let respostas: Vec<metadados::DadosDePlugin> = respostas
                    .into_iter()
                    .filter_map(|r| match r {
                        R::Dados(d) => Some(d),
                        _ => None,
                    })
                    .collect();
                self.julgar_dados(f, &respostas, e)
            }
            Tipo::Letras => {
                let respostas: Vec<letras::Resposta> = respostas
                    .into_iter()
                    .filter_map(|r| match r {
                        R::Letra {
                            plugin,
                            texto: Some(texto),
                        } => Some(letras::Resposta { plugin, texto }),
                        _ => None,
                    })
                    .collect();
                match letras::escolher(&respostas, grau)? {
                    letras::Escolha::Sincronizada(r) => Some(Achado::Letra {
                        sincronizada: true,
                        texto: r.texto,
                        plugin: r.plugin,
                        antes: grau,
                        palavras: None,
                    }),
                    letras::Escolha::Simples(r) => Some(Achado::Letra {
                        sincronizada: false,
                        texto: r.texto,
                        plugin: r.plugin,
                        antes: grau,
                        palavras: None,
                    }),
                    letras::Escolha::Instrumental(plugin) => {
                        // o plugin disse que não há letra: a faixa fica "ok" (a pessoa pode desmarcar)
                        info!(faixa = %f.caminho, %plugin, "instrumental pelo plugin");
                        self.gravar_instrumental(&f.caminho, true);
                        p.instrumentais.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                }
            }
        }
    }

    fn julgar_dados(&self, f: &Faixa, respostas: &[metadados::DadosDePlugin], e: &Estado) -> Option<Achado> {
        if respostas.is_empty() {
            return None;
        }
        let arquivo = Path::new(&f.caminho);
        let agora_tags = editor::ler(arquivo);
        let capa_agora = editor::capa(arquivo).map(|i| i.dados.len());
        let diferencas: Vec<Diferenca> = metadados::comparar(&agora_tags, capa_agora, respostas)
            .into_iter()
            .filter(|d| {
                !e.nunca
                    .contains(&chave_nunca(Tipo::Metadados, &f.caminho, &chave_campo(d)))
            })
            .collect();
        if diferencas.is_empty() {
            return None;
        }
        // a capa sugerida fica guardada até a pessoa decidir
        let capa = diferencas
            .iter()
            .any(|d| d.campo == CampoV::Capa)
            .then(|| respostas.iter().find_map(|r| r.capa.clone()))
            .flatten()
            .and_then(|b| {
                let nome = format!("{}.img", id_de(Tipo::Metadados, &f.caminho));
                let d = self.pasta_verificacoes();
                std::fs::create_dir_all(&d).ok()?;
                std::fs::write(d.join(&nome), b).ok()?;
                Some(nome)
            });
        let diferencas = diferencas
            .into_iter()
            .filter(|d| d.campo != CampoV::Capa || capa.is_some())
            .collect();
        Some(Achado::Dados { diferencas, capa })
    }

    /// A faixa é instrumental (os metadados, a marca da pessoa, ou um serviço já disse)?
    pub fn instrumental(&self, f: &Faixa, e: &Estado) -> bool {
        e.instrumentais.contains(&f.caminho)
            || letras::instrumental_pelos_metadados(&f.titulo, &f.generos)
            || self.letra_online(&f.caminho).is_some_and(|g| g.instrumental)
    }

    fn gravar_instrumental(&self, caminho: &str, sim: bool) {
        let g = LetraGuardada {
            instrumental: sim,
            achou: sim,
            quando: agora(),
            ..Default::default()
        };
        let _ = self.com_banco(|b| b.gravar_letra_online(caminho, &g));
    }

    /// Marca (ou desmarca) à mão uma faixa como instrumental: com a marca, falta de letra é "ok".
    pub fn verificacao_instrumental(&self, caminho: &str, sim: bool) -> Volta {
        let sair = self.mexer_verificacoes(|e| {
            if sim {
                e.instrumentais.insert(caminho.to_owned());
                let (sair, ficam): (Vec<Pendente>, Vec<Pendente>) = std::mem::take(&mut e.pendentes)
                    .into_iter()
                    .partition(|x| x.caminho == caminho && x.tipo() == Tipo::Letras);
                e.pendentes = ficam;
                sair
            } else {
                e.instrumentais.remove(caminho);
                Vec::new()
            }
        });
        if sim || self.letra_online(caminho).is_some_and(|g| g.instrumental) {
            self.gravar_instrumental(caminho, sim);
        }
        Volta {
            pendentes: sair,
            nunca: Vec::new(),
        }
    }

    /// Aceita um resultado (inteiro, ou só alguns campos dos metadados). Devolve o que foi feito, para mostrar.
    pub fn verificacao_aceitar(&self, id: &str, parte: &Parte) -> Result<String, String> {
        let pend = self
            .verificacoes()
            .pendentes
            .into_iter()
            .find(|x| x.id == id)
            .ok_or_else(|| i18n::tr!("este resultado não existe mais").to_owned())?;
        let feito = self.aplicar(&pend, parte)?;
        self.mexer_verificacoes(|e| {
            let restam = match (&parte, e.pendentes.iter_mut().find(|x| x.id == id)) {
                (Parte::Campos(c), Some(x)) => {
                    if let Achado::Dados { diferencas, .. } = &mut x.achado {
                        diferencas.retain(|d| !c.contains(&d.campo));
                        !diferencas.is_empty()
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if !restam {
                e.pendentes.retain(|x| x.id != id);
            }
        });
        Ok(feito)
    }

    /// Aceita todos os resultados pendentes (de um tipo, ou todos). Devolve (aceitos, falhas).
    pub fn verificacao_aceitar_todas(&self, tipo: Option<Tipo>) -> (usize, Vec<String>) {
        let ids: Vec<String> = self
            .verificacoes()
            .pendentes
            .into_iter()
            .filter(|x| tipo.is_none_or(|t| x.tipo() == t))
            .map(|x| x.id)
            .collect();
        let (mut ok, mut falhas) = (0, Vec::new());
        for id in ids {
            match self.verificacao_aceitar(&id, &Parte::Tudo) {
                Ok(_) => ok += 1,
                Err(e) => falhas.push(e),
            }
        }
        (ok, falhas)
    }

    /// Ignora (some até a próxima verificação achar de novo). Devolve o que tirou, para o "Desfazer".
    pub fn verificacao_ignorar(&self, ids: &[String]) -> Volta {
        let sair = self.mexer_verificacoes(|e| {
            let (sair, ficam): (Vec<Pendente>, Vec<Pendente>) = std::mem::take(&mut e.pendentes)
                .into_iter()
                .partition(|x| ids.contains(&x.id));
            e.pendentes = ficam;
            sair
        });
        // a próxima verificação pergunta de novo por elas
        {
            let _g = ARQUIVO.trava();
            let mut m = rodada::Memoria::abrir(self.arquivo_feitas());
            for x in &sair {
                m.esquecer(x.tipo(), &x.caminho);
            }
            m.gravar();
        }
        Volta {
            pendentes: sair,
            nunca: Vec::new(),
        }
    }

    /// O "Desfazer" de ignorar, nunca mais e instrumental: os resultados voltam e as recusas saem.
    pub fn verificacao_voltar(&self, v: &Volta) {
        self.mexer_verificacoes(|e| {
            for c in &v.nunca {
                e.nunca.remove(c);
            }
            for x in &v.pendentes {
                if !e.pendentes.iter().any(|p| p.id == x.id) {
                    e.pendentes.push(x.clone());
                }
            }
        });
    }

    /// Nunca mais sugere isto: a versão melhor da faixa, os valores sugeridos destes campos, a letra da faixa.
    pub fn verificacao_nunca(&self, ids: &[String]) -> Volta {
        self.mexer_verificacoes(|e| {
            let (sair, ficam): (Vec<Pendente>, Vec<Pendente>) = std::mem::take(&mut e.pendentes)
                .into_iter()
                .partition(|x| ids.contains(&x.id));
            e.pendentes = ficam;
            let mut chaves = Vec::new();
            for x in &sair {
                match &x.achado {
                    Achado::Dados { diferencas, .. } => {
                        for d in diferencas {
                            chaves.push(chave_nunca(Tipo::Metadados, &x.caminho, &chave_campo(d)));
                        }
                    }
                    a => chaves.push(chave_nunca(a.tipo(), &x.caminho, "")),
                }
            }
            // só as novas: desfazer não tira uma recusa de antes
            chaves.retain(|c| e.nunca.insert(c.clone()));
            Volta {
                pendentes: sair,
                nunca: chaves,
            }
        })
    }

    /// Esquece o "nunca mais sugerir" (volta a sugerir tudo).
    pub fn verificacao_esquecer_nunca(&self) -> usize {
        self.mexer_verificacoes(|e| {
            let n = e.nunca.len();
            e.nunca.clear();
            n
        })
    }

    fn aplicar(&self, p: &Pendente, parte: &Parte) -> Result<String, String> {
        match &p.achado {
            Achado::Versao {
                antes,
                depois,
                link,
                plugin,
                ..
            } => {
                let pedido = self.pedir_troca(p, link)?;
                let t = Troca {
                    pedido: pedido.clone(),
                    caminho: p.caminho.clone(),
                    titulo: p.titulo.clone(),
                    antes: antes.descrever(),
                    depois: depois.descrever(),
                    quando: agora(),
                    desfeita: false,
                };
                self.mexer_verificacoes(|e| e.trocas.push(t));
                Ok(i18n::trf!("troca pedida pela esteira ({plugin})", plugin = plugin))
            }
            Achado::Dados { diferencas, capa } => {
                let quais: Vec<&Diferenca> = diferencas
                    .iter()
                    .filter(|d| match parte {
                        Parte::Tudo => true,
                        Parte::Campos(c) => c.contains(&d.campo),
                    })
                    .collect();
                let mut ed = Edicao::default();
                for d in &quais {
                    match d.campo.do_editor() {
                        Some(c) => {
                            ed.campos.insert(c, d.sugerido.clone());
                        }
                        None => {
                            let dados = capa
                                .as_ref()
                                .and_then(|n| std::fs::read(self.pasta_verificacoes().join(n)).ok())
                                .ok_or_else(|| i18n::tr!("a capa sugerida sumiu").to_owned())?;
                            let mime = editor::tipo_da_imagem(&dados)
                                .ok_or_else(|| i18n::tr!("a capa sugerida não é JPEG nem PNG").to_owned())?;
                            ed.capa = Some(MudarCapa::Trocar {
                                dados,
                                mime: mime.to_owned(),
                            });
                        }
                    }
                }
                editor::aplicar(Path::new(&p.caminho), &ed)?;
                // a coleção relê o arquivo
                let _ = self.varrer_arquivos(&[PathBuf::from(&p.caminho)]);
                Ok(i18n::trf!("{n} campo(s) gravado(s)", n = quais.len()))
            }
            Achado::Letra {
                palavras: Some(palavras),
                ..
            } => {
                self.gravar_palavras(&p.caminho, core_store::servicos::EstadoPalavras::Tem, palavras.clone());
                self.avisar(core_model::Event::LyricsFound {
                    path: p.caminho.clone(),
                });
                Ok(i18n::tr!("letra guardada").to_owned())
            }
            Achado::Letra {
                sincronizada, texto, ..
            } => {
                let g = LetraGuardada {
                    sincronizada: sincronizada.then(|| texto.clone()),
                    simples: (!sincronizada).then(|| texto.clone()),
                    instrumental: false,
                    achou: true,
                    quando: agora(),
                };
                self.com_banco(|b| b.gravar_letra_online(&p.caminho, &g))
                    .map_err(|e| e.to_string())?;
                self.avisar(core_model::Event::LyricsFound {
                    path: p.caminho.clone(),
                });
                Ok(i18n::tr!("letra guardada").to_owned())
            }
        }
    }

    /// Põe em "para revisar" o tempo das palavras que mudaria a hora das linhas da letra da faixa. `false`: a pessoa
    /// já disse que não quer sugestão de letra nela.
    pub(crate) fn sugerir_palavras(
        &self,
        f: &core_store::servicos::FaixaSemLetra,
        linhas: &[core_meta::letras::Linha],
        palavras: String,
    ) -> bool {
        let pend = Pendente {
            id: id_de(Tipo::Letras, &f.caminho),
            caminho: f.caminho.clone(),
            titulo: f.titulo.clone(),
            artista: f
                .artistas
                .split(';')
                .filter(|a| !a.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
            achado: Achado::Letra {
                sincronizada: true,
                texto: core_meta::letra_palavras::no_lrc(&core_meta::letras::em_lrc(linhas), &palavras),
                plugin: core_meta::letras::Origem::Lrclib.nome().to_owned(),
                antes: 2,
                palavras: Some(palavras),
            },
            quando: agora(),
        };
        self.mexer_verificacoes(|e| {
            if e.nunca.contains(&chave_nunca(Tipo::Letras, &f.caminho, "")) {
                return false;
            }
            e.pendentes.retain(|x| x.id != pend.id);
            e.pendentes.push(pend);
            true
        })
    }

    /// O pedido de troca: o link do plugin, só plugins; a faixa antiga vai para `_substituidos` quando a nova
    /// chegar.
    fn pedir_troca(&self, p: &Pendente, link: &str) -> Result<String, String> {
        let colecao = self.config().esteira.colecao.clone();
        if colecao.as_os_str().is_empty() {
            return Err(i18n::tr!("escolha a pasta da coleção primeiro").to_owned());
        }
        let arquivo = Path::new(&p.caminho);
        let rel = |x: &Path| x.strip_prefix(&colecao).unwrap_or(x).to_string_lossy().into_owned();
        let pasta = arquivo.parent().unwrap_or(Path::new(""));
        let nome = if p.artista.trim().is_empty() {
            p.titulo.clone()
        } else {
            format!("{} - {}", p.artista, p.titulo)
        };
        let t = crate::esteira::TrocaPedida {
            link: link.to_owned(),
            nome,
            substitui: rel(pasta),
            substitui_arquivo: rel(arquivo),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        if !self.esteira(crate::esteira::Comando::Trocar(t, Some(tx))) {
            return Err(i18n::tr!("ligue a esteira para trocar a versão").to_owned());
        }
        rx.recv_timeout(Duration::from_secs(30))
            .map_err(|_| i18n::tr!("a esteira não respondeu").to_owned())?
    }

    /// As trocas feitas pelas verificações, as mais novas primeiro.
    pub fn verificacoes_trocas(&self) -> Vec<Troca> {
        let mut v = self.verificacoes().trocas;
        v.reverse();
        v
    }

    /// Desfaz a troca do pedido: a versão antiga volta de `_substituidos` para onde estava e a nova vai para
    /// `_substituidos` (nada é apagado). Antes de a nova chegar, só cancela o pedido.
    pub fn verificacao_desfazer(&self, pedido: &str) -> Result<String, String> {
        let p = self
            .pedido(pedido)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| i18n::tr!("o pedido da troca não existe mais").to_owned())?;
        let colecao = self.config().esteira.colecao.clone();
        let r = desfazer_troca(&colecao, &p.laudo, &p.arquivos, jiff::Timestamp::now());
        let msg = match r? {
            Desfeito::SoCancelou => {
                self.esteira(crate::esteira::Comando::Cancelar(pedido.to_owned()));
                i18n::tr!("troca cancelada antes de chegar").to_owned()
            }
            Desfeito::Voltou(arquivos) => {
                let _ = self.varrer_arquivos(&arquivos);
                i18n::tr!("a versão de antes voltou; a nova está em _substituidos").to_owned()
            }
        };
        self.mexer_verificacoes(|e| {
            for t in e.trocas.iter_mut().filter(|t| t.pedido == pedido) {
                t.desfeita = true;
            }
        });
        Ok(msg)
    }
}

/// O que o desfazer fez.
#[derive(Debug, PartialEq)]
pub enum Desfeito {
    /// a nova ainda não tinha chegado
    SoCancelou,
    /// os arquivos que voltaram
    Voltou(Vec<PathBuf>),
}

/// O desfazer, só com arquivos: `laudo` é o do pedido (`substitui`, `substituido_em`), `novos` os arquivos que a
/// troca trouxe. A versão nova sai primeiro para `_substituidos`; depois a antiga volta ao lugar de antes.
pub fn desfazer_troca(
    colecao: &Path,
    laudo: &serde_json::Value,
    novos: &[PathBuf],
    agora: jiff::Timestamp,
) -> Result<Desfeito, String> {
    let s = |k: &str| {
        laudo
            .get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let guardada = s("substituido_em");
    if guardada.is_empty() {
        return Ok(Desfeito::SoCancelou);
    }
    let guardada = PathBuf::from(guardada);
    if !guardada.is_dir() {
        return Err(i18n::tr!("a versão antiga não está mais em _substituidos").to_owned());
    }
    let destino = colecao.join(s("substitui"));
    let novos: Vec<PathBuf> = novos.iter().filter(|f| f.is_file()).cloned().collect();
    if !novos.is_empty() {
        core_pipeline::substituir::aposentar_arquivos(&novos, colecao, &s("substitui_nome"), agora)
            .map_err(|e| e.to_string())?;
    }
    let mut voltaram = Vec::new();
    for f in arquivos_em(&guardada) {
        let rel = f.strip_prefix(&guardada).unwrap_or(&f);
        let alvo = core_pipeline::arquivos::livre(&destino.join(rel));
        if let Some(pai) = alvo.parent() {
            std::fs::create_dir_all(pai).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&f, &alvo).map_err(|e| e.to_string())?;
        voltaram.push(alvo);
    }
    let _ = std::fs::remove_dir_all(&guardada);
    Ok(Desfeito::Voltou(voltaram))
}

/// Todos os arquivos dentro da pasta (sem seguir atalhos).
fn arquivos_em(raiz: &Path) -> Vec<PathBuf> {
    let (mut v, mut pastas) = (Vec::new(), vec![raiz.to_path_buf()]);
    while let Some(d) = pastas.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => pastas.push(e.path()),
                Ok(t) if t.is_file() => v.push(e.path()),
                _ => {}
            }
        }
    }
    v.sort();
    v
}

impl Motor {
    /// Revê só as pastas destes arquivos (depois de gravar tags ou de desfazer uma troca).
    fn varrer_arquivos(&self, arquivos: &[PathBuf]) -> crate::Res<()> {
        let op = self.opcoes();
        let _so_uma = self.0.varrendo.trava();
        let mut b = self.banco_da_varredura()?;
        let raizes = self.acertar_pastas(&mut b)?;
        let mut pastas: Vec<PathBuf> = arquivos
            .iter()
            .filter_map(|a| a.parent().map(Path::to_path_buf))
            .collect();
        pastas.sort();
        pastas.dedup();
        for p in pastas {
            if let Some((id, raiz)) = raizes.iter().find(|(_, r)| p.starts_with(r)) {
                self.varrer_uma(&mut b, *id, raiz, Some(&p), &op)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod medir;
#[cfg(test)]
mod testes;
#[cfg(test)]
mod testes_rodada;
