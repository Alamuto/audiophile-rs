//! Soulseek na interface (R3.6): o estado que as telas mostram (buscas, transferências, usuários),
//! as ações e a bomba de eventos do cliente. O cliente vive no motor; aqui só chegam eventos.
//!
//! Buscas e usuários abertos são abas; os resultados ficam guardados como vieram e a vista
//! (filtrada, agrupada por pasta e ordenada) é refeita só quando algo muda.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use engine::soulseek::cliente::busca::Resultado;
use engine::soulseek::cliente::transferencia::{EstadoTransf, IdTransf, Transferencia};
use engine::soulseek::cliente::{Pasta, url_teste};
use engine::soulseek::{Estado, Evento, Modo, Pedido};
use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext, Context, Entity, PathPromptOptions, Window};

use crate::app::{Casca, Tela};
use crate::listas::Dialogo;
use crate::sons::Som;

/// Abas da tela do Soulseek.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Aba {
    #[default]
    Buscar,
    Downloads,
    Envios,
    Usuarios,
}

impl Aba {
    pub const TODAS: [Aba; 4] = [Aba::Buscar, Aba::Downloads, Aba::Envios, Aba::Usuarios];

    pub fn nome(self) -> &'static str {
        match self {
            Aba::Buscar => "Buscar",
            Aba::Downloads => "Downloads",
            Aba::Envios => "Envios",
            Aba::Usuarios => "Usuários",
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Aba::Buscar => "search",
            Aba::Downloads => "download",
            Aba::Envios => "upload",
            Aba::Usuarios => "users",
        }
    }
}

/// Uma linha da vista de resultados: o cabeçalho da pasta ou um arquivo dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinhaRes {
    Pasta {
        usuario: String,
        pasta: String,
        arquivos: usize,
        bytes: u64,
        /// o primeiro resultado do grupo (velocidade, fila, vaga do usuário)
        primeiro: usize,
    },
    Arquivo(usize),
}

/// Filtros rápidos da busca (fichas acima dos resultados).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rapidos {
    pub sem_perda: bool,
    pub vaga_livre: bool,
}

pub struct Busca {
    pub token: u32,
    pub termo: String,
    pub modo: Modo,
    pub resultados: Vec<Resultado>,
    pub usuarios: usize,
    pub inicio: Instant,
    /// a vista para (versão dos resultados, filtro, rápidos) e as linhas
    pub vista: Option<(usize, String, Rapidos, Rc<Vec<LinhaRes>>)>,
    pub rapidos: Rapidos,
    pub falhou: Option<String>,
    /// pastas recolhidas (usuário, pasta)
    pub recolhidas: std::collections::HashSet<(String, String)>,
}

impl Busca {
    /// Monta (ou reaproveita) a vista: filtrada pelo texto e pelos rápidos, agrupada por pasta, com
    /// as pastas de quem tem vaga livre e é mais rápido em cima (o que o Nicotine+ chama de melhor).
    pub fn linhas(&mut self, filtro: &str) -> Rc<Vec<LinhaRes>> {
        let chave = (self.resultados.len(), filtro.to_owned(), self.rapidos);
        if let Some((n, f, r, v)) = &self.vista
            && (*n, f.as_str(), *r) == (chave.0, chave.1.as_str(), chave.2)
        {
            return v.clone();
        }
        let palavras: Vec<String> = crate::listas::dobrar_busca(filtro)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let passa = |r: &Resultado| {
            if self.rapidos.sem_perda && !sem_perda(r) {
                return false;
            }
            if self.rapidos.vaga_livre && !r.vaga_livre {
                return false;
            }
            if palavras.is_empty() {
                return true;
            }
            let alvo = crate::listas::dobrar_busca(&format!("{} {}", r.usuario, r.caminho));
            palavras.iter().all(|p| alvo.contains(p.as_str()))
        };
        let mut grupos: Vec<(String, String, Vec<usize>)> = Vec::new();
        let mut onde: HashMap<(String, String), usize> = HashMap::new();
        for (i, r) in self.resultados.iter().enumerate() {
            if !passa(r) {
                continue;
            }
            let k = (r.usuario.clone(), r.pasta().to_owned());
            match onde.get(&k) {
                Some(&g) => grupos[g].2.push(i),
                None => {
                    onde.insert(k.clone(), grupos.len());
                    grupos.push((k.0, k.1, vec![i]));
                }
            }
        }
        let rs = &self.resultados;
        grupos.sort_by(|a, b| {
            let (ra, rb) = (&rs[a.2[0]], &rs[b.2[0]]);
            rb.vaga_livre
                .cmp(&ra.vaga_livre)
                .then(ra.fila.cmp(&rb.fila))
                .then(rb.velocidade.cmp(&ra.velocidade))
        });
        let mut linhas = Vec::new();
        for (usuario, pasta, mut idx) in grupos {
            idx.sort_by(|&a, &b| rs[a].caminho.cmp(&rs[b].caminho));
            let bytes = idx.iter().map(|&i| rs[i].tamanho).sum();
            let recolhida = self.recolhidas.contains(&(usuario.clone(), pasta.clone()));
            linhas.push(LinhaRes::Pasta {
                usuario,
                pasta,
                arquivos: idx.len(),
                bytes,
                primeiro: idx[0],
            });
            if !recolhida {
                linhas.extend(idx.into_iter().map(LinhaRes::Arquivo));
            }
        }
        let v = Rc::new(linhas);
        self.vista = Some((chave.0, chave.1, chave.2, v.clone()));
        v
    }
}

/// Formatos sem perda (pelo nome, como as fichas do Nicotine+).
pub fn sem_perda(r: &Resultado) -> bool {
    matches!(
        r.extensao().as_str(),
        "flac" | "wav" | "aiff" | "aif" | "alac" | "ape" | "wv" | "dsf" | "dff" | "tak" | "tta"
    ) || (r.extensao() == "m4a" && r.bits > 0)
}

/// Um usuário aberto na aba "Usuários": a lista de arquivos e o perfil chegam separados.
#[derive(Default)]
pub struct Usuario {
    pub nome: String,
    /// `None`: pedindo; `Some(Err)`: não deu
    pub lista: Option<Result<Rc<ListaUsuario>, String>>,
    pub perfil: Option<Result<Perfil, String>>,
    pub velocidade: Option<u32>,
    pub arquivos: Option<(u32, u32)>,
    pub status: Option<(u32, bool)>,
    /// pasta escolhida (índice em `lista.pastas`)
    pub pasta: Option<usize>,
    pub pedido_em: Option<Instant>,
}

pub struct ListaUsuario {
    /// públicas e privadas juntas, em ordem de caminho; `bool`: trancada
    pub pastas: Vec<(Pasta, bool)>,
    pub bytes: u64,
    pub arquivos: usize,
}

impl ListaUsuario {
    pub fn de(pastas: Vec<Pasta>, privadas: Vec<Pasta>) -> Self {
        let mut todas: Vec<(Pasta, bool)> = pastas
            .into_iter()
            .map(|p| (p, false))
            .chain(privadas.into_iter().map(|p| (p, true)))
            .collect();
        todas.sort_by(|a, b| {
            a.0.caminho
                .to_lowercase()
                .cmp(&b.0.caminho.to_lowercase())
                .then(a.1.cmp(&b.1))
        });
        let arquivos = todas.iter().map(|(p, _)| p.arquivos.len()).sum();
        let bytes = todas
            .iter()
            .flat_map(|(p, _)| p.arquivos.iter().map(|a| a.tamanho))
            .sum();
        Self {
            pastas: todas,
            bytes,
            arquivos,
        }
    }

    /// Pastas que casam com o filtro (no caminho ou num arquivo dela).
    pub fn filtradas(&self, filtro: &str) -> Vec<usize> {
        let palavras: Vec<String> = crate::listas::dobrar_busca(filtro)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        (0..self.pastas.len())
            .filter(|&i| {
                if palavras.is_empty() {
                    return true;
                }
                let p = &self.pastas[i].0;
                let mut alvo = crate::listas::dobrar_busca(&p.caminho);
                for a in &p.arquivos {
                    alvo.push(' ');
                    alvo.push_str(&crate::listas::dobrar_busca(&a.caminho));
                }
                palavras.iter().all(|w| alvo.contains(w.as_str()))
            })
            .collect()
    }
}

#[derive(Clone)]
pub struct Perfil {
    pub descricao: String,
    pub imagem: Option<std::sync::Arc<gpui_kit::Image>>,
    pub vagas: u32,
    pub fila: u32,
    pub vaga_livre: bool,
}

pub struct Slsk {
    pub rx: Option<async_channel::Receiver<Evento>>,
    pub estado: Estado,
    pub aba: Aba,
    pub buscas: Vec<Busca>,
    pub busca_sel: usize,
    pub downloads: BTreeMap<IdTransf, Transferencia>,
    pub envios: BTreeMap<IdTransf, Transferencia>,
    /// (escaneando, pastas, arquivos)
    pub compartilhado: (bool, u32, u32),
    pub usuarios: Vec<Usuario>,
    pub usuario_sel: usize,
    pub registro: VecDeque<(Instant, String)>,
    pub campo_busca: Entity<InputState>,
    pub campo_usuario: Entity<InputState>,
    pub filtro: Entity<InputState>,
    /// estado da porta: método que abriu, ou o erro
    pub porta: Option<Result<String, String>>,
    /// transferências que acabaram de chegar ou terminar (brilham por um instante)
    pub novos: HashMap<IdTransf, Instant>,
    /// conectar assim que o cliente subir (ligado pelo botão)
    pub conectando_desde: Option<Instant>,
    /// modo da próxima busca: rede inteira, amigos ou um usuário
    pub modo_busca: ModoBusca,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModoBusca {
    #[default]
    Rede,
    Amigos,
    Usuario,
}

impl Slsk {
    pub fn novo(window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let campo = |ph: &str, window: &mut Window, cx: &mut Context<Casca>| {
            let ph = ph.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(ph))
        };
        Self {
            rx: None,
            estado: Estado::Desconectado,
            aba: Aba::Buscar,
            buscas: Vec::new(),
            busca_sel: 0,
            downloads: BTreeMap::new(),
            envios: BTreeMap::new(),
            compartilhado: (false, 0, 0),
            usuarios: Vec::new(),
            usuario_sel: 0,
            registro: VecDeque::new(),
            campo_busca: campo("Artista, álbum, faixa…  (-palavra tira, *parte casa o fim)", window, cx),
            campo_usuario: campo("Nome do usuário", window, cx),
            filtro: campo("Filtrar", window, cx),
            porta: None,
            novos: HashMap::new(),
            conectando_desde: None,
            modo_busca: ModoBusca::Rede,
        }
    }

    pub fn conectado(&self) -> bool {
        matches!(self.estado, Estado::Conectado { .. })
    }

    pub fn velocidade(&self, envios: bool) -> u64 {
        let m = if envios { &self.envios } else { &self.downloads };
        m.values()
            .filter(|t| matches!(t.estado, EstadoTransf::Transferindo))
            .map(|t| t.velocidade)
            .sum()
    }

    fn registrar(&mut self, s: String) {
        self.registro.push_back((Instant::now(), s));
        while self.registro.len() > 200 {
            self.registro.pop_front();
        }
    }
}

/// O que as telas do Soulseek pedem.
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoSlsk {
    Aba(Aba),
    Conectar,
    Desconectar,
    /// abre o diálogo de entrar (usuário e senha)
    Entrar,
    Sair,
    Buscar,
    /// põe o termo no campo e busca (histórico)
    BuscarTermo(String),
    /// vai para a busca já mirando este usuário
    BuscarNoUsuario(String),
    ModoBusca(ModoBusca),
    SelBusca(usize),
    FecharBusca(usize),
    RepetirBusca(usize),
    AlternarSemPerda,
    AlternarVagaLivre,
    /// abre ou fecha uma pasta nos resultados
    Recolher(String, String),
    /// índice em `resultados` da busca aberta
    BaixarResultado(usize),
    BaixarPastaResultado(String, String),
    /// a partir do usuário de um resultado
    Navegar(String),
    AbrirUsuario,
    SelUsuario(usize),
    FecharUsuario(usize),
    RecarregarUsuario(usize),
    SelPasta(usize),
    /// (pasta, arquivo) na lista do usuário aberto
    BaixarArquivo(usize, usize),
    BaixarPastaUsuario(usize),
    PausarDownload(IdTransf),
    RetomarDownload(IdTransf),
    RemoverDownload(IdTransf),
    MostrarDownload(IdTransf),
    PausarTodos,
    RetomarTodos,
    LimparDownloads,
    CancelarEnvio(IdTransf),
    RepetirEnvio(IdTransf),
    RemoverEnvio(IdTransf),
    LimparEnvios,
    // configurações
    AlternarConectarAoIniciar,
    AlternarMapearPorta,
    AlternarSubpasta,
    AlternarLimparDownloads,
    AlternarLimparEnvios,
    AlternarAmigosPrimeiro,
    AlternarResponder,
    AlternarRevelar,
    Vagas(u32),
    LimiteEnvio(u32),
    LimiteDownload(u32),
    TestarPorta,
    AdicionarCompartilhada,
    RemoverCompartilhada(usize),
    Reescanear,
    PastaDownloads,
    AbrirPastaDownloads,
}

/// Limites de velocidade oferecidos (KiB/s; 0: sem limite).
pub const LIMITES: [(u32, &str); 5] = [(0, "Sem limite"), (256, "256 KiB/s"), (1024, "1 MiB/s"), (4096, "4 MiB/s"), (10240, "10 MiB/s")];
pub const VAGAS: [u32; 5] = [1, 2, 3, 5, 10];

/// Tamanho para ler ("4,2 MB").
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = if n >= 1e9 {
        (n / 1e9, "GB")
    } else if n >= 1e6 {
        (n / 1e6, "MB")
    } else if n >= 1e3 {
        (n / 1e3, "kB")
    } else {
        return format!("{} B", n as u64);
    };
    let s = if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {u}", s.replace('.', ","))
}

pub fn velocidade(bps: u64) -> String {
    if bps == 0 {
        return "—".into();
    }
    format!("{}/s", bytes(bps))
}

/// "3 min", "1 h 05".
pub fn restante(segundos: u64) -> String {
    match segundos {
        0..=59 => format!("{segundos} s"),
        60..=3599 => format!("{} min", segundos.div_ceil(60)),
        _ => format!("{} h {:02}", segundos / 3600, (segundos % 3600) / 60),
    }
}

/// A linha de estado de uma transferência.
pub fn texto_estado(t: &Transferencia, envio: bool) -> String {
    match &t.estado {
        EstadoTransf::NaFila { lugar, .. } => {
            if let Some(l) = lugar.filter(|l| *l > 0) {
                format!("Na fila · {l}º lugar")
            } else if envio {
                "Na fila".into()
            } else {
                "Na fila do outro lado".into()
            }
        }
        EstadoTransf::Pedindo => {
            if envio {
                "Conectando…".into()
            } else {
                "Pedindo…".into()
            }
        }
        EstadoTransf::Transferindo => {
            let falta = t.tamanho.saturating_sub(t.feito);
            let eta = if t.velocidade > 0 {
                format!(" · faltam {}", restante(falta / t.velocidade.max(1)))
            } else {
                String::new()
            };
            format!(
                "{} de {} · {}{eta}",
                bytes(t.feito),
                bytes(t.tamanho),
                velocidade(t.velocidade)
            )
        }
        EstadoTransf::Pausada => "Pausado".into(),
        EstadoTransf::Concluida => {
            let media = t.tamanho.checked_div(t.segundos).unwrap_or(0);
            if media > 0 {
                format!("Concluído · {} · média {}", bytes(t.tamanho), velocidade(media))
            } else {
                format!("Concluído · {}", bytes(t.tamanho))
            }
        }
        EstadoTransf::Falhou(f) => f.texto(),
    }
}

/// Texto do estado da conexão para o cabeçalho.
pub fn texto_conexao(e: &Estado) -> (String, Tom) {
    match e {
        Estado::Desconectado => ("Desconectado".into(), Tom::Neutro),
        Estado::Conectando => ("Conectando…".into(), Tom::Andando),
        Estado::Conectado { usuario, .. } => (format!("Conectado como {usuario}"), Tom::Bom),
        Estado::Esperando { segundos, motivo } => (
            format!("Caiu ({motivo}); tenta de novo em {segundos} s"),
            Tom::Andando,
        ),
        Estado::Recusado { motivo } => (format!("Recusado: {}", motivo_login(motivo)), Tom::Ruim),
        Estado::Substituido => ("Sua conta entrou em outro lugar".into(), Tom::Ruim),
        Estado::SemPorta { erro } => (format!("Sem porta livre: {erro}"), Tom::Ruim),
    }
}

/// O motivo de recusa do servidor em português.
fn motivo_login(m: &str) -> String {
    match m {
        "INVALIDPASS" => "senha errada".into(),
        "INVALIDUSERNAME" => "nome de usuário inválido".into(),
        "INVALIDVERSION" => "versão do cliente recusada".into(),
        "SVRFULL" => "servidor cheio".into(),
        "SVRPRIVATE" => "servidor só para contas registradas".into(),
        outro => outro.to_lowercase(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tom {
    Neutro,
    Andando,
    Bom,
    Ruim,
}

/// Atributos de áudio para o pedido de download (os que a busca trouxe).
fn atributos(r: &Resultado) -> Vec<(u32, u32)> {
    let mut a = Vec::new();
    if r.kbps > 0 {
        a.push((0, r.kbps));
    }
    if r.segundos > 0 {
        a.push((1, r.segundos));
    }
    if r.vbr {
        a.push((2, 1));
    }
    if r.taxa > 0 {
        a.push((4, r.taxa));
    }
    if r.bits > 0 {
        a.push((5, r.bits));
    }
    a
}

impl Casca {
    /// Abertura do app: com a conta guardada e "conectar ao abrir", entra sozinho.
    pub fn slsk_ao_abrir(&mut self, cx: &mut Context<Self>) {
        let c = self.motor.config().soulseek;
        if c.ligado && c.conectar_ao_iniciar && self.motor.soulseek_tem_senha() && !c.usuario.trim().is_empty() {
            self.slsk_ligar(cx);
            self.motor.soulseek_conectar();
        }
    }

    /// Sobe o cliente (se preciso) e começa a ouvir os eventos.
    pub fn slsk_ligar(&mut self, cx: &mut Context<Self>) {
        if self.slsk.rx.is_some() {
            return;
        }
        match self.motor.soulseek_ligar() {
            Ok(rx) => {
                self.slsk.rx = Some(rx.clone());
                cx.spawn(async move |this, cx| {
                    while let Ok(primeiro) = rx.recv().await {
                        let vivo = this.update(cx, |me, cx| {
                            me.slsk_evento(primeiro, cx);
                            // o resto que já chegou vai junto, num quadro só
                            let mais: Vec<Evento> = me
                                .slsk
                                .rx
                                .as_ref()
                                .map(|r| std::iter::from_fn(|| r.try_recv().ok()).take(500).collect())
                                .unwrap_or_default();
                            for e in mais {
                                me.slsk_evento(e, cx);
                            }
                            cx.notify();
                        });
                        if vivo.is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(e) => self.avisar(format!("Não deu para ligar o Soulseek: {e}"), true),
        }
    }

    fn slsk_evento(&mut self, e: Evento, _cx: &mut Context<Self>) {
        match e {
            Evento::Estado(s) => {
                let antes = self.slsk.conectado();
                match &s {
                    Estado::Conectado { usuario, .. } if !antes => {
                        self.avisar(format!("Conectado ao Soulseek como {usuario}"), false);
                        self.tocar_som(Som::Pareado);
                        self.slsk.conectando_desde = None;
                    }
                    Estado::Recusado { motivo } => {
                        let m = motivo_login(motivo);
                        self.avisar(format!("O Soulseek recusou a entrada: {m}"), true);
                        self.tocar_som(Som::Erro);
                        self.slsk.conectando_desde = None;
                    }
                    Estado::Substituido => {
                        self.avisar(
                            "Sua conta do Soulseek entrou em outro lugar; esta sessão saiu.",
                            true,
                        );
                        self.tocar_som(Som::Atencao);
                    }
                    Estado::SemPorta { erro } => {
                        self.avisar(format!("Nenhuma porta livre para o Soulseek: {erro}"), true);
                        self.tocar_som(Som::Erro);
                    }
                    _ => {}
                }
                self.slsk.estado = s;
            }
            Evento::Porta(r) => self.slsk.porta = Some(r),
            Evento::BuscaIniciada { token, termo, modo } => {
                if !self.slsk.buscas.iter().any(|b| b.token == token) {
                    self.slsk.buscas.push(Busca {
                        token,
                        termo: termo.limpo,
                        modo,
                        resultados: Vec::new(),
                        usuarios: 0,
                        inicio: Instant::now(),
                        vista: None,
                        rapidos: Rapidos::default(),
                        falhou: None,
                        recolhidas: Default::default(),
                    });
                }
            }
            Evento::Resultados {
                token,
                resultados,
                ..
            } => {
                if let Some(b) = self.slsk.buscas.iter_mut().find(|b| b.token == token) {
                    b.usuarios += 1;
                    b.resultados.extend(resultados);
                }
            }
            Evento::BuscaFalhou { token, motivo } => {
                if let Some(b) = self.slsk.buscas.iter_mut().find(|b| b.token == token) {
                    b.falhou = Some(motivo);
                }
            }
            Evento::Config(c) => {
                if let Err(e) = self.motor.soulseek_config_do_cliente(*c) {
                    self.avisar(format!("Não deu para gravar a configuração do Soulseek: {e}"), true);
                }
            }
            Evento::Compartilhamento {
                escaneando,
                pastas,
                arquivos,
            } => self.slsk.compartilhado = (escaneando, pastas, arquivos),
            Evento::Envio(t) => {
                if !self.slsk.envios.contains_key(&t.id) {
                    self.slsk.novos.insert(t.id, Instant::now());
                    if self.motor.config().soulseek.notificacoes.envio_na_fila && t.estado.na_fila() {
                        self.tocar_som(Som::Enviado);
                    }
                }
                self.slsk.envios.insert(t.id, t);
            }
            Evento::EnvioRemovido(id) => {
                self.slsk.envios.remove(&id);
            }
            Evento::Registro(s) | Evento::Aviso(s) => self.slsk.registrar(s),
            Evento::Download(t) => {
                if !self.slsk.downloads.contains_key(&t.id) {
                    self.slsk.novos.insert(t.id, Instant::now());
                }
                self.slsk.downloads.insert(t.id, t);
            }
            Evento::DownloadRemovido(id) => {
                self.slsk.downloads.remove(&id);
            }
            Evento::DownloadConcluido { id, caminho, .. } => {
                self.slsk.novos.insert(id, Instant::now());
                if self.motor.config().soulseek.notificacoes.arquivo_baixado {
                    let nome = caminho.rsplit('\\').next().unwrap_or(&caminho).to_owned();
                    self.avisar(format!("Baixado: {nome}"), false);
                    self.tocar_som(Som::Chegou);
                }
            }
            Evento::PastaConcluida { pasta, .. } => {
                if self.motor.config().soulseek.notificacoes.pasta_baixada {
                    let nome = pasta
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.avisar(format!("Pasta baixada: {nome}"), false);
                    self.tocar_som(Som::Chegou);
                }
            }
            Evento::PastaRecebida { pasta, arquivos, .. } => {
                let nome = pasta.rsplit('\\').next().unwrap_or(&pasta).to_owned();
                self.avisar(
                    format!(
                        "{nome}: {} na fila",
                        plural(arquivos, "arquivo", "arquivos")
                    ),
                    false,
                );
            }
            Evento::PastaFalhou { pasta, motivo, .. } => {
                let nome = pasta.rsplit('\\').next().unwrap_or(&pasta).to_owned();
                self.avisar(format!("Não deu para baixar {nome}: {motivo}"), true);
                self.tocar_som(Som::Erro);
            }
            Evento::Lista {
                usuario,
                pastas,
                privadas,
            } => {
                if let Some(u) = self.slsk.usuarios.iter_mut().find(|u| u.nome == usuario) {
                    let l = ListaUsuario::de(pastas, privadas);
                    // a primeira pasta com arquivos já aberta
                    u.pasta = l.pastas.iter().position(|(p, _)| !p.arquivos.is_empty());
                    u.lista = Some(Ok(Rc::new(l)));
                }
            }
            Evento::Perfil {
                usuario,
                descricao,
                imagem,
                vagas,
                fila,
                vaga_livre,
                ..
            } => {
                if let Some(u) = self.slsk.usuarios.iter_mut().find(|u| u.nome == usuario) {
                    let imagem = imagem.and_then(|b| {
                        let formato = gpui_kit::ImageFormat::from_mime_type(
                            match image::guess_format(&b).ok()? {
                                image::ImageFormat::Png => "image/png",
                                image::ImageFormat::Jpeg => "image/jpeg",
                                image::ImageFormat::Gif => "image/gif",
                                image::ImageFormat::WebP => "image/webp",
                                image::ImageFormat::Bmp => "image/bmp",
                                _ => return None,
                            },
                        )?;
                        Some(std::sync::Arc::new(gpui_kit::Image::from_bytes(formato, b)))
                    });
                    u.perfil = Some(Ok(Perfil {
                        descricao,
                        imagem,
                        vagas,
                        fila,
                        vaga_livre,
                    }));
                }
            }
            Evento::Estatisticas {
                usuario,
                velocidade,
                arquivos,
                pastas,
            } => {
                if let Some(u) = self.slsk.usuarios.iter_mut().find(|u| u.nome == usuario) {
                    u.velocidade = Some(velocidade);
                    u.arquivos = Some((arquivos, pastas));
                }
            }
            Evento::Status {
                usuario,
                status,
                privilegiado,
            } => {
                if let Some(u) = self.slsk.usuarios.iter_mut().find(|u| u.nome == usuario) {
                    u.status = Some((status, privilegiado));
                }
            }
            Evento::UsuarioFalhou { usuario, lista, motivo } => {
                if let Some(u) = self.slsk.usuarios.iter_mut().find(|u| u.nome == usuario) {
                    if lista {
                        u.lista = Some(Err(motivo));
                    } else {
                        u.perfil = Some(Err(motivo));
                    }
                }
            }
            Evento::Distribuida(_)
            | Evento::DesejoBuscado { .. }
            | Evento::DesejoEncontrado { .. }
            | Evento::IntervaloDesejos(_) => {}
        }
    }

    /// Termo do campo de busca, aparado.
    fn termo_digitado(&self, cx: &Context<Self>) -> String {
        self.slsk.campo_busca.read(cx).value().trim().to_owned()
    }

    pub fn executar_slsk(&mut self, a: &AcaoSlsk, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoSlsk::Aba(x) => {
                self.slsk.aba = *x;
                self.slsk.filtro.update(cx, |s, cx| s.set_value("", window, cx));
                let i = Aba::TODAS.iter().position(|y| y == x).unwrap_or(0) as f32;
                self.alvo("slsk_aba", "smooth", i);
                self.mola("slsk_entrada", || crate::mola::Mola::de("smooth", 0.0))
                    .saltar_para(0.0);
                self.alvo("slsk_entrada", "smooth", 1.0);
                let foco = match x {
                    Aba::Buscar => Some(self.slsk.campo_busca.clone()),
                    Aba::Usuarios if self.slsk.usuarios.is_empty() => Some(self.slsk.campo_usuario.clone()),
                    _ => None,
                };
                if let Some(f) = foco {
                    f.update(cx, |s, cx| s.focus(window, cx));
                }
            }
            AcaoSlsk::Entrar => self.abrir_dialogo_servico(Dialogo::Soulseek, window, cx),
            AcaoSlsk::Conectar => {
                let c = self.motor.config().soulseek;
                if c.usuario.trim().is_empty() || !self.motor.soulseek_tem_senha() {
                    self.abrir_dialogo_servico(Dialogo::Soulseek, window, cx);
                    return;
                }
                if !c.ligado {
                    let _ = self.motor.soulseek_mudar(|c| c.ligado = true);
                }
                self.slsk_ligar(cx);
                self.motor.soulseek_conectar();
                self.slsk.conectando_desde = Some(Instant::now());
                self.slsk.estado = Estado::Conectando;
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::Desconectar => {
                self.motor.soulseek_pedir(Pedido::Desconectar);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::Sair => {
                self.motor.soulseek_pedir(Pedido::Desconectar);
                let r = self
                    .motor
                    .soulseek_senha("")
                    .and_then(|_| self.motor.soulseek_mudar(|c| c.ligado = false));
                match r {
                    Ok(()) => {
                        self.avisar("Saiu do Soulseek. A senha foi apagada deste computador.", false);
                        self.tocar_som(Som::Enviado);
                    }
                    Err(e) => self.avisar(format!("Não deu: {e}"), true),
                }
            }
            AcaoSlsk::Buscar => {
                let termo = self.termo_digitado(cx);
                if termo.chars().count() < self.motor.config().soulseek.busca.min_caracteres.max(1) as usize {
                    self.avisar("Digite um pouco mais para buscar.", true);
                    self.tocar_som(Som::Atencao);
                    return;
                }
                if !self.slsk.conectado() {
                    self.avisar("Conecte ao Soulseek para buscar.", true);
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let modo = match self.slsk.modo_busca {
                    ModoBusca::Rede => Modo::Global,
                    ModoBusca::Amigos => Modo::Amigos,
                    ModoBusca::Usuario => {
                        let u = self.slsk.campo_usuario.read(cx).value().trim().to_owned();
                        if u.is_empty() {
                            self.avisar("Escreva o nome do usuário no campo ao lado.", true);
                            self.tocar_som(Som::Atencao);
                            return;
                        }
                        Modo::Usuario(u)
                    }
                };
                if let Some(token) = self.motor.soulseek_buscar(&termo, modo.clone()) {
                    // a aba aparece já (o evento de início só confirma)
                    self.slsk.buscas.push(Busca {
                        token,
                        termo: termo.clone(),
                        modo,
                        resultados: Vec::new(),
                        usuarios: 0,
                        inicio: Instant::now(),
                        vista: None,
                        rapidos: Rapidos::default(),
                        falhou: None,
                        recolhidas: Default::default(),
                    });
                    self.slsk.busca_sel = self.slsk.buscas.len() - 1;
                    self.slsk.campo_busca.update(cx, |s, cx| s.set_value("", window, cx));
                    self.slsk.filtro.update(cx, |s, cx| s.set_value("", window, cx));
                    self.tocar_som(Som::Enviado);
                }
            }
            AcaoSlsk::BuscarTermo(t) => {
                let t = t.clone();
                self.slsk.campo_busca.update(cx, |s, cx| s.set_value(t, window, cx));
                self.executar_slsk(&AcaoSlsk::Buscar, window, cx);
            }
            AcaoSlsk::BuscarNoUsuario(u) => {
                let u = u.clone();
                self.slsk.modo_busca = ModoBusca::Usuario;
                self.slsk.campo_usuario.update(cx, |s, cx| s.set_value(u, window, cx));
                self.executar_slsk(&AcaoSlsk::Aba(Aba::Buscar), window, cx);
            }
            AcaoSlsk::ModoBusca(m) => {
                self.slsk.modo_busca = *m;
                if *m == ModoBusca::Usuario {
                    self.slsk.campo_usuario.update(cx, |s, cx| s.focus(window, cx));
                }
            }
            AcaoSlsk::SelBusca(i) => {
                if *i < self.slsk.buscas.len() {
                    self.slsk.busca_sel = *i;
                    self.slsk.filtro.update(cx, |s, cx| s.set_value("", window, cx));
                }
            }
            AcaoSlsk::FecharBusca(i) => {
                if *i < self.slsk.buscas.len() {
                    let b = self.slsk.buscas.remove(*i);
                    self.motor.soulseek_pedir(Pedido::PararBusca { token: b.token });
                    if self.slsk.busca_sel >= self.slsk.buscas.len() {
                        self.slsk.busca_sel = self.slsk.buscas.len().saturating_sub(1);
                    }
                }
            }
            AcaoSlsk::RepetirBusca(i) => {
                if let Some(b) = self.slsk.buscas.get_mut(*i) {
                    b.resultados.clear();
                    b.usuarios = 0;
                    b.vista = None;
                    b.falhou = None;
                    b.inicio = Instant::now();
                    self.motor.soulseek_pedir(Pedido::RepetirBusca { token: b.token });
                    self.tocar_som(Som::Enviado);
                }
            }
            AcaoSlsk::AlternarSemPerda => {
                if let Some(b) = self.slsk.buscas.get_mut(self.slsk.busca_sel) {
                    b.rapidos.sem_perda = !b.rapidos.sem_perda;
                }
            }
            AcaoSlsk::AlternarVagaLivre => {
                if let Some(b) = self.slsk.buscas.get_mut(self.slsk.busca_sel) {
                    b.rapidos.vaga_livre = !b.rapidos.vaga_livre;
                }
            }
            AcaoSlsk::Recolher(u, p) => {
                if let Some(b) = self.slsk.buscas.get_mut(self.slsk.busca_sel) {
                    let k = (u.clone(), p.clone());
                    if !b.recolhidas.remove(&k) {
                        b.recolhidas.insert(k);
                    }
                    b.vista = None;
                }
            }
            AcaoSlsk::BaixarResultado(i) => {
                let Some(r) = self
                    .slsk
                    .buscas
                    .get(self.slsk.busca_sel)
                    .and_then(|b| b.resultados.get(*i))
                    .cloned()
                else {
                    return;
                };
                self.motor.soulseek_pedir(Pedido::Baixar {
                    usuario: r.usuario.clone(),
                    caminho: r.caminho.clone(),
                    tamanho: r.tamanho,
                    atributos: atributos(&r),
                    pasta: None,
                });
                self.avisar(format!("Na fila: {}", r.nome()), false);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::BaixarPastaResultado(u, p) => {
                self.motor.soulseek_pedir(Pedido::BaixarPasta {
                    usuario: u.clone(),
                    pasta: p.clone(),
                    destino: None,
                });
                let nome = p.rsplit('\\').next().unwrap_or(p);
                self.avisar(format!("Pedindo a pasta {nome} a {u}…"), false);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::Navegar(u) => {
                self.slsk_abrir_usuario(u.clone());
                self.executar_slsk(&AcaoSlsk::Aba(Aba::Usuarios), window, cx);
            }
            AcaoSlsk::AbrirUsuario => {
                let u = self.slsk.campo_usuario.read(cx).value().trim().to_owned();
                if u.is_empty() {
                    self.tocar_som(Som::Atencao);
                    return;
                }
                self.slsk_abrir_usuario(u);
                self.slsk.campo_usuario.update(cx, |s, cx| s.set_value("", window, cx));
            }
            AcaoSlsk::SelUsuario(i) => {
                if *i < self.slsk.usuarios.len() {
                    self.slsk.usuario_sel = *i;
                    self.slsk.filtro.update(cx, |s, cx| s.set_value("", window, cx));
                }
            }
            AcaoSlsk::FecharUsuario(i) => {
                if *i < self.slsk.usuarios.len() {
                    let u = self.slsk.usuarios.remove(*i);
                    self.motor.soulseek_pedir(Pedido::PararUsuario { usuario: u.nome });
                    if self.slsk.usuario_sel >= self.slsk.usuarios.len() {
                        self.slsk.usuario_sel = self.slsk.usuarios.len().saturating_sub(1);
                    }
                }
            }
            AcaoSlsk::RecarregarUsuario(i) => {
                if let Some(u) = self.slsk.usuarios.get(*i) {
                    let nome = u.nome.clone();
                    self.slsk.usuarios.remove(*i);
                    self.slsk_abrir_usuario(nome);
                }
            }
            AcaoSlsk::SelPasta(p) => {
                if let Some(u) = self.slsk.usuarios.get_mut(self.slsk.usuario_sel) {
                    u.pasta = Some(*p);
                }
            }
            AcaoSlsk::BaixarArquivo(p, a) => {
                let Some(u) = self.slsk.usuarios.get(self.slsk.usuario_sel) else {
                    return;
                };
                let Some(Ok(l)) = &u.lista else { return };
                let Some((pasta, _)) = l.pastas.get(*p) else { return };
                let Some(arq) = pasta.arquivos.get(*a) else { return };
                let caminho = format!("{}\\{}", pasta.caminho, arq.caminho);
                self.motor.soulseek_pedir(Pedido::Baixar {
                    usuario: u.nome.clone(),
                    caminho,
                    tamanho: arq.tamanho,
                    atributos: arq.atributos.clone(),
                    pasta: None,
                });
                self.avisar(format!("Na fila: {}", arq.caminho), false);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::BaixarPastaUsuario(p) => {
                let Some(u) = self.slsk.usuarios.get(self.slsk.usuario_sel) else {
                    return;
                };
                let Some(Ok(l)) = &u.lista else { return };
                let Some((pasta, _)) = l.pastas.get(*p) else { return };
                let (usuario, caminho) = (u.nome.clone(), pasta.caminho.clone());
                self.executar_slsk(&AcaoSlsk::BaixarPastaResultado(usuario, caminho), window, cx);
            }
            AcaoSlsk::PausarDownload(id) => self.motor.soulseek_pedir(Pedido::PausarDownloads(vec![*id])),
            AcaoSlsk::RetomarDownload(id) => {
                self.motor.soulseek_pedir(Pedido::RetomarDownloads(vec![*id]));
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::RemoverDownload(id) => self.motor.soulseek_pedir(Pedido::LimparDownloads(vec![*id])),
            AcaoSlsk::MostrarDownload(id) => {
                if let Some(t) = self.slsk.downloads.get(id) {
                    let alvo = t.arquivo.clone().unwrap_or_else(|| t.local.clone());
                    crate::app::mostrar_na_pasta(&alvo.to_string_lossy());
                }
            }
            AcaoSlsk::PausarTodos => {
                let ids: Vec<IdTransf> = self
                    .slsk
                    .downloads
                    .values()
                    .filter(|t| !t.estado.terminada() && t.estado != EstadoTransf::Pausada)
                    .map(|t| t.id)
                    .collect();
                self.motor.soulseek_pedir(Pedido::PausarDownloads(ids));
            }
            AcaoSlsk::RetomarTodos => {
                let ids: Vec<IdTransf> = self
                    .slsk
                    .downloads
                    .values()
                    .filter(|t| matches!(t.estado, EstadoTransf::Pausada | EstadoTransf::Falhou(_)))
                    .map(|t| t.id)
                    .collect();
                self.motor.soulseek_pedir(Pedido::RetomarDownloads(ids));
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::LimparDownloads => self.motor.soulseek_pedir(Pedido::LimparDownloadsTerminados),
            AcaoSlsk::CancelarEnvio(id) => self.motor.soulseek_pedir(Pedido::CancelarEnvios(vec![*id])),
            AcaoSlsk::RepetirEnvio(id) => self.motor.soulseek_pedir(Pedido::RepetirEnvios(vec![*id])),
            AcaoSlsk::RemoverEnvio(id) => self.motor.soulseek_pedir(Pedido::LimparEnvios(vec![*id])),
            AcaoSlsk::LimparEnvios => self.motor.soulseek_pedir(Pedido::LimparEnviosTerminados),
            AcaoSlsk::AlternarConectarAoIniciar => self.slsk_cfg(|c| c.conectar_ao_iniciar = !c.conectar_ao_iniciar),
            AcaoSlsk::AlternarMapearPorta => self.slsk_cfg(|c| c.mapear_porta = !c.mapear_porta),
            AcaoSlsk::AlternarSubpasta => self.slsk_cfg(|c| {
                c.transferencias.subpasta_por_usuario = !c.transferencias.subpasta_por_usuario;
            }),
            AcaoSlsk::AlternarLimparDownloads => self.slsk_cfg(|c| {
                c.transferencias.limpar_downloads = !c.transferencias.limpar_downloads;
            }),
            AcaoSlsk::AlternarLimparEnvios => self.slsk_cfg(|c| {
                c.transferencias.limpar_envios = !c.transferencias.limpar_envios;
            }),
            AcaoSlsk::AlternarAmigosPrimeiro => self.slsk_cfg(|c| {
                c.transferencias.amigos_primeiro = !c.transferencias.amigos_primeiro;
            }),
            AcaoSlsk::AlternarResponder => self.slsk_cfg(|c| c.busca.responder = !c.busca.responder),
            AcaoSlsk::AlternarRevelar => self.slsk_cfg(|c| {
                let v = !c.transferencias.revelar_amigos;
                c.transferencias.revelar_amigos = v;
                c.transferencias.revelar_confianca = v;
            }),
            AcaoSlsk::Vagas(n) => self.slsk_cfg(|c| c.transferencias.vagas = *n),
            AcaoSlsk::LimiteEnvio(k) => self.slsk_cfg(|c| {
                use engine::soulseek::cliente::config::Limite;
                c.transferencias.limite_envio = if *k == 0 { Limite::Sem } else { Limite::Principal };
                if *k > 0 {
                    c.transferencias.envio_kib = *k;
                }
            }),
            AcaoSlsk::LimiteDownload(k) => self.slsk_cfg(|c| {
                use engine::soulseek::cliente::config::Limite;
                c.transferencias.limite_download = if *k == 0 { Limite::Sem } else { Limite::Principal };
                if *k > 0 {
                    c.transferencias.download_kib = *k;
                }
            }),
            AcaoSlsk::TestarPorta => {
                let porta = match &self.slsk.estado {
                    Estado::Conectado { porta, .. } => *porta,
                    _ => self.motor.config().soulseek.porta_de,
                };
                cx.open_url(&url_teste(porta));
            }
            AcaoSlsk::AdicionarCompartilhada => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: true,
                    prompt: Some("Compartilhar no Soulseek".into()),
                });
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(pastas))) = rx.await else { return };
                    let _ = this.update(cx, |me, cx| {
                        me.slsk_cfg(|c| {
                            for p in pastas {
                                let t = &mut c.transferencias;
                                if t.compartilhadas.iter().any(|x| x.caminho == p) {
                                    continue;
                                }
                                let nome = p
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| "Compartilhada".into());
                                t.compartilhadas.push(engine::soulseek::cliente::config::Pasta { nome, caminho: p });
                            }
                        });
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoSlsk::RemoverCompartilhada(i) => self.slsk_cfg(|c| {
                if *i < c.transferencias.compartilhadas.len() {
                    c.transferencias.compartilhadas.remove(*i);
                }
            }),
            AcaoSlsk::Reescanear => {
                if self.slsk.rx.is_none() {
                    self.slsk_ligar(cx);
                } else {
                    self.motor.soulseek_pedir(Pedido::Reescanear);
                }
                self.slsk.compartilhado.0 = true;
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::PastaDownloads => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some("Pasta dos downloads".into()),
                });
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(mut pastas))) = rx.await else { return };
                    let Some(p) = pastas.pop() else { return };
                    let _ = this.update(cx, |me, cx| {
                        me.slsk_cfg(|c| c.transferencias.pasta_downloads = p);
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoSlsk::AbrirPastaDownloads => {
                let p = self.slsk_pasta_downloads();
                let _ = std::fs::create_dir_all(&p);
                crate::config_ui::abrir_no_sistema(&p);
            }
        }
        cx.notify();
    }

    /// Muda a configuração do Soulseek (arquivo e cliente) com o som de liga/desliga.
    fn slsk_cfg(&mut self, f: impl FnOnce(&mut engine::soulseek::ConfigSoulseek)) {
        match self.motor.soulseek_mudar(f) {
            Ok(()) => self.tocar_som(Som::Chegou),
            Err(e) => self.avisar(format!("Não deu para gravar: {e}"), true),
        }
    }

    /// Onde os downloads caem (a pasta configurada, ou a padrão).
    pub fn slsk_pasta_downloads(&self) -> PathBuf {
        let p = self.motor.config().soulseek.transferencias.pasta_downloads;
        if p.as_os_str().is_empty() {
            dirs_downloads().join("Soulseek")
        } else {
            p
        }
    }

    pub fn slsk_abrir_usuario(&mut self, nome: String) {
        if let Some(i) = self.slsk.usuarios.iter().position(|u| u.nome == nome) {
            self.slsk.usuario_sel = i;
            return;
        }
        self.motor.soulseek_pedir(Pedido::Navegar { usuario: nome.clone() });
        self.motor.soulseek_pedir(Pedido::Perfil { usuario: nome.clone() });
        self.slsk.usuarios.push(Usuario {
            nome,
            pedido_em: Some(Instant::now()),
            ..Default::default()
        });
        self.slsk.usuario_sel = self.slsk.usuarios.len() - 1;
        self.tocar_som(Som::Enviado);
    }

    /// Entrar no Soulseek pelo diálogo (usuário e senha).
    pub fn confirmar_soulseek(&mut self, usuario: String, senha: String) {
        if usuario.is_empty() || senha.is_empty() {
            self.listas.erro_dialogo = Some("Preencha o usuário e a senha.".into());
            self.tocar_som(Som::Atencao);
            return;
        }
        if usuario.chars().count() > 30 || usuario.starts_with(' ') || usuario.ends_with(' ') {
            self.listas.erro_dialogo = Some("O nome de usuário tem até 30 letras, sem espaço nas pontas.".into());
            self.tocar_som(Som::Atencao);
            return;
        }
        let r = self.motor.soulseek_senha(&senha).and_then(|_| {
            self.motor.soulseek_mudar(|c| {
                c.usuario = usuario.clone();
                c.ligado = true;
            })
        });
        if let Err(e) = r {
            self.listas.erro_dialogo = Some(format!("Não deu para gravar: {e}"));
            return;
        }
        self.listas.erro_dialogo = None;
        self.listas.dialogo_fechando = true;
        self.alvo("dialogo", "smooth", 0.0);
        if self.reduzido {
            self.listas.dialogo = None;
        }
        // conecta de novo com a conta nova
        self.motor.soulseek_pedir(Pedido::Desconectar);
        self.slsk.estado = Estado::Conectando;
        self.slsk.conectando_desde = Some(Instant::now());
    }

    /// Teclas com um campo do Soulseek em foco: Enter age, Esc solta o campo. `true`: tratada.
    pub fn slsk_tecla(&mut self, tecla: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tela != Tela::Soulseek {
            return false;
        }
        let foco = |e: &Entity<InputState>, window: &Window, cx: &Context<Self>| {
            gpui_kit::Focusable::focus_handle(e, cx).is_focused(window)
        };
        let (b, u, f) = (
            foco(&self.slsk.campo_busca, window, cx),
            foco(&self.slsk.campo_usuario, window, cx),
            foco(&self.slsk.filtro, window, cx),
        );
        if !(b || u || f) {
            return false;
        }
        match tecla {
            "enter" if b => self.executar_slsk(&AcaoSlsk::Buscar, window, cx),
            "enter" if u && self.slsk.aba == Aba::Usuarios => self.executar_slsk(&AcaoSlsk::AbrirUsuario, window, cx),
            "enter" if u => self.executar_slsk(&AcaoSlsk::Buscar, window, cx),
            "escape" => window.focus(&self.foco, cx),
            _ => {}
        }
        true
    }

    /// Chamado a cada meio segundo: limpa os brilhos velhos; conecta depois de entrar pelo diálogo.
    pub fn slsk_tique(&mut self, cx: &mut Context<Self>) -> bool {
        let antes = self.slsk.novos.len();
        self.slsk.novos.retain(|_, t| t.elapsed() < Duration::from_secs(3));
        let mut mudou = antes != self.slsk.novos.len();
        if self.listas.dialogo.is_none()
            && self.slsk.conectando_desde.is_some()
            && matches!(self.slsk.estado, Estado::Conectando)
            && self.slsk.rx.is_none()
        {
            self.slsk_ligar(cx);
            self.motor.soulseek_conectar();
            mudou = true;
        } else if self.slsk.conectando_desde.is_some_and(|t| t.elapsed() < Duration::from_millis(700))
            && self.slsk.rx.is_some()
            && self.listas.dialogo.is_none()
            && matches!(self.slsk.estado, Estado::Conectando)
        {
            // o Desconectar do diálogo vai antes: este Conectar entra depois dele
            self.motor.soulseek_conectar();
            self.slsk.conectando_desde = Some(Instant::now() - Duration::from_secs(1));
        }
        mudou
    }

    /// Dados de exemplo para capturas da tela (`--abrir soulseek…`), sem rede.
    pub fn slsk_demo(&mut self, qual: &str) {
        use engine::soulseek::cliente::Arquivo;
        use engine::soulseek::cliente::transferencia::Falha;
        self.slsk.estado = Estado::Conectado {
            usuario: "ouvinte_exemplo".into(),
            ip: std::net::Ipv4Addr::new(192, 0, 2, 1),
            porta: 2234,
            mensagem_do_dia: String::new(),
        };
        self.slsk.compartilhado = (false, 214, 2873);
        let r = |u: &str, c: &str, t: u64, kbps: u32, s: u32, taxa: u32, bits: u32, vaga: bool, vel: u32, fila: u32| {
            Resultado {
                usuario: u.into(),
                caminho: c.into(),
                tamanho: t,
                kbps,
                segundos: s,
                vbr: false,
                taxa,
                bits,
                vaga_livre: vaga,
                velocidade: vel,
                fila,
                privado: false,
                pais: "BR".into(),
            }
        };
        let mut rs = Vec::new();
        let faixas = [
            "01 Abertura.flac",
            "02 Céu de Inverno.flac",
            "03 Ruas Molhadas.flac",
            "04 Distância.flac",
            "05 Farol.flac",
        ];
        for (i, f) in faixas.iter().enumerate() {
            rs.push(r(
                "discoteca_azul",
                &format!("Música\\Banda Exemplo\\2019 - Disco Exemplo\\{f}"),
                38_000_000 + i as u64 * 3_100_000,
                0,
                240 + i as u32 * 31,
                96_000,
                24,
                true,
                4_800_000,
                0,
            ));
        }
        for (i, f) in faixas.iter().take(4).enumerate() {
            rs.push(r(
                "vinil_e_cafe",
                &format!("share\\Banda Exemplo - Disco Exemplo (2019) [FLAC]\\{f}"),
                26_000_000 + i as u64 * 2_000_000,
                0,
                240 + i as u32 * 31,
                44_100,
                16,
                true,
                1_900_000,
                0,
            ));
        }
        for (i, f) in faixas.iter().enumerate() {
            rs.push(r(
                "mp3_do_bairro",
                &format!("mp3\\Banda Exemplo\\Disco Exemplo\\{}", f.replace(".flac", ".mp3")),
                9_000_000 + i as u64 * 800_000,
                320,
                240 + i as u32 * 31,
                0,
                0,
                false,
                600_000,
                12,
            ));
        }
        self.slsk.buscas = vec![
            Busca {
                token: 1,
                termo: "banda exemplo disco exemplo".into(),
                modo: Modo::Global,
                usuarios: 3,
                resultados: rs,
                inicio: Instant::now() - Duration::from_secs(4),
                vista: None,
                rapidos: Rapidos::default(),
                falhou: None,
                recolhidas: Default::default(),
            },
            Busca {
                token: 2,
                termo: "trilha sonora".into(),
                modo: Modo::Global,
                usuarios: 0,
                resultados: Vec::new(),
                inicio: Instant::now(),
                vista: None,
                rapidos: Rapidos::default(),
                falhou: None,
                recolhidas: Default::default(),
            },
        ];
        let tr = |id: u64, u: &str, c: &str, tam: u64, feito: u64, vel: u64, e: EstadoTransf| Transferencia {
            id,
            usuario: u.into(),
            caminho: c.into(),
            local: PathBuf::new(),
            tamanho: tam,
            feito,
            velocidade: vel,
            estado: e,
            adicionada: 0,
            token: None,
            segundos: 30,
            atributos: Vec::new(),
            arquivo: None,
        };
        let base = "Música\\Banda Exemplo\\2019 - Disco Exemplo\\";
        self.slsk.downloads = [
            tr(1, "discoteca_azul", &format!("{base}01 Abertura.flac"), 38_000_000, 38_000_000, 0, EstadoTransf::Concluida),
            tr(2, "discoteca_azul", &format!("{base}02 Céu de Inverno.flac"), 41_100_000, 26_500_000, 4_650_000, EstadoTransf::Transferindo),
            tr(3, "discoteca_azul", &format!("{base}03 Ruas Molhadas.flac"), 44_200_000, 0, 0, EstadoTransf::NaFila { prioridade: Default::default(), lugar: None }),
            tr(4, "mp3_do_bairro", "mp3\\Outra Banda\\Single\\01 Single.mp3", 9_000_000, 0, 0, EstadoTransf::NaFila { prioridade: Default::default(), lugar: Some(7) }),
            tr(5, "vinil_e_cafe", "share\\Coletânea\\05 Faixa Rara.flac", 31_000_000, 4_000_000, 0, EstadoTransf::Pausada),
            tr(6, "sumido", "musicas\\Ao Vivo\\09 Bis.flac", 52_000_000, 0, 0, EstadoTransf::Falhou(Falha::UsuarioSaiu)),
        ]
        .into_iter()
        .map(|t| (t.id, t))
        .collect();
        self.slsk.envios = [
            tr(11, "visitante_um", "Música\\Coleção\\Álbum Bom\\03 Faixa.flac", 30_000_000, 12_000_000, 1_200_000, EstadoTransf::Transferindo),
            tr(12, "visitante_dois", "Música\\Coleção\\Álbum Bom\\04 Faixa.flac", 28_000_000, 0, 0, EstadoTransf::NaFila { prioridade: Default::default(), lugar: Some(1) }),
            tr(13, "visitante_tres", "Música\\Coleção\\Outro\\01 Abre.flac", 22_000_000, 22_000_000, 0, EstadoTransf::Concluida),
        ]
        .into_iter()
        .map(|t| (t.id, t))
        .collect();
        let arq = |c: &str, t: u64, s: u32| Arquivo {
            caminho: c.into(),
            tamanho: t,
            extensao: String::new(),
            atributos: vec![(1, s), (4, 44_100), (5, 16)],
        };
        let pastas = vec![
            Pasta { caminho: "Música".into(), arquivos: Vec::new() },
            Pasta { caminho: "Música\\Banda Exemplo".into(), arquivos: Vec::new() },
            Pasta {
                caminho: "Música\\Banda Exemplo\\2019 - Disco Exemplo".into(),
                arquivos: faixas
                    .iter()
                    .enumerate()
                    .map(|(i, f)| arq(f, 26_000_000 + i as u64 * 2_000_000, 240 + i as u32 * 31))
                    .collect(),
            },
            Pasta {
                caminho: "Música\\Banda Exemplo\\2021 - Segundo Disco".into(),
                arquivos: vec![arq("01 Volta.flac", 30_000_000, 250), arq("02 Ponte.flac", 28_000_000, 233)],
            },
            Pasta {
                caminho: "Música\\Outra Banda\\Single".into(),
                arquivos: vec![arq("01 Single.flac", 24_000_000, 201)],
            },
        ];
        let privadas = vec![Pasta {
            caminho: "Música\\Raridades".into(),
            arquivos: vec![arq("01 Demo.flac", 20_000_000, 180)],
        }];
        let l = ListaUsuario::de(pastas, privadas);
        self.slsk.usuarios = vec![Usuario {
            nome: "discoteca_azul".into(),
            pasta: Some(2),
            lista: Some(Ok(Rc::new(l))),
            perfil: Some(Ok(Perfil {
                descricao: "Coleção em FLAC, quase tudo rip próprio de CD. Peça com calma; tenho 3 vagas.".into(),
                imagem: None,
                vagas: 3,
                fila: 0,
                vaga_livre: true,
            })),
            velocidade: Some(4_800_000),
            arquivos: Some((12_480, 911)),
            status: Some((2, false)),
            pedido_em: None,
        }];
        self.slsk.aba = match qual {
            "soulseek_downloads" => Aba::Downloads,
            "soulseek_envios" => Aba::Envios,
            "soulseek_usuario" => Aba::Usuarios,
            _ => Aba::Buscar,
        };
        let i = Aba::TODAS.iter().position(|a| *a == self.slsk.aba).unwrap_or(0) as f32;
        self.mola("slsk_aba", || crate::mola::Mola::de("smooth", i)).saltar_para(i);
        self.ir(Tela::Soulseek);
    }
}

fn dirs_downloads() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Downloads"))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 { format!("1 {um}") } else { format!("{} {varios}", crate::render::formatar_num(n as u64)) }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanhos_e_tempos() {
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(41_100_000), "41,1 MB");
        assert_eq!(bytes(2_500_000_000), "2,5 GB");
        assert_eq!(bytes(512_000_000), "512 MB");
        assert_eq!(velocidade(0), "—");
        assert_eq!(velocidade(4_650_000), "4,7 MB/s");
        assert_eq!(restante(42), "42 s");
        assert_eq!(restante(61), "2 min");
        assert_eq!(restante(3900), "1 h 05");
    }

    #[test]
    fn motivo_de_recusa_em_portugues() {
        assert_eq!(motivo_login("INVALIDPASS"), "senha errada");
        let (t, tom) = texto_conexao(&Estado::Recusado { motivo: "INVALIDPASS".into() });
        assert_eq!(t, "Recusado: senha errada");
        assert_eq!(tom, Tom::Ruim);
    }
}
