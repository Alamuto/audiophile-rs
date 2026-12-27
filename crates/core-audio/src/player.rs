//! O player: duas linhas de execução e um buffer entre elas.
//!
//! - **Produtora**: abre as faixas na ordem da fila, decodifica adiante (~0,5 s), aplica ReplayGain,
//!   ajusta canais, reamostra quando a saída pede, emenda faixas sem intervalo ou com crossfade, e
//!   deixa marcas no buffer (início de faixa, troca de formato, fim da fila) presas à posição exata da
//!   amostra.
//! - **Saída**: tira do buffer o que o driver pede, aplica equalizador e volume na hora, e reage às
//!   marcas quando elas chegam ao alto-falante (não quando foram decodificadas).
//!
//! Ordem dos cadeados: `ctrl` antes de `buf`, nunca o contrário. O ouvinte é sempre chamado sem
//! nenhum cadeado preso.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use core_model::protecao::sem_panico;
use core_model::trava::{Espera as _, Trava as _};

use crate::decodificar::{Decodificador, ErroDecodificar};
use crate::dsp::{AjusteRg, Equalizador, Espectro, FiltroEq, Rampa, ganho_rg};
use crate::fila::{Fila, Item, Repetir};
use crate::reamostrar::Reamostrador;
use crate::saida::{Abridor, Dispositivo, FormatoSaida, Pedido, Saida, TipoAmostra};

/// Quanto a produtora decodifica adiante.
const ADIANTE_S: f64 = 0.5;
/// Quadros por rodada da produtora.
const PEDACO: usize = 2048;
/// Rampa de pausa e retomada.
const RAMPA_MS: u32 = 12;
/// Pausa mais longa que isto solta a saída e reabre ao voltar.
const PAUSA_LONGA: Duration = Duration::from_secs(5 * 60);
/// Antes disto, "anterior" volta para a faixa anterior; depois, reinicia a atual.
const ANTERIOR_REINICIA_S: f64 = 3.0;
/// Sons da interface: a música abaixa 9 dB por baixo deles (design system, seção 7).
const ABAIXAR_GANHO: f32 = 0.354_813_4; // -9 dB
const ABAIXAR_ATAQUE_MS: u32 = 60;
const ABAIXAR_SOLTURA_MS: u32 = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    Parado,
    Tocando,
    Pausado,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InfoFaixa {
    /// posição na ordem de tocar
    pub pos_fila: usize,
    pub item: Item,
    pub duracao: Option<f64>,
    pub taxa: u32,
    pub canais: usize,
    pub bits: Option<u32>,
}

/// Uma etapa do caminho do sinal, do arquivo ao driver, na ordem em que acontece.
#[derive(Debug, Clone, PartialEq)]
pub enum Etapa {
    /// O arquivo, como está.
    Fonte {
        taxa: u32,
        bits: Option<u32>,
        canais: usize,
    },
    ReplayGain {
        db: f32,
    },
    /// Mono para estéreo, multicanal para estéreo.
    Canais {
        de: usize,
        para: usize,
    },
    Reamostragem {
        de: u32,
        para: u32,
    },
    Crossfade {
        segundos: f32,
    },
    Equalizador,
    Volume {
        porcento: u8,
    },
    /// Conversão para inteiro com ruído TPDF (só quando algo mexeu no sinal).
    Dither {
        bits: u8,
    },
    Saida {
        formato: FormatoSaida,
    },
}

fn khz(taxa: u32) -> String {
    let t = format!("{:.1}", f64::from(taxa) / 1000.0);
    t.strip_suffix(".0").unwrap_or(&t).replace('.', ",")
}

impl Etapa {
    /// Texto curto no idioma da interface (português na linha de comando).
    pub fn rotulo(&self) -> String {
        match self {
            Etapa::Fonte { taxa, bits, canais } => {
                let b = bits.map(|b| i18n::trf!("{b} bits", b = b) + " ").unwrap_or_default();
                i18n::trf!(
                    "arquivo {b}{k} kHz, {canais} canais",
                    b = b,
                    k = khz(*taxa),
                    canais = canais
                )
            }
            Etapa::ReplayGain { db } => format!("ReplayGain {db:+.1} dB").replace('.', ","),
            Etapa::Canais { de, para } => i18n::trf!("canais {de} → {para}", de = de, para = para),
            Etapa::Reamostragem { de, para } => {
                i18n::trf!("reamostragem {de} → {para} kHz", de = khz(*de), para = khz(*para))
            }
            Etapa::Crossfade { segundos } => format!("crossfade {segundos:.1} s").replace('.', ","),
            Etapa::Equalizador => i18n::tr!("equalizador").into(),
            Etapa::Volume { porcento } => i18n::trf!("volume {porcento}%", porcento = porcento),
            Etapa::Dither { bits } => i18n::trf!("dither TPDF para {bits} bits", bits = bits),
            Etapa::Saida { formato } => {
                let modo = if formato.exclusivo {
                    i18n::tr!("exclusivo")
                } else {
                    i18n::tr!("compartilhado")
                };
                let a = match formato.amostra {
                    TipoAmostra::F32 => i18n::tr!("32 bits flutuante").to_owned(),
                    TipoAmostra::Int { bits, .. } => format!("{bits} bits"),
                };
                i18n::trf!("saída {modo} {k} kHz {a}", modo = modo, k = khz(formato.taxa), a = a)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InfoSaida {
    pub formato: FormatoSaida,
    /// O que chega ao driver é exatamente o que está no arquivo.
    pub bitperfect: bool,
    /// O que aconteceu com o sinal, etapa por etapa (a primeira é sempre a fonte; a última, a saída).
    pub caminho: Vec<Etapa>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventoAudio {
    Estado(Estado),
    /// Começou a tocar (ou nada mais toca).
    Faixa(Option<InfoFaixa>),
    Posicao {
        segundos: f64,
        duracao: Option<f64>,
    },
    Saida(InfoSaida),
    Fila,
    Erro {
        caminho: Option<PathBuf>,
        mensagem: String,
    },
    FimDaFila,
}

/// Fotografia do player para a interface.
#[derive(Debug, Clone)]
pub struct Instantaneo {
    pub estado: Estado,
    pub faixa: Option<InfoFaixa>,
    pub posicao: f64,
    pub volume: f32,
    pub mudo: bool,
    pub saida: Option<InfoSaida>,
    pub repetir: Repetir,
    /// R7.8: o bloco da fila que se repete (se algum).
    pub repetir_bloco: Option<u32>,
    pub aleatorio: bool,
    pub equalizador: [f32; 10],
    pub replaygain: AjusteRg,
    pub crossfade_s: f32,
    pub exclusivo: bool,
    /// No exclusivo, faixas em outra taxa são reamostradas para a taxa que já está aberta, em vez de
    /// reabrir a saída (sem intervalo, mas deixa de ser bit-perfect nelas).
    pub manter_taxa: bool,
    pub dispositivo: Option<String>,
    pub falhas: u64,
}

// ------------------------------------------------------------------------------------------ interno

#[derive(Debug)]
enum CmdProd {
    /// Tocar a posição `pos` da fila a partir de `inicio` segundos.
    Carregar {
        pos: usize,
        inicio: f64,
    },
    Buscar(f64),
    FilaMudou,
    Parar,
    /// ReplayGain, crossfade: vale do próximo pedaço em diante.
    Ajustes,
    /// Saída ou modo exclusivo mudou: reabre a faixa atual onde está.
    Reabrir,
}

// poucas marcas vivas por vez (uma por faixa no buffer): o tamanho não pesa
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
enum TipoMarca {
    /// Começo de faixa. A saída reabre se não está aberta neste formato.
    Faixa {
        info: InfoFaixa,
        inicio: f64,
        intacta: bool,
        formato: FormatoSaida,
        pedido: Pedido,
        etapas: Vec<Etapa>,
        /// aberta porque alguém pediu (tocar, pular, buscar), e não porque a anterior acabou
        pedida: bool,
    },
    Fim,
}

impl TipoMarca {
    fn formato(&self) -> Option<FormatoSaida> {
        match self {
            TipoMarca::Faixa { formato, .. } => Some(*formato),
            TipoMarca::Fim => None,
        }
    }
}

#[derive(Debug, Clone)]
struct Marca {
    /// posição absoluta da amostra (contando desde a criação do player)
    em: u64,
    tipo: TipoMarca,
}

#[derive(Default)]
struct Buffer {
    amostras: VecDeque<f32>,
    marcas: VecDeque<Marca>,
    lidas: u64,
}

impl Buffer {
    fn escritas(&self) -> u64 {
        self.lidas + self.amostras.len() as u64
    }

    fn esvaziar(&mut self) {
        self.lidas = self.escritas();
        self.amostras.clear();
        self.marcas.clear();
    }

    /// Corta tudo a partir da primeira marca de faixa ainda não tocada. Devolve se cortou.
    /// A pedida que ainda não saiu fica: ela é a que toca, não uma próxima.
    fn cortar_proximas(&mut self) -> bool {
        let Some(i) = self
            .marcas
            .iter()
            .position(|m| matches!(m.tipo, TipoMarca::Faixa { pedida: false, .. }))
        else {
            return false;
        };
        let em = self.marcas[i].em;
        self.marcas.truncate(i);
        let manter = em.saturating_sub(self.lidas) as usize;
        self.amostras.truncate(manter);
        true
    }
}

struct Ctrl {
    fila: Fila,
    estado: Estado,
    volume: f32,
    mudo: bool,
    eq: [f32; 10],
    /// perfil paramétrico (AutoEQ exato); com ele, as 10 bandas não valem
    eq_parametrico: Option<Arc<Vec<FiltroEq>>>,
    rg: AjusteRg,
    crossfade_s: f32,
    exclusivo: bool,
    manter_taxa: bool,
    dispositivo: Option<String>,
    /// posição para começar quando `tocar` vier com o player parado (fila restaurada)
    retomar: Option<f64>,
    /// até quando a música fica abaixada por um som da interface
    abaixar_ate: Option<Instant>,
    /// pausado, larga a saída (outro player vai usar); volta ao tocar
    soltar: bool,
    pendentes: VecDeque<CmdProd>,
    // o que está saindo agora (escrito pela saída)
    faixa: Option<InfoFaixa>,
    posicao: f64,
    saida: Option<InfoSaida>,
    formato_tocando: Option<(FormatoSaida, Pedido)>,
    falhas: u64,
}

struct Nucleo {
    ctrl: Mutex<Ctrl>,
    acordar_saida: Condvar,
    buf: Mutex<Buffer>,
    acordar_prod: Condvar,
    abridor: Box<dyn Abridor>,
    ouvinte: Box<dyn Fn(EventoAudio) + Send + Sync>,
    espectro: Mutex<(Espectro, u32)>,
    sair: AtomicBool,
}

impl Nucleo {
    /// O controle. Um pânico no meio de uma mudança da fila deixaria a ordem apontando para itens que não existem, e
    /// as linhas do som cairiam ao ler: ela é conferida antes de seguir. O `buf` não precisa: no pior caso o som pula
    /// um bloco.
    #[track_caller]
    fn ctrl(&self) -> MutexGuard<'_, Ctrl> {
        self.ctrl.trava_refeita(|c| c.fila.consertar())
    }

    fn avisar(&self, e: EventoAudio) {
        (self.ouvinte)(e);
    }

    fn mandar(&self, c: &mut Ctrl, cmd: CmdProd) {
        // a pedida que ainda não foi aberta muda de lugar junto com a fila
        if let (CmdProd::FilaMudou, Some(agora)) = (&cmd, c.fila.pos()) {
            for p in &mut c.pendentes {
                if let CmdProd::Carregar { pos, .. } = p {
                    *pos = agora;
                }
            }
        }
        c.pendentes.push_back(cmd);
        self.acordar_prod.notify_all();
    }
}

// ------------------------------------------------------------------------------------------ API

/// Lê o espectro do que está saindo (o mesmo de `Player::espectro`).
#[derive(Clone)]
pub struct LeitorEspectro(Arc<Nucleo>);

impl LeitorEspectro {
    pub fn bandas(&self, bandas: usize) -> Vec<f32> {
        let e = self.0.espectro.trava();
        e.0.bandas(bandas, e.1)
    }
}

/// O player. Soltá-lo para a reprodução e as linhas de execução.
pub struct Player {
    n: Arc<Nucleo>,
    linhas: Vec<JoinHandle<()>>,
}

impl Player {
    pub fn novo(abridor: Box<dyn Abridor>, ouvinte: impl Fn(EventoAudio) + Send + Sync + 'static) -> Self {
        let n = Arc::new(Nucleo {
            ctrl: Mutex::new(Ctrl {
                fila: Fila::default(),
                estado: Estado::Parado,
                volume: 1.0,
                mudo: false,
                eq: [0.0; 10],
                eq_parametrico: None,
                rg: AjusteRg::default(),
                crossfade_s: 0.0,
                exclusivo: false,
                manter_taxa: false,
                dispositivo: None,
                retomar: None,
                abaixar_ate: None,
                soltar: false,
                pendentes: VecDeque::new(),
                faixa: None,
                posicao: 0.0,
                saida: None,
                formato_tocando: None,
                falhas: 0,
            }),
            acordar_saida: Condvar::new(),
            buf: Mutex::new(Buffer::default()),
            acordar_prod: Condvar::new(),
            abridor,
            ouvinte: Box::new(ouvinte),
            espectro: Mutex::new((Espectro::default(), 48_000)),
            sair: AtomicBool::new(false),
        });
        let (a, b) = (n.clone(), n.clone());
        let linhas = vec![
            std::thread::Builder::new()
                .name("audio-produtora".into())
                .spawn(move || produtora(&a))
                .expect("thread"),
            std::thread::Builder::new()
                .name("audio-saida".into())
                .spawn(move || saida(&b))
                .expect("thread"),
        ];
        Self { n, linhas }
    }

    fn com<T>(&self, f: impl FnOnce(&Nucleo, &mut Ctrl) -> T) -> T {
        let mut c = self.n.ctrl();
        let r = f(&self.n, &mut c);
        drop(c);
        self.n.acordar_saida.notify_all();
        r
    }

    fn mudar_estado(&self, novo: Estado) {
        let mudou = self.com(|_, c| std::mem::replace(&mut c.estado, novo) != novo);
        if mudou {
            self.n.avisar(EventoAudio::Estado(novo));
        }
    }

    /// Troca a fila e começa a tocar o item `indice`.
    pub fn tocar_fila(&self, itens: Vec<Item>, indice: usize) {
        let tem = self.com(|n, c| {
            c.fila.definir(itens, indice);
            c.retomar = None;
            match c.fila.pos() {
                Some(pos) => {
                    n.mandar(c, CmdProd::Carregar { pos, inicio: 0.0 });
                    true
                }
                None => {
                    n.mandar(c, CmdProd::Parar);
                    false
                }
            }
        });
        self.n.avisar(EventoAudio::Fila);
        self.mudar_estado(if tem { Estado::Tocando } else { Estado::Parado });
    }

    /// Põe a fila sem tocar; `tocar` começa do item `indice` em `segundos` (restaurar a sessão).
    pub fn preparar(&self, itens: Vec<Item>, indice: usize, segundos: f64) {
        self.com(|n, c| {
            n.mandar(c, CmdProd::Parar);
            c.fila.definir(itens, indice);
            c.retomar = Some(segundos.max(0.0));
            c.posicao = segundos.max(0.0);
        });
        self.n.avisar(EventoAudio::Fila);
        self.mudar_estado(Estado::Parado);
    }

    /// A música abaixa 9 dB por `segundos` (um som da interface vai tocar por cima).
    pub fn abaixar(&self, segundos: f32) {
        self.com(|_, c| c.abaixar_ate = Some(Instant::now() + Duration::from_secs_f32(segundos.max(0.0))));
    }

    pub fn tocar(&self) {
        let ok = self.com(|n, c| match (c.estado, c.fila.pos()) {
            (Estado::Parado, Some(pos)) => {
                let inicio = c.retomar.take().unwrap_or(0.0);
                n.mandar(c, CmdProd::Carregar { pos, inicio });
                true
            }
            (Estado::Parado, None) => false,
            _ => true,
        });
        if ok {
            self.mudar_estado(Estado::Tocando);
        }
    }

    pub fn pausar(&self) {
        if self.com(|_, c| c.estado == Estado::Tocando) {
            self.mudar_estado(Estado::Pausado);
        }
    }

    /// Pausado, larga a saída já (em modo exclusivo ela é de um só): tocar de novo a reabre no mesmo ponto.
    pub fn soltar_saida(&self) {
        self.com(|_, c| c.soltar = c.estado != Estado::Tocando);
    }

    pub fn alternar(&self) {
        match self.com(|_, c| c.estado) {
            Estado::Tocando => self.pausar(),
            _ => self.tocar(),
        }
    }

    pub fn parar(&self) {
        self.com(|n, c| n.mandar(c, CmdProd::Parar));
        self.mudar_estado(Estado::Parado);
    }

    fn carregar(&self, pos: usize) {
        let tocar = self.com(|n, c| {
            c.retomar = None;
            c.fila.ir_para(pos);
            n.mandar(c, CmdProd::Carregar { pos, inicio: 0.0 });
            c.estado != Estado::Tocando
        });
        if tocar {
            self.mudar_estado(Estado::Tocando);
        }
    }

    pub fn proxima(&self) {
        let alvo = self.com(|_, c| c.fila.pos().and_then(|p| c.fila.seguinte(p, false)));
        match alvo {
            Some(p) => self.carregar(p),
            None => self.parar(),
        }
    }

    pub fn anterior(&self) {
        let (pos, alvo) = self.com(|_, c| (c.posicao, c.fila.pos().and_then(|p| c.fila.anterior_de(p))));
        match alvo {
            Some(p) if pos < ANTERIOR_REINICIA_S => self.carregar(p),
            _ => self.buscar(0.0),
        }
    }

    pub fn ir_para(&self, pos: usize) {
        if self.com(|_, c| pos < c.fila.len()) {
            self.carregar(pos);
        }
    }

    pub fn buscar(&self, segundos: f64) {
        self.com(|n, c| {
            if c.faixa.is_some() || c.estado != Estado::Parado {
                c.posicao = segundos.max(0.0);
                n.mandar(c, CmdProd::Buscar(segundos.max(0.0)));
            }
        });
    }

    pub fn definir_volume(&self, v: f32) {
        self.com(|_, c| c.volume = v.clamp(0.0, 1.0));
    }

    pub fn definir_mudo(&self, m: bool) {
        self.com(|_, c| c.mudo = m);
    }

    /// As 10 bandas (sai do perfil paramétrico).
    pub fn definir_equalizador(&self, ganhos: [f32; 10]) {
        self.com(|_, c| {
            c.eq = ganhos;
            c.eq_parametrico = None;
        });
    }

    /// Um perfil paramétrico tocado como veio (filtros vazios = equalizador neutro).
    pub fn definir_equalizador_parametrico(&self, filtros: Vec<FiltroEq>) {
        self.com(|_, c| {
            c.eq = [0.0; 10];
            c.eq_parametrico = Some(Arc::new(filtros));
        });
    }

    pub fn definir_replaygain(&self, a: AjusteRg) {
        self.com(|n, c| {
            c.rg = a;
            n.mandar(c, CmdProd::Ajustes);
        });
    }

    pub fn definir_crossfade(&self, segundos: f32) {
        self.com(|n, c| {
            c.crossfade_s = segundos.clamp(0.0, 12.0);
            n.mandar(c, CmdProd::FilaMudou);
        });
    }

    pub fn definir_repetir(&self, r: Repetir) {
        self.com(|n, c| {
            c.fila.repetir = r;
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn definir_aleatorio(&self, ligar: bool) {
        self.com(|n, c| {
            c.fila.ligar_aleatorio(ligar);
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn definir_exclusivo(&self, ligar: bool) {
        self.com(|n, c| {
            if c.exclusivo != ligar {
                c.exclusivo = ligar;
                n.mandar(c, CmdProd::Reabrir);
            }
        });
    }

    /// Ver [`Instantaneo::manter_taxa`]. Vale da próxima faixa aberta em diante.
    pub fn definir_manter_taxa(&self, ligar: bool) {
        self.com(|n, c| {
            if c.manter_taxa != ligar {
                c.manter_taxa = ligar;
                n.mandar(c, CmdProd::FilaMudou);
            }
        });
    }

    pub fn definir_dispositivo(&self, id: Option<String>) {
        self.com(|n, c| {
            if c.dispositivo != id {
                c.dispositivo = id;
                n.mandar(c, CmdProd::Reabrir);
            }
        });
    }

    pub fn adicionar(&self, itens: Vec<Item>) {
        self.com(|n, c| {
            c.fila.adicionar(itens);
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn tocar_em_seguida(&self, itens: Vec<Item>) {
        self.com(|n, c| {
            c.fila.em_seguida(itens);
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn remover_da_fila(&self, pos: usize) {
        let parar = self.com(|n, c| {
            let era_atual = c.fila.remover(pos);
            let tocando = c.estado != Estado::Parado;
            match (era_atual, c.fila.pos()) {
                (true, Some(p)) if tocando => n.mandar(c, CmdProd::Carregar { pos: p, inicio: 0.0 }),
                (true, None) => return true,
                _ => n.mandar(c, CmdProd::FilaMudou),
            }
            false
        });
        self.n.avisar(EventoAudio::Fila);
        if parar {
            self.parar();
        }
    }

    /// Tira de uma vez tudo o que vem depois da atual. Devolve quantos saíram.
    pub fn cortar_depois(&self) -> usize {
        let k = self.com(|n, c| {
            let k = c.fila.cortar_depois();
            n.mandar(c, CmdProd::FilaMudou);
            k
        });
        self.n.avisar(EventoAudio::Fila);
        k
    }

    /// R7.8: tira o resto de um bloco da fila (o que toca agora continua). Devolve quantos saíram.
    pub fn remover_bloco(&self, bloco: u32) -> usize {
        let n_fora = self.com(|n, c| {
            let k = c.fila.remover_bloco(bloco);
            n.mandar(c, CmdProd::FilaMudou);
            k
        });
        self.n.avisar(EventoAudio::Fila);
        n_fora
    }

    /// Tira o resto de um bloco e devolve o que saiu, para o "Desfazer" (`devolver`).
    pub fn remover_bloco_guardando(&self, bloco: u32) -> Vec<(usize, crate::fila::Item)> {
        let fora = self.com(|n, c| {
            let f = c.fila.remover_bloco_guardando(bloco);
            n.mandar(c, CmdProd::FilaMudou);
            f
        });
        self.n.avisar(EventoAudio::Fila);
        fora
    }

    /// Põe de volta na fila o que `remover_bloco_guardando` tirou.
    pub fn devolver(&self, fora: Vec<(usize, crate::fila::Item)>) {
        self.com(|n, c| {
            c.fila.devolver(fora);
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    /// R7.8: sorteia de novo o que falta tocar de um bloco.
    pub fn embaralhar_bloco(&self, bloco: u32) {
        self.com(|n, c| {
            c.fila.embaralhar_bloco(bloco);
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    /// R7.8: repetir só um bloco (`None` desliga).
    pub fn repetir_bloco(&self, bloco: Option<u32>) {
        self.com(|n, c| {
            c.fila.repetir_bloco = bloco;
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn mover_na_fila(&self, de: usize, para: usize) {
        self.com(|n, c| {
            c.fila.mover(de, para);
            n.mandar(c, CmdProd::FilaMudou);
        });
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn limpar_fila(&self) {
        self.com(|_, c| c.fila.limpar());
        self.parar();
        self.n.avisar(EventoAudio::Fila);
    }

    pub fn fila(&self) -> (Vec<Item>, Option<usize>) {
        self.com(|_, c| (c.fila.em_ordem().into_iter().cloned().collect(), c.fila.pos()))
    }

    pub fn instantaneo(&self) -> Instantaneo {
        self.com(|_, c| Instantaneo {
            estado: c.estado,
            faixa: c.faixa.clone(),
            posicao: c.posicao,
            volume: c.volume,
            mudo: c.mudo,
            saida: c.saida.clone(),
            repetir: c.fila.repetir,
            repetir_bloco: c.fila.repetir_bloco,
            aleatorio: c.fila.aleatorio(),
            equalizador: c.eq,
            replaygain: c.rg,
            crossfade_s: c.crossfade_s,
            exclusivo: c.exclusivo,
            manter_taxa: c.manter_taxa,
            dispositivo: c.dispositivo.clone(),
            falhas: c.falhas,
        })
    }

    /// `n` bandas de 0 a 1 do que está saindo agora, para o visualizador.
    pub fn espectro(&self, bandas: usize) -> Vec<f32> {
        let e = self.n.espectro.trava();
        e.0.bandas(bandas, e.1)
    }

    /// Quem lê o espectro sem segurar o player (o visualizador numa vista própria, R8.9).
    pub fn leitor_espectro(&self) -> LeitorEspectro {
        LeitorEspectro(self.n.clone())
    }

    pub fn dispositivos(&self) -> Vec<Dispositivo> {
        self.n.abridor.dispositivos()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.n.sair.store(true, Ordering::SeqCst);
        self.n.acordar_prod.notify_all();
        self.n.acordar_saida.notify_all();
        for l in self.linhas.drain(..) {
            let _ = l.join();
        }
    }
}

// ------------------------------------------------------------------------------------------ produtora

/// Uma faixa aberta, convertendo para o formato da saída.
struct Fonte {
    dec: Decodificador,
    info: InfoFaixa,
    ganho: f32,
    rs: Option<Reamostrador>,
    canais_saida: usize,
    pend: VecDeque<f32>,
    tmp: Vec<f32>,
    tmp2: Vec<f32>,
    acabou: bool,
    /// já saiu algum som dela
    saiu: bool,
    /// o decodificador entrou em pânico (e por quê): não se mexe mais nele
    quebrada: Option<String>,
}

/// Mono vira todos os canais; muitos viram estéreo (média dos pares); o resto fica.
fn ajustar_canais(entrada: &[f32], de: usize, para: usize, saida: &mut Vec<f32>) {
    saida.clear();
    if de == para {
        saida.extend_from_slice(entrada);
        return;
    }
    for q in entrada.chunks_exact(de) {
        match (de, para) {
            (1, _) => saida.extend(std::iter::repeat_n(q[0], para)),
            (_, 1) => saida.push(q.iter().sum::<f32>() / de as f32),
            (_, 2) => {
                let (mut l, mut r) = (0.0, 0.0);
                for (i, s) in q.iter().enumerate() {
                    if i % 2 == 0 { l += s } else { r += s }
                }
                let k = de.div_ceil(2) as f32;
                saida.push(l / k);
                saida.push(r / k);
            }
            _ => {
                saida.extend(q.iter().take(para));
                saida.extend(std::iter::repeat_n(0.0, para.saturating_sub(de)));
            }
        }
    }
}

impl Fonte {
    fn restante_saida(&self, taxa_saida: u32) -> Option<u64> {
        let total = self.dec.quadros_total?;
        let resto = total.saturating_sub(self.dec.posicao);
        Some(
            (resto as f64 * f64::from(taxa_saida) / f64::from(self.dec.taxa.max(1))) as u64
                + (self.pend.len() / self.canais_saida) as u64,
        )
    }

    /// Até `quadros` quadros no formato da saída. Menos que isso só no fim da faixa.
    fn ler(&mut self, quadros: usize, out: &mut Vec<f32>) -> Result<usize, ErroDecodificar> {
        let cs = self.canais_saida;
        while self.pend.len() < quadros * cs && !self.acabou {
            self.tmp.clear();
            let n = self.dec.ler(&mut self.tmp)?;
            if n == 0 {
                self.acabou = true;
                if let Some(rs) = &mut self.rs {
                    self.tmp2.clear();
                    rs.terminar(&mut self.tmp2);
                    self.pend.extend(self.tmp2.drain(..));
                }
                break;
            }
            if self.ganho != 1.0 {
                self.tmp.iter_mut().for_each(|s| *s *= self.ganho);
            }
            ajustar_canais(&self.tmp, self.info.canais, cs, &mut self.tmp2);
            match &mut self.rs {
                Some(rs) => {
                    self.tmp.clear();
                    rs.processar(&self.tmp2, &mut self.tmp);
                    self.pend.extend(self.tmp.drain(..));
                }
                None => self.pend.extend(self.tmp2.drain(..)),
            }
        }
        let n = (quadros * cs).min(self.pend.len());
        out.extend(self.pend.drain(..n));
        Ok(n / cs)
    }

    /// [`Fonte::ler`] cercada: um arquivo malformado que faça o decodificador entrar em pânico é só um erro dela, e a
    /// linha produtora segue.
    fn ler_cercada(&mut self, quadros: usize, out: &mut Vec<f32>) -> Result<usize, String> {
        if let Some(e) = &self.quebrada {
            return Err(e.clone());
        }
        let antes = out.len();
        let r = sem_panico(|| {
            #[cfg(test)]
            testes::armadilha(&self.info.item.caminho, "panico-ao-ler");
            self.ler(quadros, out)
        });
        match r {
            Ok(Ok(n)) => {
                self.saiu |= n > 0;
                Ok(n)
            }
            Ok(Err(e)) => Err(e.to_string()),
            Err(e) => {
                out.truncate(antes);
                self.quebrada = Some(e.clone());
                Err(e)
            }
        }
    }
}

struct Producao {
    atual: Option<Fonte>,
    prox: Option<Fonte>,
    /// crossfade em curso: (total, feito) em quadros
    xf: (usize, usize),
    pos_fila: Option<usize>,
    formato: Option<(FormatoSaida, Pedido)>,
    /// a faixa da posição dada terminou de entrar no buffer: abrir a seguinte
    abrir_depois_de: Option<usize>,
    /// faixas seguidas que abriram e não deram som nenhum
    mudas: usize,
}

struct Abertura {
    fonte: Fonte,
    formato: FormatoSaida,
    pedido: Pedido,
    intacta: bool,
    etapas: Vec<Etapa>,
}

/// `aberto`: o formato da faixa anterior na produção (para "manter a taxa").
fn abrir_fonte(
    n: &Nucleo,
    item: &Item,
    pos: usize,
    inicio: f64,
    aberto: Option<&(FormatoSaida, Pedido)>,
) -> Result<Abertura, String> {
    let (rg, xf, exclusivo, dispositivo, manter) = {
        let c = n.ctrl();
        let manter = aberto
            .filter(|(f, p)| c.exclusivo && c.manter_taxa && f.exclusivo && p.dispositivo == c.dispositivo)
            .map(|(f, _)| *f);
        (c.rg, c.crossfade_s, c.exclusivo, c.dispositivo.clone(), manter)
    };
    #[cfg(test)]
    testes::armadilha(&item.caminho, "panico-ao-abrir");
    let mut dec = Decodificador::abrir(&item.caminho).map_err(|e| e.to_string())?;
    if dec.taxa == 0 || dec.canais == 0 {
        return Err("formato de áudio sem taxa ou sem canais".into());
    }
    let mut inicio_real = 0.0;
    if inicio > 0.0 {
        inicio_real = dec.buscar(inicio).map_err(|e| e.to_string())? as f64 / f64::from(dec.taxa);
    }
    let mut pedido = Pedido {
        dispositivo,
        taxa: dec.taxa,
        canais: dec.canais,
        bits: dec.bits,
        exclusivo,
    };
    // "manter a taxa": pede o que já está aberto, para a saída não reabrir
    if let Some(f) = manter
        && f.canais == dec.canais
        && let TipoAmostra::Int { bits, .. } = f.amostra
    {
        pedido.taxa = f.taxa;
        pedido.bits = Some(dec.bits.unwrap_or(0).max(u32::from(bits)));
    }
    let formato = n.abridor.negociar(&pedido).map_err(|e| e.to_string())?;
    let ganho = ganho_rg(&item.rg, &rg);
    let rs = (formato.taxa != dec.taxa).then(|| Reamostrador::novo(dec.taxa, formato.taxa, formato.canais));
    let cabe = match (formato.amostra, dec.bits) {
        (TipoAmostra::Int { bits, .. }, Some(b)) => u32::from(bits) >= b && b <= 24,
        _ => false,
    };
    let intacta =
        formato.exclusivo && cabe && ganho == 1.0 && rs.is_none() && formato.canais == dec.canais && xf == 0.0;
    let info = InfoFaixa {
        pos_fila: pos,
        item: item.clone(),
        duracao: dec.duracao(),
        taxa: dec.taxa,
        canais: dec.canais,
        bits: dec.bits,
    };
    let _ = inicio_real;
    let mut etapas = vec![Etapa::Fonte {
        taxa: dec.taxa,
        bits: dec.bits,
        canais: dec.canais,
    }];
    if ganho != 1.0 {
        etapas.push(Etapa::ReplayGain {
            db: 20.0 * ganho.log10(),
        });
    }
    if formato.canais != dec.canais {
        etapas.push(Etapa::Canais {
            de: dec.canais,
            para: formato.canais,
        });
    }
    if rs.is_some() {
        etapas.push(Etapa::Reamostragem {
            de: dec.taxa,
            para: formato.taxa,
        });
    }
    if xf > 0.0 {
        etapas.push(Etapa::Crossfade { segundos: xf });
    }
    Ok(Abertura {
        fonte: Fonte {
            dec,
            info,
            ganho,
            rs,
            canais_saida: formato.canais,
            pend: VecDeque::new(),
            tmp: Vec::new(),
            tmp2: Vec::new(),
            acabou: false,
            saiu: false,
            quebrada: None,
        },
        formato,
        pedido,
        intacta,
        etapas,
    })
}

/// [`abrir_fonte`] cercada contra o pânico de um decodificador (ela só segura a trava do controle para copiar os
/// ajustes, antes de tocar no arquivo).
fn abrir_cercada(
    n: &Nucleo,
    item: &Item,
    pos: usize,
    inicio: f64,
    aberto: Option<&(FormatoSaida, Pedido)>,
) -> Result<Abertura, String> {
    sem_panico(|| abrir_fonte(n, item, pos, inicio, aberto)).and_then(|r| r)
}

impl Producao {
    /// Abre a faixa da posição `pos` (pulando as que falham) e marca o começo dela no buffer.
    fn abrir(&mut self, n: &Nucleo, pos: usize, inicio: f64, sozinha: bool) {
        let mut pos = Some(pos);
        let mut tentativas = 0;
        while let Some(p) = pos {
            let item = n.ctrl().fila.item_em(p).cloned();
            let Some(item) = item else { break };
            let de = if tentativas == 0 { inicio } else { 0.0 };
            match abrir_cercada(n, &item, p, de, self.formato.as_ref()) {
                Ok(a) => {
                    let mut b = n.buf.trava();
                    let em = b.escritas();
                    let inicio_marca = a.fonte.dec.posicao as f64 / f64::from(a.fonte.dec.taxa);
                    b.marcas.push_back(Marca {
                        em,
                        tipo: TipoMarca::Faixa {
                            info: a.fonte.info.clone(),
                            inicio: inicio_marca,
                            intacta: a.intacta,
                            formato: a.formato,
                            pedido: a.pedido.clone(),
                            etapas: a.etapas.clone(),
                            pedida: !sozinha,
                        },
                    });
                    drop(b);
                    self.formato = Some((a.formato, a.pedido));
                    self.atual = Some(a.fonte);
                    // a pedida não abriu e entrou outra no lugar: é nela que a fila está
                    if tentativas > 0 && !sozinha {
                        n.ctrl().fila.ir_para(p);
                    }
                    self.pos_fila = Some(p);
                    self.abrir_depois_de = None;
                    return;
                }
                Err(e) => {
                    n.ctrl().falhas += 1;
                    n.avisar(EventoAudio::Erro {
                        caminho: Some(item.caminho.clone()),
                        mensagem: e,
                    });
                    tentativas += 1;
                    let c = n.ctrl();
                    if tentativas >= c.fila.len() {
                        break;
                    }
                    pos = c.fila.seguinte(p, sozinha && c.fila.repetir != Repetir::Uma);
                }
            }
        }
        // nada mais para tocar
        self.acabar(n);
    }

    fn acabar(&mut self, n: &Nucleo) {
        let mut b = n.buf.trava();
        let em = b.escritas();
        b.marcas.push_back(Marca {
            em,
            tipo: TipoMarca::Fim,
        });
        self.atual = None;
        self.abrir_depois_de = None;
        self.mudas = 0;
    }

    fn esvaziar(&mut self, n: &Nucleo) {
        n.buf.trava().esvaziar();
        self.atual = None;
        self.prox = None;
        self.xf = (0, 0);
        self.abrir_depois_de = None;
        self.mudas = 0;
        // o formato da saída continua o mesmo até uma nova marca
    }
}

fn produtora(n: &Nucleo) {
    let mut p = Producao {
        atual: None,
        prox: None,
        xf: (0, 0),
        pos_fila: None,
        formato: None,
        abrir_depois_de: None,
        mudas: 0,
    };
    let mut a = Vec::with_capacity(PEDACO * 8);
    let mut bb = Vec::with_capacity(PEDACO * 8);
    while !n.sair.load(Ordering::SeqCst) {
        // comandos
        let cmds: Vec<CmdProd> = n.ctrl().pendentes.drain(..).collect();
        for cmd in cmds {
            match cmd {
                CmdProd::Carregar { pos, inicio } => {
                    p.esvaziar(n);
                    p.abrir(n, pos, inicio, false);
                }
                CmdProd::Buscar(s) => {
                    let pos = n.ctrl().fila.pos();
                    if let Some(pos) = pos {
                        p.esvaziar(n);
                        p.abrir(n, pos, s, false);
                    }
                }
                CmdProd::Reabrir => {
                    let (pos, seg, tocando) = {
                        let c = n.ctrl();
                        (c.fila.pos(), c.posicao, c.estado != Estado::Parado)
                    };
                    p.esvaziar(n);
                    p.formato = None;
                    if let (Some(pos), true) = (pos, tocando) {
                        p.abrir(n, pos, seg, false);
                    }
                }
                CmdProd::FilaMudou | CmdProd::Ajustes => {
                    // o que já foi decodificado da faixa seguinte pode estar errado agora
                    let cortou = n.buf.trava().cortar_proximas();
                    let (pos_tocando, formato, faixa, rg) = {
                        let c = n.ctrl();
                        (c.fila.pos(), c.formato_tocando.clone(), c.faixa.clone(), c.rg)
                    };
                    // a pedida que ainda não saiu, no lugar novo dela
                    let mut esperando = false;
                    if let Some(pos) = pos_tocando {
                        for m in &mut n.buf.trava().marcas {
                            if let TipoMarca::Faixa { pedida: true, info, .. } = &mut m.tipo {
                                info.pos_fila = pos;
                                esperando = true;
                            }
                        }
                    }
                    if cortou {
                        p.prox = None;
                        p.xf = (0, 0);
                        p.atual = None;
                        p.formato = formato.or(p.formato.take());
                        p.abrir_depois_de = pos_tocando;
                    } else {
                        // no meio de um crossfade, a que entrou já é a que toca, e a mistura segue
                        for f in [&mut p.atual, &mut p.prox].into_iter().flatten() {
                            f.ganho = ganho_rg(&f.info.item.rg, &rg);
                        }
                        let ultima = p.prox.as_mut().or(p.atual.as_mut());
                        if let (Some(f), Some(pos)) = (ultima, pos_tocando) {
                            if esperando {
                                f.info.pos_fila = pos;
                            }
                            // a posição muda com a fila: a próxima se conta de onde a que toca está agora
                            if esperando || faixa.as_ref() == Some(&f.info) {
                                p.pos_fila = Some(pos);
                            }
                        }
                    }
                }
                CmdProd::Parar => {
                    p.esvaziar(n);
                    p.formato = None;
                }
            }
        }

        if p.atual.is_none() {
            if let Some(depois) = p.abrir_depois_de.take() {
                let seguinte = n.ctrl().fila.seguinte(depois, true);
                match seguinte {
                    Some(s) => p.abrir(n, s, 0.0, true),
                    None => {
                        let mut b = n.buf.trava();
                        let em = b.escritas();
                        b.marcas.push_back(Marca {
                            em,
                            tipo: TipoMarca::Fim,
                        });
                    }
                }
                continue;
            }
            let b = n.buf.trava();
            drop(n.acordar_prod.esperar_ate(b, Duration::from_millis(50)));
            continue;
        }

        // espaço no buffer?
        let (formato, _) = p.formato.clone().expect("formato definido ao abrir");
        let alvo = (ADIANTE_S * f64::from(formato.taxa)) as usize * formato.canais;
        {
            let b = n.buf.trava();
            if b.amostras.len() >= alvo {
                drop(n.acordar_prod.esperar_ate(b, Duration::from_millis(20)));
                continue;
            }
        }

        // crossfade: abrir a próxima quando faltar o tempo do crossfade
        let xf_s = n.ctrl().crossfade_s;
        if xf_s > 0.0
            && p.prox.is_none()
            && let Some(atual) = &p.atual
            && let Some(resto) = atual.restante_saida(formato.taxa)
        {
            let xf_q = (f64::from(xf_s) * f64::from(formato.taxa)) as u64;
            if resto <= xf_q {
                let pos = p.pos_fila.unwrap_or(0);
                let seguinte = n.ctrl().fila.seguinte(pos, true);
                if let Some(s) = seguinte {
                    let item = n.ctrl().fila.item_em(s).cloned();
                    if let Some(item) = item
                        && let Ok(ab) = abrir_cercada(n, &item, s, 0.0, p.formato.as_ref())
                        && ab.formato == formato
                        && resto > 0
                    {
                        let mut b = n.buf.trava();
                        let em = b.escritas();
                        b.marcas.push_back(Marca {
                            em,
                            tipo: TipoMarca::Faixa {
                                info: ab.fonte.info.clone(),
                                inicio: 0.0,
                                intacta: false,
                                formato: ab.formato,
                                pedido: ab.pedido,
                                etapas: ab.etapas,
                                pedida: false,
                            },
                        });
                        drop(b);
                        p.prox = Some(ab.fonte);
                        p.xf = (resto as usize, 0);
                        p.pos_fila = Some(s);
                    }
                }
            }
        }

        // um pedaço
        a.clear();
        let atual = p.atual.as_mut().expect("verificado acima");
        let lidos = match atual.ler_cercada(PEDACO, &mut a) {
            Ok(q) => q,
            Err(e) => {
                n.avisar(EventoAudio::Erro {
                    caminho: Some(atual.info.item.caminho.clone()),
                    mensagem: e,
                });
                n.ctrl().falhas += 1;
                0
            }
        };
        if let Some(prox) = &mut p.prox {
            bb.clear();
            let pedir = if lidos > 0 { lidos } else { PEDACO };
            let lidos_b = prox.ler_cercada(pedir, &mut bb).unwrap_or(0);
            let cs = formato.canais;
            let (total, feito) = p.xf;
            let quadros = lidos.max(lidos_b);
            a.resize(quadros * cs, 0.0);
            bb.resize(quadros * cs, 0.0);
            for q in 0..quadros {
                let t = ((feito + q) as f32 / total.max(1) as f32).min(1.0);
                let (ga, gb) = (
                    (t * std::f32::consts::FRAC_PI_2).cos(),
                    (t * std::f32::consts::FRAC_PI_2).sin(),
                );
                for ch in 0..cs {
                    let i = q * cs + ch;
                    a[i] = a[i] * ga + bb[i] * gb;
                }
            }
            p.xf.1 += quadros;
            if lidos == 0 {
                // a anterior acabou: a próxima vira a atual
                p.atual = p.prox.take();
                p.xf = (0, 0);
            }
        } else if lidos == 0 {
            // com a fila repetindo, faixas que abrem e não dão som passariam para sempre, uma atrás da outra: depois
            // de uma volta inteira sem som, acaba
            p.mudas = if atual.saiu { 0 } else { p.mudas + 1 };
            if p.mudas > n.ctrl().fila.len() {
                p.acabar(n);
            } else {
                p.abrir_depois_de = p.pos_fila;
                p.atual = None;
            }
        }
        if !a.is_empty() {
            let mut b = n.buf.trava();
            b.amostras.extend(a.iter().copied());
        }
    }
}

// ------------------------------------------------------------------------------------------ saída

/// A faixa que está saindo, desde a marca dela.
struct Tocando {
    em: u64,
    inicio: f64,
    info: InfoFaixa,
    intacta: bool,
    etapas: Vec<Etapa>,
}

fn saida(n: &Nucleo) {
    // sem o MMCSS (raro) a saída segue com a prioridade normal
    #[cfg(windows)]
    let _ = crate::wasapi::prioridade_de_audio();
    let mut dev: Option<Box<dyn Saida>> = None;
    let mut formato: Option<FormatoSaida> = None;
    let mut eq = Equalizador::novo(48_000, 2);
    let mut rampa = Rampa::new(0.0);
    let mut faixa: Option<Tocando> = None;
    let mut reabrir: Option<(FormatoSaida, Pedido)> = None;
    let mut pedido_aberto: Option<Pedido> = None;
    let mut fim_visto = false;
    let mut bloco: Vec<f32> = Vec::new();
    let mut ultimo_aviso = Instant::now();
    let mut saida_avisada: Option<InfoSaida> = None;
    let mut pausado_no_driver = false;
    // desde quando o driver está parado: pausa longa solta a saída e reabre ao voltar (retorno R9, item 2:
    // depois de horas, o Windows pode ter trocado ou adormecido o aparelho e a espera estourava)
    let mut parado_desde = Instant::now();
    // falhas seguidas da saída: a primeira só reabre, sem aviso
    let mut falhas_saida = 0u32;
    let mut estava_abaixada = false;

    while !n.sair.load(Ordering::SeqCst) {
        let (estado, vol, eqg, eqp, abaixada, soltar) = {
            let mut c = n.ctrl();
            let abaixada = c.abaixar_ate.is_some_and(|t| Instant::now() < t);
            c.soltar &= c.estado != Estado::Tocando;
            (
                c.estado,
                if c.mudo { 0.0 } else { c.volume },
                c.eq,
                c.eq_parametrico.clone(),
                abaixada,
                c.soltar,
            )
        };

        if estado != Estado::Tocando {
            // pausa: rampa até o silêncio antes de parar o driver
            if let (Some(d), Some(f)) = (&mut dev, formato)
                && !rampa.parada_em(0.0)
                && estado == Estado::Pausado
            {
                rampa.ir(0.0, (f.taxa * RAMPA_MS / 1000) as usize);
                if let Ok(q) = d.esperar_espaco() {
                    bloco.clear();
                    let mut b = n.buf.trava();
                    let k = (q * f.canais).min(b.amostras.len());
                    bloco.extend(b.amostras.drain(..k));
                    b.lidas += k as u64;
                    drop(b);
                    bloco.resize(q * f.canais, 0.0);
                    rampa.processar(&mut bloco, f.canais);
                    let _ = d.escrever(&bloco, true);
                }
                continue;
            }
            if estado == Estado::Parado {
                if dev.take().is_some() {
                    let mut c = n.ctrl();
                    c.saida = None;
                    c.faixa = None;
                    c.formato_tocando = None;
                }
                formato = None;
                faixa = None;
                pedido_aberto = None;
                fim_visto = false;
                saida_avisada = None;
                n.espectro.trava().0.silenciar();
            } else if let Some(d) = &mut dev
                && !pausado_no_driver
            {
                let _ = d.parar();
                pausado_no_driver = true;
                parado_desde = Instant::now();
            }
            if soltar && pausado_no_driver {
                dev = None;
            }
            let c = n.ctrl();
            drop(n.acordar_saida.esperar_ate(c, Duration::from_millis(50)));
            continue;
        }

        // solta durante a pausa (`soltar_saida`): reabre onde estava
        if pausado_no_driver && dev.is_none() && reabrir.is_none() {
            reabrir = n.ctrl().formato_tocando.clone();
        }
        // marcas na cabeça do buffer; uma faixa em outro formato (ou sem saída aberta) reabre a saída
        {
            let mut b = n.buf.trava();
            while let Some(m) = b.marcas.front() {
                if m.em > b.lidas {
                    break;
                }
                let m = b.marcas.pop_front().expect("existe");
                match m.tipo {
                    TipoMarca::Faixa {
                        info,
                        inicio,
                        intacta,
                        formato: fm,
                        pedido,
                        etapas,
                        ..
                    } => {
                        if dev.is_none()
                            || formato != Some(fm)
                            || pedido_aberto.as_ref().map(|p| &p.dispositivo) != Some(&pedido.dispositivo)
                        {
                            reabrir = Some((fm, pedido));
                        }
                        faixa = Some(Tocando {
                            em: m.em,
                            inicio,
                            info,
                            intacta,
                            etapas,
                        });
                    }
                    TipoMarca::Fim => fim_visto = true,
                }
            }
        }
        if let Some((f, ped)) = reabrir.take() {
            dev = None;
            match n.abridor.abrir(&ped, f) {
                Ok(mut d) => {
                    let _ = d.iniciar();
                    pausado_no_driver = false;
                    eq = Equalizador::novo(f.taxa, f.canais);
                    formato = Some(f);
                    n.espectro.trava().1 = f.taxa;
                    dev = Some(d);
                    saida_avisada = None;
                    pedido_aberto = Some(ped.clone());
                    n.ctrl().formato_tocando = Some((f, ped));
                    // começo de faixa entra no volume certo, sem rampa (a rampa é só da pausa)
                    rampa = Rampa::new(vol);
                }
                Err(e) => {
                    n.avisar(EventoAudio::Erro {
                        caminho: None,
                        mensagem: format!("não consegui abrir a saída: {e}"),
                    });
                    let mut c = n.ctrl();
                    c.estado = Estado::Pausado;
                    drop(c);
                    n.avisar(EventoAudio::Estado(Estado::Pausado));
                    continue;
                }
            }
        }
        if let Some(Tocando { info, .. }) = &faixa
            && n.ctrl().faixa.as_ref() != Some(info)
        {
            let info = info.clone();
            {
                let mut c = n.ctrl();
                c.fila.ir_para(info.pos_fila);
                c.faixa = Some(info.clone());
            }
            n.avisar(EventoAudio::Faixa(Some(info)));
        }

        let (Some(d), Some(f)) = (&mut dev, formato) else {
            if fim_visto {
                fim_da_fila(n, &mut fim_visto);
                continue;
            }
            // esperando a produtora
            let b = n.buf.trava();
            drop(n.acordar_prod.esperar_ate(b, Duration::from_millis(5)));
            continue;
        };
        if pausado_no_driver {
            pausado_no_driver = false;
            if parado_desde.elapsed() > PAUSA_LONGA {
                dev = None;
                reabrir = n.ctrl().formato_tocando.clone();
                continue;
            }
            let _ = d.iniciar();
        }
        match eqp {
            Some(p) if !eq.parametrico().is_some_and(|a| Arc::ptr_eq(a, &p)) => eq.definir_parametrico(p),
            Some(_) => {}
            None if eq.parametrico().is_some() || eqg != eq.ganhos() => eq.definir(eqg),
            None => {}
        }
        // som da interface por cima: abaixa rápido, volta devagar
        let (alvo_vol, ms) = if abaixada {
            (vol * ABAIXAR_GANHO, ABAIXAR_ATAQUE_MS)
        } else if rampa.atual() < vol * 0.99 && estava_abaixada {
            (vol, ABAIXAR_SOLTURA_MS)
        } else {
            estava_abaixada = false;
            (vol, RAMPA_MS)
        };
        if abaixada {
            estava_abaixada = true;
        }
        rampa.ir(alvo_vol, (f.taxa * ms / 1000) as usize);

        let quadros = match d.esperar_espaco() {
            Ok(q) => q,
            Err(e) => {
                falhas_saida += 1;
                if falhas_saida >= 2 {
                    n.avisar(EventoAudio::Erro {
                        caminho: None,
                        mensagem: e.to_string(),
                    });
                }
                dev = None;
                reabrir = n.ctrl().formato_tocando.clone();
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        };
        if quadros == 0 {
            continue;
        }
        if !d.tempo_real() {
            // saída de teste: espera a produtora ter o bloco inteiro (ou chegar ao fim)
            let b = n.buf.trava();
            let tem = fim_visto
                || b.amostras.len() >= quadros * f.canais
                || b.marcas
                    .iter()
                    .any(|m| matches!(m.tipo, TipoMarca::Fim) || m.tipo.formato().is_some_and(|fm| fm != f));
            if !tem {
                drop(n.acordar_prod.esperar_ate(b, Duration::from_millis(5)));
                continue;
            }
        }
        bloco.clear();
        let mut cruzou_faixa = None;
        let tirados;
        {
            let mut b = n.buf.trava();
            let mut quero = quadros * f.canais;
            // parar antes de uma faixa em outro formato: a saída reabre na próxima volta
            for m in &b.marcas {
                let ate = (m.em - b.lidas) as usize;
                if ate >= quero {
                    break;
                }
                if m.tipo.formato().is_some_and(|fm| fm != f) {
                    quero = ate;
                    break;
                }
            }
            let k = quero.min(b.amostras.len());
            bloco.extend(b.amostras.drain(..k));
            let antes = b.lidas;
            b.lidas += k as u64;
            tirados = k;
            while let Some(m) = b.marcas.front() {
                if m.em > b.lidas || m.em == b.lidas && m.tipo.formato().is_some_and(|fm| fm != f) {
                    break;
                }
                let m = b.marcas.pop_front().expect("existe");
                match m.tipo {
                    TipoMarca::Faixa {
                        info,
                        inicio,
                        intacta,
                        etapas,
                        ..
                    } => {
                        cruzou_faixa = Some(Tocando {
                            em: m.em.max(antes),
                            inicio,
                            info,
                            intacta,
                            etapas,
                        })
                    }
                    TipoMarca::Fim => fim_visto = true,
                }
            }
        }
        n.acordar_prod.notify_all();
        if tirados < quadros * f.canais {
            if tirados == 0 && fim_visto {
                fim_da_fila(n, &mut fim_visto);
                dev = None;
                formato = None;
                faixa = None;
                pedido_aberto = None;
                continue;
            }
            // faltou: completa com silêncio (só conta como falha se não é o fim nem troca de formato)
            let troca = n
                .buf
                .trava()
                .marcas
                .front()
                .is_some_and(|m| m.tipo.formato().is_some_and(|fm| fm != f));
            if !fim_visto && !troca && tirados == 0 {
                n.ctrl().falhas += 1;
            }
            bloco.resize(quadros * f.canais, 0.0);
        }
        if let Some(nova) = cruzou_faixa {
            faixa = Some(nova);
        }

        eq.processar(&mut bloco);
        // o visualizador mede antes do volume: o desenho não encolhe com o som baixo
        n.espectro.trava().0.alimentar(&bloco, f.canais);
        rampa.processar(&mut bloco, f.canais);
        let intacta = faixa.as_ref().is_some_and(|x| x.intacta);
        let bitperfect = f.exclusivo && intacta && !eq.ativo() && rampa.parada_em(1.0);
        if let Err(e) = d.escrever(&bloco, !bitperfect) {
            falhas_saida += 1;
            if falhas_saida >= 2 {
                n.avisar(EventoAudio::Erro {
                    caminho: None,
                    mensagem: e.to_string(),
                });
            }
            dev = None;
            reabrir = n.ctrl().formato_tocando.clone();
            continue;
        }
        falhas_saida = 0;

        // avisos
        if let Some(Tocando { em, inicio, info, .. }) = &faixa {
            let lidas = n.buf.trava().lidas;
            let seg = inicio + lidas.saturating_sub(*em) as f64 / (f.taxa as f64 * f.canais as f64);
            let mudou_faixa = {
                let mut c = n.ctrl();
                c.posicao = seg;
                if c.faixa.as_ref() != Some(info) {
                    c.fila.ir_para(info.pos_fila);
                    c.faixa = Some(info.clone());
                    true
                } else {
                    false
                }
            };
            if mudou_faixa {
                n.avisar(EventoAudio::Faixa(Some(info.clone())));
            }
            if ultimo_aviso.elapsed() >= Duration::from_millis(100) {
                ultimo_aviso = Instant::now();
                n.avisar(EventoAudio::Posicao {
                    segundos: seg,
                    duracao: info.duracao,
                });
            }
        }
        let mut caminho = faixa.as_ref().map(|x| x.etapas.clone()).unwrap_or_default();
        if eq.ativo() {
            caminho.push(Etapa::Equalizador);
        }
        if !rampa.parada_em(1.0) {
            caminho.push(Etapa::Volume {
                porcento: (vol * 100.0).round() as u8,
            });
        }
        if let (false, TipoAmostra::Int { bits, .. }) = (bitperfect, f.amostra) {
            caminho.push(Etapa::Dither { bits });
        }
        caminho.push(Etapa::Saida { formato: f });
        if saida_avisada
            .as_ref()
            .is_none_or(|s| s.caminho != caminho || s.bitperfect != bitperfect)
        {
            let info = InfoSaida {
                formato: f,
                bitperfect,
                caminho,
            };
            saida_avisada = Some(info.clone());
            n.ctrl().saida = Some(info.clone());
            n.avisar(EventoAudio::Saida(info));
        }
    }
}

fn fim_da_fila(n: &Nucleo, fim_visto: &mut bool) {
    *fim_visto = false;
    {
        let mut c = n.ctrl();
        c.estado = Estado::Parado;
        c.faixa = None;
        c.posicao = 0.0;
        c.saida = None;
        c.formato_tocando = None;
    }
    n.avisar(EventoAudio::Faixa(None));
    n.avisar(EventoAudio::FimDaFila);
    n.avisar(EventoAudio::Estado(Estado::Parado));
}

#[cfg(test)]
mod testes {
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::decodificar::testes::{dir, wav};
    use crate::saida::{AbridorNulo, Captura};

    struct Banco {
        player: Player,
        eventos: Arc<Mutex<Vec<EventoAudio>>>,
        captura: Arc<Mutex<Captura>>,
    }

    fn montar(ajustar: impl FnOnce(&mut AbridorNulo)) -> Banco {
        let mut ab = AbridorNulo::novo(false);
        ajustar(&mut ab);
        let captura = ab.captura.clone();
        let eventos: Arc<Mutex<Vec<EventoAudio>>> = Arc::default();
        let e2 = eventos.clone();
        let player = Player::novo(Box::new(ab), move |e| e2.lock().unwrap().push(e));
        Banco {
            player,
            eventos,
            captura,
        }
    }

    impl Banco {
        fn esperar(&self, f: impl Fn(&[EventoAudio]) -> bool) {
            let t0 = Instant::now();
            while !f(&self.eventos.lock().unwrap()) {
                assert!(
                    t0.elapsed() < Duration::from_secs(20),
                    "tempo esgotado; eventos: {:?}",
                    self.eventos.lock().unwrap()
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn esperar_fim(&self) {
            self.esperar(|e| e.contains(&EventoAudio::FimDaFila));
        }

        fn faixas_tocadas(&self) -> Vec<usize> {
            self.eventos
                .lock()
                .unwrap()
                .iter()
                .filter_map(|e| match e {
                    EventoAudio::Faixa(Some(i)) => Some(i.pos_fila),
                    _ => None,
                })
                .collect()
        }
    }

    fn item(p: &Path) -> Item {
        Item::arquivo(p)
    }

    /// Entra em pânico se o nome do arquivo pede, como um decodificador diante de um arquivo malformado.
    pub(super) fn armadilha(p: &Path, quando: &str) {
        assert!(!p.to_string_lossy().contains(quando), "arquivo malformado ({quando})");
    }

    fn erros(t: &Banco) -> usize {
        let e = t.eventos.lock().unwrap();
        e.iter().filter(|e| matches!(e, EventoAudio::Erro { .. })).count()
    }

    #[test]
    fn panico_no_decodificador_pula_a_faixa_e_o_tocador_segue() {
        let d = dir("player-panico");
        let nomes = ["a", "panico-ao-abrir", "b", "panico-ao-ler", "c"];
        let v: Vec<_> = nomes.iter().map(|n| d.join(format!("{n}.wav"))).collect();
        v.iter().for_each(|p| drop(wav(p, 48_000, 2, 16, 4800)));
        for crossfade in [0.0, 0.05] {
            let t = montar(|_| {});
            t.player.definir_crossfade(crossfade);
            t.player.tocar_fila(v.iter().map(|p| item(p)).collect(), 0);
            t.esperar_fim();
            let tocadas = t.faixas_tocadas();
            assert!([0, 2, 4].iter().all(|i| tocadas.contains(i)), "{tocadas:?}");
            assert!(erros(&t) >= 2, "cada arquivo ruim fica registrado");
            // e a linha continua viva: toca de novo
            t.eventos.lock().unwrap().clear();
            t.player.tocar_fila(vec![item(&v[0])], 0);
            t.esperar_fim();
            assert_eq!(t.faixas_tocadas(), [0]);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Um pânico com o controle (e a fila pela metade), o buffer ou o espectro na mão: o tocador segue.
    #[test]
    fn panico_com_as_travas_na_mao_nao_cala_o_tocador() {
        let d = dir("player-travas");
        let v: Vec<_> = ["a", "b", "c"].iter().map(|n| d.join(format!("{n}.wav"))).collect();
        v.iter().for_each(|p| drop(wav(p, 48_000, 2, 16, 4800)));
        let t = montar(|_| {});
        let n = t.player.n.clone();
        let r = std::thread::spawn(move || {
            let mut c = n.ctrl.lock().unwrap();
            c.fila.definir(vec![item(Path::new("x")), item(Path::new("y"))], 1);
            c.fila.quebrar();
            let _b = n.buf.lock().unwrap();
            let _e = n.espectro.lock().unwrap();
            panic!("com as travas na mão");
        });
        assert!(r.join().is_err());
        // só sobrou o "x", e a ordem ainda falava em dois
        let (itens, pos) = t.player.fila();
        assert_eq!((itens.len(), pos), (1, Some(0)));
        t.player.tocar_fila(v.iter().map(|p| item(p)).collect(), 0);
        t.esperar_fim();
        assert_eq!(t.faixas_tocadas(), [0, 1, 2]);
        assert_eq!(erros(&t), 0);
        assert_eq!(t.player.espectro(8).len(), 8);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn repetindo_so_arquivos_ruins_acaba_em_vez_de_girar() {
        let d = dir("player-ruins");
        let v = [d.join("panico-ao-ler.wav"), d.join("panico-ao-ler-2.wav")];
        v.iter().for_each(|p| drop(wav(p, 48_000, 2, 16, 4800)));
        let t = montar(|_| {});
        t.player.definir_repetir(Repetir::Tudo);
        t.player.tocar_fila(v.iter().map(|p| item(p)).collect(), 0);
        t.esperar_fim();
        assert_eq!(erros(&t), 3, "uma volta e para");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Arquivos de verdade estragados de muitos jeitos: nenhum pode parar o tocador.
    #[test]
    fn arquivos_malformados_nao_param_o_tocador() {
        let d = dir("player-malformados");
        let bom = d.join("bom.wav");
        wav(&bom, 48_000, 2, 16, 2400);
        let base = std::fs::read(&bom).unwrap();
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        let mut sorte = move |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let mut itens = Vec::new();
        for i in 0..48 {
            let mut b = base.clone();
            for _ in 0..=sorte(4) {
                let onde = sorte(44);
                b[onde] = sorte(256) as u8;
            }
            if i % 3 == 0 {
                b.truncate(sorte(b.len()));
            }
            // o mesmo lixo com o começo de outros formatos
            let marca: &[u8] = [
                &b""[..],
                b"fLaC\0\0\0\x22",
                b"OggS\0\x02",
                b"ID3\x04\0\0\x7f\x7f\x7f\x7f",
            ][i % 4];
            for (x, m) in b.iter_mut().zip(marca) {
                *x = *m;
            }
            let p = d.join(format!("{i}.{}", ["wav", "flac", "opus", "mp3"][i % 4]));
            std::fs::write(&p, b).unwrap();
            itens.push(item(&p));
        }
        itens.push(item(&bom));
        let t = montar(|_| {});
        t.player.tocar_fila(itens, 0);
        t.esperar_fim();
        assert_eq!(t.faixas_tocadas().last(), Some(&48), "chega na boa, no fim da fila");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sem_intervalo_e_bitperfect_no_exclusivo() {
        let d = dir("player-gapless");
        // um sinal contínuo cortado em três arquivos, em pontos que não caem em fronteira de bloco
        let (a, b, c) = (d.join("a.wav"), d.join("b.wav"), d.join("c.wav"));
        let todo = wav(&d.join("todo.wav"), 96_000, 2, 24, 30_001);
        wav(&a, 96_000, 2, 24, 10_007);
        // os pedaços seguintes continuam a rampa: gera e corta à mão
        let corte = |nome: &Path, de: usize, ate: usize| {
            let bytes = std::fs::read(d.join("todo.wav")).unwrap();
            let mut v = bytes[..44].to_vec();
            let dados = &bytes[44 + de * 6..44 + ate * 6];
            v[40..44].copy_from_slice(&(dados.len() as u32).to_le_bytes());
            v[4..8].copy_from_slice(&(36 + dados.len() as u32).to_le_bytes());
            v.extend_from_slice(dados);
            std::fs::write(nome, v).unwrap();
        };
        corte(&a, 0, 10_007);
        corte(&b, 10_007, 20_011);
        corte(&c, 20_011, 30_001);
        let t = montar(|_| {});
        t.player.definir_exclusivo(true);
        t.player.tocar_fila(vec![item(&a), item(&b), item(&c)], 0);
        t.esperar_fim();
        let cap = t.captura.lock().unwrap();
        assert_eq!(cap.aberturas.len(), 1, "mesmo formato: a saída abre uma vez só");
        let esperado: Vec<i32> = todo.iter().map(|x| x << 8).collect();
        assert!(cap.inteiros.len() >= esperado.len());
        assert_eq!(
            &cap.inteiros[..esperado.len()],
            &esperado[..],
            "cada amostra igual ao arquivo, sem buraco nas emendas"
        );
        assert!(
            cap.inteiros[esperado.len()..].iter().all(|&x| x == 0),
            "depois do fim, só silêncio"
        );
        drop(cap);
        assert_eq!(t.faixas_tocadas(), [0, 1, 2]);
        let saidas: Vec<bool> = t
            .eventos
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                EventoAudio::Saida(s) => Some(s.bitperfect),
                _ => None,
            })
            .collect();
        assert_eq!(saidas.first(), Some(&true));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn volume_e_equalizador_tiram_do_bitperfect_e_compartilhado_reamostra() {
        let d = dir("player-rs");
        let a = d.join("a.wav");
        wav(&a, 44_100, 2, 16, 44_100);
        let t = montar(|_| {});
        t.player.definir_volume(0.5);
        t.player.tocar_fila(vec![item(&a)], 0);
        t.esperar_fim();
        let cap = t.captura.lock().unwrap();
        assert_eq!(cap.aberturas[0].taxa, 48_000);
        assert_eq!(cap.aberturas[0].amostra, TipoAmostra::F32);
        let quadros = cap.f32.len() / 2;
        assert!((48_000..48_000 + 1000).contains(&quadros), "{quadros}");
        drop(cap);
        let s = t
            .eventos
            .lock()
            .unwrap()
            .iter()
            .find_map(|e| match e {
                EventoAudio::Saida(s) => Some(s.clone()),
                _ => None,
            })
            .unwrap();
        assert!(!s.bitperfect);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn troca_de_taxa_reabre_a_saida_no_exclusivo() {
        let d = dir("player-taxa");
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        wav(&a, 44_100, 2, 16, 4410);
        wav(&b, 96_000, 2, 24, 9600);
        let t = montar(|_| {});
        t.player.definir_exclusivo(true);
        t.player.tocar_fila(vec![item(&a), item(&b)], 0);
        t.esperar_fim();
        let taxas: Vec<u32> = t.captura.lock().unwrap().aberturas.iter().map(|f| f.taxa).collect();
        assert_eq!(taxas, [44_100, 96_000]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Os trechos de conferir: o da fila pausa e larga a saída exclusiva, o outro toca, e o da fila volta no mesmo
    /// ponto. Sem largar, a segunda abertura encontraria a saída ocupada.
    #[test]
    fn dois_players_se_revezam_na_saida_exclusiva() {
        use crate::saida::ErroSaida;

        struct SoUm(AbridorNulo, Arc<AtomicBool>);
        struct Uma(Box<dyn Saida>, Arc<AtomicBool>);
        impl Drop for Uma {
            fn drop(&mut self) {
                self.1.store(false, Ordering::SeqCst);
            }
        }
        impl Saida for Uma {
            fn formato(&self) -> FormatoSaida {
                self.0.formato()
            }
            fn esperar_espaco(&mut self) -> Result<usize, ErroSaida> {
                self.0.esperar_espaco()
            }
            fn escrever(&mut self, a: &[f32], d: bool) -> Result<(), ErroSaida> {
                self.0.escrever(a, d)
            }
            fn iniciar(&mut self) -> Result<(), ErroSaida> {
                self.0.iniciar()
            }
            fn parar(&mut self) -> Result<(), ErroSaida> {
                self.0.parar()
            }
        }
        impl Abridor for SoUm {
            fn dispositivos(&self) -> Vec<crate::saida::Dispositivo> {
                self.0.dispositivos()
            }
            fn negociar(&self, p: &Pedido) -> Result<FormatoSaida, ErroSaida> {
                self.0.negociar(p)
            }
            fn abrir(&self, p: &Pedido, f: FormatoSaida) -> Result<Box<dyn Saida>, ErroSaida> {
                if self.1.swap(true, Ordering::SeqCst) {
                    return Err(ErroSaida::Abrir("ocupada".into()));
                }
                Ok(Box::new(Uma(self.0.abrir(p, f)?, self.1.clone())))
            }
        }

        let d = dir("player-turnos");
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        wav(&a, 48_000, 2, 16, 48_000 * 20);
        wav(&b, 48_000, 2, 16, 48_000 * 20);
        let ocupada = Arc::new(AtomicBool::new(false));
        let um = || Box::new(SoUm(AbridorNulo::novo(true), ocupada.clone()));
        let (x, y) = crate::saida::em_turnos(um(), um());
        let erros: Arc<Mutex<Vec<EventoAudio>>> = Arc::default();
        let novo = |ab| {
            let e = erros.clone();
            let p = Player::novo(ab, move |ev| {
                if matches!(ev, EventoAudio::Erro { .. }) {
                    e.lock().unwrap().push(ev);
                }
            });
            p.definir_exclusivo(true);
            p
        };
        let (fila, trecho) = (novo(x), novo(y));
        let tocando = |p: &Player, de: f64| {
            let t0 = Instant::now();
            loop {
                let i = p.instantaneo();
                if i.estado == Estado::Tocando && i.faixa.is_some() && i.posicao > de {
                    return i.posicao;
                }
                assert!(t0.elapsed() < Duration::from_secs(10), "não tocou: {i:?} {erros:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        fila.tocar_fila(vec![item(&a), item(&b)], 1);
        tocando(&fila, 0.1);
        for _ in 0..3 {
            fila.pausar();
            fila.soltar_saida();
            trecho.preparar(vec![item(&a)], 0, 5.0);
            trecho.tocar();
            tocando(&trecho, 5.05);
            let parada = fila.instantaneo().posicao;
            trecho.parar();
            fila.tocar();
            let volta = tocando(&fila, parada);
            assert!(volta - parada < 1.0, "voltou longe: {parada} → {volta}");
            assert_eq!(fila.fila().1, Some(1));
        }
        assert!(erros.lock().unwrap().is_empty(), "{erros:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn preparar_restaura_a_fila_e_a_posicao_sem_tocar() {
        let d = dir("player-preparar");
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        wav(&a, 48_000, 2, 16, 4800);
        wav(&b, 48_000, 2, 16, 96_000);
        let t = montar(|_| {});
        t.player.preparar(vec![item(&a), item(&b)], 1, 1.0);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(t.player.instantaneo().estado, Estado::Parado);
        assert!(
            t.captura.lock().unwrap().aberturas.is_empty(),
            "preparar não abre a saída"
        );
        assert_eq!(t.player.fila().1, Some(1));
        t.player.tocar();
        t.esperar_fim();
        // a segunda faixa tem 2 s; começando em 1 s, sai ~1 s
        let quadros = {
            let cap = t.captura.lock().unwrap();
            cap.inteiros.len().max(cap.f32.len()) / 2
        };
        assert!((47_000..=49_500).contains(&quadros), "{quadros}");
        assert_eq!(t.faixas_tocadas(), [1]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn manter_a_taxa_emenda_sem_reabrir_e_mostra_o_caminho() {
        let d = dir("player-manter");
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        wav(&a, 44_100, 2, 16, 4410);
        wav(&b, 96_000, 2, 16, 9600);
        let t = montar(|_| {});
        t.player.definir_exclusivo(true);
        t.player.definir_manter_taxa(true);
        t.player.tocar_fila(vec![item(&a), item(&b)], 0);
        t.esperar_fim();
        let taxas: Vec<u32> = t.captura.lock().unwrap().aberturas.iter().map(|f| f.taxa).collect();
        assert_eq!(taxas, [44_100], "a saída abre uma vez só");
        let saidas: Vec<InfoSaida> = t
            .eventos
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                EventoAudio::Saida(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let primeira = &saidas[0];
        assert!(primeira.bitperfect);
        assert_eq!(
            primeira.caminho.len(),
            2,
            "fonte e saída, nada no meio: {:?}",
            primeira.caminho
        );
        let segunda = saidas.last().unwrap();
        assert!(!segunda.bitperfect);
        assert!(segunda.caminho.contains(&Etapa::Reamostragem {
            de: 96_000,
            para: 44_100
        }));
        assert!(matches!(
            segunda.caminho.first(),
            Some(Etapa::Fonte { taxa: 96_000, .. })
        ));
        assert!(matches!(segunda.caminho.last(), Some(Etapa::Saida { .. })));
        assert!(segunda.caminho.iter().any(|e| matches!(e, Etapa::Dither { .. })));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn arquivo_quebrado_e_pulado_com_aviso() {
        let d = dir("player-erro");
        let (a, b) = (d.join("ruim.flac"), d.join("b.wav"));
        std::fs::write(&a, b"nada").unwrap();
        wav(&b, 48_000, 2, 16, 4800);
        let t = montar(|_| {});
        t.player.tocar_fila(vec![item(&a), item(&b)], 0);
        t.esperar_fim();
        let ev = t.eventos.lock().unwrap();
        assert!(
            ev.iter()
                .any(|e| matches!(e, EventoAudio::Erro { caminho: Some(c), .. } if c == &a))
        );
        drop(ev);
        assert_eq!(t.faixas_tocadas(), [1]);
        assert_eq!(t.player.instantaneo().falhas, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn crossfade_encurta_e_mistura() {
        let d = dir("player-xf");
        let (a, b) = (d.join("a.wav"), d.join("b.wav"));
        wav(&a, 48_000, 2, 16, 48_000);
        wav(&b, 48_000, 2, 16, 48_000);
        let t = montar(|_| {});
        t.player.definir_crossfade(0.5);
        t.player.tocar_fila(vec![item(&a), item(&b)], 0);
        t.esperar_fim();
        let quadros = t.captura.lock().unwrap().f32.len() / 2;
        // 2 s de música com 0,5 s sobrepostos = ~1,5 s
        assert!((72_000..74_000).contains(&quadros), "{quadros}");
        assert_eq!(t.faixas_tocadas(), [0, 1]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Toca `v` a partir de `de` no ritmo de verdade; devolve o player e, a cada pergunta, os arquivos que já tocaram.
    fn em_tempo_real(v: &[PathBuf], de: usize, crossfade: f32) -> (Player, impl Fn() -> Vec<PathBuf>) {
        let mut ab = AbridorNulo::novo(true);
        ab.taxa_compartilhada = 48_000;
        let tocou: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let t2 = tocou.clone();
        let player = Player::novo(Box::new(ab), move |e| {
            if let EventoAudio::Faixa(Some(i)) = e {
                t2.lock().unwrap().push(i.item.caminho);
            }
        });
        player.definir_crossfade(crossfade);
        player.tocar_fila(v.iter().map(|p| item(p)).collect(), de);
        (player, move || tocou.lock().unwrap().clone())
    }

    fn ate(quando: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !quando() {
            assert!(t0.elapsed() < Duration::from_secs(20), "tempo esgotado");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Tirar uma já tocada ou arrastar a que toca muda a posição dela: a próxima é a que a fila mostra.
    #[test]
    fn mexer_na_fila_no_meio_da_musica_nao_troca_a_proxima() {
        let d = dir("player-mexer");
        let v: Vec<PathBuf> = (0..5).map(|i| d.join(format!("{i}.wav"))).collect();
        v.iter().for_each(|p| drop(wav(p, 48_000, 2, 16, 48_000 * 3 / 2)));
        let mexidas: [fn(&Player); 2] = [|p| p.remover_da_fila(0), |p| p.mover_na_fila(1, 3)];
        for mexer in mexidas {
            let (p, tocou) = em_tempo_real(&v, 1, 0.0);
            ate(|| !tocou().is_empty());
            mexer(&p);
            let (fila, pos) = p.fila();
            let certa = &fila[pos.unwrap() + 1].caminho;
            ate(|| tocou().len() > 1);
            assert_eq!([&tocou()[0], &tocou()[1]], [&v[1], certa]);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A que entrou no crossfade já é a que toca: mudar o resto da fila não a derruba.
    #[test]
    fn mexer_na_fila_no_meio_do_crossfade_nao_pula_a_que_entrou() {
        let d = dir("player-xf-mexer");
        let v: Vec<PathBuf> = (0..3).map(|i| d.join(format!("{i}.wav"))).collect();
        v.iter().for_each(|p| drop(wav(p, 48_000, 2, 16, 48_000 * 4)));
        let (p, tocou) = em_tempo_real(&v, 0, 2.0);
        ate(|| tocou().len() == 2);
        p.adicionar(vec![item(&v[0])]);
        // a segunda ainda tem 2 s só dela depois da mistura; derrubada, a terceira entraria no fim da primeira
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(p.instantaneo().faixa.unwrap().item.caminho, v[1]);
        ate(|| tocou().len() == 3);
        assert_eq!(tocou(), v);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// O que acabou de ser aberto e ainda não saiu (pausado depois de avançar, ou a saída ainda abrindo) é a que
    /// toca, não uma próxima: mudar a fila não a pula.
    #[test]
    fn mexer_na_fila_antes_de_o_som_sair_nao_pula_a_escolhida() {
        let d = dir("player-antes");
        let v: Vec<PathBuf> = (0..3).map(|i| d.join(format!("{i}.wav"))).collect();
        v.iter().for_each(|p| drop(wav(p, 48_000, 2, 16, 48_000 * 3)));
        let (p, tocou) = em_tempo_real(&v, 0, 0.0);
        ate(|| !tocou().is_empty());
        p.pausar();
        std::thread::sleep(Duration::from_millis(100));
        p.buscar(1.0);
        std::thread::sleep(Duration::from_millis(200));
        p.adicionar(vec![item(&v[1])]);
        std::thread::sleep(Duration::from_millis(100));
        p.tocar();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(p.instantaneo().faixa.unwrap().item.caminho, v[0]);
        // e a que foi pedida agora mesmo
        for espera in [0, 1, 3, 10, 20] {
            p.ir_para(1);
            std::thread::sleep(Duration::from_millis(espera));
            p.definir_repetir(Repetir::Tudo);
            ate(|| {
                let i = p.instantaneo();
                i.posicao < 1.0 && i.faixa.is_some_and(|f| f.item.caminho == v[1])
            });
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!tocou().contains(&v[2]), "pulou a escolhida: {:?}", tocou());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn comandos_de_fila_e_busca_em_tempo_real() {
        let d = dir("player-cmd");
        let itens: Vec<Item> = (0..3)
            .map(|i| {
                let p = d.join(format!("{i}.wav"));
                wav(&p, 48_000, 2, 16, 48_000 * 3);
                item(&p)
            })
            .collect();
        let mut ab = AbridorNulo::novo(true);
        ab.taxa_compartilhada = 48_000;
        let eventos: Arc<Mutex<Vec<EventoAudio>>> = Arc::default();
        let e2 = eventos.clone();
        let player = Player::novo(Box::new(ab), move |e| e2.lock().unwrap().push(e));
        player.tocar_fila(itens, 0);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(player.instantaneo().estado, Estado::Tocando);
        player.buscar(2.0);
        std::thread::sleep(Duration::from_millis(150));
        let pos = player.instantaneo().posicao;
        assert!((2.0..3.0).contains(&pos), "{pos}");
        player.proxima();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(player.instantaneo().faixa.unwrap().pos_fila, 1);
        player.anterior(); // < 3 s: volta para a anterior
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(player.instantaneo().faixa.unwrap().pos_fila, 0);
        player.pausar();
        std::thread::sleep(Duration::from_millis(100));
        let p1 = player.instantaneo().posicao;
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(player.instantaneo().posicao, p1, "pausado não anda");
        player.tocar();
        std::thread::sleep(Duration::from_millis(200));
        assert!(player.instantaneo().posicao > p1);
        player.remover_da_fila(1);
        assert_eq!(player.fila().0.len(), 2);
        player.parar();
        std::thread::sleep(Duration::from_millis(100));
        let i = player.instantaneo();
        assert_eq!(i.estado, Estado::Parado);
        assert!(i.faixa.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
