//! O tutorial (AFAZERES §4): o estado da tela, o que cada passo vê agora e para onde ele leva. A regra de cada passo é
//! do motor (`engine::guia`); aqui só se juntam os fatos da sessão e se abrem as telas de verdade.

pub(crate) mod boas_vindas;
pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use engine::guia::{DoBanco, Fatos, Marcas, Passo, Sinal, Situacao};
use engine::soulseek::Estado;
use gpui_kit::{Bounds, Context, Pixels, ScrollHandle, Window};

use crate::app::{Acao, Casca, Tela};
use crate::dialogos::Dialogo;
use crate::sons::Som;
use crate::telas::config::{AcaoConfig, Secao};
use crate::telas::slsk::{Aba, AcaoSlsk, TesteBusca, plural};

/// Com o tutorial à vista, o banco é relido de tempos em tempos (um evento perdido não trava um passo).
const RELER: Duration = Duration::from_secs(5);
/// Depois de um download, por quanto tempo se espera a Esteira pegar o que chegou (ela aguarda a pasta sossegar).
const CHEGOU: Duration = Duration::from_secs(600);
/// O silêncio que a Esteira espera, com folga: antes disso, um pedido parado é de outra coisa.
const SOSSEGA: Duration = Duration::from_secs(150);
/// Onde a pessoa baixa o app do celular.
const PAGINA_DO_APP: &str = "https://github.com/Alamuto/audiophile-releases/releases/latest";
/// Quanto tempo o destaque espera pelo clique.
const DESTAQUE: Duration = Duration::from_secs(45);

/// As ajudas curtas, abertas onde a dúvida aparece e no fim do tutorial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topico {
    Ideia,
    Equivalencias,
    Plugins,
    Soulseek,
    Resultados,
    Esteira,
    Descobrir,
    Ouvir,
    Fora,
}

impl Topico {
    pub const TODOS: [Topico; 9] = [
        Topico::Ideia,
        Topico::Equivalencias,
        Topico::Plugins,
        Topico::Soulseek,
        Topico::Resultados,
        Topico::Esteira,
        Topico::Descobrir,
        Topico::Ouvir,
        Topico::Fora,
    ];

    pub fn titulo(self) -> &'static str {
        match self {
            Topico::Ideia => tr!("Como o Audiophile funciona"),
            Topico::Equivalencias => tr!("Do Spotify para cá: onde está cada coisa"),
            Topico::Plugins => tr!("O que são os plugins"),
            Topico::Soulseek => tr!("O que é o Soulseek"),
            Topico::Resultados => tr!("Como escolher um resultado"),
            Topico::Esteira => tr!("O que a Esteira faz"),
            Topico::Descobrir => tr!("Como achar música nova"),
            Topico::Ouvir => tr!("Ouvir no celular sem baixar"),
            Topico::Fora => tr!("O celular fora de casa"),
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Topico::Ideia => "lightbulb",
            Topico::Equivalencias => "repeat",
            Topico::Plugins => "plug",
            Topico::Soulseek => "radio",
            Topico::Resultados => "search",
            Topico::Esteira => "workflow",
            Topico::Descobrir => "compass",
            Topico::Ouvir => "smartphone",
            Topico::Fora => "wifi",
        }
    }

    /// Parágrafos curtos.
    pub fn textos(self) -> Vec<&'static str> {
        match self {
            Topico::Ideia => vec![
                tr!("No Spotify a música fica no servidor deles. Aqui ela é sua: são arquivos no seu computador."),
                tr!(
                    "O PC procura, baixa, arruma e toca. O celular toca a coleção do PC pela rede e guarda as que você mais ouve."
                ),
            ],
            Topico::Equivalencias => Vec::new(),
            Topico::Plugins => vec![
                tr!(
                    "São programas pequenos que você instala em Configurações › Plugins. Cada um faz uma coisa: baixar músicas, trazer letras, corrigir informações ou achar links."
                ),
                tr!(
                    "Com um que baixa músicas, procure na aba Plugins da Busca ou cole um link. O que chega passa pela Esteira, como tudo."
                ),
            ],
            Topico::Soulseek => vec![
                tr!(
                    "É uma rede em que pessoas trocam as próprias coleções. Não há um catálogo central: cada resultado é um arquivo no computador de alguém."
                ),
                tr!(
                    "Por isso a mesma busca muda de um dia para o outro, e um download pode esperar a vez ou parar se a pessoa desligar o computador."
                ),
                tr!(
                    "O nome da sua conta é público. Os outros veem só as músicas que você compartilha e o que acompanha os discos (letras, capas, encarte)."
                ),
            ],
            Topico::Resultados => vec![
                tr!("FLAC guarda o som inteiro e ocupa mais. MP3 de 320 já soa muito bem e baixa mais rápido."),
                tr!("Dê preferência a quem está sem fila: começa na hora. Os outros fazem você esperar a vez."),
                tr!(
                    "Não achou? Tente só o artista, ou só parte do título. Na Wishlist, o app repete a busca por você de tempos em tempos."
                ),
            ],
            Topico::Esteira => vec![
                tr!(
                    "Ela procura o que você pede (site do link, plugins e Soulseek) e, depois do download, trabalha sozinha: confere se o arquivo está inteiro, completa os dados e a capa, e guarda na pasta certa."
                ),
                tr!(
                    "No fim, prepara a cópia que vai para o celular. Se precisar de você, o pedido aparece em \"Esperando você\"."
                ),
            ],
            Topico::Descobrir => vec![
                tr!("O Descobrir toca trechos do que você já tem e quase não ouve."),
                tr!("\"Começar rádio\", no menu de uma música, monta uma fila com as parecidas da sua coleção."),
                tr!(
                    "\"Completar a discografia\", no menu de um artista, mostra os álbuns que faltam e pede os que você quiser."
                ),
            ],
            Topico::Ouvir => vec![
                tr!(
                    "A coleção inteira do PC aparece no celular e toca na hora, sem baixar antes. Em casa vai o arquivo original; fora, uma versão leve."
                ),
                tr!(
                    "As 200 mais ouvidas e as “Amei” ficam guardadas no celular, em boa qualidade, e tocam até no avião. Para guardar mais, use “Baixar no celular”, no menu de um álbum ou de uma música."
                ),
                tr!(
                    "O PC precisa estar ligado, com o Audiophile aberto. Enquanto ele estiver aberto, o computador não dorme; a tela pode apagar."
                ),
            ],
            Topico::Fora => vec![
                tr!(
                    "O celular acha o PC sozinho, em qualquer rede, sem abrir porta no roteador. O que está baixado toca mesmo sem rede."
                ),
                tr!(
                    "Quando as duas redes não deixam a ligação direta, a música passa, cifrada, por um servidor de apoio, a até 96 kbps. Aí as baixadas esperam o caminho direto."
                ),
                tr!(
                    "Em “Diagnóstico da conexão”, no celular, dá para ver por onde a música chega e quanto ela gastou neste mês."
                ),
            ],
        }
    }
}

/// A tabela Spotify → Audiophile. Só entra o que existe no app.
pub fn equivalencias() -> Vec<(&'static str, &'static str)> {
    vec![
        (tr!("Músicas curtidas"), tr!("Amei, na sua biblioteca")),
        (tr!("Playlists"), tr!("Playlists, na barra lateral")),
        (tr!("Rádio da música"), tr!("\"Começar rádio\", no menu da música")),
        (tr!("Descobertas"), tr!("Descobrir, só com o que você já tem")),
        (tr!("Letra e fila"), tr!("Os botões na barra de baixo")),
        (tr!("Equalizador"), tr!("Configurações › Reprodução")),
        (
            tr!("Retrospectiva"),
            tr!("Estatísticas: o ícone de barras no topo da janela"),
        ),
        (tr!("Spotify Connect"), tr!("O celular controla o que toca no PC")),
        (
            tr!("Modo offline"),
            tr!("As mais ouvidas e as “Amei” já ficam no celular"),
        ),
        (
            tr!("Seguir artistas"),
            tr!("“Acompanhar”, no artista do Catálogo, na Busca: avisa quando sai disco novo"),
        ),
    ]
}

/// A dica curta da primeira visita a uma aba (as funções novas se aprendem onde se usam): chave guardada, ícone,
/// texto. Só as abas cujo próprio cabeçalho não diz isso.
pub fn dica_da_tela(t: Tela) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match t {
        Tela::Soulseek => (
            "soulseek",
            "radio",
            tr!("A pasta da coleção é compartilhada sozinha. No Soulseek, cada um divide o que tem."),
        ),
        Tela::Esteira => (
            "esteira",
            "workflow",
            tr!("Tudo o que você baixa passa por aqui: a Esteira confere, arruma os nomes e põe na coleção."),
        ),
        Tela::Plugins => (
            "plugins",
            "plug",
            tr!("Os plugins procuram em outros lugares. O app não vem com nenhum: instale só os de quem você confia."),
        ),
        Tela::Spotify => (
            "spotify",
            "inbox",
            tr!("O que faltar fica marcado na playlist, e “Baixar o que falta” pede tudo de uma vez."),
        ),
        Tela::Aparelhos => (
            "aparelhos",
            "smartphone",
            tr!("Pareado, o celular toca a coleção inteira do PC, em casa ou fora, sem baixar antes."),
        ),
        _ => return None,
    })
}

/// Para onde um passo leva; o destaque acende no alvo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destino {
    Spotify,
    Conta,
    /// Instalar um plugin.
    Plugins,
    /// Procurar nos plugins.
    Musicas,
    Buscar,
    Esteira,
    Aparelhos,
}

impl Destino {
    /// Os ids que podem estar na tela (o alvo muda com o estado dela).
    pub fn alvos(self) -> &'static [&'static str] {
        match self {
            // o começo, a prévia do arquivo, o andamento ou o resumo: a tela muda com o que já veio
            Destino::Spotify => &[
                "sp_exportify",
                "sp_trazer",
                "sp_ligar",
                "sp_pausar",
                "sp_denovo",
                "sp_todas_baixar",
            ],
            Destino::Conta => &["slsk_criar"],
            Destino::Plugins => &["plugin_escolher"],
            Destino::Musicas => &["proc_ir", "proc_instalar"],
            // sem conta, a aba mostra a entrada; desconectado, o botão de conectar
            Destino::Buscar => &["slsk_campo", "slsk_criar", "slsk_conectar"],
            Destino::Esteira => &["est_ligar_v", "est_colecao"],
            Destino::Aparelhos => &["ap_ligar_v", "ap_qr"],
        }
    }
}

/// O primeiro download sugerido a quem chega sem música: um álbum que a própria banda liberou de graça (2008,
/// Creative Commons) e que é fácil de achar no Soulseek.
pub const SUGESTAO: &str = "Nine Inch Nails The Slip";

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoGuia {
    /// Abre o tutorial (do menu, do lembrete, do cartão que acompanha).
    Abrir,
    /// O fim das boas-vindas: o primeiro passo que falta, na tela de verdade, sem abrir a lista.
    Comecar,
    /// Abre ou fecha um passo na lista.
    Passo(Passo),
    Ir(Passo, Destino),
    /// Conecta, se preciso, e faz a busca de teste.
    Testar,
    LerPastas,
    TocarBaixada(i64),
    /// "Não uso celular": pula o passo, ou desfaz.
    Pular(Passo, bool),
    /// A página com o app do celular.
    PaginaDoApp,
    /// Busca a sugestão de primeiro download.
    Sugestao,
    Topico(Topico),
    /// A ajuda num diálogo, no lugar da dúvida.
    Ver(Topico),
    /// Fecha o cartão que acompanha nas outras telas.
    Largar,
    /// O cartão que acompanha passa ao próximo passo que falta, ali mesmo.
    Seguir,
    /// "Entendi" na dica da primeira visita.
    DicaVista,
    LembreteNao,
}

/// O tom da frase de um passo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TomGuia {
    Bom,
    Andando,
    Atencao,
    Neutro,
}

pub struct BotaoGuia {
    pub icone: &'static str,
    pub rotulo: &'static str,
    pub acao: Acao,
}

pub struct GuiaUi {
    /// Passo das boas-vindas abertas (0 a 2), ou fechadas.
    pub boas_vindas: Option<usize>,
    pub boas_vindas_fechando: bool,
    pub marcas: Marcas,
    /// `None` até a primeira leitura.
    pub banco: Option<DoBanco>,
    pub sujo: bool,
    relendo: bool,
    vigiando: bool,
    /// O passo aberto na lista; `None`: o próximo por fazer.
    pub aberto: Option<Passo>,
    pub fechados: bool,
    /// O passo que a pessoa foi fazer noutra tela.
    pub acompanhando: Option<Passo>,
    /// A dica da primeira visita à vista: some ao trocar de tela ou no "Entendi".
    pub dica: Option<Tela>,
    /// Acabou de sair das boas-vindas: quando o banco responder, o cartão mostra o primeiro passo que falta.
    pub comecar: bool,
    alvos: &'static [&'static str],
    alvo_desde: Instant,
    /// Onde o alvo foi desenhado (para rolar até ele).
    pub caixa: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub rolar: bool,
    antes: Option<[bool; Passo::TODOS.len()]>,
    /// Quando o último download terminou, nesta sessão.
    pub chegou: Option<Instant>,
    /// Onde o passo aberto foi desenhado, e se falta rolar a lista até ele.
    pub caixa_passo: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub mostrar_passo: bool,
    /// O lembrete apareceu nesta sessão: fica até a pessoa responder ou fechar o app.
    pub lembrete: bool,
    pub topico: Option<Topico>,
    pub rolagem: ScrollHandle,
    /// Captura de tela (`--abrir guia…`): fatos de exemplo.
    pub demo: Option<Fatos>,
}

impl GuiaUi {
    pub fn novo(motor: &engine::Motor) -> Self {
        let mut marcas = motor.guia_marcas();
        // quem já passou das boas-vindas antes de o tutorial existir: o convite conta a partir de agora
        if marcas.convite_em == 0 && motor.config().interface.boas_vindas {
            marcas.convite_em = crate::telas::playlists::agora_s();
            let _ = motor.guia_marcar(&marcas);
        }
        // só para quem chega de mãos vazias: sem pastas e sem nada no banco
        let cfg = motor.config();
        let abrir_boas_vindas = !cfg.interface.boas_vindas
            && cfg.biblioteca.pastas.is_empty()
            && motor.contagens().is_ok_and(|c| c.faixas == 0);
        Self {
            boas_vindas: abrir_boas_vindas.then_some(0),
            boas_vindas_fechando: false,
            marcas,
            banco: None,
            sujo: true,
            relendo: false,
            vigiando: false,
            aberto: None,
            fechados: false,
            acompanhando: None,
            comecar: false,
            dica: None,
            alvos: &[],
            alvo_desde: Instant::now(),
            caixa: Rc::default(),
            rolar: false,
            antes: None,
            chegou: None,
            caixa_passo: Rc::default(),
            mostrar_passo: false,
            lembrete: false,
            topico: None,
            rolagem: ScrollHandle::new(),
            demo: None,
        }
    }
}

impl Casca {
    pub fn guia_fatos(&self) -> Fatos {
        if let Some(f) = &self.guia.demo {
            return f.clone();
        }
        let cfg = self.motor.config();
        let s = &self.slsk;
        let conta = if self.motor.soulseek_tem_senha() {
            cfg.soulseek.usuario.trim().to_owned()
        } else {
            String::new()
        };
        let bib = &cfg.biblioteca;
        Fatos {
            spotify_trouxe: self.spotify.trouxe(),
            conta,
            sinal: if matches!(s.estado, Estado::Recusado { .. }) || s.conta_ativa == Some(false) {
                Sinal::Recusada
            } else if matches!(s.teste, TesteBusca::Vazia(_)) {
                Sinal::SemResposta
            } else {
                Sinal::Nenhum
            },
            tem_pasta: !bib.colecao.as_os_str().is_empty() || !bib.pastas.is_empty(),
            lendo: self.varredura.is_some(),
            do_banco: self.guia.banco.clone().unwrap_or_default(),
            marcas: self.guia.marcas.clone(),
        }
    }

    fn guia_guardar(&mut self, m: Marcas) {
        if let Err(e) = self.motor.guia_marcar(&m) {
            tracing::warn!("tutorial: {e}");
        }
        self.guia.marcas = m;
    }

    /// O convite do fim das boas-vindas foi mostrado: o lembrete conta a partir daqui.
    pub fn guia_convidado(&mut self) {
        if self.guia.marcas.convite_em == 0 {
            let m = Marcas {
                convite_em: crate::telas::playlists::agora_s(),
                ..self.guia.marcas.clone()
            };
            self.guia_guardar(m);
        }
    }

    /// Alguém respondeu a uma busca: é a prova de que a conta funciona.
    pub fn guia_rede_respondeu(&mut self) {
        // o teste tinha passado do prazo, mas a rede responde
        if matches!(self.slsk.teste, TesteBusca::Vazia(_)) {
            self.slsk.teste = TesteBusca::Nenhum;
        }
        let Estado::Conectado { usuario, .. } = &self.slsk.estado else {
            return;
        };
        if self.guia.marcas.respondeu_para != *usuario {
            let m = Marcas {
                respondeu_para: usuario.clone(),
                ..self.guia.marcas.clone()
            };
            self.guia_guardar(m);
            self.guia_conferir();
        }
    }

    /// Trocou de conta: o que a antiga provou não vale para a nova.
    pub fn guia_trocou_conta(&mut self, antes: &str, agora: &str) {
        if antes.trim().is_empty() || antes == agora || !self.guia.marcas.respondeu_para.is_empty() {
            return;
        }
        let m = Marcas {
            respondeu_para: antes.to_owned(),
            ..self.guia.marcas.clone()
        };
        self.guia_guardar(m);
    }

    /// Relê o banco se algo mudou.
    pub fn guia_reler(&mut self, cx: &mut Context<Self>) {
        self.spotify_reler(cx);
        if !self.guia.sujo || self.guia.relendo || self.guia.demo.is_some() {
            return;
        }
        self.guia.sujo = false;
        self.guia.relendo = true;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.guia_do_banco() })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.guia.relendo = false;
                match r {
                    Ok(b) => me.guia.banco = Some(b),
                    Err(e) => tracing::warn!("tutorial: {e}"),
                }
                me.guia_conferir();
                cx.notify();
            });
        })
        .detach();
    }

    /// A tela do tutorial, ou o cartão que acompanha, está à vista.
    pub fn guia_ao_mostrar(&mut self, cx: &mut Context<Self>) {
        if self.guia.vigiando || self.guia.demo.is_some() {
            return;
        }
        self.guia.vigiando = true;
        cx.tarefa(async move |this, cx| {
            loop {
                let vivo = this.update(cx, |me, cx| {
                    if me.tela != Tela::Guia && me.guia.acompanhando.is_none() {
                        me.guia.vigiando = false;
                        return false;
                    }
                    me.guia.sujo = true;
                    me.guia_reler(cx);
                    me.esteira_ao_mostrar(cx);
                    me.aparelhos_ao_mostrar(cx);
                    true
                });
                if !matches!(vivo, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(RELER).await;
            }
        })
        .detach();
    }

    /// Guarda o que acabou de ser provado e festeja o passo que fechou à vista da pessoa.
    pub fn guia_conferir(&mut self) {
        if self.guia.banco.is_none() || self.spotify.quadro.is_none() || self.guia.demo.is_some() {
            return;
        }
        let f = self.guia_fatos();
        if let Some(m) = f.marcas_novas() {
            self.guia_guardar(m);
        }
        if std::mem::take(&mut self.guia.comecar) {
            self.guia.acompanhando = f.proximo();
            self.mola("guia_acomp", || crate::mola::Mola::de("smooth", 0.0))
                .saltar_para(0.0);
            self.alvo("guia_acomp", "smooth", 1.0);
        }
        let agora = Passo::TODOS.map(|p| f.situacao(p) == Situacao::Feito);
        let Some(antes) = self.guia.antes.replace(agora) else {
            return;
        };
        for (i, p) in Passo::TODOS.into_iter().enumerate() {
            if !agora[i] || antes[i] {
                continue;
            }
            if self.tela == Tela::Guia || self.guia.acompanhando == Some(p) {
                let k = format!("guia_ok{i}");
                self.mola(&k, || crate::mola::Mola::de("bouncy", 0.0)).saltar_para(0.0);
                self.alvo(&k, "bouncy", 1.0);
                self.tocar_som(Som::Chegou);
            }
            // o seguinte se abre sozinho
            if self.guia.aberto.is_none_or(|a| a == p) {
                self.guia_abrir_passo(f.proximo_depois(p));
            }
        }
    }

    /// Abre um passo na lista e o traz à vista. `None`: o próximo por fazer.
    fn guia_abrir_passo(&mut self, p: Option<Passo>) {
        self.guia.fechados = false;
        self.guia.aberto = p;
        self.guia.caixa_passo.set(None);
        self.guia.mostrar_passo = true;
        self.mola("guia_abre", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("guia_abre", "smooth", 1.0);
    }

    /// Teclas na tela do tutorial. `true`: tratada.
    pub fn guia_tecla(&mut self, tecla: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let f = self.guia_fatos();
        let aberto = self.guia_aberto(&f);
        let i = aberto.and_then(|p| Passo::TODOS.iter().position(|q| *q == p));
        match tecla {
            "down" => self.guia_abrir_passo(Some(Passo::TODOS[i.map_or(0, |i| (i + 1).min(Passo::TODOS.len() - 1))])),
            "up" => self.guia_abrir_passo(Some(
                Passo::TODOS[i.map_or(Passo::TODOS.len() - 1, |i| i.saturating_sub(1))],
            )),
            "enter" => {
                let Some(b) = aberto.and_then(|p| self.guia_botoes(p, &f).into_iter().next()) else {
                    return false;
                };
                self.executar(&b.acao, window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// A dica da primeira visita a esta tela: marcada como vista assim que aparece (não volta), e fica até trocar
    /// de tela ou o "Entendi". Nada por cima das boas-vindas nem do tutorial.
    pub fn guia_dica_agora(&mut self) -> Option<(&'static str, &'static str)> {
        if self.guia.dica.is_some_and(|t| t != self.tela) {
            self.guia.dica = None;
        }
        let (chave, icone, texto) = dica_da_tela(self.tela)?;
        // no meio de uma importação a dica não ajuda e cobriria a prévia numa janela pequena
        if self.tela == Tela::Spotify && self.spotify.fase() != crate::telas::spotify::Fase::Inicio {
            return None;
        }
        if self.guia.dica == Some(self.tela) {
            return Some((icone, texto));
        }
        if self.guia.boas_vindas.is_some()
            || self.guia.demo.is_some()
            || self.guia.marcas.dicas.iter().any(|d| d == chave)
        {
            return None;
        }
        let mut m = self.guia.marcas.clone();
        m.dicas.push(chave.to_owned());
        self.guia_guardar(m);
        self.guia.dica = Some(self.tela);
        Some((icone, texto))
    }

    // ------------------------------------------------------------------ destaque

    /// Este id é o alvo do passo em andamento?
    pub fn guia_destaca(&self, id: &str) -> bool {
        self.guia.alvos.contains(&id) && self.guia.alvo_desde.elapsed() < DESTAQUE
    }

    /// Há um alvo aceso nesta tela: o cartão que acompanha encolhe e deixa a tela falar.
    pub fn guia_destacando(&self) -> bool {
        !self.guia.alvos.is_empty() && self.guia.alvo_desde.elapsed() < DESTAQUE
    }

    pub fn guia_apagar_destaque(&mut self) {
        self.guia.alvos = &[];
        self.guia.rolar = false;
    }

    // ------------------------------------------------------------------ o que cada passo diz

    /// O que o app vê agora neste passo.
    pub fn guia_frase(&self, p: Passo, f: &Fatos) -> (TomGuia, String) {
        use TomGuia::*;
        let s = |t: &str| t.to_owned();
        match p {
            Passo::Musica => self.guia_frase_musica(f),
            Passo::Tocar => match f.situacao(p) {
                Situacao::Feito => (Bom, s(tr!("Já tocou. A sua coleção inteira fica na barra lateral."))),
                _ if f.situacao(Passo::Musica) != Situacao::Feito => {
                    (Neutro, s(tr!("Assim que houver música na coleção, é só tocar.")))
                }
                _ => (
                    Neutro,
                    s(tr!(
                        "Toque a primeira. Depois, é só dar dois cliques em qualquer faixa."
                    )),
                ),
            },
            Passo::Celular => self.guia_frase_celular(f),
        }
    }

    fn guia_frase_musica(&self, f: &Fatos) -> (TomGuia, String) {
        use TomGuia::*;
        let s = |t: &str| t.to_owned();
        match f.situacao(Passo::Musica) {
            Situacao::Atencao => {
                return (
                    Atencao,
                    trf!(
                        "Não achei a pasta {p}. Conecte o disco e leia de novo, ou escolha outra.",
                        p = f
                            .do_banco
                            .pasta_sumida
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ),
                );
            }
            Situacao::Feito => {
                return (
                    Bom,
                    trf!(
                        "A coleção tem {n}.",
                        n = plural(f.do_banco.colecao.faixas, tr!("música"), tr!("músicas"))
                    ),
                );
            }
            _ => {}
        }
        if f.lendo {
            return (Andando, s(tr!("Lendo a pasta…")));
        }
        if !f.tem_fonte() {
            return if f.tem_pasta {
                (
                    Neutro,
                    s(tr!(
                        "A pasta está vazia. Baixe a primeira música por um plugin ou pelo Soulseek."
                    )),
                )
            } else {
                (
                    Neutro,
                    s(tr!(
                        "Sem música ainda? Baixe a primeira pelo Soulseek ou por um plugin."
                    )),
                )
            };
        }
        // há de onde baixar: o caminho do primeiro download
        if !f.conta.is_empty() && !f.do_banco.plugins {
            match &self.slsk.estado {
                Estado::Conectando => return (Andando, s(tr!("Entrando no Soulseek…"))),
                Estado::Recusado { motivo } => {
                    return (
                        Atencao,
                        trf!(
                            "O Soulseek recusou a entrada: {m}",
                            m = crate::telas::slsk::motivo_login(motivo)
                        ),
                    );
                }
                // sem internet, servidor fora: o app tenta de novo sozinho, e a frase diz quando
                Estado::Esperando { .. } => {
                    return (
                        Atencao,
                        crate::telas::slsk::texto_conexao(&self.slsk.estado, None).0
                            + ". "
                            + tr!("Confira a sua internet. O app continua tentando sozinho."),
                    );
                }
                Estado::Substituido => {
                    return (Atencao, crate::telas::slsk::aviso_substituido(self.slsk.outro_programa));
                }
                Estado::SemPorta { erro } => {
                    return (
                        Atencao,
                        crate::telas::slsk::aviso_sem_porta(self.slsk.outro_programa, erro),
                    );
                }
                _ => {}
            }
        }
        match self.guia_estagio(f) {
            Estagio::SemEsteira => (
                Neutro,
                s(tr!("Ligue a Esteira: é ela que põe na coleção o que você baixar.")),
            ),
            Estagio::SemConta => (Atencao, s(tr!("O Soulseek está desconectado. Conecte para buscar."))),
            Estagio::Baixando => (
                Andando,
                s(tr!("Baixando. No Soulseek, ele pode esperar a vez na fila da pessoa.")),
            ),
            Estagio::Chegou => (
                Andando,
                s(tr!("Chegou! A Esteira espera uns 2 minutos e então põe na coleção.")),
            ),
            Estagio::Arrumando => (Andando, s(tr!("Chegou. A Esteira está arrumando."))),
            Estagio::Parado => (
                Atencao,
                s(tr!("Um pedido parou e precisa de você: veja o motivo na Esteira.")),
            ),
            Estagio::Pronta | Estagio::Pedir => (
                Neutro,
                s(tr!(
                    "Busque uma música e baixe um resultado. Ela entra na coleção sozinha."
                )),
            ),
        }
    }

    fn guia_frase_celular(&self, f: &Fatos) -> (TomGuia, String) {
        use TomGuia::*;
        let s = |t: &str| t.to_owned();
        if f.situacao(Passo::Celular) == Situacao::Pulado {
            return (Neutro, s(tr!("Você disse que não usa o celular com o app.")));
        }
        if self.guia.demo.is_none()
            && self
                .aparelhos
                .lista
                .iter()
                .any(|a| a.estado == sync::aparelhos::EstadoAparelho::Pendente)
        {
            return (
                Atencao,
                s(tr!("Um aparelho está pedindo para entrar. Confira o nome e permita.")),
            );
        }
        if f.do_banco.pareados > 0 {
            return (
                Bom,
                s(tr!(
                    "Pareado. No celular, toque em qualquer música: ela vem do PC na hora."
                )),
            );
        }
        if self.tela == Tela::Aparelhos && !self.motor.config().rede.ligada {
            return (
                Neutro,
                s(tr!(
                    "Clique em \"Ligar a conexão\": o código para o celular aparece em seguida."
                )),
            );
        }
        (
            Neutro,
            s(tr!(
                "Instale o app no Android e toque em Parear. Ele toca a coleção inteira do PC, sem baixar."
            )),
        )
    }

    /// Onde está o primeiro download, do pedido até chegar à coleção.
    pub fn guia_estagio(&self, f: &Fatos) -> Estagio {
        use core_pipeline::estados::Estado as E;
        if f.do_banco.baixadas.uma.is_some() {
            return Estagio::Pronta;
        }
        if self.guia.demo.is_some() {
            return Estagio::Pedir;
        }
        let ps = &self.esteira.pedidos;
        if ps.iter().any(|p| {
            matches!(
                p.estado,
                E::Verificando | E::Importando | E::Convertendo | E::Sincronizando
            )
        }) {
            return Estagio::Arrumando;
        }
        if self
            .slsk
            .downloads
            .values()
            .any(|t| t.estado.ativa() || t.estado.na_fila())
            || ps.iter().any(|p| !p.estado.terminal() && !p.estado.esperando())
        {
            return Estagio::Baixando;
        }
        if !self.motor.esteira_ligada() {
            return Estagio::SemEsteira;
        }
        // terminou de baixar e a Esteira ainda não pegou: sem isto, o passo voltava a mandar procurar
        let chegou = self.guia.chegou.map(|t| t.elapsed());
        if chegou.is_some_and(|t| t < SOSSEGA) {
            return Estagio::Chegou;
        }
        if ps.iter().any(|p| p.estado.esperando() || p.estado == E::Erro) {
            return Estagio::Parado;
        }
        if chegou.is_some_and(|t| t < CHEGOU) {
            return Estagio::Chegou;
        }
        if !self.slsk.conectado() && !f.do_banco.plugins {
            return Estagio::SemConta;
        }
        Estagio::Pedir
    }

    /// O que dá para fazer neste passo agora; o primeiro é o principal. Nunca vazio enquanto falta algo: sempre há
    /// um próximo passo claro (sem pasta, sem conta, sem plugin ou sem internet).
    pub fn guia_botoes(&self, p: Passo, f: &Fatos) -> Vec<BotaoGuia> {
        let b = |icone, rotulo, acao| BotaoGuia {
            icone,
            rotulo,
            acao: Acao::Guia(acao),
        };
        let pasta = |rotulo| BotaoGuia {
            icone: "folder-open",
            rotulo,
            acao: Acao::Config(AcaoConfig::EscolherColecao),
        };
        let sit = f.situacao(p);
        match p {
            Passo::Musica => {
                if sit == Situacao::Atencao {
                    return vec![
                        b("refresh-cw", tr!("Ler de novo"), AcaoGuia::LerPastas),
                        pasta(tr!("Escolher outra")),
                    ];
                }
                if sit == Situacao::Feito || f.lendo {
                    return vec![pasta(tr!("Trocar a pasta"))];
                }
                let plugin = b("plug", tr!("Instalar um plugin"), AcaoGuia::Ir(p, Destino::Plugins));
                let soulseek = b("radio", tr!("Usar o Soulseek"), AcaoGuia::Ir(p, Destino::Conta));
                let spotify = b("inbox", tr!("Trazer do Spotify"), AcaoGuia::Ir(p, Destino::Spotify));
                if !f.tem_fonte() {
                    // a pasta já foi perguntada nas boas-vindas: quem pulou provavelmente não tem música
                    let mut v = vec![soulseek, plugin];
                    if !f.tem_pasta {
                        v.push(pasta(tr!("Escolher a pasta")));
                    }
                    v.push(spotify);
                    return v;
                }
                let onde = if f.do_banco.plugins {
                    Destino::Musicas
                } else {
                    Destino::Buscar
                };
                let buscar = b("search", tr!("Buscar uma música"), AcaoGuia::Ir(p, onde));
                let esteira = |r| b("workflow", r, AcaoGuia::Ir(p, Destino::Esteira));
                let entrar = |rotulo| BotaoGuia {
                    icone: "pencil",
                    rotulo,
                    acao: Acao::Slsk(AcaoSlsk::Entrar),
                };
                if !f.conta.is_empty() && !f.do_banco.plugins {
                    match &self.slsk.estado {
                        Estado::Recusado { .. } => return vec![entrar(tr!("Corrigir a conta")), plugin],
                        Estado::Conectando => return vec![entrar(tr!("Trocar de conta"))],
                        Estado::Esperando { .. } | Estado::Substituido | Estado::SemPorta { .. } => {
                            return vec![b("refresh-cw", tr!("Tentar agora"), AcaoGuia::Testar), plugin];
                        }
                        _ => {}
                    }
                }
                match self.guia_estagio(f) {
                    Estagio::SemEsteira => vec![esteira(tr!("Ligar a Esteira"))],
                    Estagio::SemConta => vec![b("plug", tr!("Conectar"), AcaoGuia::Testar), plugin],
                    Estagio::Pedir | Estagio::Pronta if f.do_banco.plugins => vec![buscar, spotify],
                    Estagio::Pedir | Estagio::Pronta => {
                        vec![buscar, b("sparkles", tr!("Buscar a sugestão"), AcaoGuia::Sugestao)]
                    }
                    Estagio::Parado => vec![esteira(tr!("Ver na Esteira")), buscar],
                    _ => vec![esteira(tr!("Ver na Esteira"))],
                }
            }
            Passo::Tocar => match f.do_banco.baixadas.uma.or(f.do_banco.colecao.uma) {
                Some(id) if sit != Situacao::Feito => {
                    vec![b("play", tr!("Tocar agora"), AcaoGuia::TocarBaixada(id))]
                }
                _ => Vec::new(),
            },
            Passo::Celular => {
                let mut v = vec![b(
                    "smartphone",
                    if f.do_banco.pareados > 0 {
                        tr!("Ver os aparelhos")
                    } else {
                        tr!("Parear o celular")
                    },
                    AcaoGuia::Ir(p, Destino::Aparelhos),
                )];
                if !sit.resolvido() {
                    v.push(b("download", tr!("Baixar o app"), AcaoGuia::PaginaDoApp));
                    v.push(b("x", tr!("Não uso celular"), AcaoGuia::Pular(p, true)));
                }
                v
            }
        }
    }

    // ------------------------------------------------------------------ ações

    pub fn executar_guia(&mut self, a: &AcaoGuia, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoGuia::Abrir => {
                if self.guia.boas_vindas.is_some() && !self.guia.boas_vindas_fechando {
                    self.passo_boas_vindas(None);
                }
                self.guia_abrir(window, cx);
            }
            AcaoGuia::Comecar => {
                if self.guia.boas_vindas.is_some() && !self.guia.boas_vindas_fechando {
                    self.passo_boas_vindas(None);
                }
                self.guia.sujo = true;
                self.guia.comecar = true;
                self.guia_reler(cx);
                self.guia_ao_mostrar(cx);
            }
            AcaoGuia::LembreteNao => self.guia.lembrete = false,
            AcaoGuia::Passo(p) => {
                if self.guia_aberto(&self.guia_fatos()) == Some(*p) {
                    self.guia.fechados = true;
                } else {
                    self.guia_abrir_passo(Some(*p));
                }
            }
            AcaoGuia::Ir(p, d) => self.guia_levar(*p, *d, window, cx),
            AcaoGuia::Testar => {
                if self.slsk.conectado() {
                    self.testar_busca(cx);
                } else {
                    self.slsk.teste = TesteBusca::Nenhum;
                    self.slsk.testar = true;
                    self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Conectar), window, cx);
                }
            }
            AcaoGuia::LerPastas => {
                self.slsk_ligar(cx);
                if self.guia_fatos().do_banco.pasta_sumida.is_some() {
                    // a pasta voltou: a biblioteca relê e a esteira sobe de novo (ou diz que ela ainda falta)
                    self.colecao_mudou(cx);
                } else {
                    self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Reescanear), window, cx);
                }
            }
            AcaoGuia::TocarBaixada(id) => {
                self.executar(&Acao::TocarFaixa(*id), window, cx);
                // tocou pelo tutorial: o passo fecha na hora, sem esperar o banco
                if !self.guia.marcas.ouviu {
                    let m = Marcas {
                        ouviu: true,
                        ..self.guia.marcas.clone()
                    };
                    self.guia_guardar(m);
                    self.guia_conferir();
                }
            }
            AcaoGuia::Pular(p, sim) => {
                self.guia_pular(*p, *sim);
                let depois = self.guia_fatos().proximo_depois(*p);
                self.guia_abrir_passo(depois);
            }
            AcaoGuia::PaginaDoApp => cx.open_url(PAGINA_DO_APP),
            AcaoGuia::Sugestao => {
                self.guia_levar(Passo::Musica, Destino::Buscar, window, cx);
                self.slsk
                    .campo_busca
                    .update(cx, |s, cx| s.set_value(SUGESTAO, window, cx));
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Buscar), window, cx);
            }
            AcaoGuia::Topico(t) => {
                self.guia.topico = (self.guia.topico != Some(*t)).then_some(*t);
                self.mola("guia_topico", || crate::mola::Mola::de("smooth", 0.0))
                    .saltar_para(0.0);
                self.alvo("guia_topico", "smooth", 1.0);
            }
            AcaoGuia::Ver(t) => self.abrir_dialogo_simples(Dialogo::Ajuda(*t)),
            AcaoGuia::DicaVista => self.guia.dica = None,
            AcaoGuia::Seguir => {
                let f = self.guia_fatos();
                self.guia.acompanhando = self.guia.acompanhando.and_then(|p| f.proximo_depois(p));
                self.guia_apagar_destaque();
                self.mola("guia_acomp", || crate::mola::Mola::de("smooth", 0.0))
                    .saltar_para(0.0);
                self.alvo("guia_acomp", "smooth", 1.0);
            }
            AcaoGuia::Largar => {
                self.guia.acompanhando = None;
                self.guia_apagar_destaque();
            }
        }
        cx.notify();
    }

    /// Marca (ou desmarca) um passo como "não é para mim". Só o celular se pula: os outros levam à música.
    pub fn guia_pular(&mut self, p: Passo, sim: bool) {
        if p != Passo::Celular || self.guia.marcas.celular_pulado == sim {
            return;
        }
        let m = Marcas {
            celular_pulado: sim,
            ..self.guia.marcas.clone()
        };
        self.guia_guardar(m);
    }

    fn guia_abrir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // de volta de outra tela: o mesmo passo, ou o seguinte se ele terminou
        let f = self.guia_fatos();
        let passo = self.guia.acompanhando.take().and_then(|p| {
            if f.situacao(p).resolvido() {
                f.proximo_depois(p)
            } else {
                Some(p)
            }
        });
        self.guia_abrir_passo(passo);
        self.guia.lembrete = false;
        self.guia_apagar_destaque();
        self.guia.sujo = true;
        // abriu o tutorial: não há mais o que lembrar
        if !self.guia.marcas.lembrete_visto {
            let m = Marcas {
                lembrete_visto: true,
                ..self.guia.marcas.clone()
            };
            self.guia_guardar(m);
        }
        self.ir_pela_aba(Tela::Guia, window, cx);
        // o foco pode ter ficado na busca da tela de antes, e o teclado daqui não responderia
        window.focus(&self.foco, cx);
        self.guia_ao_mostrar(cx);
    }

    /// O passo aberto na lista: o escolhido, ou o próximo por fazer.
    pub fn guia_aberto(&self, f: &Fatos) -> Option<Passo> {
        if self.guia.fechados {
            return None;
        }
        self.guia.aberto.or_else(|| f.proximo())
    }

    fn guia_levar(&mut self, p: Passo, d: Destino, window: &mut Window, cx: &mut Context<Self>) {
        // foi fazer: o "agora não" de antes já não vale
        self.guia_pular(p, false);
        let ja = self.guia_fatos().situacao(p) == Situacao::Feito;
        self.guia.acompanhando = (!ja).then_some(p);
        match d {
            Destino::Spotify => self.ir_pela_aba(Tela::Spotify, window, cx),
            // a entrada fica na aba Buscar: quem deixou outra aba aberta não acharia o botão
            Destino::Conta => {
                self.ir_pela_aba(Tela::Soulseek, window, cx);
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Aba(Aba::Buscar)), window, cx);
            }
            Destino::Plugins => {
                self.ir_pela_aba(Tela::Config, window, cx);
                self.executar(&Acao::Config(AcaoConfig::Secao(Secao::Plugins)), window, cx);
            }
            Destino::Musicas => {
                self.ir_pela_aba(Tela::Plugins, window, cx);
                let aba = crate::telas::procurar::AcaoProcurar::Aba(engine::plugins::Tipo::Baixar);
                self.executar(&crate::app::Acao::Procurar(aba.clone()), window, cx);
            }
            Destino::Buscar => {
                self.ir_pela_aba(Tela::Soulseek, window, cx);
                self.executar(&crate::app::Acao::Slsk(AcaoSlsk::Aba(Aba::Buscar)), window, cx);
            }
            Destino::Esteira => self.ir_pela_aba(Tela::Esteira, window, cx),
            Destino::Aparelhos => self.ir_pela_aba(Tela::Aparelhos, window, cx),
        }
        // um passo já feito não precisa de seta; o botão de instalar plugin fica no meio das configurações
        self.guia.alvos = if ja { &[] } else { d.alvos() };
        self.guia.alvo_desde = Instant::now();
        self.guia.caixa.set(None);
        self.guia.rolar = d == Destino::Plugins;
        self.mola("guia_acomp", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("guia_acomp", "smooth", 1.0);
        self.guia_ao_mostrar(cx);
    }

    /// O lembrete do Início. Marca como visto assim que aparece: não volta na próxima abertura.
    pub fn guia_lembrete(&mut self, janela_ativa: bool) -> bool {
        if self.guia.lembrete {
            return true;
        }
        // só conta como visto com a janela na frente da pessoa
        if self.guia.banco.is_none() || self.spotify.quadro.is_none() || !janela_ativa {
            return false;
        }
        if self.guia.boas_vindas.is_some() || !self.guia_fatos().lembrar(crate::telas::playlists::agora_s()) {
            return false;
        }
        let m = Marcas {
            lembrete_visto: true,
            ..self.guia.marcas.clone()
        };
        self.guia_guardar(m);
        self.guia.lembrete = true;
        true
    }

    /// Estados prontos para as capturas (`--abrir guia…`), sem nada real.
    #[cfg(feature = "bancada")]
    pub fn guia_demo(&mut self, qual: &str) {
        let mut f = Fatos::default();
        let com_musica = |f: &mut Fatos| {
            f.tem_pasta = true;
            f.do_banco.colecao = core_store::guia::Colecao {
                faixas: 214,
                uma: Some(1),
                tocou: false,
            };
        };
        self.tela = Tela::Guia;
        match qual {
            "guia_plugin" => f.do_banco.plugins = true,
            "guia_conta" => {
                f.conta = "ouvinte_exemplo".into();
                f.marcas.respondeu_para = f.conta.clone();
            }
            "guia_vazio" => f.tem_pasta = true,
            "guia_tocar" | "guia_acomp" => com_musica(&mut f),
            "guia_celular" | "guia_alvo_celular" => {
                com_musica(&mut f);
                f.marcas.ouviu = true;
            }
            "guia_pronto" | "guia_pareado" => {
                com_musica(&mut f);
                f.marcas.ouviu = true;
                f.do_banco.pareados = 1;
                f.do_banco.sincronizados = usize::from(qual == "guia_pronto");
            }
            "guia_ajuda" => {
                self.guia.topico = Some(Topico::Equivalencias);
                self.guia
                    .rolagem
                    .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-420.0)));
            }
            "guia_lembrete" => {
                self.guia.lembrete = true;
                self.tela = Tela::Inicio;
            }
            _ => {}
        }
        let acompanhar = match qual {
            "guia_acomp" => Some((Passo::Tocar, None, Tela::Inicio)),
            "guia_alvo" => Some((Passo::Musica, Some(Destino::Conta), Tela::Soulseek)),
            "guia_alvo_plugin" => Some((Passo::Musica, Some(Destino::Plugins), Tela::Config)),
            "guia_alvo_celular" => Some((Passo::Celular, Some(Destino::Aparelhos), Tela::Aparelhos)),
            _ => None,
        };
        if let Some((p, d, tela)) = acompanhar {
            self.guia.acompanhando = Some(p);
            self.tela = tela;
            self.guia.alvos = d.map_or(&[], Destino::alvos);
            self.guia.alvo_desde = Instant::now();
            self.guia.rolar = d == Some(Destino::Plugins);
            self.mola("guia_acomp", || crate::mola::Mola::de("smooth", 1.0));
        }
        self.guia.banco = Some(f.do_banco.clone());
        self.guia.demo = Some(f);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estagio {
    SemEsteira,
    /// Sem conta, ou fora da rede: não há onde procurar.
    SemConta,
    Pedir,
    Baixando,
    /// Baixou; a Esteira ainda espera a pasta sossegar.
    Chegou,
    Arrumando,
    /// Um pedido espera a pessoa (ou falhou).
    Parado,
    Pronta,
}

impl Estagio {
    /// Em que trecho do caminho (0 pedir, 1 baixar, 2 arrumar, 3 tocar).
    pub fn trecho(self) -> usize {
        match self {
            Estagio::SemEsteira | Estagio::SemConta | Estagio::Pedir => 0,
            Estagio::Baixando | Estagio::Parado => 1,
            Estagio::Chegou | Estagio::Arrumando => 2,
            Estagio::Pronta => 3,
        }
    }
}
