//! Os diálogos e os menus suspensos: um de cada vez, por cima de qualquer tela. Cada tela põe aqui o que quer mostrar
//! ([`Dialogos::mostrar`]) e desenha o miolo; a moldura, a guarda contra cliques sem querer e o fechar são daqui.

use crate::app::{Acao, Casca};
use crate::sons::Som;
use crate::telas::playlists::{AcaoLista, DestinoNome, EditorRegras};
use gpui_kit::{Context, Window};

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
    ItemDeLista(crate::telas::config::Lista),
    Atalho(usize),
    // R3.6: entrar no Soulseek
    Soulseek,
    /// por que a busca do Soulseek volta vazia
    RedeSoulseek,
    /// substitutas em dúvida: a entrada e a opção escolhida (`None`: deixa como está)
    Substitutas(Vec<(core_store::substitutas::Falta, Option<usize>)>),
    // R5.5: o que vai para um aparelho
    Escolha(Box<crate::telas::aparelhos::EditorEscolha>),
    /// a prévia de um relato (em `feedback.pronto`)
    Relato,
    /// o app caiu na sessão anterior
    Queda,
    /// uma ajuda curta do tutorial
    Ajuda(crate::telas::guia::Topico),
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

/// O recado no pé de um diálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recado {
    /// ainda fazendo o que a pessoa pediu ("Falando com…"): o ícone gira
    Andamento(String),
    Erro(String),
}

/// O que está aberto por cima da tela.
#[derive(Default)]
pub struct Dialogos {
    pub dialogo: Option<Dialogo>,
    pub dialogo_fechando: bool,
    pub guarda: Guarda,
    /// A abertura do diálogo cujo conteúdo não coube e não tem lista própria: ele rola inteiro.
    pub inteiro: std::rc::Rc<std::cell::Cell<Option<u64>>>,
    pub recado: Option<Recado>,
    pub suspenso: Option<Suspenso>,
    pub suspenso_fechando: bool,
}

impl Dialogos {
    /// Põe um diálogo na tela. Sempre por aqui: é o que avisa a guarda de que ele acabou de aparecer.
    pub fn mostrar(&mut self, d: Dialogo) {
        self.dialogo = Some(d);
        self.guarda.nova();
    }
}

impl Casca {
    /// Abre um diálogo sem campos de texto.
    pub fn abrir_dialogo_simples(&mut self, d: Dialogo) {
        self.fechar_menu_ctx();
        self.dialogos.suspenso = None;
        self.dialogos.recado = None;
        self.dialogos.mostrar(d);
        self.dialogos.dialogo_fechando = false;
        self.mola("dialogo", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("dialogo", "smooth", 1.0);
        self.tocar_som(Som::Atencao);
    }

    pub fn fechar_dialogo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogos.dialogo.is_none() {
            return;
        }
        // Esc num passo de serviço volta ao painel, não fecha tudo
        if matches!(
            self.dialogos.dialogo,
            Some(Dialogo::Lastfm | Dialogo::LastfmEspera | Dialogo::ListenBrainz | Dialogo::Discord)
        ) {
            self.servicos.lastfm_espera = None;
            self.dialogos.recado = None;
            self.dialogos.mostrar(Dialogo::Servicos);
            return;
        }
        if matches!(self.dialogos.dialogo, Some(Dialogo::Editar))
            && let Some(e) = &self.editor
        {
            e.cancelar.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(e) = &self.imagens {
            e.cancelar.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.dialogos.dialogo_fechando = true;
        self.alvo("dialogo", "smooth", 0.0);
        if self.aparencia.reduzido {
            self.dialogos.dialogo = None;
        }
        window.focus(&self.foco, cx);
    }

    pub fn abrir_suspenso(&mut self, itens: Vec<ItemSuspenso>, x: f32, y: f32, largura: f32) {
        self.dialogos.suspenso = Some(Suspenso { itens, x, y, largura });
        self.dialogos.suspenso_fechando = false;
        self.mola("suspenso", || crate::mola::Mola::de("snappy", 0.0))
            .saltar_para(0.0);
        self.alvo("suspenso", "snappy", 1.0);
    }

    pub fn fechar_suspenso(&mut self) {
        if self.dialogos.suspenso.is_some() {
            self.dialogos.suspenso_fechando = true;
            self.alvo("suspenso", "snappy", 0.0);
        }
    }
}
