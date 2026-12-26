//! Soulseek na interface (R3.6): o estado que as telas mostram (buscas, transferências, usuários),
//! as ações e a bomba de eventos do cliente. O cliente vive no motor; aqui só chegam eventos.
//!
//! Buscas e usuários abertos são abas; os resultados ficam guardados como vieram e a vista
//! (filtrada, agrupada por pasta e ordenada) é refeita só quando algo muda.

pub(crate) mod cfg;
pub(crate) mod cfg_desenho;
pub(crate) mod desenho;

use crate::dialogos::Recado;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use engine::soulseek::MotivoEspera;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use engine::soulseek::cliente::busca::Resultado;
use engine::soulseek::cliente::filtro::Filtros;
use engine::soulseek::cliente::transferencia::{EstadoTransf, IdTransf, Transferencia};
use engine::soulseek::cliente::{Pasta, url_teste};
use engine::soulseek::{Estado, Evento, Modo, Pedido};
use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext, Context, Entity, PathPromptOptions, Window};

use crate::app::{Casca, Tela};
use crate::dialogos::Dialogo;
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
            Aba::Buscar => tr!("Buscar"),
            Aba::Downloads => tr!("Downloads"),
            Aba::Envios => tr!("Envios"),
            Aba::Usuarios => tr!("Usuários"),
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
    /// esconde os resultados privados (vem da opção da busca, não é ficha)
    pub sem_privados: bool,
    /// retorno R9, item 17: as pastas com o melhor arquivo em cima (sem perda hi-res > sem perda > kbps)
    pub por_qualidade: bool,
}

/// A vista guardada: (versão dos resultados, filtro, rápidos, filtros) e as linhas.
pub type Vista = (usize, String, Rapidos, Filtros, Rc<Vec<LinhaRes>>);

pub struct Busca {
    pub token: u32,
    pub termo: String,
    pub modo: Modo,
    pub resultados: Vec<Resultado>,
    pub usuarios: usize,
    pub inicio: Instant,
    /// a vista para (versão dos resultados, filtro, rápidos, filtros) e as linhas
    pub vista: Option<Vista>,
    /// filtros avançados desta busca (a sintaxe do Nicotine+)
    pub filtros: Filtros,
    pub rapidos: Rapidos,
    pub falhou: Option<String>,
    /// pastas recolhidas (usuário, pasta)
    pub recolhidas: std::collections::HashSet<(String, String)>,
}

impl Busca {
    pub fn nova(token: u32, termo: String, modo: Modo) -> Self {
        Self {
            token,
            termo,
            modo,
            resultados: Vec::new(),
            usuarios: 0,
            inicio: Instant::now(),
            vista: None,
            filtros: Filtros::default(),
            rapidos: Rapidos::default(),
            falhou: None,
            recolhidas: Default::default(),
        }
    }

    /// Monta (ou reaproveita) a vista: filtrada pelo texto e pelos rápidos, agrupada por pasta, com
    /// as pastas de quem tem vaga livre e é mais rápido em cima (o que o Nicotine+ chama de melhor).
    pub fn linhas(&mut self, filtro: &str) -> Rc<Vec<LinhaRes>> {
        let chave = (self.resultados.len(), filtro.to_owned(), self.rapidos);
        if let Some((n, f, r, fs, v)) = &self.vista
            && (*n, f.as_str(), *r) == (chave.0, chave.1.as_str(), chave.2)
            && *fs == self.filtros
        {
            return v.clone();
        }
        let avancado = (self.filtros.ativos() > 0).then(|| self.filtros.compilar());
        let palavras: Vec<String> = crate::telas::playlists::dobrar_busca(filtro)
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
            if self.rapidos.sem_privados && r.privado {
                return false;
            }
            if let Some(f) = &avancado
                && !f.aceita(&r.alvo())
            {
                return false;
            }
            if palavras.is_empty() {
                return true;
            }
            let alvo = crate::telas::playlists::dobrar_busca(&format!("{} {}", r.usuario, r.caminho));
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
        let melhor = |g: &(String, String, Vec<usize>)| g.2.iter().map(|&i| qualidade(&rs[i])).max().unwrap_or(0);
        let por_qualidade = self.rapidos.por_qualidade;
        grupos.sort_by_cached_key(|g| {
            let r = &rs[g.2[0]];
            (
                std::cmp::Reverse(if por_qualidade { melhor(g) } else { 0 }),
                !r.vaga_livre,
                r.fila,
                std::cmp::Reverse(r.velocidade),
            )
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
        self.vista = Some((chave.0, chave.1, chave.2, self.filtros.clone(), v.clone()));
        v
    }
}

/// O resumo do espectro de um download (o veredito e a frequência de corte, se houver).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laudinho {
    pub veredito: core_pipeline::espectro::Veredito,
    pub corte_hz: Option<u32>,
}

impl Laudinho {
    pub fn do_registro(r: &engine::conferencia::Registro) -> Self {
        Laudinho {
            veredito: r.veredito().unwrap_or(core_pipeline::espectro::Veredito::Indeterminado),
            corte_hz: r.espectro.as_ref().and_then(|e| e.corte_hz),
        }
    }

    /// (ícone, texto curto, explicação, tom: 0 ok, 1 atenção, 2 ruim, 3 neutro)
    pub fn selo(&self) -> (&'static str, String, String, u8) {
        use core_pipeline::espectro::Veredito as V;
        let corte = self.corte_hz.map(|c| format!("{:.1} kHz", c as f32 / 1000.0));
        match self.veredito {
            V::Ok => (
                "shield-check",
                tr!("Sem perda real").into(),
                tr!("O espectro vai até o fim, como num FLAC de verdade").into(),
                0,
            ),
            V::Suspeito => (
                "shield-alert",
                tr!("Suspeito").into(),
                match corte {
                    Some(c) => trf!("Corte em {a0}: pode ter vindo de um MP3 ou AAC", a0 = c),
                    None => tr!("Algo no espectro não parece sem perda").into(),
                },
                1,
            ),
            V::ComPerdas => (
                "shield-x",
                tr!("FLAC falso").into(),
                match corte {
                    Some(c) => trf!("Corte em {a0}: é um arquivo com perdas convertido para FLAC", a0 = c),
                    None => tr!("É um arquivo com perdas convertido para FLAC").into(),
                },
                2,
            ),
            V::Indeterminado => (
                "shield",
                tr!("Sem laudo").into(),
                tr!("Curto ou silencioso demais para julgar").into(),
                3,
            ),
        }
    }
}

/// Extensões que o detector de FLAC falso olha.
pub fn verificavel(caminho: &str) -> bool {
    let ext = caminho.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "flac" | "wav" | "aiff" | "aif" | "wv" | "ape" | "alac")
}

/// Nota de qualidade de um resultado, para ordenar: sem perda acima de tudo (mais bits e mais taxa
/// primeiro; sem bits informados conta como 16/44,1), depois com perdas pelo kbps.
pub fn qualidade(r: &Resultado) -> u64 {
    if sem_perda(r) {
        let bits = if r.bits == 0 { 16 } else { r.bits.min(32) } as u64;
        let taxa = if r.taxa == 0 { 44_100 } else { r.taxa.min(768_000) } as u64;
        1_000_000_000 + bits * 1_000_000 + taxa
    } else {
        r.kbps.min(10_000) as u64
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
        let palavras: Vec<String> = crate::telas::playlists::dobrar_busca(filtro)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        (0..self.pastas.len())
            .filter(|&i| {
                if palavras.is_empty() {
                    return true;
                }
                let p = &self.pastas[i].0;
                let mut alvo = crate::telas::playlists::dobrar_busca(&p.caminho);
                for a in &p.arquivos {
                    alvo.push(' ');
                    alvo.push_str(&crate::telas::playlists::dobrar_busca(&a.caminho));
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

/// A busca de teste: diz se a rede responde, sem abrir aba.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TesteBusca {
    Nenhum,
    Andando(u32),
    Respondeu(u32),
    Vazia(u32),
}

impl TesteBusca {
    /// O token é o da busca de teste (as respostas dela continuam chegando depois do veredito).
    pub fn e_este(self, token: u32) -> bool {
        matches!(self, Self::Andando(t) | Self::Respondeu(t) | Self::Vazia(t) if t == token)
    }
}

/// Quanto a busca de teste espera pela primeira resposta.
const ESPERA_TESTE: Duration = Duration::from_secs(30);
/// Por quanto tempo o veredito da busca de teste vale (depois, abrir o diagnóstico testa de novo).
const VALIDADE_TESTE: Duration = Duration::from_secs(5 * 60);
/// Uma palavra comum em nomes de música: numa rede que funciona, volta em segundos.
const TERMO_TESTE: &str = "love";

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
    /// o cliente já contou os arquivos compartilhados nesta sessão
    pub compartilhado_lido: bool,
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
    /// retorno R9, item 15: o laudo do espectro de cada download sem perdas (`None`: analisando)
    pub laudos: HashMap<IdTransf, Option<Laudinho>>,
    /// conectar assim que o cliente subir (ligado pelo botão)
    pub conectando_desde: Option<Instant>,
    /// Pediu para sair e entrar com outra conta: o "Desconectado" do meio não conta.
    pub trocando_conta: bool,
    /// o servidor confirmou que a nossa conta existe (`None`: ainda conferindo)
    pub conta_ativa: Option<bool>,
    /// o diálogo da conta está em "criar" (e não em "já tenho conta")
    pub criando: bool,
    /// a conta acabou de ser posta: quando o servidor confirmar, uma busca de teste
    pub testar: bool,
    pub teste: TesteBusca,
    /// quando a busca de teste respondeu (o veredito envelhece: o diálogo da rede testa de novo)
    pub teste_em: Option<Instant>,
    /// as buscas da pessoa voltaram vazias depois de terem achado: as automáticas estão pausadas
    pub buscas_paradas: bool,
    /// outro programa do Soulseek aberto (visto quando a conta ou a porta falhou)
    pub outro_programa: Option<&'static str>,
    /// modo da próxima busca: rede inteira, amigos ou um usuário
    pub modo_busca: ModoBusca,
    /// campos de texto das configurações (criados com a janela)
    pub campos_cfg: Vec<(crate::telas::slsk::cfg::Texto, Entity<InputState>)>,
    /// bloco Avançado das configurações aberto
    pub ver_avancado: bool,
    pub campo_bloqueio: Entity<InputState>,
    pub campo_desejo: Entity<InputState>,
    pub assinaturas: Vec<gpui_kit::Subscription>,
    /// a última vez que o usuário mexeu no app (ausente automático)
    pub ultima_atividade: Instant,
    /// estamos ausentes porque o tempo passou (volta sozinho ao mexer)
    pub ausente_auto: bool,
    /// a aba Buscar mostra a wishlist
    pub ver_desejos: bool,
    /// token → termo dos itens da wishlist já buscados
    pub desejos_tokens: HashMap<u32, String>,
    /// minutos entre buscas da wishlist (o servidor manda)
    pub intervalo_desejos: u32,
    /// "buscar agora" pedido para este desejo: a aba abre quando o núcleo confirmar
    pub abrir_desejo: Option<String>,
    pub campos_filtro: Vec<(CampoFiltro, Entity<InputState>)>,
    pub ver_filtros: bool,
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
            compartilhado_lido: false,
            usuarios: Vec::new(),
            usuario_sel: 0,
            registro: VecDeque::new(),
            campo_busca: campo(tr!("Artista, álbum, faixa…"), window, cx),
            campo_usuario: campo(tr!("Nome do usuário"), window, cx),
            filtro: campo(tr!("Filtrar"), window, cx),
            porta: None,
            novos: HashMap::new(),
            laudos: HashMap::new(),
            conectando_desde: None,
            trocando_conta: false,
            conta_ativa: None,
            criando: false,
            testar: false,
            teste: TesteBusca::Nenhum,
            teste_em: None,
            buscas_paradas: false,
            outro_programa: None,
            modo_busca: ModoBusca::Rede,
            campos_cfg: Vec::new(),
            ver_avancado: false,
            campo_bloqueio: campo(tr!("Nome do usuário"), window, cx),
            campo_desejo: campo(tr!("O que procurar sempre (ex.: miles davis kind of blue)"), window, cx),
            assinaturas: Vec::new(),
            ultima_atividade: Instant::now(),
            ausente_auto: false,
            ver_desejos: false,
            desejos_tokens: HashMap::new(),
            intervalo_desejos: 0,
            abrir_desejo: None,
            campos_filtro: Vec::new(),
            ver_filtros: false,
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

/// Campos dos filtros avançados de uma busca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CampoFiltro {
    Incluir,
    Excluir,
    Tamanho,
    Bitrate,
    Duracao,
    Pais,
    Tipo,
}

impl CampoFiltro {
    pub const TODOS: [CampoFiltro; 7] = [
        CampoFiltro::Incluir,
        CampoFiltro::Excluir,
        CampoFiltro::Tamanho,
        CampoFiltro::Bitrate,
        CampoFiltro::Duracao,
        CampoFiltro::Pais,
        CampoFiltro::Tipo,
    ];

    pub fn rotulo(self) -> &'static str {
        match self {
            CampoFiltro::Incluir => tr!("Com"),
            CampoFiltro::Excluir => tr!("Sem"),
            CampoFiltro::Tamanho => tr!("Tamanho"),
            CampoFiltro::Bitrate => tr!("Bitrate"),
            CampoFiltro::Duracao => tr!("Duração"),
            CampoFiltro::Pais => tr!("País"),
            CampoFiltro::Tipo => tr!("Tipo"),
        }
    }

    pub fn dica(self) -> &'static str {
        match self {
            CampoFiltro::Incluir => tr!("ex.: remaster|deluxe"),
            CampoFiltro::Excluir => tr!("ex.: live|karaoke"),
            CampoFiltro::Tamanho => tr!("ex.: >20m <=50m"),
            CampoFiltro::Bitrate => tr!("ex.: >=320"),
            CampoFiltro::Duracao => tr!("ex.: >2:00"),
            CampoFiltro::Pais => tr!("ex.: XX !YY"),
            CampoFiltro::Tipo => tr!("ex.: flac !mp3"),
        }
    }

    pub fn ler(self, f: &Filtros) -> &str {
        match self {
            CampoFiltro::Incluir => &f.incluir,
            CampoFiltro::Excluir => &f.excluir,
            CampoFiltro::Tamanho => &f.tamanho,
            CampoFiltro::Bitrate => &f.bitrate,
            CampoFiltro::Duracao => &f.duracao,
            CampoFiltro::Pais => &f.pais,
            CampoFiltro::Tipo => &f.tipo,
        }
    }

    pub fn campo(self, f: &mut Filtros) -> &mut String {
        match self {
            CampoFiltro::Incluir => &mut f.incluir,
            CampoFiltro::Excluir => &mut f.excluir,
            CampoFiltro::Tamanho => &mut f.tamanho,
            CampoFiltro::Bitrate => &mut f.bitrate,
            CampoFiltro::Duracao => &mut f.duracao,
            CampoFiltro::Pais => &mut f.pais,
            CampoFiltro::Tipo => &mut f.tipo,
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
    /// o mesmo diálogo, para quem ainda não tem conta
    CriarConta,
    /// troca entre criar e entrar, com o diálogo aberto
    ModoConta(bool),
    /// por que a busca volta vazia: o que está e o que não está funcionando
    VerRede,
    /// busca de teste de novo (no diagnóstico da rede)
    TestarBusca,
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
    /// retorno R9, item 17: ordenar as pastas pela qualidade
    AlternarQualidade,
    AlternarVagaLivre,
    /// mostra ou esconde os filtros avançados
    VerFiltros,
    LimparFiltros,
    /// os filtros desta busca valem para toda busca nova (de novo: deixam de valer)
    FiltrosPadrao,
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
    /// (nível: 0 todos, 1 amigos, 2 confiáveis; índice na lista do nível)
    RemoverCompartilhada(u8, usize),
    Reescanear,
    PastaDownloads,
    AbrirPastaDownloads,
    /// opções das configurações (R3.8)
    Cfg(crate::telas::slsk::cfg::AcaoCfg),
    // wishlist
    VerDesejos,
    /// vai à aba Buscar já mostrando a wishlist
    AbrirWishlist,
    /// o termo do campo da wishlist
    AdicionarDesejo,
    /// o termo da busca aberta neste índice
    GuardarBusca(usize),
    RemoverDesejo(String),
    BuscarDesejo(String),
}

/// Limites de velocidade oferecidos (KiB/s; 0: sem limite).
pub const LIMITES: [(u32, &str); 5] = [
    (0, "Sem limite"),
    (256, "256 KiB/s"),
    (1024, "1 MiB/s"),
    (4096, "4 MiB/s"),
    (10240, "10 MiB/s"),
];
pub const VAGAS: [u32; 5] = [1, 2, 3, 5, 10];

/// Tamanho para ler ("4,2 MB").
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = if n >= 1e9 {
        (n / 1e9, tr!("GB"))
    } else if n >= 1e6 {
        (n / 1e6, tr!("MB"))
    } else if n >= 1e3 {
        (n / 1e3, "kB")
    } else {
        return format!("{} B", n as u64);
    };
    let s = if v >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    format!("{} {u}", s.replace('.', i18n::virgula()))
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
                trf!("Na fila · {l}º lugar", l = l)
            } else if envio {
                tr!("Na fila").into()
            } else {
                tr!("Na fila do outro lado").into()
            }
        }
        EstadoTransf::Pedindo => {
            if envio {
                tr!("Conectando…").into()
            } else {
                tr!("Pedindo…").into()
            }
        }
        EstadoTransf::Transferindo => {
            let falta = t.tamanho.saturating_sub(t.feito);
            let eta = if t.velocidade > 0 {
                trf!(" · faltam {a0}", a0 = restante(falta / t.velocidade.max(1)))
            } else {
                String::new()
            };
            trf!(
                "{a0} de {a1} · {a2}{eta}",
                a0 = bytes(t.feito),
                a1 = bytes(t.tamanho),
                a2 = velocidade(t.velocidade),
                eta = eta
            )
        }
        EstadoTransf::Pausada => tr!("Pausado").into(),
        EstadoTransf::Concluida => {
            let media = t.tamanho.checked_div(t.segundos).unwrap_or(0);
            if media > 0 {
                trf!(
                    "Concluído · {a0} · média {a1}",
                    a0 = bytes(t.tamanho),
                    a1 = velocidade(media)
                )
            } else {
                trf!("Concluído · {a0}", a0 = bytes(t.tamanho))
            }
        }
        EstadoTransf::Falhou(f) => f.texto(),
    }
}

/// Texto do estado da conexão para o cabeçalho.
///
/// Só diz que a conta está pronta depois de o servidor aceitar o login e confirmar que ela existe
/// (`conta`: resposta ao WatchUser do próprio nome).
pub fn texto_conexao(e: &Estado, conta: Option<bool>) -> (String, Tom) {
    match e {
        Estado::Desconectado => (tr!("Desconectado").into(), Tom::Neutro),
        Estado::Conectando => (tr!("Conectando…").into(), Tom::Andando),
        Estado::Conectado { usuario, .. } => match conta {
            Some(true) => (trf!("{usuario} · Conta ativa na rede ✓", usuario = usuario), Tom::Bom),
            Some(false) => (
                trf!(
                    "O servidor não confirmou a conta {usuario}: saia e entre de novo, ou escolha outro nome",
                    usuario = usuario
                ),
                Tom::Ruim,
            ),
            None => (trf!("Conferindo a conta {usuario}…", usuario = usuario), Tom::Andando),
        },
        Estado::Esperando {
            segundos,
            motivo: MotivoEspera::SemResposta,
        } => (
            trf!(
                "O servidor não respondeu: tentando de novo em {segundos} s",
                segundos = segundos
            ),
            Tom::Andando,
        ),
        Estado::Esperando { segundos, motivo } => (
            trf!(
                "Caiu ({motivo}); tenta de novo em {segundos} s",
                motivo = motivo,
                segundos = segundos
            ),
            Tom::Andando,
        ),
        Estado::Recusado { motivo } if orientacao_login(motivo).is_some() => {
            (orientacao_login(motivo).unwrap_or_default(), Tom::Ruim)
        }
        Estado::Recusado { motivo } => (trf!("Recusado: {a0}", a0 = motivo_login(motivo)), Tom::Ruim),
        Estado::Substituido => (tr!("Sua conta entrou em outro lugar").into(), Tom::Ruim),
        Estado::SemPorta { erro } => (trf!("Sem porta livre: {erro}", erro = erro), Tom::Ruim),
    }
}

/// Recusas que pedem uma ação de quem está entrando: o texto inteiro já diz o que fazer.
fn orientacao_login(m: &str) -> Option<String> {
    match m {
        // no Soulseek o primeiro login cria a conta; senha errada quer dizer que o nome já existe
        "INVALIDPASS" => Some(tr!("Esse nome já tem dono: escolha outro, ou digite a senha dessa conta").into()),
        "INVALIDUSERNAME" => Some(tr!("Nome inválido: só letras e números, até 30").into()),
        _ => None,
    }
}

/// O motivo de recusa do servidor em português.
pub fn motivo_login(m: &str) -> String {
    if let Some(o) = orientacao_login(m) {
        return o;
    }
    match m {
        "INVALIDVERSION" => tr!("versão do cliente recusada").into(),
        "SVRFULL" => tr!("servidor cheio").into(),
        "SVRPRIVATE" => tr!("servidor só para contas registradas").into(),
        outro => outro.to_lowercase(),
    }
}

/// A conta entrou em outro programa: qual, quando dá para saber, e o que fazer.
pub fn aviso_substituido(outro: Option<&str>) -> String {
    match outro {
        Some(p) => trf!(
            "Sua conta do Soulseek entrou em outro lugar, e o {programa} está aberto neste computador. Feche-o e conecte de novo: cada conta fica em um programa por vez.",
            programa = p
        ),
        None => tr!(
            "Sua conta do Soulseek entrou em outro programa ou computador, e esta sessão saiu: cada conta fica em um lugar por vez."
        )
        .into(),
    }
}

pub fn aviso_sem_porta(outro: Option<&str>, erro: &str) -> String {
    match outro {
        Some(p) => trf!(
            "As portas do Soulseek estão ocupadas, e o {programa} está aberto. Feche-o e conecte de novo, ou troque a faixa de portas nas configurações.",
            programa = p
        ),
        None => trf!("Nenhuma porta livre para o Soulseek: {erro}", erro = erro),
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
        let c = self.motor.config().soulseek.clone();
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
                cx.tarefa(async move |this, cx| {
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
            Err(e) => self.avisar(trf!("Não deu para ligar o Soulseek: {e}", e = e), true),
        }
    }

    fn slsk_evento(&mut self, e: Evento, cx: &mut Context<Self>) {
        let Some(e) = self.social_evento(e) else { return };
        match e {
            Evento::Estado(s) => {
                tracing::info!("soulseek: {}", engine::trilha::nome_da_acao(&s));
                // a saída da conta de antes não é notícia: a entrada da nova vem logo atrás
                if std::mem::take(&mut self.slsk.trocando_conta) && matches!(s, Estado::Desconectado) {
                    return;
                }
                let antes = self.slsk.conectado();
                match &s {
                    Estado::Conectado { usuario, .. } if !antes => {
                        self.avisar(trf!("Conectado ao Soulseek como {usuario}", usuario = usuario), false);
                        self.tocar_som(Som::Pareado);
                        self.slsk.conectando_desde = None;
                    }
                    Estado::Recusado { motivo } => {
                        let m = motivo_login(motivo);
                        self.avisar(trf!("O Soulseek recusou a entrada: {m}", m = m), true);
                        self.tocar_som(Som::Erro);
                        self.slsk.conectando_desde = None;
                    }
                    Estado::Substituido => {
                        self.slsk.outro_programa = crate::sistema::outro_soulseek();
                        self.avisar(aviso_substituido(self.slsk.outro_programa), true);
                        self.tocar_som(Som::Atencao);
                    }
                    Estado::SemPorta { erro } => {
                        self.slsk.outro_programa = crate::sistema::outro_soulseek();
                        self.avisar(aviso_sem_porta(self.slsk.outro_programa, erro), true);
                        self.tocar_som(Som::Erro);
                    }
                    _ => {}
                }
                if !matches!(s, Estado::Conectado { .. }) || !antes {
                    self.slsk.conta_ativa = None;
                }
                self.slsk.estado = s;
            }
            Evento::Conta { ativa } => {
                if self.slsk.conta_ativa != Some(ativa) {
                    if ativa {
                        self.avisar(tr!("Conta ativa na rede ✓"), false);
                    } else {
                        self.avisar(
                            tr!("O servidor aceitou a entrada, mas não confirmou a conta: as buscas podem voltar vazias."),
                            true,
                        );
                        self.tocar_som(Som::Erro);
                    }
                }
                self.slsk.conta_ativa = Some(ativa);
                if ativa && std::mem::take(&mut self.slsk.testar) {
                    self.testar_busca(cx);
                }
            }
            Evento::Porta(r) => self.slsk.porta = Some(r),
            Evento::BuscaIniciada { token, .. } if self.slsk.teste.e_este(token) => {}
            // as da esteira aparecem nos Downloads e no progresso dela, não aqui
            Evento::BuscaIniciada { auto: true, .. } => {}
            Evento::BuscaIniciada { token, termo, modo, .. } => {
                if !self.slsk.buscas.iter().any(|b| b.token == token) {
                    let nova = self.nova_busca(token, termo.limpo, modo);
                    self.slsk.buscas.push(nova);
                }
            }
            Evento::Resultados { token, .. } if self.slsk.teste.e_este(token) => {
                if matches!(self.slsk.teste, TesteBusca::Andando(_)) {
                    self.avisar(tr!("Busca testada: a rede do Soulseek está respondendo ✓"), false);
                }
                self.slsk.teste = TesteBusca::Respondeu(token);
                self.slsk.teste_em = Some(Instant::now());
                self.guia_rede_respondeu();
            }
            Evento::Resultados { token, resultados, .. } => {
                if !self.slsk.buscas.iter().any(|b| b.token == token)
                    && let Some(termo) = self.slsk.desejos_tokens.get(&token).cloned()
                {
                    let nova = self.nova_busca(token, termo, Modo::Desejo);
                    self.slsk.buscas.push(nova);
                }
                if let Some(b) = self.slsk.buscas.iter_mut().find(|b| b.token == token) {
                    b.usuarios += 1;
                    b.resultados.extend(resultados);
                }
                self.guia_rede_respondeu();
            }
            Evento::BuscaFalhou { token, motivo } => {
                if let Some(b) = self.slsk.buscas.iter_mut().find(|b| b.token == token) {
                    b.falhou = Some(motivo);
                }
            }
            Evento::Config(c) => {
                if let Err(e) = self.motor.soulseek_config_do_cliente(*c) {
                    self.avisar(trf!("Não deu para gravar a configuração do Soulseek: {e}", e = e), true);
                }
            }
            Evento::Compartilhamento {
                escaneando,
                pastas,
                arquivos,
            } => {
                self.slsk.compartilhado = (escaneando, pastas, arquivos);
                self.slsk.compartilhado_lido |= !escaneando;
                self.guia_conferir();
            }
            Evento::Envio(t) => {
                if !self.slsk.envios.contains_key(&t.id) {
                    self.slsk.novos.insert(t.id, Instant::now());
                    if self.motor.config().soulseek.notificacoes.envio_na_fila && t.estado.na_fila() {
                        let nome = t.caminho.rsplit('\\').next().unwrap_or(&t.caminho).to_owned();
                        self.notificar_windows(&trf!("{a0} pediu um arquivo seu", a0 = t.usuario), &nome, "envios");
                        self.som_slsk(Som::Enviado);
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
            Evento::DownloadConcluido {
                id, caminho, arquivo, ..
            } => {
                self.slsk.novos.insert(id, Instant::now());
                self.guia.chegou = Some(Instant::now());
                self.verificar_download(id, arquivo, cx);
                if self.motor.config().soulseek.notificacoes.arquivo_baixado {
                    let nome = caminho.rsplit('\\').next().unwrap_or(&caminho).to_owned();
                    self.avisar(trf!("Baixado: {nome}", nome = nome), false);
                    self.notificar_windows(tr!("Download concluído"), &nome, "downloads");
                    self.som_slsk(Som::Chegou);
                }
            }
            Evento::PastaConcluida { pasta, .. } => {
                if self.motor.config().soulseek.notificacoes.pasta_baixada {
                    let nome = pasta
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.avisar(trf!("Pasta baixada: {nome}", nome = nome), false);
                    self.notificar_windows(tr!("Pasta baixada"), &nome, "downloads");
                    self.som_slsk(Som::Chegou);
                }
            }
            Evento::PastaRecebida { pasta, arquivos, .. } => {
                let nome = pasta.rsplit('\\').next().unwrap_or(&pasta).to_owned();
                self.avisar(
                    trf!(
                        "{nome}: {a0} na fila",
                        nome = nome,
                        a0 = plural(arquivos, tr!("arquivo"), tr!("arquivos"))
                    ),
                    false,
                );
            }
            Evento::PastaFalhou { pasta, motivo, .. } => {
                let nome = pasta.rsplit('\\').next().unwrap_or(&pasta).to_owned();
                self.avisar(
                    trf!("Não deu para baixar {nome}: {motivo}", nome = nome, motivo = motivo),
                    true,
                );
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
                        let formato = gpui_kit::ImageFormat::from_mime_type(match image::guess_format(&b).ok()? {
                            image::ImageFormat::Png => "image/png",
                            image::ImageFormat::Jpeg => "image/jpeg",
                            image::ImageFormat::Gif => "image/gif",
                            image::ImageFormat::WebP => "image/webp",
                            image::ImageFormat::Bmp => "image/bmp",
                            _ => return None,
                        })?;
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
            Evento::IntervaloDesejos(m) => self.slsk.intervalo_desejos = m,
            Evento::BuscasPararam { .. } => {
                self.slsk.buscas_paradas = true;
                self.avisar(
                    tr!("O Soulseek parou de responder às suas buscas. Pausei as buscas automáticas para a conta não piorar."),
                    true,
                );
            }
            Evento::BuscasVoltaram => {
                self.slsk.buscas_paradas = false;
                self.avisar(
                    tr!("As buscas voltaram a achar resultados. As automáticas seguem."),
                    false,
                );
            }
            Evento::DesejoBuscado { termo, token } => {
                if self.slsk.abrir_desejo.as_deref() == Some(termo.as_str()) {
                    self.slsk.abrir_desejo = None;
                    let i = match self.slsk.buscas.iter().position(|b| b.token == token) {
                        Some(i) => {
                            self.slsk.buscas[i].inicio = Instant::now();
                            i
                        }
                        None => {
                            let nova = self.nova_busca(token, termo.clone(), Modo::Desejo);
                            self.slsk.buscas.push(nova);
                            self.slsk.buscas.len() - 1
                        }
                    };
                    self.slsk.busca_sel = i;
                    self.slsk.ver_desejos = false;
                }
                self.slsk.desejos_tokens.insert(token, termo);
            }
            Evento::DesejoEncontrado { termo, quantos }
                if quantos > 0 && self.motor.config().soulseek.notificacoes.desejo_encontrado =>
            {
                let quanto = plural(quantos, tr!("resultado novo"), tr!("resultados novos"));
                let texto = trf!("Wishlist: {quanto} para “{termo}”", quanto = quanto, termo = termo);
                self.notificar_desejo(texto.clone(), &termo);
                self.avisar(texto, false);
                self.notificar_windows(
                    tr!("Wishlist encontrou algo"),
                    &trf!("{quanto} para “{termo}”", quanto = quanto, termo = termo),
                    &format!("desejo:{termo}"),
                );
                self.som_slsk(Som::Atencao);
            }
            // os do lado social já foram tratados em `social_evento`
            _ => {}
        }
    }

    /// Termo do campo de busca, aparado.
    fn termo_digitado(&self, cx: &Context<Self>) -> String {
        self.slsk.campo_busca.read(cx).value().trim().to_owned()
    }

    /// Som de aviso do Soulseek, se os sons de aviso estão ligados nas opções dele.
    /// Retorno R9, item 15: o detector de FLAC falso em cada download sem perdas que termina (o mesmo
    /// da esteira; desligado junto com "Procurar FLAC falso"). FLAC falso avisa; o resto fica no selo.
    fn verificar_download(&mut self, id: IdTransf, arquivo: PathBuf, cx: &mut Context<Self>) {
        if !self.motor.config().esteira.flac_falso || !verificavel(&arquivo.to_string_lossy()) {
            return;
        }
        self.slsk.laudos.insert(id, None);
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let alvo = arquivo.clone();
            let l = cx
                .background_executor()
                .rodar(async move {
                    let nunca = std::sync::atomic::AtomicBool::new(false);
                    motor.conferir_arquivo(&alvo, false, &nunca)
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                let Some(l) = l.as_ref().map(Laudinho::do_registro) else {
                    me.slsk.laudos.remove(&id); // já saiu dali
                    return;
                };
                me.slsk.laudos.insert(id, Some(l));
                if l.veredito == core_pipeline::espectro::Veredito::ComPerdas {
                    let nome = arquivo
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let (_, _, porque, _) = l.selo();
                    let texto = trf!("FLAC falso: {nome}. {a0}", nome = nome, a0 = porque);
                    me.notificar_fim(&texto, Tela::Verificador, true);
                    me.mostrar_aviso(texto, None, true);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn som_slsk(&mut self, s: Som) {
        if self.motor.config().soulseek.notificacoes.som {
            self.tocar_som(s);
        }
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
            AcaoSlsk::Entrar => {
                self.slsk.criando = false;
                self.abrir_dialogo_servico(Dialogo::Soulseek, window, cx);
            }
            AcaoSlsk::CriarConta => {
                self.slsk.criando = true;
                self.abrir_dialogo_servico(Dialogo::Soulseek, window, cx);
            }
            AcaoSlsk::ModoConta(criar) => {
                self.slsk.criando = *criar;
                self.dialogos.recado = None;
            }
            AcaoSlsk::VerRede => {
                // um "a rede respondeu" de horas atrás não diz nada de agora
                if self.slsk.teste_em.is_none_or(|t| t.elapsed() > VALIDADE_TESTE) {
                    self.testar_busca(cx);
                }
                self.abrir_rede_slsk();
            }
            AcaoSlsk::TestarBusca => self.testar_busca(cx),
            AcaoSlsk::Conectar => {
                let c = self.motor.config().soulseek.clone();
                if c.usuario.trim().is_empty() || !self.motor.soulseek_tem_senha() {
                    self.slsk.criando = false;
                    self.abrir_dialogo_servico(Dialogo::Soulseek, window, cx);
                    return;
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
                        self.avisar(tr!("Saiu do Soulseek. A senha foi apagada deste computador."), false);
                        self.tocar_som(Som::Enviado);
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            AcaoSlsk::Buscar => {
                let termo = self.termo_digitado(cx);
                if termo.chars().count() < self.motor.config().soulseek.busca.min_caracteres.max(1) as usize {
                    self.recusar(tr!("Digite um pouco mais para buscar."));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                if !self.slsk.conectado() {
                    self.recusar(tr!("Conecte ao Soulseek para buscar."));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let modo = match self.slsk.modo_busca {
                    ModoBusca::Rede => Modo::Global,
                    ModoBusca::Amigos => Modo::Amigos,
                    ModoBusca::Usuario => {
                        let u = self.slsk.campo_usuario.read(cx).value().trim().to_owned();
                        if u.is_empty() {
                            self.recusar(tr!("Escreva o nome do usuário no campo ao lado."));
                            self.tocar_som(Som::Atencao);
                            return;
                        }
                        Modo::Usuario(u)
                    }
                };
                if let Some(token) = self.motor.soulseek_buscar(&termo, modo.clone()) {
                    // a aba aparece já (o evento de início só confirma)
                    let nova = self.nova_busca(token, termo.clone(), modo);
                    self.slsk.buscas.push(nova);
                    self.slsk.ver_desejos = false;
                    self.slsk.busca_sel = self.slsk.buscas.len() - 1;
                    self.carregar_filtros(window, cx);
                    self.slsk.campo_busca.update(cx, |s, cx| s.set_value("", window, cx));
                    self.slsk.filtro.update(cx, |s, cx| s.set_value("", window, cx));
                    self.tocar_som(Som::Enviado);
                }
            }
            AcaoSlsk::BuscarTermo(t) => {
                let t = t.clone();
                self.slsk.campo_busca.update(cx, |s, cx| s.set_value(t, window, cx));
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Buscar), window, cx);
            }
            AcaoSlsk::BuscarNoUsuario(u) => {
                let u = u.clone();
                self.slsk.modo_busca = ModoBusca::Usuario;
                self.slsk.campo_usuario.update(cx, |s, cx| s.set_value(u, window, cx));
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Aba(Aba::Buscar)), window, cx);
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
                    self.carregar_filtros(window, cx);
                }
            }
            AcaoSlsk::VerFiltros => {
                self.slsk.ver_filtros = !self.slsk.ver_filtros;
                self.carregar_filtros(window, cx);
                if self.slsk.ver_filtros
                    && let Some((_, e)) = self.slsk.campos_filtro.first().cloned()
                {
                    e.update(cx, |s, cx| s.focus(window, cx));
                }
            }
            AcaoSlsk::LimparFiltros => {
                if let Some(b) = self.slsk.buscas.get_mut(self.slsk.busca_sel) {
                    b.filtros = Filtros::default();
                }
                self.carregar_filtros(window, cx);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::FiltrosPadrao => {
                let Some(f) = self.slsk.buscas.get(self.slsk.busca_sel).map(|b| b.filtros.clone()) else {
                    return;
                };
                let c = self.motor.config().soulseek.busca.clone();
                let ja = c.filtros_ligados && c.filtros_padrao == f;
                self.slsk_cfg(|c| {
                    c.busca.filtros_ligados = !ja && f.ativos() > 0;
                    c.busca.filtros_padrao = if ja { Filtros::default() } else { f };
                });
                self.avisar(
                    if ja {
                        tr!("Buscas novas começam sem filtros")
                    } else {
                        tr!("Estes filtros valem para toda busca nova")
                    },
                    false,
                );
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
            AcaoSlsk::AlternarQualidade => {
                if let Some(b) = self.slsk.buscas.get_mut(self.slsk.busca_sel) {
                    b.rapidos.por_qualidade = !b.rapidos.por_qualidade;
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
                self.avisar(trf!("Na fila: {a0}", a0 = r.nome()), false);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::BaixarPastaResultado(u, p) => {
                // os arquivos dessa pasta que vieram na busca já entram na fila; o resto chega com a
                // resposta do outro lado (se ela vier)
                let conhecidos: Vec<_> = self
                    .slsk
                    .buscas
                    .iter()
                    .flat_map(|b| b.resultados.iter())
                    .filter(|r| r.usuario == *u && r.pasta() == p.as_str())
                    .map(|r| (r.caminho.clone(), r.tamanho, atributos(r)))
                    .collect();
                let n = conhecidos.len();
                self.motor.soulseek_pedir(Pedido::BaixarPasta {
                    usuario: u.clone(),
                    pasta: p.clone(),
                    destino: None,
                    conhecidos,
                });
                let nome = p.rsplit('\\').next().unwrap_or(p);
                if n > 0 {
                    self.avisar(trf!("Baixando {nome} de {u}", nome = nome, u = u), false);
                } else {
                    self.avisar(trf!("Pedindo a pasta {nome} a {u}…", nome = nome, u = u), false);
                }
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::Navegar(u) => {
                self.slsk_abrir_usuario(u.clone());
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Aba(Aba::Usuarios)), window, cx);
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
                self.avisar(trf!("Na fila: {a0}", a0 = arq.caminho), false);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::BaixarPastaUsuario(p) => {
                let Some(u) = self.slsk.usuarios.get(self.slsk.usuario_sel) else {
                    return;
                };
                let Some(Ok(l)) = &u.lista else { return };
                let Some((pasta, _)) = l.pastas.get(*p) else { return };
                // a lista do usuário já diz todos os arquivos: vão para a fila na hora
                let conhecidos: Vec<_> = pasta
                    .arquivos
                    .iter()
                    .map(|a| {
                        (
                            format!("{}\\{}", pasta.caminho, a.caminho),
                            a.tamanho,
                            a.atributos.clone(),
                        )
                    })
                    .collect();
                let (usuario, caminho) = (u.nome.clone(), pasta.caminho.clone());
                self.motor.soulseek_pedir(Pedido::BaixarPasta {
                    usuario: usuario.clone(),
                    pasta: caminho.clone(),
                    destino: None,
                    conhecidos,
                });
                let nome = caminho.rsplit('\\').next().unwrap_or(&caminho).to_owned();
                self.avisar(
                    trf!("Baixando {nome} de {usuario}", nome = nome, usuario = usuario),
                    false,
                );
                self.tocar_som(Som::Enviado);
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
                    prompt: Some(tr!("Compartilhar no Soulseek").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let Ok(Ok(Some(pastas))) = rx.await else { return };
                    let _ = this.update(cx, |me, cx| {
                        me.slsk_cfg(|c| {
                            for p in pastas {
                                let t = &mut c.transferencias;
                                if t.compartilhadas
                                    .iter()
                                    .chain(&t.so_amigos)
                                    .chain(&t.de_confianca)
                                    .any(|x| x.caminho == p)
                                {
                                    continue;
                                }
                                let nome = p
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| tr!("Compartilhada").into());
                                t.compartilhadas
                                    .push(engine::soulseek::cliente::config::Pasta { nome, caminho: p });
                            }
                        });
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoSlsk::RemoverCompartilhada(n, i) => self.slsk_cfg(|c| {
                let t = &mut c.transferencias;
                let l = match n {
                    1 => &mut t.so_amigos,
                    2 => &mut t.de_confianca,
                    _ => &mut t.compartilhadas,
                };
                if *i < l.len() {
                    l.remove(*i);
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
                    prompt: Some(tr!("Pasta dos downloads").into()),
                });
                cx.tarefa(async move |this, cx| {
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
                crate::telas::config::abrir_no_sistema(&p);
            }
            AcaoSlsk::Cfg(c) => self.executar_cfg(c, window, cx),
            AcaoSlsk::VerDesejos => {
                self.slsk.ver_desejos = !self.slsk.ver_desejos;
                self.mola("slsk_entrada", || crate::mola::Mola::de("smooth", 0.0))
                    .saltar_para(0.0);
                self.alvo("slsk_entrada", "smooth", 1.0);
                if self.slsk.ver_desejos {
                    let f = self.slsk.campo_desejo.clone();
                    f.update(cx, |s, cx| s.focus(window, cx));
                }
            }
            AcaoSlsk::AbrirWishlist => {
                self.ir(Tela::Soulseek);
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Aba(Aba::Buscar)), window, cx);
                self.slsk.ver_desejos = false;
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::VerDesejos), window, cx);
            }
            AcaoSlsk::AdicionarDesejo => {
                let termo = self.slsk.campo_desejo.read(cx).value().trim().to_owned();
                if termo.is_empty() {
                    return;
                }
                self.slsk.campo_desejo.update(cx, |s, cx| s.set_value("", window, cx));
                self.adicionar_desejo(termo);
            }
            AcaoSlsk::GuardarBusca(i) => {
                let Some(b) = self.slsk.buscas.get(*i) else { return };
                let termo = b.termo.clone();
                if self
                    .motor
                    .config()
                    .soulseek
                    .busca
                    .desejos
                    .iter()
                    .any(|d| d.termo == termo)
                {
                    self.executar(&crate::app::Acao::Slsk(AcaoSlsk::RemoverDesejo(termo)), window, cx);
                } else {
                    self.adicionar_desejo(termo);
                }
            }
            AcaoSlsk::RemoverDesejo(t) => {
                self.motor.soulseek_pedir(Pedido::RemoverDesejo { termo: t.clone() });
                self.avisar(trf!("“{t}” saiu da wishlist", t = t), false);
                self.tocar_som(Som::Enviado);
            }
            AcaoSlsk::BuscarDesejo(t) => {
                if !self.slsk.conectado() {
                    self.recusar(tr!("Conecte ao Soulseek para buscar."));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                self.slsk.abrir_desejo = Some(t.clone());
                self.motor.soulseek_pedir(Pedido::BuscarDesejo { termo: t.clone() });
                self.tocar_som(Som::Enviado);
            }
        }
        cx.notify();
    }

    /// Aba nova de busca, já com os filtros padrão (se ligados).
    fn nova_busca(&self, token: u32, termo: String, modo: Modo) -> Busca {
        let mut b = Busca::nova(token, termo, modo);
        let c = self.motor.config().soulseek.busca.clone();
        if c.filtros_ligados {
            b.filtros = c.filtros_padrao;
        }
        b
    }

    /// Põe os filtros da busca aberta nos campos.
    fn carregar_filtros(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let f = self
            .slsk
            .buscas
            .get(self.slsk.busca_sel)
            .map(|b| b.filtros.clone())
            .unwrap_or_default();
        for (c, e) in self.slsk.campos_filtro.clone() {
            let valor = c.ler(&f).to_owned();
            if e.read(cx).value() != valor.as_str() {
                e.update(cx, |s, cx| s.set_value(valor, window, cx));
            }
        }
    }

    fn adicionar_desejo(&mut self, termo: String) {
        if self
            .motor
            .config()
            .soulseek
            .busca
            .desejos
            .iter()
            .any(|d| d.termo == termo)
        {
            self.avisar(trf!("“{termo}” já está na wishlist", termo = termo), false);
            return;
        }
        self.motor
            .soulseek_pedir(Pedido::AdicionarDesejo { termo: termo.clone() });
        self.avisar(
            trf!(
                "“{termo}” entrou na wishlist: buscado sozinho de tempos em tempos",
                termo = termo
            ),
            false,
        );
        self.tocar_som(Som::Pareado);
    }

    /// Muda a configuração do Soulseek (arquivo e cliente) com o som de liga/desliga.
    fn slsk_cfg(&mut self, f: impl FnOnce(&mut engine::soulseek::ConfigSoulseek)) {
        match self.motor.soulseek_mudar(f) {
            Ok(()) => self.tocar_som(Som::Chegou),
            Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
        }
    }

    /// Onde os downloads caem (a pasta configurada, ou a padrão).
    pub fn slsk_pasta_downloads(&self) -> PathBuf {
        let p = self.motor.config().soulseek.transferencias.pasta_downloads.clone();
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

    /// Uma busca silenciosa por uma palavra comum; sem nenhuma resposta, abre o diagnóstico da rede.
    pub fn testar_busca(&mut self, cx: &mut Context<Self>) {
        if !self.slsk.conectado() || matches!(self.slsk.teste, TesteBusca::Andando(_)) {
            return;
        }
        let Some(token) = self.motor.soulseek_buscar_teste(TERMO_TESTE) else {
            return;
        };
        self.slsk.teste = TesteBusca::Andando(token);
        cx.tarefa(async move |this, cx| {
            cx.background_executor().timer(ESPERA_TESTE).await;
            let _ = this.update(cx, |me, cx| {
                // respondeu, ou já é outro teste
                if me.slsk.teste != TesteBusca::Andando(token) {
                    return;
                }
                // a conexão caiu no meio: não diz nada da busca
                if !me.slsk.conectado() {
                    me.slsk.teste = TesteBusca::Nenhum;
                    return;
                }
                me.slsk.teste = TesteBusca::Vazia(token);
                // não atropela um diálogo aberto
                if me.dialogos.dialogo.is_none() {
                    me.abrir_rede_slsk();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn abrir_rede_slsk(&mut self) {
        self.slsk.outro_programa = crate::sistema::outro_soulseek();
        self.abrir_dialogo_simples(Dialogo::RedeSoulseek);
    }

    /// Entrar no Soulseek pelo diálogo (usuário e senha).
    pub fn confirmar_soulseek(&mut self, usuario: String, senha: String) {
        if usuario.is_empty() || senha.is_empty() {
            self.dialogos.recado = Some(Recado::Erro(tr!("Preencha o usuário e a senha.").into()));
            self.tocar_som(Som::Atencao);
            return;
        }
        if usuario.chars().count() > 30 || usuario.starts_with(' ') || usuario.ends_with(' ') {
            self.dialogos.recado = Some(Recado::Erro(
                tr!("O nome de usuário tem até 30 letras, sem espaço nas pontas.").into(),
            ));
            self.tocar_som(Som::Atencao);
            return;
        }
        let antes = self.motor.config().soulseek.usuario.clone();
        let r = self.motor.soulseek_senha(&senha).and_then(|_| {
            self.motor.soulseek_mudar(|c| {
                c.usuario = usuario.clone();
                c.ligado = true;
            })
        });
        if let Err(e) = r {
            self.dialogos.recado = Some(Recado::Erro(trf!("Não deu para gravar: {e}", e = e)));
            return;
        }
        self.guia_trocou_conta(&antes, &usuario);
        self.dialogos.recado = None;
        self.dialogos.dialogo_fechando = true;
        self.alvo("dialogo", "smooth", 0.0);
        if self.aparencia.reduzido {
            self.dialogos.dialogo = None;
        }
        self.slsk.testar = true;
        self.slsk.teste = TesteBusca::Nenhum;
        self.slsk.estado = Estado::Conectando;
        self.slsk.conectando_desde = Some(Instant::now());
        // com o cliente de pé, sai e entra com a conta nova, já nesta ordem: esperar o diálogo fechar perdia a vez
        // para o "Desconectado" da saída, e a pessoa ficava fora da rede sem aviso. Sem ele, quem liga e conecta
        // é o `slsk_tique`.
        if self.slsk.rx.is_some() {
            self.motor.soulseek_pedir(Pedido::Desconectar);
            self.motor.soulseek_conectar();
            self.slsk.trocando_conta = true;
        }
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
            "enter" if b => self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Buscar), window, cx),
            "enter" if u && self.slsk.aba == Aba::Usuarios => {
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::AbrirUsuario), window, cx)
            }
            "enter" if u => self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Buscar), window, cx),
            "escape" => window.focus(&self.foco, cx),
            _ => {}
        }
        true
    }

    /// Chamado a cada meio segundo: limpa os brilhos velhos; conecta depois de entrar pelo diálogo.
    pub fn slsk_tique(&mut self, cx: &mut Context<Self>) -> bool {
        let antes = self.slsk.novos.len();
        self.slsk.novos.retain(|_, t| t.elapsed() < Duration::from_secs(3));
        let mut mudou = antes != self.slsk.novos.len() || self.slsk_ausente_auto();
        if self.dialogos.dialogo.is_none()
            && self.slsk.conectando_desde.is_some()
            && matches!(self.slsk.estado, Estado::Conectando)
            && self.slsk.rx.is_none()
        {
            self.slsk_ligar(cx);
            self.motor.soulseek_conectar();
            mudou = true;
        }
        mudou
    }

    /// Dados de exemplo para capturas da tela (`--abrir soulseek…`), sem rede.
    #[cfg(feature = "bancada")]
    pub fn slsk_demo(&mut self, qual: &str) {
        use engine::soulseek::cliente::Arquivo;
        use engine::soulseek::cliente::transferencia::Falha;
        self.slsk.estado = Estado::Conectado {
            usuario: "ouvinte_exemplo".into(),
            ip: std::net::Ipv4Addr::new(192, 0, 2, 1),
            porta: 2234,
            mensagem_do_dia: String::new(),
        };
        self.slsk.conta_ativa = Some(true);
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
                pais: tr!("BR").into(),
            }
        };
        let mut rs = Vec::new();
        let faixas = [
            tr!("01 Abertura.flac"),
            tr!("02 Céu de Inverno.flac"),
            tr!("03 Ruas Molhadas.flac"),
            tr!("04 Distância.flac"),
            tr!("05 Farol.flac"),
        ];
        for (i, f) in faixas.iter().enumerate() {
            rs.push(r(
                "discoteca_azul",
                &trf!("Música\\Banda Exemplo\\2019 - Disco Exemplo\\{f}", f = f),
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
                &trf!("share\\Banda Exemplo - Disco Exemplo (2019) [FLAC]\\{f}", f = f),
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
                &trf!(
                    "mp3\\Banda Exemplo\\Disco Exemplo\\{a0}",
                    a0 = f.replace(".flac", ".mp3")
                ),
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
        let mut b1 = Busca::nova(1, tr!("banda exemplo disco exemplo").into(), Modo::Global);
        b1.usuarios = 3;
        b1.resultados = rs;
        b1.inicio = Instant::now() - Duration::from_secs(4);
        self.slsk.buscas = vec![b1, Busca::nova(2, tr!("trilha sonora").into(), Modo::Global)];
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
        let base = tr!("Música\\Banda Exemplo\\2019 - Disco Exemplo\\");
        self.slsk.downloads = [
            tr(
                1,
                "discoteca_azul",
                &trf!("{base}01 Abertura.flac", base = base),
                38_000_000,
                38_000_000,
                0,
                EstadoTransf::Concluida,
            ),
            tr(
                2,
                "discoteca_azul",
                &trf!("{base}02 Céu de Inverno.flac", base = base),
                41_100_000,
                26_500_000,
                4_650_000,
                EstadoTransf::Transferindo,
            ),
            tr(
                3,
                "discoteca_azul",
                &trf!("{base}03 Ruas Molhadas.flac", base = base),
                44_200_000,
                0,
                0,
                EstadoTransf::NaFila {
                    prioridade: Default::default(),
                    lugar: None,
                },
            ),
            tr(
                4,
                "mp3_do_bairro",
                "mp3\\Outra Banda\\Single\\01 Single.mp3",
                9_000_000,
                0,
                0,
                EstadoTransf::NaFila {
                    prioridade: Default::default(),
                    lugar: Some(7),
                },
            ),
            tr(
                5,
                "vinil_e_cafe",
                "share\\Coletânea\\05 Faixa Rara.flac",
                31_000_000,
                4_000_000,
                0,
                EstadoTransf::Pausada,
            ),
            tr(
                6,
                "sumido",
                "musicas\\Ao Vivo\\09 Bis.flac",
                52_000_000,
                0,
                0,
                EstadoTransf::Falhou(Falha::UsuarioSaiu),
            ),
        ]
        .into_iter()
        .map(|t| (t.id, t))
        .collect();
        self.slsk.envios = [
            tr(
                11,
                "visitante_um",
                "Música\\Coleção\\Álbum Bom\\03 Faixa.flac",
                30_000_000,
                12_000_000,
                1_200_000,
                EstadoTransf::Transferindo,
            ),
            tr(
                12,
                "visitante_dois",
                "Música\\Coleção\\Álbum Bom\\04 Faixa.flac",
                28_000_000,
                0,
                0,
                EstadoTransf::NaFila {
                    prioridade: Default::default(),
                    lugar: Some(1),
                },
            ),
            tr(
                13,
                "visitante_tres",
                "Música\\Coleção\\Outro\\01 Abre.flac",
                22_000_000,
                22_000_000,
                0,
                EstadoTransf::Concluida,
            ),
        ]
        .into_iter()
        .map(|t| (t.id, t))
        .collect();
        // retorno R9, item 15: um laudo bom e um FLAC falso, para as capturas
        use core_pipeline::espectro::Veredito;
        self.slsk.laudos = [
            (
                1,
                Some(Laudinho {
                    veredito: Veredito::Ok,
                    corte_hz: None,
                }),
            ),
            (
                13,
                Some(Laudinho {
                    veredito: Veredito::ComPerdas,
                    corte_hz: Some(16_000),
                }),
            ),
        ]
        .into_iter()
        .collect();
        let arq = |c: &str, t: u64, s: u32| Arquivo {
            caminho: c.into(),
            tamanho: t,
            extensao: String::new(),
            atributos: vec![(1, s), (4, 44_100), (5, 16)],
        };
        let pastas = vec![
            Pasta {
                caminho: tr!("Música").into(),
                arquivos: Vec::new(),
            },
            Pasta {
                caminho: tr!("Música\\Banda Exemplo").into(),
                arquivos: Vec::new(),
            },
            Pasta {
                caminho: tr!("Música\\Banda Exemplo\\2019 - Disco Exemplo").into(),
                arquivos: faixas
                    .iter()
                    .enumerate()
                    .map(|(i, f)| arq(f, 26_000_000 + i as u64 * 2_000_000, 240 + i as u32 * 31))
                    .collect(),
            },
            Pasta {
                caminho: tr!("Música\\Banda Exemplo\\2021 - Segundo Disco").into(),
                arquivos: vec![
                    arq("01 Volta.flac", 30_000_000, 250),
                    arq("02 Ponte.flac", 28_000_000, 233),
                ],
            },
            Pasta {
                caminho: tr!("Música\\Outra Banda\\Single").into(),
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
                descricao: tr!("Coleção em FLAC, quase tudo rip próprio de CD. Peça com calma; tenho 3 vagas.").into(),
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
            "soulseek_usuario" | "soulseek_usuario_bloq" => Aba::Usuarios,
            _ => Aba::Buscar,
        };
        if qual == "soulseek_usuario_bloq" {
            let _ = self
                .motor
                .soulseek_mudar(|c| c.ignorados = vec!["discoteca_azul".into()]);
        }
        if qual == "soulseek_wishlist" {
            self.slsk_demo_cfg();
            self.slsk.ver_desejos = true;
        }
        let i = Aba::TODAS.iter().position(|a| *a == self.slsk.aba).unwrap_or(0) as f32;
        self.mola("slsk_aba", || crate::mola::Mola::de("smooth", i))
            .saltar_para(i);
        self.ir(Tela::Soulseek);
    }
}

impl Casca {
    /// Configuração de exemplo para capturas (só no modo portátil das capturas): wishlist,
    /// bloqueados e estatísticas.
    #[cfg(feature = "bancada")]
    pub fn slsk_demo_cfg(&mut self) {
        use engine::soulseek::cliente::config::{Desejo, Estatisticas};
        let agora = engine::soulseek::cliente::transferencia::agora();
        let _ = self.motor.soulseek_mudar(|c| {
            c.busca.desejos = [
                (tr!("miles davis kind of blue flac"), 3 * 86_400),
                (tr!("nara leão 1964"), 3600),
                (tr!("trilha sonora exemplo"), 40 * 86_400),
            ]
            .into_iter()
            .map(|(t, h)| Desejo {
                termo: t.into(),
                automatico: true,
                adicionado: agora - h,
                ..Desejo::default()
            })
            .collect();
            c.banidos = vec!["copiador_veloz".into()];
            c.ignorados = vec!["spam_de_sala".into()];
            c.estatisticas = Estatisticas {
                desde: agora - 12 * 86_400,
                downloads_iniciados: 148,
                downloads_concluidos: 141,
                baixado: 9_620_000_000,
                envios_iniciados: 233,
                envios_concluidos: 219,
                enviado: 14_300_000_000,
            };
            use engine::soulseek::cliente::config::Pasta as P;
            c.transferencias.compartilhadas = vec![P {
                nome: tr!("Música").into(),
                caminho: r"D:\Exemplo\Música".into(),
            }];
            c.transferencias.so_amigos = vec![P {
                nome: tr!("Raridades").into(),
                caminho: r"D:\Exemplo\Raridades".into(),
            }];
            c.conversas.vigiar_palavras = true;
            c.conversas.palavras_chave = vec!["coltrane".into(), "vinil".into()];
            c.transferencias.filtros_download_ligados = true;
            c.transferencias.filtros_download = vec![
                ("*.exe".into(), true),
                ("*.url".into(), true),
                ("desktop.ini".into(), false),
                ("*.lnk".into(), true),
            ];
            c.transferencias.filtros_compartilhar = vec!["*.cue".into(), "Rascunhos\\".into()];
            c.ips_bloqueados = [("198.51.100.*".to_owned(), String::new())].into_iter().collect();
        });
        self.slsk.intervalo_desejos = 12;
        if let Some(i) = self.slsk.buscas.iter().position(|b| b.termo.contains("miles")) {
            self.slsk.buscas[i].modo = Modo::Desejo;
        }
    }
}

fn dirs_downloads() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|p| p.join("Downloads"))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um}")
    } else {
        format!("{} {varios}", crate::render::formatar_num(n as u64))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn qualidade_poe_sem_perda_hires_em_cima() {
        let r = |c: &str, kbps: u32, bits: u32, taxa: u32| Resultado {
            usuario: "u".into(),
            caminho: c.into(),
            tamanho: 1,
            kbps,
            segundos: 1,
            vbr: false,
            taxa,
            bits,
            vaga_livre: true,
            velocidade: 1,
            fila: 0,
            privado: false,
            pais: String::new(),
        };
        let mp3 = qualidade(&r("a\\x.mp3", 320, 0, 44_100));
        let cd = qualidade(&r("a\\x.flac", 900, 16, 44_100));
        let sem_bits = qualidade(&r("a\\x.flac", 900, 0, 0));
        let hires = qualidade(&r("a\\x.flac", 3000, 24, 96_000));
        assert!(hires > cd && cd > mp3 && sem_bits == cd);
        assert!(qualidade(&r("a\\x.mp3", 320, 0, 0)) > qualidade(&r("a\\x.mp3", 128, 0, 0)));
        assert!(verificavel("C:\\m\\x.FLAC") && !verificavel("x.mp3"));
    }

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
        let (t, tom) = texto_conexao(
            &Estado::Recusado {
                motivo: "INVALIDPASS".into(),
            },
            None,
        );
        assert_eq!(t, "Esse nome já tem dono: escolha outro, ou digite a senha dessa conta");
        assert_eq!(tom, Tom::Ruim);
        let (t, _) = texto_conexao(
            &Estado::Recusado {
                motivo: "SVRFULL".into(),
            },
            None,
        );
        assert_eq!(t, "Recusado: servidor cheio");
        let (t, _) = texto_conexao(
            &Estado::Esperando {
                segundos: 20,
                motivo: MotivoEspera::SemResposta,
            },
            None,
        );
        assert_eq!(t, "O servidor não respondeu: tentando de novo em 20 s");
    }

    #[test]
    fn so_diz_pronto_com_a_conta_confirmada() {
        let e = Estado::Conectado {
            usuario: "ana".into(),
            ip: std::net::Ipv4Addr::LOCALHOST,
            porta: 2234,
            mensagem_do_dia: String::new(),
        };
        assert_eq!(texto_conexao(&e, None).1, Tom::Andando);
        assert_eq!(
            texto_conexao(&e, Some(true)),
            ("ana · Conta ativa na rede ✓".into(), Tom::Bom)
        );
        assert_eq!(texto_conexao(&e, Some(false)).1, Tom::Ruim);
    }
}
