//! R2.6 na interface: liga o player ao sistema (controles de mídia, bandeja, atalhos globais) e aos
//! serviços (scrobbling, Discord, downloads em segundo plano), e recebe o que o motor descobre
//! (letras, artistas, capas, estado dos serviços).

use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

use core_audio::player::Estado;
use core_model::{Command, Event};
use engine::servicos::{FaixaTocando, Sinal};
use gpui_kit::{Context, Window};

use crate::app::{Acao, Casca, Tela};
use crate::sistema::{self, ComandoSistema, EstadoMidia, InfoMidia, OpcoesSistema, Sistema};
use crate::telas::playlists::AcaoLista;

/// O que já foi contado ao sistema e aos serviços, e o que eles responderam.
#[derive(Default)]
pub struct Integracao {
    /// a janela principal no Windows (esconder na bandeja, mostrar de volta)
    pub hwnd: isize,
    pub faixa_servicos: Option<engine::servicos::FaixaTocando>,
    pub midia_estado: Option<Estado>,
    pub midia_pos: Option<(f64, Instant)>,
    /// A capa posta no ícone da janela agora (hash; os hashes do mosaico juntos), para não refazer à toa.
    pub icone_capa: Option<String>,
    /// A fila nasceu de uma playlist: as capas do mosaico dela e os caminhos das faixas. Enquanto toca uma
    /// faixa dela, o ícone da janela é o mosaico da playlist; qualquer outra fila apaga.
    pub icone_playlist: Option<(Vec<String>, HashSet<String>)>,
    /// foto e resumo dos artistas, pela chave (nome dobrado)
    pub artistas_info: HashMap<String, Rc<core_store::servicos::ArtistaInfo>>,
    /// artistas já pedidos com prioridade nesta sessão
    pub artistas_pedidos: HashSet<String>,
    pub observador: Option<core_library::observar::Observador>,
    /// atalhos globais que outro programa já registrou (o painel de serviços mostra)
    pub atalhos_ocupados: Vec<String>,
    /// o usuário acabou de ligar os atalhos: se algum estiver ocupado, avisa
    pub avisar_atalhos: bool,
}

/// Campo delimitado (`;a;;b;`) em texto para gente ("a, b").
pub fn juntar(campo: &str) -> String {
    let v: Vec<&str> = campo.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
    if v.is_empty() {
        campo.trim().to_owned()
    } else {
        v.join(", ")
    }
}

pub(crate) fn hwnd_de(window: &Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

impl Casca {
    pub fn iniciar_integracao(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.motor.iniciar_servicos();
        self.motor.iniciar_fundo();
        // o canal dos aparelhos (R5), se ligado nas configurações
        self.aparelhos_iniciar();
        // a esteira (R4) só sobe com a coleção escolhida em [esteira]
        if let Err(e) = self.motor.esteira_ligar() {
            tracing::warn!("esteira: {e}");
        }
        self.motor.iniciar_saidas();
        self.motor.iniciar_conferencia();
        self.integracao.hwnd = hwnd_de(window);
        // pastas mudando no disco: a coleção se revê sozinha (e, ao abrir, revê o que mudou com o app
        // fechado; o observador liga de novo no fim)
        self.reiniciar_observador();
        self.atualizar_colecao_ao_abrir(cx);
        let cfg = self.motor.config();
        // comandos do sistema (teclas de mídia, ícone, atalhos, botões da miniatura)
        let (tx, rx) = async_channel::unbounded();
        if self.integracao.hwnd != 0 {
            sistema::vigiar_janela(self.integracao.hwnd, tx.clone());
        }
        // R9: "Abrir com" e abrir de novo chegam aqui pela outra cópia
        crate::instancia::ouvir(tx.clone());
        sistema::minimizar_para_bandeja(cfg.sistema.minimizar_para_bandeja && cfg.sistema.icone_na_bandeja);

        self.sistema = Some(Sistema::iniciar(&OpcoesSistema::de(&cfg.sistema), tx));
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(c) = rx.recv().await {
                let vivo = this.update_in(cx, |me, w, cx| {
                    me.comando_sistema(c, w, cx);
                    cx.notify();
                });
                if vivo.is_err() {
                    break;
                }
            }
        })
        .detach();

        // o que o motor descobre (o barramento é do tokio: uma linha de execução repassa)
        let mut ev = self.motor.assinar();
        let (etx, erx) = async_channel::unbounded();
        let _ = std::thread::Builder::new().name("eventos-ui".into()).spawn(move || {
            loop {
                match ev.blocking_recv() {
                    Ok(e) => {
                        if etx.send_blocking(e).is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => break,
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(e) = erx.recv().await {
                if this.update_in(cx, |me, w, cx| me.evento_motor(e, w, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        self.downloads_vigiar(window, cx);

        // fechar vai para a bandeja, se pedido; senão, sai. A janela guarda um tratador só: não registrar outro
        let motor = self.motor.clone();
        let hwnd = self.integracao.hwnd;
        let eu = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = eu.update(cx, |me, _| me.salvar());
            let c = motor.config().sistema.clone();
            if c.fechar_para_bandeja && c.icone_na_bandeja && hwnd != 0 {
                sistema::esconder(hwnd);
                false
            } else {
                crate::instancia::largar(&motor.locais().dados);
                cx.quit();
                true
            }
        });
        self.carregar_artistas_info();
    }

    /// Configuração mudou: o sistema e os serviços releem.
    pub fn reconfigurar_integracao(&mut self) {
        let cfg = self.motor.config();
        // registra de novo: a lista de ocupados volta a ser apurada
        self.integracao.atalhos_ocupados.clear();
        sistema::minimizar_para_bandeja(cfg.sistema.minimizar_para_bandeja && cfg.sistema.icone_na_bandeja);
        if let Some(s) = self.sistema.as_mut() {
            s.reconfigurar(&OpcoesSistema::de(&cfg.sistema));
        }
        self.motor.sinal(Sinal::Reconfigurar);
        self.motor.pedir(engine::fundo::Pedido::Acordar);
    }

    pub fn carregar_artistas_info(&mut self) {
        let v = self.motor.com_banco(|b| b.artistas_info()).unwrap_or_default();
        self.integracao.artistas_info = v.into_iter().map(|a| (a.chave.clone(), Rc::new(a))).collect();
    }

    /// O que se sabe de um artista (foto, resumo), pelo nome.
    pub fn info_do_artista(&self, nome: &str) -> Option<Rc<core_store::servicos::ArtistaInfo>> {
        self.integracao
            .artistas_info
            .get(&engine::fundo::chave_do_artista(nome))
            .cloned()
    }

    /// Caminho da foto baixada do artista, se houver.
    pub fn foto_do_artista(&self, nome: &str) -> Option<std::path::PathBuf> {
        let a = self.info_do_artista(nome)?;
        (!a.imagem.is_empty()).then(|| self.motor.locais().artistas().join(&a.imagem))
    }

    fn comando_sistema(&mut self, c: ComandoSistema, window: &mut Window, cx: &mut Context<Self>) {
        match c {
            ComandoSistema::TocarPausar => self.executar(&Acao::TocarPausar, window, cx),
            ComandoSistema::Tocar => {
                if self.inst.estado != Estado::Tocando {
                    self.executar(&Acao::TocarPausar, window, cx);
                }
            }
            ComandoSistema::Pausar => {
                self.parar_trecho(false);
                if self.inst.estado == Estado::Tocando {
                    self.executar(&Acao::TocarPausar, window, cx);
                }
            }
            ComandoSistema::Parar => self.executar(&Acao::Parar, window, cx),
            ComandoSistema::Proxima => self.executar(&Acao::Proxima, window, cx),
            ComandoSistema::Anterior => self.executar(&Acao::Anterior, window, cx),
            ComandoSistema::VolumeMais => self.definir_volume(self.inst.volume + 0.05),
            ComandoSistema::VolumeMenos => self.definir_volume(self.inst.volume - 0.05),
            ComandoSistema::Amei => {
                if let Some(a) = self.atual.clone() {
                    let (_, amada) = self.avaliacao_de(&a.caminho);
                    self.executar(
                        &Acao::Lista(AcaoLista::Amar {
                            caminhos: vec![a.caminho.clone()],
                            amada: !amada,
                        }),
                        window,
                        cx,
                    );
                    self.avisar(
                        if amada {
                            trf!("“{a0}” saiu de Amei", a0 = a.titulo)
                        } else {
                            trf!("“{a0}” em Amei", a0 = a.titulo)
                        },
                        false,
                    );
                }
            }
            ComandoSistema::Mostrar => {
                if self.integracao.hwnd != 0 {
                    sistema::mostrar(self.integracao.hwnd);
                }
            }
            ComandoSistema::Abrir(p) => {
                self.abrir_de_fora(p, cx);
                if self.integracao.hwnd != 0 {
                    sistema::mostrar(self.integracao.hwnd);
                }
            }
            ComandoSistema::AlternarJanela => {
                if self.integracao.hwnd != 0 {
                    if sistema::visivel(self.integracao.hwnd) {
                        sistema::esconder(self.integracao.hwnd);
                    } else {
                        sistema::mostrar(self.integracao.hwnd);
                    }
                }
            }
            ComandoSistema::Sair => {
                crate::instancia::largar(&self.motor.locais().dados);
                self.salvar();
                self.motor.sinal(Sinal::Parou);
                cx.quit();
            }
            ComandoSistema::Buscar(s) => self.executar(&Acao::BuscarPara(s), window, cx),
            ComandoSistema::Aviso(alvo) => self.abrir_aviso(&alvo, window, cx),
            ComandoSistema::AtalhosOcupados(v) => {
                // ao abrir, só guarda (o painel mostra); avisa quando o usuário acabou de ligá-los
                if std::mem::take(&mut self.integracao.avisar_atalhos) {
                    self.recusar(trf!("Estes atalhos já são de outro programa: {a0}", a0 = v.join(", ")));
                }
                self.integracao.atalhos_ocupados = v;
                cx.notify();
            }
        }
    }

    fn evento_motor(&mut self, e: Event, window: &mut Window, cx: &mut Context<Self>) {
        match e {
            Event::DevicesChanged => {
                // relê sempre: um pendente novo vira aviso mesmo com outra tela aberta
                self.aparelhos.sujo = true;
                self.aparelhos_recarregar(cx);
            }
            Event::StreamingChanged => {
                self.aparelhos.ouvindo = self
                    .motor
                    .ouvintes()
                    .into_iter()
                    .map(|o| (o.aparelho.clone(), o))
                    .collect();
                cx.notify();
            }
            Event::SpotifyChanged { library } => self.spotify_mudou(library, cx),
            Event::RemoteCommand { device, command } => {
                let c = match command {
                    Command::Play => Some(ComandoSistema::Tocar),
                    Command::Pause => Some(ComandoSistema::Pausar),
                    Command::Next => Some(ComandoSistema::Proxima),
                    Command::Previous => Some(ComandoSistema::Anterior),
                    Command::SetVolume(x) => {
                        self.definir_volume(x.clamp(0.0, 1.0));
                        self.publicar_tocando();
                        None
                    }
                    // busca e cancelamento o motor resolve sozinho
                    Command::Search { .. } | Command::CancelRequest { .. } => None,
                };
                tracing::debug!("controle remoto de {device}");
                if let Some(c) = c {
                    self.comando_sistema(c, window, cx);
                }
                cx.notify();
            }
            Event::LyricsFound { path } => {
                if self.atual.as_ref().is_some_and(|a| a.caminho == path) {
                    // a letra da faixa tocando chegou: relê (agora do banco)
                    self.letra = None;
                    self.letra_pedida = None;
                    self.carregar_letra(cx);
                    cx.notify();
                }
            }
            Event::ArtistInfoFound { key } => {
                if let Ok(Some(a)) = self.motor.com_banco(|b| b.artista_info(&key)) {
                    // a foto nova pode ter o mesmo nome de arquivo de uma que não existia
                    self.existe.clear();
                    self.integracao.artistas_info.insert(key, Rc::new(a));
                    cx.notify();
                }
            }
            Event::CoversChanged { tracks } if tracks > 0 => {
                // capas novas: a coleção relê (os álbuns ganham capa)
                self.carregar_colecao(cx);
            }
            Event::RequestChanged { id, state } => {
                self.notificar_pedido(id, state);
                // os sons do Audiofilo: precisa de você, falhou, ficou pronto, entrou na fila
                use core_model::RequestState as R;
                let som = match state {
                    R::Escolhendo | R::Quarentena => Some(crate::sons::Som::Atencao),
                    R::Erro => Some(crate::sons::Som::Erro),
                    R::SemCelular | R::NoCelular | R::Concluido => Some(crate::sons::Som::Chegou),
                    R::NaFila => Some(crate::sons::Som::Enviado),
                    _ => None,
                };
                if let Some(s) = som {
                    self.tocar_som(s);
                }
                // pedido da esteira andou: a tela relê (junta vários eventos numa leitura)
                self.esteira.sujo = true;
                if self.tela == Tela::Esteira {
                    self.esteira_ao_mostrar(cx);
                }
            }
            Event::LibraryScanProgress { folder, done, total } => {
                self.varredura = Some((folder, done, total));
                cx.notify();
            }
            Event::LibraryScanFinished {
                added,
                changed,
                removed,
                ..
            } => {
                // revisão do observador (a do botão "Atualizar" recarrega ao terminar)
                if !self.atualizando {
                    self.varredura = None;
                    if added + changed + removed > 0 {
                        self.carregar_colecao(cx);
                    }
                    cx.notify();
                }
            }
            Event::ServiceStatus { service, ok, message } => {
                let nome = match service.as_str() {
                    "lastfm" => tr!("Last.fm"),
                    "listenbrainz" => tr!("ListenBrainz"),
                    "discord" => tr!("Discord"),
                    _ => tr!("Serviço"),
                };
                // as mensagens do motor vêm em português, marcadas para o catálogo
                let message = i18n::traduzir(&message);
                if ok {
                    if service != "discord" {
                        self.avisar(format!("{nome}: {message}"), false);
                    }
                } else {
                    self.avisar(format!("{nome}: {message}"), true);
                }
                cx.notify();
            }
            Event::Notice {
                title,
                message,
                warn,
                about,
            } => {
                self.notificar_do_motor(&title, &message, warn, about);
                self.mostrar_aviso(format!("{title}: {message}"), None, warn);
                cx.notify();
            }
            Event::DeviceSynced { id, name, tracks } => {
                self.notificar_sincronizado(&id, &name, tracks as usize);
                cx.notify();
            }
            Event::Problem { message } => {
                self.notificar_problema(&message);
                cx.notify();
            }
            _ => {}
        }
    }

    /// A capa no ícone da barra de tarefas, quando a opção está ligada (senão, o ícone do app).
    pub fn atualizar_icone_da_janela(&mut self) {
        // tocando de uma playlist: o mosaico dela (4 capas; menos que isso, a primeira, como na tela)
        let capas: Vec<String> = if !self.motor.config().sistema.capa_no_icone {
            Vec::new()
        } else if let Some((capas, caminhos)) = self.integracao.icone_playlist.as_ref()
            && !capas.is_empty()
            && self.atual.as_ref().is_some_and(|a| caminhos.contains(&a.caminho))
        {
            if capas.len() == 4 {
                capas.clone()
            } else {
                capas[..1].to_vec()
            }
        } else {
            self.atual.as_ref().and_then(|a| a.capa.clone()).into_iter().collect()
        };
        let selo = self.motor.config().sistema.selo_no_icone.clone();
        // o selo entra na chave: trocar o selo redesenha o ícone
        let capa = (!capas.is_empty()).then(|| format!("{}#{selo}", capas.join("+")));
        if capa == self.integracao.icone_capa {
            return;
        }
        let caminhos: Vec<std::path::PathBuf> = capas
            .iter()
            .map(|h| core_library::capas::miniatura(&self.dir_capas, h))
            .filter(|p| p.exists())
            .collect();
        crate::sistema::icone_da_janela(self.integracao.hwnd, &caminhos, crate::sistema::Selo::de(&selo));
        self.integracao.icone_capa = capa;
    }

    /// Faixa nova: o sistema e os serviços ficam sabendo.
    pub fn atualizar_midia_faixa(&mut self) {
        self.atualizar_icone_da_janela();
        let Some(a) = self.atual.clone() else {
            self.integracao.faixa_servicos = None;
            return;
        };
        let (aa, mb_g, mb_l) = self
            .motor
            .com_banco(|b| b.ids_para_servicos(&a.caminho))
            .ok()
            .flatten()
            .unwrap_or_default();
        let capa = a
            .capa
            .as_ref()
            .map(|h| core_library::capas::miniatura(&self.dir_capas, h))
            .filter(|p| p.exists());
        let duracao_s = a.duracao_ms as f64 / 1000.0;
        if let Some(s) = self.sistema.as_ref() {
            s.faixa(&InfoMidia {
                titulo: a.titulo.clone(),
                artista: juntar(&a.artistas),
                album: a.album.clone(),
                artista_album: juntar(&aa),
                capa,
                duracao_s,
            });
        }
        let f = FaixaTocando {
            caminho: a.caminho.clone(),
            titulo: a.titulo.clone(),
            artistas: a.artistas.clone(),
            artistas_album: aa,
            album: a.album.clone(),
            duracao_s,
            mb_gravacao: mb_g,
            mb_lancamento: mb_l,
        };
        self.integracao.faixa_servicos = Some(f.clone());
        if self.inst.estado == Estado::Tocando {
            self.motor.sinal(Sinal::Tocando {
                faixa: f,
                posicao_s: self.inst.posicao,
            });
        }
        // o estado vai junto (posição zerada, duração nova)
        self.integracao.midia_estado = None;
        self.atualizar_midia_estado();
    }

    /// Estado do player mudou (ou a posição pulou): o sistema e os serviços ficam sabendo.
    pub fn atualizar_midia_estado(&mut self) {
        let e = self.inst.estado;
        let pos = self.inst.posicao;
        // pulo na faixa: a posição esperada e a real diferem
        let pulou = self.integracao.midia_estado == Some(Estado::Tocando)
            && e == Estado::Tocando
            && self
                .integracao
                .midia_pos
                .is_some_and(|(p, t)| (p + t.elapsed().as_secs_f64() - pos).abs() > 3.0);
        if self.integracao.midia_estado == Some(e) && !pulou {
            return;
        }
        self.integracao.midia_estado = Some(e);
        self.integracao.midia_pos = Some((pos, Instant::now()));
        // tocando, o computador não entra em suspensão no meio do disco
        sistema::impedir_suspensao(e == Estado::Tocando);
        sistema::miniatura_tocando(e == Estado::Tocando);
        if let Some(s) = self.sistema.as_ref() {
            s.estado(
                match e {
                    Estado::Tocando => EstadoMidia::Tocando,
                    Estado::Pausado => EstadoMidia::Pausado,
                    Estado::Parado => EstadoMidia::Parado,
                },
                pos,
            );
            let dica = self
                .atual
                .as_ref()
                .map(|a| {
                    let ar = juntar(&a.artistas);
                    if ar.is_empty() {
                        a.titulo.clone()
                    } else {
                        format!("{} — {}", a.titulo, ar)
                    }
                })
                .unwrap_or_default();
            s.tocando(e == Estado::Tocando, dica);
        }
        match e {
            Estado::Tocando => {
                if let Some(f) = self.integracao.faixa_servicos.clone() {
                    self.motor.sinal(Sinal::Tocando {
                        faixa: f,
                        posicao_s: pos,
                    });
                }
            }
            Estado::Pausado => self.motor.sinal(Sinal::Pausado { posicao_s: pos }),
            Estado::Parado => self.motor.sinal(Sinal::Parou),
        }
        self.publicar_tocando();
    }

    /// O que está tocando, para o controle remoto dos aparelhos (`GET` tocando). A posição vale no
    /// instante `at` (segundos Unix): o aparelho anda o relógio sozinho enquanto `playing`.
    pub fn publicar_tocando(&self) {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let estado = match self.inst.estado {
            Estado::Tocando => "playing",
            Estado::Pausado => "paused",
            Estado::Parado => "stopped",
        };
        let mut j = serde_json::json!({
            "playing": self.inst.estado == Estado::Tocando,
            "state": estado,
            "volume": self.inst.volume,
            "muted": self.inst.mudo,
            "position": self.inst.posicao,
            "at": at,
        });
        if let Some(a) = self.atual.as_ref() {
            j["title"] = a.titulo.clone().into();
            j["artist"] = juntar(&a.artistas).into();
            j["album"] = a.album.clone().into();
            j["duration"] = (a.duracao_ms as f64 / 1000.0).into();
            j["path"] = a.caminho.clone().into();
        }
        self.motor.definir_tocando(j);
    }

    /// "Amei" mudou: o Last.fm e o ListenBrainz ficam sabendo (até 50 faixas por vez).
    pub fn contar_amei_aos_servicos(&self, caminhos: &[String], amada: bool) {
        let Some(c) = self.colecao.as_ref() else { return };
        for cam in caminhos.iter().take(50) {
            let Some(i) = c.indice_do_caminho(cam) else {
                continue;
            };
            let f = &c.faixas[i];
            let (aa, mb_g, mb_l) = self
                .motor
                .com_banco(|b| b.ids_para_servicos(cam))
                .ok()
                .flatten()
                .unwrap_or_default();
            self.motor.sinal(Sinal::Amei {
                faixa: FaixaTocando {
                    caminho: cam.clone(),
                    titulo: f.titulo.clone(),
                    artistas: f.artistas.join(";"),
                    artistas_album: aa,
                    album: f.album.clone(),
                    duracao_s: f.duracao_ms as f64 / 1000.0,
                    mb_gravacao: mb_g,
                    mb_lancamento: mb_l,
                },
                amada,
            });
        }
    }

    /// Letra que não está no arquivo nem ao lado: a baixada (do banco), ou um pedido ao LRCLIB.
    /// Devolve o que achou no banco; se pediu, marca `letra_pedida`.
    pub fn letra_do_banco_ou_pedir(
        &mut self,
        caminho: &str,
    ) -> Option<(core_meta::letras::Letra, core_meta::letras::Origem)> {
        use core_meta::letras::{Letra, Origem, interpretar};
        if let Some(g) = self.motor.letra_online(caminho) {
            if g.achou {
                if let Some(l) = g.sincronizada.as_deref().and_then(interpretar) {
                    return Some((l, Origem::Lrclib));
                }
                if let Some(t) = g.simples {
                    return Some((Letra::Simples(t.lines().map(str::to_owned).collect()), Origem::Lrclib));
                }
                if g.instrumental {
                    self.letra_instrumental = Some(caminho.to_owned());
                }
                return None;
            }
            // já tentou há pouco e não tinha
            let trinta_dias = 30 * 24 * 3600;
            if g.quando > crate::telas::playlists::agora_s() - trinta_dias {
                return None;
            }
        }
        if !self.motor.config().servicos.baixar_letras {
            return None;
        }
        let a = self.atual.as_ref().filter(|a| a.caminho == caminho)?;
        if a.titulo.is_empty() || a.artistas.trim_matches(';').is_empty() {
            return None;
        }
        self.motor
            .pedir(engine::fundo::Pedido::Letra(core_store::servicos::FaixaSemLetra {
                caminho: a.caminho.clone(),
                titulo: a.titulo.clone(),
                artistas: a.artistas.clone(),
                album: a.album.clone(),
                duracao_ms: a.duracao_ms,
            }));
        self.letra_pedida = Some((caminho.to_owned(), std::time::Instant::now()));
        None
    }

    /// Abriu um artista: a foto e o resumo dele passam na frente na fila de downloads.
    pub fn pedir_artista(&mut self, nome: &str) {
        if self.info_do_artista(nome).is_none()
            && self.integracao.artistas_pedidos.insert(nome.to_owned())
            && self.motor.config().servicos.imagens_de_artistas
        {
            self.motor.pedir(engine::fundo::Pedido::Artista(nome.to_owned()));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn juntar_delimitado() {
        assert_eq!(juntar(";A;;B;"), "A, B");
        assert_eq!(juntar("Solo"), "Solo");
        assert_eq!(juntar(""), "");
    }
}
