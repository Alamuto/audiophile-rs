//! "Serviços e integração": contas (Last.fm, ListenBrainz, Discord), downloads em segundo plano e
//! opções do Windows, num diálogo só (a tela de configurações chega na R2.7 e vai reaproveitá-lo).
//!
//! O login do Last.fm é pelo navegador: o programa pede um token, abre a página do Last.fm, e fica
//! perguntando a cada 2,5 s se a pessoa já autorizou (até 5 minutos). A senha nunca passa por aqui.

pub(crate) mod desenho;
pub(crate) mod letras_massa;

use crate::dialogos::Recado;
use crate::registro_ui::{Ouvir as _, Rodar as _};
use gpui_kit::Entity;
use std::time::{Duration, Instant};

use engine::config::Config;
use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext, Context, Window};

use crate::app::Casca;
use crate::dialogos::Dialogo;
use crate::sons::Som;

/// O estado da tela de Serviços e da procura de letras em massa.
#[derive(Default)]
pub struct ServicosUi {
    /// campos dos diálogos de serviço (chave, segredo, token, ID)
    pub campos: Vec<Entity<InputState>>,
    /// login do Last.fm em andamento: token e quando começou
    pub lastfm_espera: Option<(String, String, Instant)>,
    /// A procura de letras em massa em curso (e o resumo da última).
    pub letras_massa: Option<std::sync::Arc<engine::letras::Progresso>>,
    pub letras_resumo: Option<String>,
}

/// Opção liga/desliga do painel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcao {
    Letras,
    MusicBrainz,
    Capas,
    Artistas,
    /// "Mais tocadas" do artista (ListenBrainz)
    MaisTocadas,
    Midia,
    Icone,
    Minimizar,
    Fechar,
    Inverter,
    CapaNoIcone,
    Atalhos,
    Discord,
    /// Fica no registro do Windows, não na config (`sistema::iniciar_com_windows`).
    IniciarComWindows,
}

impl Opcao {
    pub fn ler(self, c: &Config) -> bool {
        match self {
            Opcao::Letras => c.servicos.baixar_letras,
            Opcao::MusicBrainz => c.servicos.metadados_musicbrainz,
            Opcao::Capas => c.servicos.baixar_capas,
            Opcao::Artistas => c.servicos.imagens_de_artistas,
            Opcao::MaisTocadas => c.servicos.mais_tocadas,
            Opcao::Midia => c.sistema.midia_do_sistema,
            Opcao::Icone => c.sistema.icone_na_bandeja,
            Opcao::Minimizar => c.sistema.minimizar_para_bandeja,
            Opcao::Fechar => c.sistema.fechar_para_bandeja,
            Opcao::Inverter => c.sistema.inverter_icone,
            Opcao::CapaNoIcone => c.sistema.capa_no_icone,
            Opcao::Atalhos => c.sistema.atalhos_globais,
            Opcao::Discord => c.discord.ligado,
            Opcao::IniciarComWindows => crate::sistema::inicia_com_windows(),
        }
    }

    fn mudar(self, c: &mut Config, v: bool) {
        match self {
            Opcao::Letras => c.servicos.baixar_letras = v,
            Opcao::MusicBrainz => c.servicos.metadados_musicbrainz = v,
            Opcao::Capas => c.servicos.baixar_capas = v,
            Opcao::Artistas => c.servicos.imagens_de_artistas = v,
            Opcao::MaisTocadas => c.servicos.mais_tocadas = v,
            Opcao::Midia => c.sistema.midia_do_sistema = v,
            Opcao::Icone => c.sistema.icone_na_bandeja = v,
            Opcao::Minimizar => c.sistema.minimizar_para_bandeja = v,
            Opcao::Fechar => c.sistema.fechar_para_bandeja = v,
            Opcao::Inverter => c.sistema.inverter_icone = v,
            Opcao::CapaNoIcone => c.sistema.capa_no_icone = v,
            Opcao::Atalhos => c.sistema.atalhos_globais = v,
            Opcao::Discord => c.discord.ligado = v,
            Opcao::IniciarComWindows => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoServico {
    Painel,
    /// `lastfm`, `listenbrainz` ou `discord`
    Conectar(&'static str),
    Desconectar(&'static str),
    Alternar(Opcao),
    AbrirUrl(String),
    /// "Abrir de novo" a página de autorização do Last.fm.
    ReabrirLastfm,
    VoltarAoPainel,
    /// Selo na capa do ícone: `nenhum`, `ambar` ou `app`.
    SeloIcone(&'static str),
}

impl Casca {
    pub fn executar_servico(&mut self, a: &AcaoServico, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoServico::Painel => self.abrir_dialogo_servico(Dialogo::Servicos, window, cx),
            AcaoServico::VoltarAoPainel => {
                self.servicos.lastfm_espera = None;
                self.dialogos.recado = None;
                self.dialogos.mostrar(Dialogo::Servicos);
            }
            AcaoServico::Conectar(s) => {
                let d = match *s {
                    "lastfm" => Dialogo::Lastfm,
                    "listenbrainz" => Dialogo::ListenBrainz,
                    _ => {
                        // Discord com ID já salvo: só liga
                        let id = self.motor.config().discord.id_aplicativo.clone();
                        if !id.trim().is_empty() {
                            self.alternar_opcao(Opcao::Discord, Some(true));
                            return;
                        }
                        Dialogo::Discord
                    }
                };
                self.abrir_dialogo_servico(d, window, cx);
            }
            AcaoServico::Desconectar(s) => {
                if *s == "discord" {
                    self.alternar_opcao(Opcao::Discord, Some(false));
                    return;
                }
                match self.motor.desconectar(s) {
                    Ok(()) => {
                        self.avisar(
                            if *s == "lastfm" {
                                tr!("Saiu do Last.fm. As escutas não vão mais para lá.")
                            } else {
                                tr!("Saiu do ListenBrainz. As escutas não vão mais para lá.")
                            },
                            false,
                        );
                        self.tocar_som(Som::Enviado);
                    }
                    Err(e) => self.avisar(trf!("Não deu: {e}", e = e), true),
                }
            }
            AcaoServico::Alternar(o) => self.alternar_opcao(*o, None),
            AcaoServico::SeloIcone(s) => {
                if let Err(e) = self.motor.mudar_config(|c| c.sistema.selo_no_icone = (*s).to_owned()) {
                    self.avisar(trf!("Não gravou a configuração: {e}", e = e.to_string()), true);
                }
                self.atualizar_icone_da_janela();
            }
            AcaoServico::AbrirUrl(u) => cx.open_url(u),
            AcaoServico::ReabrirLastfm => {
                if let Some((url, _, _)) = &self.servicos.lastfm_espera {
                    cx.open_url(url);
                }
            }
        }
    }

    fn alternar_opcao(&mut self, o: Opcao, valor: Option<bool>) {
        let novo = valor.unwrap_or(!o.ler(&self.motor.config()));
        if o == Opcao::IniciarComWindows {
            match crate::sistema::iniciar_com_windows(novo) {
                Ok(()) => self.tocar_som(if novo { Som::Chegou } else { Som::Enviado }),
                Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
            }
            return;
        }
        if let Err(e) = self.motor.mudar_config(|c| o.mudar(c, novo)) {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
            return;
        }
        self.tocar_som(if novo { Som::Chegou } else { Som::Enviado });
        self.integracao.avisar_atalhos = o == Opcao::Atalhos && novo;
        self.reconfigurar_integracao();
        if o == Opcao::CapaNoIcone {
            self.atualizar_icone_da_janela();
        }
    }

    /// Abre (ou troca para) um diálogo de serviço, criando os campos que ele usa.
    pub fn abrir_dialogo_servico(&mut self, d: Dialogo, window: &mut Window, cx: &mut Context<Self>) {
        let novo = |ph: &str, window: &mut Window, cx: &mut Context<Self>| {
            let ph = ph.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(ph))
        };
        // chaves e tokens aparecem como pontinhos; o olho no campo mostra quando a pessoa quer conferir
        let secreto = |ph: &str, window: &mut Window, cx: &mut Context<Self>| {
            let ph = ph.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).masked(true))
        };
        self.servicos.campos = match &d {
            Dialogo::Lastfm => vec![
                secreto(tr!("Chave da API (32 letras e números)"), window, cx),
                secreto(tr!("Segredo compartilhado"), window, cx),
            ],
            Dialogo::ListenBrainz => vec![secreto(tr!("Token do usuário"), window, cx)],
            Dialogo::Discord => {
                let e = novo(tr!("ID do aplicativo (só números)"), window, cx);
                let atual = self.motor.config().discord.id_aplicativo.clone();
                if !atual.is_empty() {
                    e.update(cx, |s, cx| s.set_value(atual, window, cx));
                }
                vec![e]
            }
            Dialogo::ItemDeLista(l) => {
                // a frase inteira já está no alto do diálogo; no campo, longa, era cortada até na janela padrão
                let exemplo = match l {
                    crate::telas::config::Lista::Separadores => "feat.",
                    _ => l.dica(),
                };
                let e = novo(exemplo, window, cx);
                if *l == crate::telas::config::Lista::NomePc {
                    let atual = self.motor.config().rede.nome.clone();
                    e.update(cx, |s, cx| s.set_value(atual, window, cx));
                }
                if *l == crate::telas::config::Lista::RelayProprio {
                    let atual = self.motor.config().rede.relay.clone();
                    e.update(cx, |s, cx| s.set_value(atual, window, cx));
                }
                if *l == crate::telas::config::Lista::EnderecoAtualizacoes {
                    let atual = self.motor.config().atualizacoes.endereco.clone();
                    e.update(cx, |s, cx| s.set_value(atual, window, cx));
                }
                vec![e]
            }
            Dialogo::Soulseek => {
                let u = novo(tr!("Nome de usuário"), window, cx);
                let atual = self.motor.config().soulseek.usuario.clone();
                if !atual.is_empty() {
                    u.update(cx, |s, cx| s.set_value(atual, window, cx));
                }
                vec![u, secreto(tr!("Senha"), window, cx)]
            }
            Dialogo::FichaNavegador => {
                let (env, layout) = match self.motor.plugins().navegador() {
                    engine::plugins::Situacao::Pronto(n) => (n.ficha.home_env, n.ficha.home_layout),
                    _ => Default::default(),
                };
                // exemplos genéricos: o nome certo é o que o plugin pede
                let e = novo("NAVEGADOR_EXEMPLO_HOME", window, cx);
                let l = novo("motor-{version}", window, cx);
                e.update(cx, |s, cx| s.set_value(env, window, cx));
                l.update(cx, |s, cx| s.set_value(layout, window, cx));
                vec![e, l]
            }
            _ => Vec::new(),
        };
        if let Some(c) = self.servicos.campos.first().cloned() {
            c.update(cx, |s, cx| s.focus(window, cx));
        }
        self.fechar_menu_ctx();
        self.dialogos.suspenso = None;
        let ja_aberto = self.dialogos.dialogo.is_some() && !self.dialogos.dialogo_fechando;
        self.dialogos.recado = None;
        self.dialogos.mostrar(d);
        self.dialogos.dialogo_fechando = false;
        if !ja_aberto {
            self.mola("dialogo", || crate::mola::Mola::de("smooth", 0.0))
                .saltar_para(0.0);
            self.alvo("dialogo", "smooth", 1.0);
        }
    }

    /// Enter / botão principal num diálogo de serviço.
    pub fn confirmar_servico(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let campo = |me: &Self, i: usize, cx: &Context<Self>| {
            me.servicos
                .campos
                .get(i)
                .map(|e| e.read(cx).value().trim().to_owned())
                .unwrap_or_default()
        };
        match self.dialogos.dialogo.as_ref() {
            Some(Dialogo::ItemDeLista(_) | Dialogo::Atalho(_)) => self.confirmar_config(window, cx),
            Some(Dialogo::Servicos) => self.fechar_dialogo(window, cx),
            Some(Dialogo::Lastfm) => {
                let (chave, segredo) = (campo(self, 0, cx), campo(self, 1, cx));
                if chave.len() != 32 || segredo.len() != 32 {
                    self.dialogos.recado = Some(Recado::Erro(
                        tr!("A chave e o segredo têm 32 letras e números cada. Copie os dois da página da API.").into(),
                    ));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                self.dialogos.recado = Some(Recado::Andamento(tr!("Falando com o Last.fm…").into()));
                let motor = self.motor.clone();
                cx.tarefa_em(window, async move |this, cx| {
                    let r = cx
                        .background_executor()
                        .rodar(async move { motor.lastfm_comecar(&chave, &segredo) })
                        .await;
                    let _ = this.update_in(cx, |me, _w, cx| {
                        match r {
                            Ok((url, token)) => {
                                me.dialogos.recado = None;
                                me.servicos.lastfm_espera = Some((url.clone(), token, Instant::now()));
                                me.dialogos.mostrar(Dialogo::LastfmEspera);
                                cx.open_url(&url);
                                me.esperar_lastfm(cx);
                            }
                            Err(e) => {
                                me.dialogos.recado = Some(Recado::Erro(e.to_string()));
                                me.tocar_som(Som::Atencao);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Some(Dialogo::LastfmEspera) => {}
            Some(Dialogo::Soulseek) => {
                let usuario = campo(self, 0, cx);
                let senha = self
                    .servicos
                    .campos
                    .get(1)
                    .map(|e| e.read(cx).value().to_string())
                    .unwrap_or_default();
                self.confirmar_soulseek(usuario, senha);
            }
            Some(Dialogo::ListenBrainz) => {
                let token = campo(self, 0, cx);
                if token.len() < 20 {
                    self.dialogos.recado = Some(Recado::Erro(
                        tr!("Cole o token inteiro (fica em listenbrainz.org/settings).").into(),
                    ));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                self.dialogos.recado = Some(Recado::Andamento(tr!("Conferindo o token…").into()));
                let motor = self.motor.clone();
                cx.tarefa_em(window, async move |this, cx| {
                    let r = cx
                        .background_executor()
                        .rodar(async move { motor.listenbrainz_entrar(&token) })
                        .await;
                    let _ = this.update_in(cx, |me, _w, cx| {
                        match r {
                            Ok(u) => {
                                me.dialogos.recado = None;
                                me.dialogos.mostrar(Dialogo::Servicos);
                                me.avisar(trf!("Conectado ao ListenBrainz como {u}", u = u), false);
                                me.tocar_som(Som::Chegou);
                            }
                            Err(e) => {
                                me.dialogos.recado = Some(Recado::Erro(e.to_string()));
                                me.tocar_som(Som::Atencao);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Some(Dialogo::Discord) => {
                let id = campo(self, 0, cx);
                if !(17..=20).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
                    self.dialogos.recado = Some(Recado::Erro(
                        tr!("O ID do aplicativo tem de 17 a 20 números (Developer Portal → General Information).")
                            .into(),
                    ));
                    self.tocar_som(Som::Atencao);
                    return;
                }
                match self.motor.mudar_config(|c| {
                    c.discord.id_aplicativo = id.clone();
                    c.discord.ligado = true;
                }) {
                    Ok(()) => {
                        self.reconfigurar_integracao();
                        self.dialogos.recado = None;
                        self.dialogos.mostrar(Dialogo::Servicos);
                        self.avisar(tr!("Discord ligado: aparece no perfil quando algo tocar"), false);
                        self.tocar_som(Som::Chegou);
                    }
                    Err(e) => self.dialogos.recado = Some(Recado::Erro(e.to_string())),
                }
            }
            Some(Dialogo::FichaNavegador) => {
                let (env, layout) = (campo(self, 0, cx), campo(self, 1, cx));
                let versao = match self.motor.plugins().navegador() {
                    engine::plugins::Situacao::Pronto(n) => n.ficha.versao,
                    _ => String::new(),
                };
                // o diálogo já mostra o erro destes, ao vivo
                let ruim = engine::plugins::navegador::conferir_home_env(&env).is_err()
                    || engine::plugins::navegador::subpasta_home(&layout, &versao).is_err();
                if ruim {
                    self.dialogos.recado = None;
                    self.tocar_som(Som::Atencao);
                    return;
                }
                self.plugins.quadro = None;
                match self.motor.plugins().gravar_compat_do_navegador(&env, &layout) {
                    Ok(f) => {
                        self.dialogos.recado = None;
                        self.fechar_dialogo(window, cx);
                        self.avisar(trf!("Ficha de {nome} salva", nome = f.nome), false);
                        self.tocar_som(Som::Chegou);
                    }
                    Err(e) => {
                        self.dialogos.recado = Some(Recado::Erro(e.to_string()));
                        self.tocar_som(Som::Atencao);
                    }
                }
            }
            _ => {}
        }
    }

    /// Pergunta ao Last.fm, a cada 2,5 s, se a pessoa já autorizou no navegador.
    fn esperar_lastfm(&mut self, cx: &mut Context<Self>) {
        cx.tarefa(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(2500)).await;
                let Ok(Some((token, desde, motor))) = this.update(cx, |me, _| {
                    me.servicos
                        .lastfm_espera
                        .as_ref()
                        .map(|(_, t, d)| (t.clone(), *d, me.motor.clone()))
                }) else {
                    break;
                };
                if desde.elapsed() > Duration::from_secs(300) {
                    let _ = this.update(cx, |me, cx| {
                        me.servicos.lastfm_espera = None;
                        me.dialogos.mostrar(Dialogo::Lastfm);
                        me.dialogos.recado = Some(Recado::Erro(
                            tr!("O tempo para autorizar acabou. Clique em Continuar para tentar de novo.").into(),
                        ));
                        cx.notify();
                    });
                    break;
                }
                let r = cx
                    .background_executor()
                    .rodar(async move { motor.lastfm_concluir(&token) })
                    .await;
                let fim = this.update(cx, |me, cx| {
                    if me.servicos.lastfm_espera.is_none() {
                        return true;
                    }
                    match r {
                        Ok(Some(u)) => {
                            me.servicos.lastfm_espera = None;
                            if matches!(me.dialogos.dialogo, Some(Dialogo::LastfmEspera)) {
                                me.dialogos.mostrar(Dialogo::Servicos);
                            }
                            me.avisar(trf!("Conectado ao Last.fm como {u}", u = u), false);
                            me.tocar_som(Som::Chegou);
                            cx.notify();
                            true
                        }
                        Ok(None) => false,
                        Err(e) => {
                            me.servicos.lastfm_espera = None;
                            me.dialogos.mostrar(Dialogo::Lastfm);
                            me.dialogos.recado = Some(Recado::Erro(e.to_string()));
                            cx.notify();
                            true
                        }
                    }
                });
                if fim.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }
}
