//! Playlists, pastas de playlists, listas inteligentes, estrelas e "amei" (R2.5): o estado e as ações.
//! O desenho fica em `render/playlists.rs`.
//!
//! As faixas de uma playlist são guardadas pelo caminho (o banco explica por quê); aqui cada caminho
//! vira um índice da coleção, ou `None` quando o arquivo saiu dela ("não encontrada").

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use core_library::colecao::Colecao;
use core_library::inteligente::{self, Campo, Limite, Medida, Op, Ordem, Regra, Regras, TipoCampo};
use core_library::playlist_io::{Entrada, Formato, nome_de_arquivo};
use core_store::{PastaPlaylist, Playlist, Reproducao};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext, Context, Entity, PathPromptOptions, Subscription, Window};

use crate::app::{Acao, Casca, Tela};
use crate::sons::Som;

pub fn agora_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoLista {
    Selecionar(i64),
    /// Na janela estreita: volta da playlist para a lista delas.
    VerArvore,
    AlternarPasta(i64),
    NovaPlaylist {
        pasta: Option<i64>,
        caminhos: Vec<String>,
    },
    NovaInteligente {
        pasta: Option<i64>,
        modelo: Option<usize>,
    },
    NovaPasta {
        pai: Option<i64>,
    },
    Renomear(i64),
    RenomearPasta(i64),
    Apagar(i64),
    ApagarPasta(i64),
    Duplicar(i64),
    MoverPara {
        id: i64,
        pasta: Option<i64>,
    },
    EditarRegras(i64),
    /// toca a playlist selecionada a partir da linha `inicio`
    Tocar {
        aleatorio: bool,
        inicio: usize,
    },
    Exportar(i64, Formato),
    Importar,
    AdicionarA {
        id: i64,
        caminhos: Vec<String>,
    },
    /// tira linhas (posições) da playlist selecionada
    RemoverPosicoes(Vec<usize>),
    /// o "Desfazer" do aviso: devolve à playlist as faixas na ordem de antes
    Restaurar {
        id: i64,
        caminhos: Vec<String>,
    },
    Mover {
        de: usize,
        para: usize,
    },
    TirarFaltando,
    /// O "Desfazer" do de cima: a playlist volta a ter estas faixas.
    DevolverFaixas(i64, Vec<String>),
    /// As faixas que saíram da coleção: mostra a cópia sugerida para cada uma.
    Consertar,
    /// Marca ou desmarca a i-ésima sugestão.
    MarcarConserto(usize),
    /// Procura uma cópia na coleção para as faixas que sumiram da playlist aberta (`None`: todas) e troca
    /// as certas; as duvidosas vão para a escolha.
    ProcurarSubstitutas(i64, Option<Vec<String>>),
    /// No diálogo de escolha: a entrada `i` fica com a opção `j` (`None`: deixa como está).
    EscolherSubstituta(usize, Option<usize>),
    /// Abre a escolha das substitutas que ficaram em dúvida.
    AbrirEscolhas,
    /// Volta as trocas por substitutas (ids de `playlist_trocas`).
    DesfazerTrocas(Vec<i64>),
    /// As trocas da playlist aberta ficam (somem da lista de desfazer).
    ManterTrocas,
    /// Pede à esteira o i-ésimo álbum do diálogo "Álbuns que faltam".
    PedirQueFalta(usize),
    Estrelas {
        caminhos: Vec<String>,
        n: u32,
    },
    Amar {
        caminhos: Vec<String>,
        amada: bool,
    },
    /// o menu de contexto mostra a lista "Adicionar à playlist"
    PaginaDoMenu(bool),
    /// retorno R9, item 11: apagar as playlists repetidas, ficando a mais antiga
    JuntarRepetidas,
    /// retorno R9, item 10: a página "Mais opções" do menu de contexto
    ExtrasDoMenu(bool),
    /// R7.10: "+ Nova playlist" vira um campo dentro do menu (digita e cria, sem sair dele)
    NovaNoMenu,
    CriarNoMenu,
    ExportarAvaliacoes,
    ImportarAvaliacoes,
    /// botão principal do diálogo aberto (ou Enter)
    Confirmar,
    /// fecha o diálogo (ou Esc)
    Fechar,
    /// abre a folha de atalhos (Ctrl /)
    VerAtalhos,
    Regra(EdicaoRegra),
    /// sorteia de novo a ordem das listas inteligentes aleatórias
    Sortear,
    /// R7.9: filtra a lista inteligente aberta por um artista ou gênero (`None` tira o filtro)
    Filtrar(Option<(Campo, String)>),
    /// R7.9: abre o editor de regras com uma lista nova = a aberta + o filtro
    Dinamica,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EdicaoRegra {
    Adicionar,
    Remover(usize),
    Campo(usize, Campo),
    Op(usize, Op),
    /// valor das regras de sim ou não
    Valor(usize, String),
    Todas(bool),
    Ordem(Ordem),
    Decrescente(bool),
    Limitar(bool),
    Medida(Medida),
    Modelo(usize),
}

/// Um item do menu suspenso (o "+" da lista, o "…" das linhas, os seletores do editor de regras).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemSuspenso {
    pub icone: &'static str,
    pub rotulo: String,
    pub acao: Acao,
    pub perigo: bool,
    pub marcado: bool,
    pub separador_antes: bool,
    /// título de seção desenhado antes do item (com separador)
    pub secao: Option<&'static str>,
}

impl ItemSuspenso {
    pub fn novo(icone: &'static str, rotulo: impl Into<String>, acao: Acao) -> Self {
        Self {
            icone,
            rotulo: rotulo.into(),
            acao,
            perigo: false,
            marcado: false,
            separador_antes: false,
            secao: None,
        }
    }

    pub fn com_secao(mut self, titulo: &'static str) -> Self {
        self.separador_antes = true;
        self.secao = Some(titulo);
        self
    }

    pub fn perigo(mut self) -> Self {
        self.perigo = true;
        self
    }

    pub fn marcado(mut self, m: bool) -> Self {
        self.marcado = m;
        self
    }

    pub fn separado(mut self) -> Self {
        self.separador_antes = true;
        self
    }
}

pub struct Suspenso {
    pub itens: Vec<ItemSuspenso>,
    pub x: f32,
    pub y: f32,
    pub largura: f32,
}

/// Para onde vai o nome digitado no diálogo de nome.
#[derive(Debug, Clone, PartialEq)]
pub enum DestinoNome {
    NovaPlaylist { pasta: Option<i64>, caminhos: Vec<String> },
    NovaPasta { pai: Option<i64> },
    Playlist(i64),
    Pasta(i64),
}

pub struct EditorRegras {
    pub id: Option<i64>,
    pub pasta: Option<i64>,
    pub regras: Regras,
    /// um campo de texto por regra (os de sim ou não ficam sem uso)
    pub valores: Vec<Entity<InputState>>,
    pub limite: Entity<InputState>,
    _assinaturas: Vec<Subscription>,
    /// prévia: (json das regras, faixas, duração) — refeita só quando as regras mudam
    pub previa: Option<(String, usize, u64)>,
}

pub enum Dialogo {
    Nome {
        titulo: String,
        botao: String,
        destino: DestinoNome,
    },
    Regras(Box<EditorRegras>),
    Confirmar {
        titulo: String,
        texto: String,
        botao: String,
        acao: Box<AcaoLista>,
    },
    /// O editor de informações (o estado fica em `Casca::editor`).
    Editar,
    /// trocar capa ou foto (em `Casca::imagens`)
    Imagens,
    /// Hora marcada e o que fazer quando a fila de downloads acabar.
    PlanoDownloads,
    /// Pastas e nomes do que chega.
    Nomes,
    /// Uma pergunta sobre qualquer ação do app (sem o vermelho do apagar).
    Fazer {
        icone: &'static str,
        titulo: String,
        texto: String,
        botao: String,
        acao: Box<crate::app::Acao>,
    },
    Faltando {
        nome: String,
        achadas: usize,
        faltando: Vec<String>,
    },
    /// Álbuns de estúdio do artista que a coleção não tem (`None` enquanto o MusicBrainz responde);
    /// `pedidos`: os que já foram mandados à esteira.
    Faltam {
        artista: String,
        lista: Option<Result<Vec<core_pipeline::busca::faltando::AlbumQueFalta>, String>>,
        pedidos: std::collections::BTreeSet<usize>,
    },
    // R2.6: serviços e integração
    Servicos,
    Lastfm,
    LastfmEspera,
    ListenBrainz,
    Discord,
    // R2.7: configurações
    ItemDeLista(crate::config_ui::Lista),
    Atalho(usize),
    // R3.6: entrar no Soulseek
    Soulseek,
    /// por que a busca do Soulseek volta vazia
    RedeSoulseek,
    /// faixas de playlist que saíram da coleção e a cópia sugerida (marcada ou não)
    Consertar(Vec<(core_store::religar::Conserto, bool)>),
    /// substitutas em dúvida: a entrada e a opção escolhida (`None`: deixa como está)
    Substitutas(Vec<(core_store::substitutas::Falta, Option<usize>)>),
    // R5.5: o que vai para um aparelho
    Escolha(Box<crate::aparelhos_ui::EditorEscolha>),
    /// a prévia de um relato (em `feedback.pronto`)
    Relato,
    /// o app caiu na sessão anterior
    Queda,
    /// uma ajuda curta do tutorial
    Ajuda(crate::guia_ui::Topico),
    /// a folha de atalhos do teclado (Ctrl /)
    Atalhos,
    /// `home_env` e `home_layout` da ficha do navegador dos plugins (campos em `Casca::campos_servico`)
    FichaNavegador,
    /// Um link de playlist na aba Plugins trouxe o máximo que o link mostra (`n`): pedir só essas ou trazer a
    /// playlist inteira pela tela de trazer.
    PlaylistGrande {
        link: String,
        nome: String,
        n: usize,
        youtube: bool,
    },
    /// "Converter o que falta" numa saída extra: a lista para conferir (em `Casca::saidas_ui`)
    Saida,
}

impl Listas {
    /// Põe um diálogo na tela. Sempre por aqui: é o que avisa a guarda de que ele acabou de aparecer.
    pub fn mostrar(&mut self, d: Dialogo) {
        self.dialogo = Some(d);
        self.guarda.nova();
    }
}

impl Dialogo {
    /// O nome da variante e se um clique fora do cartão o fecha. Fecha só o que não guarda nada da pessoa;
    /// arquivos escolhidos, texto digitado, marcas e confirmações de importar ou instalar só saem por Cancelar
    /// ou Esc. Sem `_`: um diálogo novo decide aqui, e o fluxo `dialogos` da bancada cobra a captura dele.
    pub fn regra(&self) -> (&'static str, bool) {
        match self {
            Dialogo::Nome { .. } => ("Nome", false),
            Dialogo::Regras(_) => ("Regras", false),
            Dialogo::Confirmar { .. } => ("Confirmar", true),
            Dialogo::Editar => ("Editar", false),
            Dialogo::Imagens => ("Imagens", false),
            Dialogo::PlanoDownloads => ("PlanoDownloads", false),
            Dialogo::Nomes => ("Nomes", false),
            Dialogo::Fazer { .. } => ("Fazer", false),
            Dialogo::Faltando { .. } => ("Faltando", true),
            Dialogo::Faltam { .. } => ("Faltam", true),
            Dialogo::Servicos => ("Servicos", true),
            Dialogo::Lastfm => ("Lastfm", false),
            Dialogo::LastfmEspera => ("LastfmEspera", false),
            Dialogo::ListenBrainz => ("ListenBrainz", false),
            Dialogo::Discord => ("Discord", false),
            Dialogo::ItemDeLista(_) => ("ItemDeLista", false),
            Dialogo::Atalho(_) => ("Atalho", false),
            Dialogo::Soulseek => ("Soulseek", false),
            Dialogo::RedeSoulseek => ("RedeSoulseek", true),
            Dialogo::Consertar(_) => ("Consertar", false),
            Dialogo::Substitutas(_) => ("Substitutas", false),
            Dialogo::Escolha(_) => ("Escolha", false),
            Dialogo::Relato => ("Relato", false),
            Dialogo::Queda => ("Queda", false),
            Dialogo::Ajuda(_) => ("Ajuda", true),
            Dialogo::Atalhos => ("Atalhos", true),
            Dialogo::FichaNavegador => ("FichaNavegador", false),
            Dialogo::PlaylistGrande { .. } => ("PlaylistGrande", false),
            Dialogo::Saida => ("Saida", false),
        }
    }
}

/// Uma linha da playlist aberta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLista {
    pub caminho: String,
    /// índice em `colecao.faixas`; `None`: o arquivo saiu da coleção
    pub fi: Option<usize>,
}

/// A reprodução em curso, para contar como ouvida (metade da faixa ou 4 minutos) ou pulada.
pub struct Ouvindo {
    pub caminho: String,
    pub id: i64,
    pub contada: bool,
}

/// O tempo que a pessoa leva para ver um diálogo: antes disso, um clique já estava a caminho de outra coisa.
const CALMA: std::time::Duration = std::time::Duration::from_millis(350);
/// Até quanto o mouse treme num clique; mais que isto é arrasto.
const TREMOR: f32 = 4.0;

/// Protege o diálogo aberto dos gestos sem querer: um clique que já estava a caminho quando ele apareceu não chega
/// nele, e fora do cartão só conta apertar e soltar no mesmo lugar.
#[derive(Default)]
pub struct Guarda {
    /// Muda a cada diálogo: é o id do elemento, então um aperto num diálogo não vira clique no seguinte.
    pub geracao: u64,
    variante: &'static str,
    /// O primeiro quadro dele.
    desde: Option<std::time::Instant>,
    /// Já houve um primeiro clique com ele na tela (o segundo de um duplo que começou antes não vale).
    viu_primeiro: bool,
    aperto_fora: Option<gpui_kit::Point<gpui_kit::Pixels>>,
}

impl Guarda {
    /// Um diálogo que acabou de abrir, mesmo que da mesma variante do anterior.
    pub fn nova(&mut self) {
        *self = Self {
            geracao: self.geracao + 1,
            ..Self::default()
        };
    }

    /// A cada quadro com um diálogo. A troca de um diálogo por outro sem passar por `nova` também conta.
    pub fn quadro(&mut self, variante: &'static str, agora: std::time::Instant) {
        if self.variante != variante {
            self.nova();
            self.variante = variante;
        }
        self.desde.get_or_insert(agora);
    }

    /// A geração que já teve um quadro na tela.
    pub fn geracao_vista(&self) -> Option<u64> {
        self.desde.map(|_| self.geracao)
    }

    pub fn cedo(&self, agora: std::time::Instant) -> bool {
        self.desde.is_none_or(|d| agora.saturating_duration_since(d) < CALMA)
    }

    /// Um aperto chegando ao diálogo. `false`: não pode passar.
    pub fn apertou(&mut self, vezes: usize, agora: std::time::Instant) -> bool {
        self.aperto_fora = None;
        self.viu_primeiro |= vezes <= 1;
        self.viu_primeiro && !self.cedo(agora)
    }

    pub fn apertou_fora(&mut self, p: gpui_kit::Point<gpui_kit::Pixels>) {
        self.aperto_fora = Some(p);
    }

    pub fn moveu_fora(&mut self, p: gpui_kit::Point<gpui_kit::Pixels>) {
        self.aperto_fora = self.aperto_fora.filter(|a| perto(*a, p));
    }

    /// Soltou fora do cartão: foi um clique?
    pub fn soltou_fora(&mut self, p: gpui_kit::Point<gpui_kit::Pixels>) -> bool {
        self.aperto_fora.take().is_some_and(|a| perto(a, p))
    }
}

fn perto(a: gpui_kit::Point<gpui_kit::Pixels>, b: gpui_kit::Point<gpui_kit::Pixels>) -> bool {
    f32::from(a.x - b.x).hypot(f32::from(a.y - b.y)) <= TREMOR
}

#[derive(Default)]
pub struct Listas {
    pub pastas: Vec<PastaPlaylist>,
    pub playlists: Vec<Playlist>,
    pub sel: Option<i64>,
    /// Na janela estreita só cabe um por vez: a árvore (`true`) ou a playlist escolhida.
    pub arvore_na_frente: bool,
    pub abertas: HashSet<i64>,
    pub itens: Rc<Vec<ItemLista>>,
    /// faixas de cada lista inteligente (calculadas)
    pub contagens: HashMap<i64, usize>,
    /// até quatro capas diferentes de cada playlist (para as miniaturas da lista)
    pub capas: HashMap<i64, Vec<String>>,
    pub semente: u64,
    pub dialogo: Option<Dialogo>,
    pub dialogo_fechando: bool,
    pub guarda: Guarda,
    pub erro_dialogo: Option<String>,
    pub suspenso: Option<Suspenso>,
    pub suspenso_fechando: bool,
    /// o menu de contexto está na página "Adicionar à playlist"
    pub pagina_menu: bool,
    /// retorno R9, item 11: playlists iguais a outra mais antiga (mesmo nome e faixas)
    pub repetidas: usize,
    /// o menu de contexto está na página "Mais opções"
    pub menu_extras: bool,
    pub por_caminho: HashMap<String, usize>,
    /// linha recém-chegada (pisca no acento) e quando
    pub destaque: Option<(i64, Instant)>,
    /// estrela sob o mouse: (peça, nota que o clique daria)
    pub hover_estrela: Option<(gpui_kit::SharedString, u32)>,
    /// R7.10: o menu de contexto está com o campo de nova playlist aberto
    pub nova_no_menu: bool,
    /// R7.9: filtro da lista inteligente aberta (campo, valor)
    pub filtro: Option<(Campo, String)>,
    /// R7.9: os artistas e gêneros que mais aparecem na lista aberta (sem filtro), para as fichas
    pub facetas: Vec<(Campo, String, usize)>,
    /// O que a playlist aberta ainda espera do Spotify.
    pub faltam: Rc<Vec<engine::spotify::ItemSpotify>>,
    /// As trocas por substitutas da playlist aberta que ainda podem ser desfeitas.
    pub trocas: Rc<Vec<core_store::substitutas::Troca>>,
    /// O que o banco guardou das entradas que saíram da coleção (título, artista, álbum), por caminho.
    pub saidas: Rc<std::collections::HashMap<String, (String, String, String)>>,
    /// Substitutas em dúvida da playlist aberta (a procura automática não troca sozinha: pergunta).
    pub escolher: Vec<core_store::substitutas::Falta>,
    /// A procura de substitutas está rodando nesta playlist.
    pub procurando: Option<i64>,
}

impl Listas {
    pub fn playlist(&self, id: i64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn selecionada(&self) -> Option<&Playlist> {
        self.sel.and_then(|id| self.playlist(id))
    }

    pub fn pasta(&self, id: i64) -> Option<&PastaPlaylist> {
        self.pastas.iter().find(|p| p.id == id)
    }

    pub fn total(&self, p: &Playlist) -> usize {
        if p.regras.is_empty() {
            p.faixas
        } else {
            self.contagens.get(&p.id).copied().unwrap_or(0)
        }
    }

    /// As linhas da árvore na ordem de desenho: (nível, pasta ou playlist). Pastas fechadas escondem o
    /// que têm dentro.
    pub fn arvore(&self) -> Vec<(usize, NoArvore)> {
        let mut v = Vec::new();
        self.descer(None, 0, &mut v);
        v
    }

    fn descer(&self, pai: Option<i64>, nivel: usize, v: &mut Vec<(usize, NoArvore)>) {
        let mut pastas: Vec<&PastaPlaylist> = self.pastas.iter().filter(|p| p.pai == pai).collect();
        pastas.sort_by_key(|p| crate::app::dobrar(&p.nome));
        for p in pastas {
            v.push((nivel, NoArvore::Pasta(p.id)));
            if self.abertas.contains(&p.id) {
                self.descer(Some(p.id), nivel + 1, v);
            }
        }
        let mut pls: Vec<&Playlist> = self.playlists.iter().filter(|p| p.pasta == pai).collect();
        pls.sort_by_key(|p| crate::app::dobrar(&p.nome));
        for p in pls {
            v.push((nivel, NoArvore::Playlist(p.id)));
        }
    }

    /// Itens de pasta para "Mover para": raiz e todas as pastas, com o nível.
    pub fn pastas_em_ordem(&self) -> Vec<(usize, &PastaPlaylist)> {
        fn ir<'a>(l: &'a Listas, pai: Option<i64>, nivel: usize, v: &mut Vec<(usize, &'a PastaPlaylist)>) {
            let mut ps: Vec<&PastaPlaylist> = l.pastas.iter().filter(|p| p.pai == pai).collect();
            ps.sort_by_key(|p| crate::app::dobrar(&p.nome));
            for p in ps {
                v.push((nivel, p));
                ir(l, Some(p.id), nivel + 1, v);
            }
        }
        let mut v = Vec::new();
        ir(self, None, 0, &mut v);
        v
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoArvore {
    Pasta(i64),
    Playlist(i64),
}

pub fn pasta_de_musica() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|h| PathBuf::from(h).join("Music"))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Casca {
    // ------------------------------------------------------------------ carregar

    /// Lê pastas e playlists do banco e refaz as contagens das inteligentes e a lista aberta.
    pub fn recarregar_listas(&mut self) {
        match self.motor.com_banco(|b| Ok((b.pastas_playlist()?, b.playlists()?))) {
            Ok((pastas, pls)) => {
                self.listas.pastas = pastas;
                self.listas.playlists = pls;
                self.listas.repetidas = self.motor.playlists_repetidas().unwrap_or(0);
            }
            Err(e) => {
                self.avisar(trf!("Não consegui ler as playlists: {e}", e = e), true);
                return;
            }
        }
        if self.listas.sel.is_some_and(|id| self.listas.playlist(id).is_none()) {
            self.listas.sel = None;
        }
        if self.listas.sel.is_none() {
            self.listas.sel = self.listas.arvore().iter().find_map(|(_, n)| match n {
                NoArvore::Playlist(id) => Some(*id),
                NoArvore::Pasta(_) => None,
            });
        }
        self.contar_inteligentes();
        self.recalcular_itens();
    }

    pub fn indexar_caminhos(&mut self) {
        self.listas.por_caminho = self
            .colecao
            .as_ref()
            .map(|c| {
                c.faixas
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (f.caminho.clone(), i))
                    .collect()
            })
            .unwrap_or_default();
    }

    fn contar_inteligentes(&mut self) {
        self.listas.contagens.clear();
        self.listas.capas.clear();
        let Some(c) = self.colecao.clone() else { return };
        let agora = agora_s();
        let quatro = |fis: &mut dyn Iterator<Item = usize>| {
            let mut capas: Vec<String> = Vec::new();
            for fi in fis {
                if let Some(h) = c.faixas[fi].capa.as_ref()
                    && !capas.contains(h)
                {
                    capas.push(h.clone());
                    if capas.len() == 4 {
                        break;
                    }
                }
            }
            capas
        };
        let mut capas = HashMap::new();
        for p in &self.listas.playlists {
            if let Some(r) = Regras::de_json(&p.regras) {
                let fis = inteligente::avaliar(&r, &c.faixas, agora, self.listas.semente);
                self.listas.contagens.insert(p.id, fis.len());
                capas.insert(p.id, quatro(&mut fis.into_iter()));
            } else {
                let caminhos = self.motor.com_banco(|b| b.faixas_da_playlist(p.id)).unwrap_or_default();
                let por = &self.listas.por_caminho;
                capas.insert(p.id, quatro(&mut caminhos.iter().filter_map(|k| por.get(k).copied())));
            }
        }
        self.listas.capas = capas;
    }

    /// Refaz as linhas da playlist aberta (guardada: do banco; inteligente: pelas regras).
    pub fn recalcular_itens(&mut self) {
        let Some(p) = self.listas.selecionada().cloned() else {
            self.listas.itens = Rc::default();
            self.listas.faltam = Rc::default();
            self.listas.trocas = Rc::default();
            self.listas.saidas = Rc::default();
            return;
        };
        self.listas.trocas = Rc::new(if p.regras.is_empty() {
            self.motor.com_banco(|b| b.trocas_da_playlist(p.id)).unwrap_or_default()
        } else {
            Vec::new()
        });
        self.listas.saidas = Rc::new(if p.regras.is_empty() {
            self.motor.com_banco(|b| b.saidas_da_playlist(p.id)).unwrap_or_default()
        } else {
            Default::default()
        });
        self.listas.faltam = Rc::new(if p.regras.is_empty() {
            self.motor.spotify_faltam(p.id).unwrap_or_default()
        } else {
            Vec::new()
        });
        self.listas.facetas.clear();
        let itens: Vec<ItemLista> = if let Some(r) = Regras::de_json(&p.regras) {
            match self.colecao.clone() {
                Some(c) => {
                    let todas = inteligente::avaliar(&r, &c.faixas, agora_s(), self.listas.semente);
                    self.listas.facetas = facetas(&c, &todas);
                    let fis = match &self.listas.filtro {
                        Some((campo, valor)) => {
                            let alvo = core_store::dobrar(valor);
                            todas
                                .into_iter()
                                .filter(|&i| {
                                    let f = &c.faixas[i];
                                    let vs = if *campo == Campo::Genero {
                                        &f.generos
                                    } else {
                                        &f.artistas
                                    };
                                    vs.iter().any(|v| core_store::dobrar(v) == alvo)
                                })
                                .collect()
                        }
                        None => todas,
                    };
                    fis.into_iter()
                        .map(|i| ItemLista {
                            caminho: c.faixas[i].caminho.clone(),
                            fi: Some(i),
                        })
                        .collect()
                }
                None => Vec::new(),
            }
        } else {
            self.motor
                .com_banco(|b| b.faixas_da_playlist(p.id))
                .unwrap_or_default()
                .into_iter()
                .map(|caminho| ItemLista {
                    fi: self.listas.por_caminho.get(&caminho).copied(),
                    caminho,
                })
                .collect()
        };
        self.listas.itens = Rc::new(itens);
        self.rolagens.remove("playlist");
    }

    /// Depois de mudar estrelas, "amei" ou contagens: as inteligentes podem ganhar ou perder faixas.
    fn depois_de_mudar_faixas(&mut self) {
        self.contar_inteligentes();
        if self.listas.selecionada().is_some_and(|p| !p.regras.is_empty()) {
            self.recalcular_itens();
        }
        self.vistas = crate::app::Vistas::default();
    }

    /// Muda as faixas da coleção em memória (a cópia só acontece se outro dono segura a coleção).
    fn mudar_na_colecao(&mut self, caminhos: &[String], f: impl Fn(&mut core_library::colecao::Faixa)) {
        let idx: Vec<usize> = caminhos
            .iter()
            .filter_map(|c| self.listas.por_caminho.get(c).copied())
            .collect();
        if idx.is_empty() {
            return;
        }
        if let Some(arc) = self.colecao.as_mut() {
            let c: &mut Colecao = Arc::make_mut(arc);
            for i in idx {
                if let Some(x) = c.faixas.get_mut(i) {
                    f(x);
                }
            }
        }
    }

    pub fn caminhos_de_ids(&self, ids: &[i64]) -> Vec<String> {
        let Some(c) = &self.colecao else { return Vec::new() };
        ids.iter()
            .filter_map(|id| self.por_id.get(id).map(|&i| c.faixas[i].caminho.clone()))
            .collect()
    }

    // ------------------------------------------------------------------ diálogos

    fn abrir_nome(
        &mut self,
        titulo: &str,
        botao: &str,
        destino: DestinoNome,
        valor: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fechar_menu_ctx();
        self.listas.suspenso = None;
        self.listas.mostrar(Dialogo::Nome {
            titulo: titulo.into(),
            botao: botao.into(),
            destino,
        });
        self.listas.dialogo_fechando = false;
        self.listas.erro_dialogo = None;
        let v = valor.to_owned();
        self.nome_lista.update(cx, |s, cx| {
            s.set_value(v, window, cx);
            s.focus(window, cx);
        });
        self.mola("dialogo", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("dialogo", "smooth", 1.0);
    }

    fn abrir_confirmacao(&mut self, titulo: String, texto: String, botao: &str, acao: AcaoLista) {
        self.abrir_dialogo_simples(Dialogo::Confirmar {
            titulo,
            texto,
            botao: botao.into(),
            acao: Box::new(acao),
        });
    }

    /// Abre um diálogo sem campos de texto.
    pub fn abrir_dialogo_simples(&mut self, d: Dialogo) {
        self.fechar_menu_ctx();
        self.listas.suspenso = None;
        self.listas.erro_dialogo = None;
        self.listas.mostrar(d);
        self.listas.dialogo_fechando = false;
        self.mola("dialogo", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("dialogo", "smooth", 1.0);
        self.tocar_som(Som::Atencao);
    }

    fn abrir_regras(
        &mut self,
        id: Option<i64>,
        pasta: Option<i64>,
        nome: &str,
        regras: Regras,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fechar_menu_ctx();
        self.listas.suspenso = None;
        let mut subs = Vec::new();
        let mut valores = Vec::new();
        for r in &regras.regras {
            let (e, s) = self.campo_de_valor(&r.valor, window, cx);
            valores.push(e);
            subs.push(s);
        }
        let quanto = regras.limite.map_or(25, |l| l.quanto).to_string();
        let (limite, s) = self.campo_de_valor(&quanto, window, cx);
        subs.push(s);
        self.listas.mostrar(Dialogo::Regras(Box::new(EditorRegras {
            id,
            pasta,
            regras,
            valores,
            limite,
            _assinaturas: subs,
            previa: None,
        })));
        self.listas.dialogo_fechando = false;
        self.listas.erro_dialogo = None;
        let n = nome.to_owned();
        self.nome_lista.update(cx, |s, cx| {
            s.set_value(n, window, cx);
            s.focus(window, cx);
        });
        self.mola("dialogo", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("dialogo", "smooth", 1.0);
    }

    pub fn campo_de_valor(
        &mut self,
        valor: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let v = valor.to_owned();
        let e = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("valor");
            s.set_value(v, window, cx);
            s
        });
        let sub = cx.subscribe_in(&e, window, |_: &mut Self, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        (e, sub)
    }

    pub fn fechar_dialogo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.listas.dialogo.is_none() {
            return;
        }
        // Esc num passo de serviço volta ao painel, não fecha tudo
        if matches!(
            self.listas.dialogo,
            Some(Dialogo::Lastfm | Dialogo::LastfmEspera | Dialogo::ListenBrainz | Dialogo::Discord)
        ) {
            self.lastfm_espera = None;
            self.listas.erro_dialogo = None;
            self.listas.mostrar(Dialogo::Servicos);
            return;
        }
        if matches!(self.listas.dialogo, Some(Dialogo::Editar))
            && let Some(e) = &self.editor
        {
            e.cancelar.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(e) = &self.imagens {
            e.cancelar.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.listas.dialogo_fechando = true;
        self.alvo("dialogo", "smooth", 0.0);
        if self.reduzido {
            self.listas.dialogo = None;
        }
        window.focus(&self.foco, cx);
    }

    /// As regras como estão no editor (com os valores digitados).
    pub fn regras_do_editor(ed: &EditorRegras, cx: &gpui_kit::App) -> Regras {
        let mut r = ed.regras.clone();
        for (i, regra) in r.regras.iter_mut().enumerate() {
            if regra.campo.tipo() != TipoCampo::SimNao
                && let Some(e) = ed.valores.get(i)
            {
                regra.valor = e.read(cx).value().trim().to_owned();
            }
        }
        if let Some(l) = r.limite.as_mut() {
            l.quanto = ed.limite.read(cx).value().trim().parse().unwrap_or(0);
        }
        r
    }

    fn confirmar_dialogo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // já respondido, só terminando de sair: um segundo clique ou Enter não faz a ação de novo
        if self.listas.dialogo_fechando {
            return;
        }
        let nome = self.nome_lista.read(cx).value().trim().to_owned();
        match self.listas.dialogo.as_ref() {
            Some(Dialogo::Nome { destino, .. }) => {
                if nome.is_empty() {
                    self.listas.erro_dialogo = Some(tr!("Dê um nome.").into());
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let destino = destino.clone();
                let r = match destino {
                    DestinoNome::NovaPlaylist { pasta, caminhos } => self
                        .motor
                        .com_banco(|b| {
                            let id = b.criar_playlist(&nome, pasta, "")?;
                            if !caminhos.is_empty() {
                                b.adicionar_a_playlist(id, &caminhos, false)?;
                            }
                            Ok((id, caminhos.len()))
                        })
                        .map(|(id, n)| {
                            self.listas.sel = Some(id);
                            if let Some(p) = pasta {
                                self.listas.abertas.insert(p);
                            }
                            self.marcar_destaque(id);
                            if n > 0 {
                                trf!("Playlist “{nome}” criada com {a0}", nome = nome, a0 = plural_faixas(n))
                            } else {
                                trf!("Playlist “{nome}” criada", nome = nome)
                            }
                        }),
                    DestinoNome::NovaPasta { pai } => {
                        self.motor.com_banco(|b| b.criar_pasta_playlist(&nome, pai)).map(|id| {
                            self.listas.abertas.insert(id);
                            if let Some(p) = pai {
                                self.listas.abertas.insert(p);
                            }
                            trf!("Pasta “{nome}” criada", nome = nome)
                        })
                    }
                    DestinoNome::Playlist(id) => self
                        .motor
                        .com_banco(|b| b.renomear_playlist(id, &nome))
                        .map(|()| tr!("Nome trocado").to_owned()),
                    DestinoNome::Pasta(id) => self
                        .motor
                        .com_banco(|b| b.renomear_pasta_playlist(id, &nome))
                        .map(|()| tr!("Nome trocado").to_owned()),
                };
                self.fechar_dialogo(window, cx);
                match r {
                    Ok(msg) => {
                        self.recarregar_listas();
                        self.avisar(msg, false);
                        self.tocar_som(Som::Chegou);
                        if self.tela != Tela::Playlists {
                            // criada a partir do menu de contexto: não troca de tela, só avisa
                        }
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            Some(Dialogo::Regras(ed)) => {
                if nome.is_empty() {
                    self.listas.erro_dialogo = Some(tr!("Dê um nome à lista.").into());
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let regras = Self::regras_do_editor(ed, cx);
                if let Some(e) = erro_nas_regras(&regras) {
                    self.listas.erro_dialogo = Some(e);
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let (id, pasta) = (ed.id, ed.pasta);
                let json = regras.para_json();
                let r = self.motor.com_banco(|b| match id {
                    Some(id) => {
                        b.renomear_playlist(id, &nome)?;
                        b.definir_regras(id, &json)?;
                        Ok(id)
                    }
                    None => b.criar_playlist(&nome, pasta, &json),
                });
                self.fechar_dialogo(window, cx);
                match r {
                    Ok(novo) => {
                        self.listas.sel = Some(novo);
                        self.marcar_destaque(novo);
                        self.recarregar_listas();
                        self.avisar(
                            if id.is_some() {
                                trf!("Lista “{nome}” atualizada", nome = nome)
                            } else {
                                trf!("Lista inteligente “{nome}” criada", nome = nome)
                            },
                            false,
                        );
                        self.tocar_som(Som::Chegou);
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            Some(Dialogo::Confirmar { acao, .. }) => {
                let acao = (**acao).clone();
                self.fechar_dialogo(window, cx);
                self.fazer_confirmado(&acao);
            }
            Some(Dialogo::Editar) => self.editor_salvar(window, cx),
            Some(Dialogo::Imagens) => self.executar_imagens(&crate::imagens_ui::AcaoImagens::Usar, cx),
            Some(Dialogo::PlanoDownloads) => self.downloads_confirmar_plano(window, cx),
            Some(Dialogo::Nomes) => self.nomes_confirmar(window, cx),
            Some(Dialogo::Fazer { acao, .. }) => {
                let acao = (**acao).clone();
                self.fechar_dialogo(window, cx);
                self.executar(&acao, window, cx);
            }
            Some(Dialogo::Saida) => {
                if self.saidas_confirmar() {
                    self.fechar_dialogo(window, cx);
                } else {
                    self.tocar_som(Som::Atencao);
                }
            }
            Some(Dialogo::PlaylistGrande { link, youtube, .. }) => {
                use crate::spotify_ui::AcaoSpotify;
                let acao = if *youtube {
                    AcaoSpotify::AbrirYouTube(Some(link.clone()))
                } else {
                    AcaoSpotify::Abrir
                };
                self.fechar_dialogo(window, cx);
                self.executar(&crate::app::Acao::Spotify(acao), window, cx);
            }
            // o Enter nunca manda um relato: só o botão
            Some(Dialogo::Relato | Dialogo::Queda) => {}
            Some(Dialogo::Faltando { .. } | Dialogo::Faltam { .. } | Dialogo::RedeSoulseek | Dialogo::Ajuda(_)) => {
                self.fechar_dialogo(window, cx)
            }
            Some(Dialogo::Consertar(v)) => {
                let trocas: Vec<_> = v.iter().filter(|(_, m)| *m).map(|(c, _)| c.clone()).collect();
                if trocas.is_empty() {
                    self.tocar_som(Som::Atencao);
                    return;
                }
                self.fechar_dialogo(window, cx);
                match self.motor.consertar_playlists(&trocas) {
                    Ok(n) => {
                        self.recarregar_listas();
                        self.avisar(trf!("{a0} de volta nas playlists", a0 = plural_faixas(n)), false);
                        self.tocar_som(Som::Chegou);
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            Some(Dialogo::Substitutas(v)) => {
                let trocas: Vec<(i64, String, String)> = v
                    .iter()
                    .filter_map(|(f, j)| match (&f.par, j) {
                        (core_store::substitutas::Par::Varias(o), Some(j)) => {
                            o.get(*j).map(|o| (f.playlist, f.de.clone(), o.caminho.clone()))
                        }
                        _ => None,
                    })
                    .collect();
                self.fechar_dialogo(window, cx);
                let mut n = 0;
                for (pl, de, para) in &trocas {
                    match self.motor.usar_substituta(*pl, de, para) {
                        Ok(ids) => n += usize::from(!ids.is_empty()),
                        Err(e) => {
                            self.avisar(trf!("Não deu para trocar: {e}", e = e), true);
                            break;
                        }
                    }
                }
                if n > 0 {
                    self.recarregar_listas();
                    self.avisar(
                        trf!("{a0} trocadas por uma cópia da coleção", a0 = plural_faixas(n)),
                        false,
                    );
                    self.tocar_som(Som::Chegou);
                }
            }
            Some(Dialogo::Escolha(_)) => {
                self.executar_aparelhos(&crate::aparelhos_ui::AcaoAparelhos::EscSalvar, window, cx)
            }
            Some(_) => self.confirmar_servico(window, cx),
            None => {}
        }
    }

    /// O que uma confirmação libera (apagar).
    fn fazer_confirmado(&mut self, a: &AcaoLista) {
        match a {
            AcaoLista::Apagar(id) => {
                let nome = self.listas.playlist(*id).map(|p| p.nome.clone()).unwrap_or_default();
                match self.motor.com_banco(|b| b.apagar_playlist(*id)) {
                    Ok(()) => {
                        if self.listas.sel == Some(*id) {
                            self.listas.sel = None;
                        }
                        self.recarregar_listas();
                        self.avisar(trf!("Playlist “{nome}” apagada", nome = nome), false);
                    }
                    Err(e) => self.avisar(trf!("Não deu para apagar: {e}", e = e), true),
                }
            }
            AcaoLista::ApagarPasta(id) => {
                let nome = self.listas.pasta(*id).map(|p| p.nome.clone()).unwrap_or_default();
                match self.motor.com_banco(|b| b.apagar_pasta_playlist(*id)) {
                    Ok(()) => {
                        self.recarregar_listas();
                        self.avisar(trf!("Pasta “{nome}” apagada", nome = nome), false);
                    }
                    Err(e) => self.avisar(trf!("Não deu para apagar: {e}", e = e), true),
                }
            }
            _ => {}
        }
    }

    pub(crate) fn fechar_menu_ctx(&mut self) {
        self.menu = None;
        self.listas.pagina_menu = false;
        self.listas.menu_extras = false;
        self.listas.nova_no_menu = false;
        self.alvo("menu_ctx", "snappy", 0.0);
    }

    pub fn abrir_suspenso(&mut self, itens: Vec<ItemSuspenso>, x: f32, y: f32, largura: f32) {
        self.listas.suspenso = Some(Suspenso { itens, x, y, largura });
        self.listas.suspenso_fechando = false;
        self.mola("suspenso", || crate::mola::Mola::de("snappy", 0.0))
            .saltar_para(0.0);
        self.alvo("suspenso", "snappy", 1.0);
    }

    pub fn fechar_suspenso(&mut self) {
        if self.listas.suspenso.is_some() {
            self.listas.suspenso_fechando = true;
            self.alvo("suspenso", "snappy", 0.0);
        }
    }

    // ------------------------------------------------------------------ ações

    pub fn executar_lista(&mut self, a: &AcaoLista, window: &mut Window, cx: &mut Context<Self>) {
        // um item do menu suspenso fecha o menu (a não ser que abra outro)
        self.fechar_suspenso();
        match a {
            AcaoLista::PedirQueFalta(i) => self.pedir_que_falta(*i, window, cx),
            AcaoLista::VerArvore => self.listas.arvore_na_frente = true,
            AcaoLista::Selecionar(id) => {
                self.listas.arvore_na_frente = false;
                let abriu = self.listas.sel != Some(*id) || self.tela != Tela::Playlists;
                if self.listas.sel != Some(*id) {
                    self.listas.sel = Some(*id);
                    self.listas.filtro = None;
                    self.listas.escolher.clear();
                    self.recalcular_itens();
                    self.alvo_trocar_lista();
                }
                if self.tela != Tela::Playlists {
                    self.ir(Tela::Playlists);
                }
                // uma vez por abertura, por trás: as que sumiram procuram uma cópia na coleção
                if abriu && self.listas.itens.iter().any(|i| i.fi.is_none()) {
                    self.procurar_substitutas(*id, None, false, cx);
                }
            }
            AcaoLista::AlternarPasta(id) => {
                if !self.listas.abertas.remove(id) {
                    self.listas.abertas.insert(*id);
                }
            }
            AcaoLista::NovaPlaylist { pasta, caminhos } => {
                let titulo = if caminhos.is_empty() {
                    tr!("Nova playlist").to_owned()
                } else {
                    trf!("Nova playlist com {a0}", a0 = plural_faixas(caminhos.len()))
                };
                self.abrir_nome(
                    &titulo,
                    tr!("Criar"),
                    DestinoNome::NovaPlaylist {
                        pasta: *pasta,
                        caminhos: caminhos.clone(),
                    },
                    "",
                    window,
                    cx,
                );
            }
            AcaoLista::NovaInteligente { pasta, modelo } => {
                let (nome, regras) = match modelo.and_then(|m| Regras::modelos().into_iter().nth(m)) {
                    Some((n, r)) => (n.to_owned(), r),
                    None => (String::new(), Regras::default()),
                };
                self.abrir_regras(None, *pasta, &nome, regras, window, cx);
            }
            AcaoLista::NovaPasta { pai } => {
                self.abrir_nome(
                    tr!("Nova pasta"),
                    tr!("Criar"),
                    DestinoNome::NovaPasta { pai: *pai },
                    "",
                    window,
                    cx,
                );
            }
            AcaoLista::Renomear(id) => {
                let nome = self.listas.playlist(*id).map(|p| p.nome.clone()).unwrap_or_default();
                self.abrir_nome(
                    tr!("Renomear playlist"),
                    tr!("Salvar"),
                    DestinoNome::Playlist(*id),
                    &nome,
                    window,
                    cx,
                );
            }
            AcaoLista::RenomearPasta(id) => {
                let nome = self.listas.pasta(*id).map(|p| p.nome.clone()).unwrap_or_default();
                self.abrir_nome(
                    tr!("Renomear pasta"),
                    tr!("Salvar"),
                    DestinoNome::Pasta(*id),
                    &nome,
                    window,
                    cx,
                );
            }
            AcaoLista::Apagar(id) => {
                let Some(p) = self.listas.playlist(*id).cloned() else {
                    return;
                };
                let n = self.listas.total(&p);
                let texto = if p.regras.is_empty() {
                    trf!(
                        "A playlist e a ordem das suas {a0} somem. As faixas continuam na coleção.",
                        a0 = plural_faixas(n)
                    )
                } else {
                    tr!("As regras somem. As faixas continuam na coleção.").to_owned()
                };
                self.abrir_confirmacao(trf!("Apagar “{a0}”?", a0 = p.nome), texto, tr!("Apagar"), a.clone());
            }
            AcaoLista::ApagarPasta(id) => {
                let Some(p) = self.listas.pasta(*id).cloned() else {
                    return;
                };
                let dentro = self.contar_dentro(*id);
                let texto = if dentro == 0 {
                    tr!("A pasta está vazia.").to_owned()
                } else {
                    format!(
                        "{} dentro dela também {}. As faixas continuam na coleção.",
                        if dentro == 1 {
                            tr!("A playlist").to_owned()
                        } else {
                            trf!("As {dentro} playlists", dentro = dentro)
                        },
                        if dentro == 1 { "some" } else { "somem" }
                    )
                };
                self.abrir_confirmacao(
                    trf!("Apagar a pasta “{a0}”?", a0 = p.nome),
                    texto,
                    tr!("Apagar"),
                    a.clone(),
                );
            }
            AcaoLista::Duplicar(id) => {
                let Some(p) = self.listas.playlist(*id).cloned() else {
                    return;
                };
                let nome = trf!("{a0} (cópia)", a0 = p.nome);
                let r = self.motor.com_banco(|b| {
                    let novo = b.criar_playlist(&nome, p.pasta, &p.regras)?;
                    if p.regras.is_empty() {
                        let fx = b.faixas_da_playlist(p.id)?;
                        b.definir_faixas_da_playlist(novo, &fx)?;
                    }
                    Ok(novo)
                });
                if let Ok(novo) = r {
                    self.listas.sel = Some(novo);
                    self.marcar_destaque(novo);
                    self.recarregar_listas();
                    self.avisar(trf!("“{nome}” criada", nome = nome), false);
                }
            }
            AcaoLista::MoverPara { id, pasta } => {
                if self.motor.com_banco(|b| b.mover_playlist(*id, *pasta)).is_ok() {
                    if let Some(p) = pasta {
                        self.listas.abertas.insert(*p);
                    }
                    self.recarregar_listas();
                    let onde = pasta
                        .and_then(|p| self.listas.pasta(p))
                        .map_or(tr!("a raiz").to_owned(), |p| format!("“{}”", p.nome));
                    self.avisar(trf!("Movida para {onde}", onde = onde), false);
                }
            }
            AcaoLista::EditarRegras(id) => {
                let Some(p) = self.listas.playlist(*id).cloned() else {
                    return;
                };
                let r = Regras::de_json(&p.regras).unwrap_or_default();
                self.abrir_regras(Some(p.id), p.pasta, &p.nome, r, window, cx);
            }
            AcaoLista::Tocar { aleatorio, inicio } => {
                let Some(c) = self.colecao.clone() else { return };
                let mut ids = Vec::new();
                let mut comeco = 0;
                for (pos, it) in self.listas.itens.iter().enumerate() {
                    if let Some(fi) = it.fi {
                        if pos == *inicio {
                            comeco = ids.len();
                        }
                        ids.push(c.faixas[fi].id);
                    }
                }
                if ids.is_empty() {
                    self.avisar(tr!("Nada para tocar: a playlist está vazia."), true);
                    return;
                }
                self.tocar_ids(&ids, comeco, *aleatorio);
                // o ícone da janela mostra o mosaico da playlist (as mesmas até 4 capas da tela dela)
                let mut capas: Vec<String> = Vec::new();
                for it in self.listas.itens.iter() {
                    if let Some(h) = it.fi.and_then(|fi| c.faixas[fi].capa.clone())
                        && !capas.contains(&h)
                    {
                        capas.push(h);
                        if capas.len() == 4 {
                            break;
                        }
                    }
                }
                let caminhos = self.listas.itens.iter().map(|it| it.caminho.clone()).collect();
                self.icone_playlist = Some((capas, caminhos));
                self.lista_tocando = self.listas.sel;
                self.atualizar_icone_da_janela();
            }
            AcaoLista::Exportar(id, formato) => self.exportar(*id, *formato, cx),
            AcaoLista::Importar => self.importar(cx),
            AcaoLista::AdicionarA { id, caminhos } => {
                let nome = self.listas.playlist(*id).map(|p| p.nome.clone()).unwrap_or_default();
                let r = self.motor.com_banco(|b| b.adicionar_a_playlist(*id, caminhos, true));
                self.fechar_menu_ctx();
                match r {
                    Ok(0) => self.avisar(trf!("Já estava em “{nome}”", nome = nome), false),
                    Ok(n) => {
                        let repetidas = caminhos.len().saturating_sub(n);
                        let extra = if repetidas > 0 {
                            trf!(" ({repetidas} já estavam)", repetidas = repetidas)
                        } else {
                            String::new()
                        };
                        self.avisar(
                            trf!(
                                "{a0} em “{nome}”{extra}",
                                a0 = plural_faixas(n),
                                nome = nome,
                                extra = extra
                            ),
                            false,
                        );
                        self.tocar_som(Som::Enviado);
                        self.marcar_destaque(*id);
                        self.recarregar_listas();
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            AcaoLista::RemoverPosicoes(pos) => {
                let Some(id) = self.listas.sel else { return };
                let fora: HashSet<usize> = pos.iter().copied().collect();
                let antes: Vec<String> = self.listas.itens.iter().map(|it| it.caminho.clone()).collect();
                let ficam: Vec<String> = self
                    .listas
                    .itens
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !fora.contains(i))
                    .map(|(_, it)| it.caminho.clone())
                    .collect();
                self.fechar_menu_ctx();
                if self
                    .motor
                    .com_banco(|b| b.definir_faixas_da_playlist(id, &ficam))
                    .is_ok()
                {
                    self.recarregar_listas();
                    self.avisar_com_desfazer(
                        trf!("{a0} fora da playlist", a0 = plural_faixas(fora.len())),
                        Acao::Lista(AcaoLista::Restaurar { id, caminhos: antes }),
                    );
                }
            }
            AcaoLista::Restaurar { id, caminhos } => {
                let id = *id;
                if self
                    .motor
                    .com_banco(|b| b.definir_faixas_da_playlist(id, caminhos))
                    .is_ok()
                {
                    self.recarregar_listas();
                    self.avisar(tr!("Faixas de volta à playlist"), false);
                }
            }
            AcaoLista::Mover { de, para } => {
                let Some(id) = self.listas.sel else { return };
                let mut v: Vec<String> = self.listas.itens.iter().map(|i| i.caminho.clone()).collect();
                if *de >= v.len() || de == para {
                    return;
                }
                let x = v.remove(*de);
                let para = (*para).min(v.len());
                v.insert(para, x);
                if self.motor.com_banco(|b| b.definir_faixas_da_playlist(id, &v)).is_ok() {
                    let mut itens = (*self.listas.itens).clone();
                    let it = itens.remove(*de);
                    itens.insert(para, it);
                    self.listas.itens = Rc::new(itens);
                }
            }
            AcaoLista::Consertar => {
                let v = self.motor.consertos_de_playlists().unwrap_or_default();
                if v.is_empty() {
                    self.executar_lista(&AcaoLista::TirarFaltando, window, cx);
                    return;
                }
                // com dúvida fica desmarcada: a pessoa decide
                let v = v
                    .into_iter()
                    .map(|c| {
                        let m = !c.duvida;
                        (c, m)
                    })
                    .collect();
                self.abrir_dialogo_simples(Dialogo::Consertar(v));
            }
            AcaoLista::MarcarConserto(i) => {
                if let Some(Dialogo::Consertar(v)) = self.listas.dialogo.as_mut()
                    && let Some(x) = v.get_mut(*i)
                {
                    x.1 = !x.1;
                }
            }
            AcaoLista::ProcurarSubstitutas(id, so) => {
                let Some(p) = self.listas.playlist(*id) else { return };
                if !p.regras.is_empty() {
                    self.avisar(
                        tr!("Uma lista inteligente escolhe as faixas pelas regras: não há entrada para trocar."),
                        false,
                    );
                    return;
                }
                let id = p.id;
                self.fechar_menu_ctx();
                self.procurar_substitutas(id, so.clone(), true, cx);
            }
            AcaoLista::AbrirEscolhas => {
                let v: Vec<_> = self.listas.escolher.drain(..).map(|f| (f, Some(0))).collect();
                if !v.is_empty() {
                    self.abrir_dialogo_simples(Dialogo::Substitutas(v));
                }
            }
            AcaoLista::EscolherSubstituta(i, j) => {
                if let Some(Dialogo::Substitutas(v)) = self.listas.dialogo.as_mut()
                    && let Some(x) = v.get_mut(*i)
                {
                    x.1 = *j;
                }
            }
            AcaoLista::DesfazerTrocas(ids) => {
                self.fechar_menu_ctx();
                match self.motor.desfazer_trocas(ids) {
                    Ok(n) => {
                        self.recarregar_listas();
                        self.avisar(
                            if n == 1 {
                                tr!("Troca desfeita: a faixa voltou a ser a que não foi encontrada").to_owned()
                            } else {
                                trf!("{a0} trocas desfeitas", a0 = crate::render::formatar_num(n as u64))
                            },
                            false,
                        );
                    }
                    Err(e) => self.avisar(trf!("Não deu para desfazer: {e}", e = e), true),
                }
            }
            AcaoLista::ManterTrocas => {
                if let Some(id) = self.listas.sel
                    && self.motor.com_banco(|b| b.esquecer_trocas(id)).is_ok()
                {
                    self.listas.trocas = Rc::default();
                }
            }
            AcaoLista::TirarFaltando => {
                let Some(id) = self.listas.sel else { return };
                // sem a coleção lida, todas pareceriam faltar
                if self.colecao.is_none() {
                    return;
                }
                // a partir do que o banco tem, não da tela: ela fica vazia quando a leitura falha
                let antes = match self.motor.com_banco(|b| b.faixas_da_playlist(id)) {
                    Ok(v) => v,
                    Err(e) => {
                        self.avisar(trf!("Não deu: {e}", e = e), true);
                        return;
                    }
                };
                let ficam: Vec<String> = antes
                    .iter()
                    .filter(|c| self.listas.por_caminho.contains_key(*c))
                    .cloned()
                    .collect();
                let saem = antes.len() - ficam.len();
                match self.motor.com_banco(|b| b.definir_faixas_da_playlist(id, &ficam)) {
                    Ok(_) => {
                        self.recarregar_listas();
                        self.avisar_com_desfazer(
                            trf!("{a0} fora da playlist", a0 = plural_faixas(saem)),
                            Acao::Lista(AcaoLista::DevolverFaixas(id, antes)),
                        );
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            AcaoLista::DevolverFaixas(id, v) => match self.motor.com_banco(|b| b.definir_faixas_da_playlist(*id, v)) {
                Ok(_) => self.recarregar_listas(),
                Err(e) => self.avisar(trf!("Não deu para desfazer: {e}", e = e), true),
            },
            AcaoLista::Estrelas { caminhos, n } => self.dar_estrelas(caminhos.clone(), *n, cx),
            AcaoLista::Amar { caminhos, amada } => {
                let amada = *amada;
                match self.motor.amar(caminhos, amada) {
                    Ok(()) => {
                        self.contar_amei_aos_servicos(caminhos, amada);
                        self.mudar_na_colecao(caminhos, |f| f.amada = amada);
                        self.depois_de_mudar_faixas();
                        self.tocar_som(if amada { Som::Chegou } else { Som::Enviado });
                        let chave = "pulso_amei".to_owned();
                        self.mola(&chave, || crate::mola::Mola::de("bouncy", 1.0))
                            .saltar_para(0.6);
                        self.alvo(&chave, "bouncy", 1.0);
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            AcaoLista::JuntarRepetidas => match self.motor.juntar_playlists_repetidas() {
                Ok(n) => {
                    self.recarregar_listas();
                    self.avisar(
                        trf!(
                            "{a0} repetidas saíram; ficou a mais antiga de cada",
                            a0 = crate::slsk_ui::plural(n, tr!("playlist"), tr!("playlists"))
                        ),
                        false,
                    );
                }
                Err(e) => self.avisar(trf!("Não deu para juntar as playlists: {e}", e = e), true),
            },
            AcaoLista::ExtrasDoMenu(p) => {
                self.listas.menu_extras = *p;
                self.mola("menu_pagina", || crate::mola::Mola::de("snappy", 0.0))
                    .saltar_para(0.0);
                self.alvo("menu_pagina", "snappy", 1.0);
            }
            AcaoLista::PaginaDoMenu(p) => {
                self.listas.pagina_menu = *p;
                self.mola("menu_pagina", || crate::mola::Mola::de("snappy", 0.0))
                    .saltar_para(0.0);
                self.alvo("menu_pagina", "snappy", 1.0);
            }
            AcaoLista::NovaNoMenu => {
                self.listas.nova_no_menu = true;
                self.nome_lista.update(cx, |s, cx| {
                    s.set_value("", window, cx);
                    s.focus(window, cx);
                });
            }
            AcaoLista::CriarNoMenu => {
                let nome = self.nome_lista.read(cx).value().trim().to_owned();
                let Some(m) = self.menu.clone() else { return };
                if nome.is_empty() {
                    self.tocar_som(Som::Atencao);
                    return;
                }
                let caminhos = self.caminhos_de_ids(&m.ids);
                let r = self.motor.com_banco(|b| {
                    let id = b.criar_playlist(&nome, None, "")?;
                    b.adicionar_a_playlist(id, &caminhos, false)?;
                    Ok(id)
                });
                self.fechar_menu_ctx();
                match r {
                    Ok(id) => {
                        self.marcar_destaque(id);
                        self.recarregar_listas();
                        self.avisar(
                            trf!(
                                "Playlist “{nome}” criada com {a0}",
                                nome = nome,
                                a0 = plural_faixas(caminhos.len())
                            ),
                            false,
                        );
                        self.tocar_som(Som::Chegou);
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            AcaoLista::ExportarAvaliacoes => self.exportar_avaliacoes(cx),
            AcaoLista::ImportarAvaliacoes => self.importar_avaliacoes(cx),
            AcaoLista::Confirmar => self.confirmar_dialogo(window, cx),
            AcaoLista::Fechar => self.fechar_dialogo(window, cx),
            AcaoLista::VerAtalhos => self.abrir_dialogo_simples(Dialogo::Atalhos),
            AcaoLista::Regra(e) => self.editar_regra(e, window, cx),
            AcaoLista::Filtrar(f) => {
                if self.listas.filtro != *f {
                    self.listas.filtro = f.clone();
                    self.recalcular_itens();
                    self.alvo_trocar_lista();
                }
            }
            AcaoLista::Dinamica => {
                let Some(p) = self.listas.selecionada().cloned() else {
                    return;
                };
                let (Some(r), Some((campo, valor))) = (Regras::de_json(&p.regras), self.listas.filtro.clone()) else {
                    return;
                };
                match r.com_filtro(campo, &valor) {
                    Some(nova) => {
                        let nome = format!("{} · {valor}", p.nome);
                        self.abrir_regras(None, p.pasta, &nome, nova, window, cx);
                    }
                    None => self.avisar(
                        tr!(
                            "Esta lista casa “qualquer uma” das regras; o filtro não dá para somar. Troque por “todas”."
                        ),
                        true,
                    ),
                }
            }
            AcaoLista::Sortear => {
                self.listas.semente = self
                    .listas
                    .semente
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                self.recalcular_itens();
                self.alvo_trocar_lista();
            }
        }
    }

    /// A linha da playlist recém-criada (ou que ganhou faixas) acende no acento e apaga devagar.
    /// Teclado na tela de playlists: ↑/↓ andam nas faixas, ←/→ trocam de playlist (na ordem da
    /// árvore), Enter toca a partir da faixa, Delete tira a faixa (playlists guardadas).
    /// `false` quando a tecla não é desta tela.
    pub fn tecla_playlists(&mut self, tecla: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tela != Tela::Playlists || self.menu.is_some() || self.listas.dialogo.is_some() {
            return false;
        }
        if matches!(tecla, "left" | "right") {
            let ordem: Vec<i64> = self
                .listas
                .arvore()
                .into_iter()
                .filter_map(|(_, n)| match n {
                    NoArvore::Playlist(id) => Some(id),
                    NoArvore::Pasta(_) => None,
                })
                .collect();
            if ordem.is_empty() {
                return false;
            }
            let i = self.listas.sel.and_then(|s| ordem.iter().position(|&x| x == s));
            let j = match (i, tecla) {
                (None, _) => 0,
                (Some(i), "left") => i.saturating_sub(1),
                (Some(i), _) => (i + 1).min(ordem.len() - 1),
            };
            if Some(j) != i {
                self.executar_lista(&AcaoLista::Selecionar(ordem[j]), window, cx);
                self.cursor.remove(&Tela::Playlists);
            }
            return true;
        }
        let n = self.listas.itens.len();
        if n == 0 {
            return false;
        }
        let c = self.cursor.get(&Tela::Playlists).copied().unwrap_or(0).min(n - 1);
        match tecla {
            "enter" if self.cursor_visivel => {
                self.executar_lista(
                    &AcaoLista::Tocar {
                        aleatorio: false,
                        inicio: c,
                    },
                    window,
                    cx,
                );
                return true;
            }
            "delete" if self.cursor_visivel => {
                let guardada = self.listas.selecionada().is_some_and(|p| p.regras.trim().is_empty());
                if guardada {
                    self.executar_lista(&AcaoLista::RemoverPosicoes(vec![c]), window, cx);
                    let n = self.listas.itens.len();
                    if n > 0 {
                        self.cursor.insert(Tela::Playlists, c.min(n - 1));
                    }
                }
                return guardada;
            }
            _ => {}
        }
        let novo = if !self.cursor_visivel {
            c
        } else {
            match tecla {
                "down" => (c + 1).min(n - 1),
                "up" => c.saturating_sub(1),
                "home" => 0,
                "end" => n - 1,
                "pagedown" => (c + 10).min(n - 1),
                "pageup" => c.saturating_sub(10),
                _ => return false,
            }
        };
        if !matches!(tecla, "down" | "up" | "home" | "end" | "pagedown" | "pageup") {
            return false;
        }
        self.cursor_visivel = true;
        self.cursor.insert(Tela::Playlists, novo);
        self.rolagem("playlist")
            .scroll_to_item(novo, gpui_kit::ScrollStrategy::Nearest);
        true
    }

    pub fn marcar_destaque(&mut self, id: i64) {
        self.listas.destaque = Some((id, Instant::now()));
        self.mola("destaque", || crate::mola::Mola::de("gentle", 0.0))
            .saltar_para(1.0);
        self.alvo("destaque", "gentle", 0.0);
    }

    fn alvo_trocar_lista(&mut self) {
        self.mola("lista_troca", || crate::mola::Mola::de("smooth", 1.0))
            .saltar_para(0.0);
        self.alvo("lista_troca", "smooth", 1.0);
    }

    fn contar_dentro(&self, pasta: i64) -> usize {
        let mut pastas = vec![pasta];
        let mut i = 0;
        while i < pastas.len() {
            let p = pastas[i];
            pastas.extend(self.listas.pastas.iter().filter(|x| x.pai == Some(p)).map(|x| x.id));
            i += 1;
        }
        self.listas
            .playlists
            .iter()
            .filter(|p| p.pasta.is_some_and(|x| pastas.contains(&x)))
            .count()
    }

    fn editar_regra(&mut self, e: &EdicaoRegra, window: &mut Window, cx: &mut Context<Self>) {
        // um campo novo precisa de janela para nascer; cria antes de pegar o editor emprestado
        let novo = matches!(e, EdicaoRegra::Adicionar).then(|| self.campo_de_valor("", window, cx));
        let Some(Dialogo::Regras(ed)) = self.listas.dialogo.as_mut() else {
            return;
        };
        self.listas.erro_dialogo = None;
        match e {
            EdicaoRegra::Adicionar => {
                if let Some((ent, sub)) = novo {
                    ed.regras.regras.push(Regra {
                        campo: Campo::Artista,
                        op: Op::Contem,
                        valor: String::new(),
                    });
                    ed.valores.push(ent.clone());
                    ed._assinaturas.push(sub);
                    ent.update(cx, |s, cx| s.focus(window, cx));
                }
            }
            EdicaoRegra::Remover(i) => {
                if *i < ed.regras.regras.len() {
                    ed.regras.regras.remove(*i);
                    ed.valores.remove(*i);
                }
            }
            EdicaoRegra::Campo(i, c) => {
                if let Some(r) = ed.regras.regras.get_mut(*i) {
                    let tipo_antes = r.campo.tipo();
                    r.campo = *c;
                    if !c.operadores().contains(&r.op) {
                        r.op = c.operadores()[0];
                    }
                    if c.tipo() == TipoCampo::SimNao {
                        r.valor = "sim".into();
                    } else if c.tipo() != tipo_antes
                        && let Some(ent) = ed.valores.get(*i)
                    {
                        ent.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                }
            }
            EdicaoRegra::Op(i, o) => {
                if let Some(r) = ed.regras.regras.get_mut(*i) {
                    r.op = *o;
                }
            }
            EdicaoRegra::Valor(i, v) => {
                if let Some(r) = ed.regras.regras.get_mut(*i) {
                    r.valor = v.clone();
                }
            }
            EdicaoRegra::Todas(t) => ed.regras.todas = *t,
            EdicaoRegra::Ordem(o) => ed.regras.ordem = *o,
            EdicaoRegra::Decrescente(d) => ed.regras.decrescente = *d,
            EdicaoRegra::Limitar(l) => {
                ed.regras.limite = l.then(|| Limite {
                    quanto: ed.limite.read(cx).value().trim().parse().unwrap_or(25),
                    medida: ed.regras.limite.map_or(Medida::Faixas, |x| x.medida),
                });
            }
            EdicaoRegra::Medida(m) => {
                if let Some(l) = ed.regras.limite.as_mut() {
                    l.medida = *m;
                } else {
                    ed.regras.limite = Some(Limite { quanto: 25, medida: *m });
                }
            }
            EdicaoRegra::Modelo(m) => {
                if let Some((nome, r)) = Regras::modelos().into_iter().nth(*m) {
                    let id = ed.id;
                    let pasta = ed.pasta;
                    self.abrir_regras(id, pasta, nome, r, window, cx);
                }
            }
        }
    }

    // ------------------------------------------------------------------ substitutas

    /// Procura, por trás, uma cópia na coleção para as faixas que sumiram da playlist `id` e troca as certas.
    /// `manual`: a pessoa pediu (mostra o resultado mesmo sem nada achado e já abre a escolha das duvidosas).
    pub fn procurar_substitutas(&mut self, id: i64, so: Option<Vec<String>>, manual: bool, cx: &mut Context<Self>) {
        if self.listas.procurando == Some(id) {
            return;
        }
        self.listas.procurando = Some(id);
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { motor.substitutas(id, so.as_deref()) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.listas.procurando = None;
                match r {
                    Ok(r) => me.depois_das_substitutas(id, r, manual),
                    Err(e) => {
                        if manual {
                            me.avisar(trf!("Não deu para procurar substitutas: {e}", e = e), true);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn depois_das_substitutas(&mut self, id: i64, r: engine::Substitutas, manual: bool) {
        let escolher = r.escolher.len();
        if r.trocadas > 0 {
            self.recarregar_listas();
            self.tocar_som(Som::Chegou);
        }
        let mut duvidas = r.escolher;
        if manual {
            if self.listas.sel == Some(id) {
                self.listas.escolher.clear();
            }
        } else if self.listas.sel == Some(id) {
            self.listas.escolher = std::mem::take(&mut duvidas);
        }
        if !manual && r.trocadas == 0 && escolher == 0 {
            return;
        }
        let mut partes = Vec::new();
        if r.trocadas > 0 {
            partes.push(trf!(
                "{a0} trocadas por uma cópia da coleção",
                a0 = plural_faixas(r.trocadas)
            ));
        }
        if escolher > 0 {
            partes.push(trf!(
                "{a0} para escolher",
                a0 = crate::render::formatar_num(escolher as u64)
            ));
        }
        if r.sem_par > 0 {
            partes.push(trf!("{a0} sem par", a0 = crate::render::formatar_num(r.sem_par as u64)));
        }
        if partes.is_empty() {
            partes.push(tr!("Nenhuma faixa para substituir").to_owned());
        }
        self.avisar(partes.join(" · "), false);
        if manual && !duvidas.is_empty() {
            if self.listas.dialogo.is_none() {
                let v: Vec<_> = duvidas.into_iter().map(|f| (f, Some(0))).collect();
                self.abrir_dialogo_simples(Dialogo::Substitutas(v));
            } else if self.listas.sel == Some(id) {
                self.listas.escolher = duvidas;
            }
        }
    }

    // ------------------------------------------------------------------ estrelas

    /// Estrelas na hora na interface; o banco e (se a configuração deixar) os arquivos, por trás.
    fn dar_estrelas(&mut self, caminhos: Vec<String>, n: u32, cx: &mut Context<Self>) {
        let n = n.min(5);
        self.mudar_na_colecao(&caminhos, |f| f.nota = n);
        self.depois_de_mudar_faixas();
        self.tocar_som(Som::Enviado);
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { motor.avaliar(&caminhos, n) })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(falhas) if falhas.is_empty() => {}
                    Ok(falhas) => {
                        let (arq, motivo) = &falhas[0];
                        let nome = std::path::Path::new(arq)
                            .file_name()
                            .map(|x| x.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let mais = if falhas.len() > 1 {
                            trf!(" (e mais {a0})", a0 = falhas.len() - 1)
                        } else {
                            String::new()
                        };
                        me.avisar(
                            trf!(
                                "Estrelas salvas no app, mas não no arquivo {nome}{mais}: {motivo}",
                                nome = nome,
                                mais = mais,
                                motivo = motivo
                            ),
                            true,
                        );
                    }
                    Err(e) => me.avisar(trf!("Não consegui salvar as estrelas: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ arquivos

    fn exportar(&mut self, id: i64, formato: Formato, cx: &mut Context<Self>) {
        let Some(p) = self.listas.playlist(id).cloned() else {
            return;
        };
        if self.listas.sel != Some(id) {
            self.listas.sel = Some(id);
            self.recalcular_itens();
        }
        let entradas: Vec<Entrada> = {
            let c = self.colecao.clone();
            self.listas
                .itens
                .iter()
                .map(|it| match (it.fi, &c) {
                    (Some(fi), Some(c)) => {
                        let f = &c.faixas[fi];
                        Entrada {
                            caminho: f.caminho.clone(),
                            titulo: f.titulo_ou_arquivo().to_owned(),
                            artista: f.artistas.join("; "),
                            album: f.album.clone(),
                            duracao_ms: f.duracao_ms,
                        }
                    }
                    _ => Entrada {
                        caminho: it.caminho.clone(),
                        ..Entrada::default()
                    },
                })
                .collect()
        };
        let sugestao = nome_de_arquivo(&p.nome, formato).to_string_lossy().to_string();
        let rx = cx.prompt_for_new_path(&pasta_de_musica(), Some(&sugestao));
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut destino))) = rx.await else { return };
            if Formato::do_caminho(&destino).is_none() {
                destino.set_extension(formato.extensao());
            }
            let r = motor.exportar_playlist(&p.nome, &entradas, &destino);
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(()) => {
                        me.avisar(
                            format!(
                                "“{}” exportada em {}",
                                p.nome,
                                destino
                                    .file_name()
                                    .map(|x| x.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ),
                            false,
                        );
                        me.tocar_som(Som::Enviado);
                    }
                    Err(e) => me.avisar(trf!("Não consegui exportar: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn importar(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.colecao.clone() else {
            self.avisar(tr!("Espere a coleção carregar para importar."), true);
            return;
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr!("Importar").into()),
        });
        let motor = self.motor.clone();
        let pasta = self.pasta_da_selecao();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(arquivos))) = rx.await else { return };
            let r = cx
                .background_executor()
                .spawn(async move {
                    arquivos
                        .iter()
                        .map(|a| (a.clone(), motor.importar_playlist(a, &c, pasta)))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                let mut ultima = None;
                let mut faltando_tudo = Vec::new();
                let mut achadas = 0;
                let mut nomes = Vec::new();
                for (arq, res) in r {
                    match res {
                        Ok((id, imp)) => {
                            ultima = Some(id);
                            achadas += imp.caminhos.len();
                            faltando_tudo.extend(imp.faltando);
                            nomes.push(
                                arq.file_stem()
                                    .map(|x| x.to_string_lossy().to_string())
                                    .unwrap_or_default(),
                            );
                        }
                        Err(e) => me.avisar(
                            format!(
                                "{}: {e}",
                                arq.file_name()
                                    .map(|x| x.to_string_lossy().to_string())
                                    .unwrap_or_default()
                            ),
                            true,
                        ),
                    }
                }
                if let Some(id) = ultima {
                    me.listas.sel = Some(id);
                    me.marcar_destaque(id);
                    me.recarregar_listas();
                    if me.tela != Tela::Playlists {
                        me.ir(Tela::Playlists);
                    }
                    if faltando_tudo.is_empty() {
                        me.avisar(
                            trf!(
                                "“{a0}” importada: {a1}",
                                a0 = nomes.join("”, “"),
                                a1 = plural_faixas(achadas)
                            ),
                            false,
                        );
                        me.tocar_som(Som::Chegou);
                    } else {
                        me.listas.mostrar(Dialogo::Faltando {
                            nome: nomes.join(", "),
                            achadas,
                            faltando: faltando_tudo,
                        });
                        me.listas.dialogo_fechando = false;
                        me.mola("dialogo", || crate::mola::Mola::de("smooth", 0.0))
                            .saltar_para(0.0);
                        me.alvo("dialogo", "smooth", 1.0);
                        me.tocar_som(Som::Atencao);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Pasta onde nasce o que for criado agora: a da playlist selecionada.
    pub fn pasta_da_selecao(&self) -> Option<i64> {
        self.listas.selecionada().and_then(|p| p.pasta)
    }

    fn exportar_avaliacoes(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_new_path(&pasta_de_musica(), Some("avaliacoes-audiophile.json"));
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(destino))) = rx.await else { return };
            let r = motor.exportar_avaliacoes(&destino);
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(n) => me.avisar(trf!("Backup de {a0} salvo", a0 = plural_faixas(n)), false),
                    Err(e) => me.avisar(trf!("Não consegui salvar o backup: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn importar_avaliacoes(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("Restaurar").into()),
        });
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(arqs))) = rx.await else { return };
            let Some(origem) = arqs.into_iter().next() else { return };
            let r = motor.importar_avaliacoes(&origem);
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(n) => {
                        me.avisar(trf!("Avaliações restauradas em {a0}", a0 = plural_faixas(n)), false);
                        me.carregar_colecao(cx);
                    }
                    Err(e) => me.avisar(trf!("Não consegui restaurar: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ------------------------------------------------------------------ contar o que foi ouvido

    /// Chamado a cada evento do player: conta a faixa como ouvida ao passar da metade (ou de 4 minutos).
    pub fn acompanhar_ouvida(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.atual.clone() else { return };
        if self.listas_ouvindo().is_none_or(|o| o.caminho != at.caminho) {
            self.ouvindo = Some(Ouvindo {
                caminho: at.caminho.clone(),
                id: at.id,
                contada: false,
            });
        }
        let dur = self.duracao().unwrap_or(at.duracao_ms as f64 / 1000.0);
        if dur <= 0.0 {
            return;
        }
        let limiar = (dur / 2.0).min(240.0);
        let pos = self.inst.posicao;
        let Some(o) = self.ouvindo.as_mut() else { return };
        if o.contada || pos < limiar {
            return;
        }
        o.contada = true;
        let quando = agora_s();
        let r = Reproducao {
            faixa_id: (o.id > 0).then_some(o.id),
            caminho: o.caminho.clone(),
            titulo: at.titulo.clone(),
            artistas: at.artistas.clone(),
            album: at.album.clone(),
            duracao_ms: (dur * 1000.0) as u64,
            quando,
            tocado_ms: (pos * 1000.0) as u64,
            aparelho: "desktop".into(),
        };
        let caminho = r.caminho.clone();
        let motor = self.motor.clone();
        let gravar = cx.background_executor().spawn(async move {
            let _ = motor.registrar_ouvida(&r);
        });
        cx.spawn(async move |this, cx| {
            gravar.await;
            let _ = this.update(cx, |me, cx| {
                me.estatisticas_mudaram();
                cx.notify();
            });
        })
        .detach();
        self.mudar_na_colecao(std::slice::from_ref(&caminho), |f| {
            f.tocada_vezes += 1;
            f.tocada_em = quando;
        });
        self.depois_de_mudar_faixas();
    }

    fn listas_ouvindo(&self) -> Option<&Ouvindo> {
        self.ouvindo.as_ref()
    }

    /// "Próxima" antes de a faixa contar como ouvida: um pulo.
    pub fn contar_pulo_se_preciso(&mut self) {
        if let Some(o) = self.ouvindo.as_mut()
            && !o.contada
            && self.inst.posicao > 0.5
        {
            o.contada = true;
            let motor = self.motor.clone();
            let c = o.caminho.clone();
            std::thread::spawn(move || {
                let _ = motor.registrar_pulo(&c);
            });
        }
    }
}

pub fn plural_faixas(n: usize) -> String {
    if n == 1 {
        tr!("1 faixa").into()
    } else {
        trf!("{n} faixas", n = n)
    }
}

/// O que impede salvar as regras (texto pronto para mostrar), se houver.
pub fn erro_nas_regras(r: &Regras) -> Option<String> {
    for (i, x) in r.regras.iter().enumerate() {
        match x.campo.tipo() {
            TipoCampo::Numero | TipoCampo::Dias => {
                if x.valor.trim().replace(',', ".").parse::<f64>().is_err() {
                    return Some(trf!("A regra {a0} precisa de um número.", a0 = i + 1));
                }
            }
            TipoCampo::Texto => {
                if x.valor.trim().is_empty() {
                    return Some(trf!("A regra {a0} está sem valor.", a0 = i + 1));
                }
            }
            TipoCampo::SimNao => {}
        }
    }
    if r.limite.is_some_and(|l| l.quanto == 0) {
        return Some(tr!("O limite precisa ser maior que zero.").into());
    }
    None
}

/// Texto dobrado para busca (sem acento, sem caixa), aparado.
pub fn dobrar_busca(s: &str) -> String {
    crate::app::dobrar(s.trim())
}

/// R7.9: os cinco artistas e os três gêneros que mais aparecem nas faixas `fis` (para as fichas de
/// filtro da lista inteligente). Só valem os que aparecem em pelo menos duas faixas e não em todas.
pub fn facetas(c: &Colecao, fis: &[usize]) -> Vec<(Campo, String, usize)> {
    let mut v = Vec::new();
    for (campo, quantos) in [(Campo::Artista, 5), (Campo::Genero, 3)] {
        let mut conta: HashMap<String, (String, usize)> = HashMap::new();
        for &i in fis {
            let f = &c.faixas[i];
            let vs = if campo == Campo::Genero {
                &f.generos
            } else {
                &f.artistas
            };
            for s in vs {
                if s.trim().is_empty() {
                    continue;
                }
                conta.entry(core_store::dobrar(s)).or_insert_with(|| (s.clone(), 0)).1 += 1;
            }
        }
        let mut l: Vec<(String, usize)> = conta.into_values().filter(|(_, n)| *n >= 2 && *n < fis.len()).collect();
        l.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.extend(l.into_iter().take(quantos).map(|(s, n)| (campo, s, n)));
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn regras_sem_valor_nao_salvam() {
        let mut r = Regras::default();
        assert_eq!(erro_nas_regras(&r), None);
        r.regras[0].valor = "três".into();
        assert!(erro_nas_regras(&r).unwrap().contains("número"));
        r.regras[0] = Regra {
            campo: Campo::Artista,
            op: Op::Contem,
            valor: " ".into(),
        };
        assert!(erro_nas_regras(&r).unwrap().contains("sem valor"));
        r.regras[0].valor = "Björk".into();
        r.limite = Some(Limite {
            quanto: 0,
            medida: Medida::Faixas,
        });
        assert!(erro_nas_regras(&r).unwrap().contains("limite"));
    }

    #[test]
    fn arvore_esconde_o_que_esta_em_pasta_fechada() {
        let mut l = Listas {
            pastas: vec![
                PastaPlaylist {
                    id: 1,
                    nome: "Rock".into(),
                    pai: None,
                },
                PastaPlaylist {
                    id: 2,
                    nome: "Anos 80".into(),
                    pai: Some(1),
                },
            ],
            ..Default::default()
        };
        let pl = |id, nome: &str, pasta| Playlist {
            id,
            nome: nome.into(),
            pasta,
            regras: String::new(),
            criada: 0,
            modificada: 0,
            faixas: 0,
        };
        l.playlists = vec![
            pl(10, "Zebra", None),
            pl(11, "abacaxi", None),
            pl(12, "Dentro", Some(2)),
        ];
        // fechada: só a pasta e as playlists da raiz (ordem sem caixa)
        assert_eq!(
            l.arvore(),
            vec![
                (0, NoArvore::Pasta(1)),
                (0, NoArvore::Playlist(11)),
                (0, NoArvore::Playlist(10))
            ]
        );
        l.abertas.insert(1);
        l.abertas.insert(2);
        assert_eq!(
            l.arvore(),
            vec![
                (0, NoArvore::Pasta(1)),
                (1, NoArvore::Pasta(2)),
                (2, NoArvore::Playlist(12)),
                (0, NoArvore::Playlist(11)),
                (0, NoArvore::Playlist(10))
            ]
        );
        assert_eq!(l.pastas_em_ordem().len(), 2);
    }
}
