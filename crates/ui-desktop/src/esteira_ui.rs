//! A esteira na interface (R4.8): pedidos, o detalhe de um pedido (candidatos, download, laudo,
//! revisão de metadados, linha do tempo) e a busca que cria pedidos. O trabalho todo é do motor; aqui
//! só se lê o banco (fora da linha da interface) e se mandam [`Comando`]s.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use core_pipeline::busca::{Candidato, Tipo};
use core_pipeline::estados::Estado;
use core_pipeline::metadados::Pendente;
use core_pipeline::pedidos::{Evento, Pedido};
use engine::esteira::{Busca, Comando};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext, Context, Entity, PathPromptOptions, Subscription, Window};

use crate::app::{Casca, Tela};

/// Quantos pedidos a tela lê de cada vez.
const LIMITE: usize = 400;
/// De quanto em quanto tempo a tela relê enquanto há trabalho andando.
const RELER: Duration = Duration::from_secs(2);

/// O recorte da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filtro {
    #[default]
    Andando,
    Esperando,
    Prontos,
    Todos,
}

impl Filtro {
    pub const TODOS: [Filtro; 4] = [Filtro::Andando, Filtro::Esperando, Filtro::Prontos, Filtro::Todos];

    pub fn nome(self) -> &'static str {
        match self {
            Filtro::Andando => "Andando",
            Filtro::Esperando => "Esperando você",
            Filtro::Prontos => "Prontos",
            Filtro::Todos => "Todos",
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            Filtro::Andando => "activity",
            Filtro::Esperando => "circle-alert",
            Filtro::Prontos => "check",
            Filtro::Todos => "list",
        }
    }

    pub fn aceita(self, e: Estado) -> bool {
        match self {
            Filtro::Andando => !e.esperando() && !pronto(e) && e != Estado::Cancelado,
            Filtro::Esperando => e.esperando(),
            Filtro::Prontos => pronto(e),
            Filtro::Todos => true,
        }
    }
}

/// Chegou ao fim bom (convertido, no celular ou concluído).
pub fn pronto(e: Estado) -> bool {
    matches!(e, Estado::Pronto | Estado::Concluido | Estado::NoCelular)
}

/// Os tipos de busca, na ordem dos segmentos.
pub const TIPOS: [Tipo; 3] = [Tipo::Album, Tipo::Faixa, Tipo::Artista];

pub struct EsteiraUi {
    pub filtro: Filtro,
    pub sel: Option<String>,
    pub pedidos: Vec<Pedido>,
    pub linha: Vec<Evento>,
    /// Releitura pedida (evento do motor ou ação).
    pub sujo: bool,
    pub carregando: bool,
    pub lido: Option<Instant>,
    pub erro: Option<String>,
    pub campo_busca: Entity<InputState>,
    pub tipo: Tipo,
    pub auto: bool,
    pub buscando: bool,
    /// Revisões de metadados marcadas para gravar (índices), do pedido selecionado.
    pub marcadas: BTreeSet<usize>,
    pub marcadas_de: Option<String>,
    /// Perfis de conversão rodando agora (pelo `audiophile.exe` ao lado do app).
    pub perfis_rodando: BTreeSet<String>,
    pub assinaturas: Vec<Subscription>,
}

impl EsteiraUi {
    pub fn novo(window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let campo_busca =
            cx.new(|cx| InputState::new(window, cx).placeholder("Artista e álbum, faixa ou artista…  (Enter busca)"));
        Self {
            filtro: Filtro::Andando,
            sel: None,
            pedidos: Vec::new(),
            linha: Vec::new(),
            sujo: true,
            carregando: false,
            lido: None,
            erro: None,
            campo_busca,
            tipo: Tipo::Album,
            auto: true,
            buscando: false,
            marcadas: BTreeSet::new(),
            marcadas_de: None,
            perfis_rodando: BTreeSet::new(),
            assinaturas: Vec::new(),
        }
    }

    pub fn visiveis(&self) -> Vec<&Pedido> {
        self.pedidos.iter().filter(|p| self.filtro.aceita(p.estado)).collect()
    }

    pub fn contagem(&self, f: Filtro) -> usize {
        self.pedidos.iter().filter(|p| f.aceita(p.estado)).count()
    }

    pub fn selecionado(&self) -> Option<&Pedido> {
        let id = self.sel.as_deref()?;
        self.pedidos.iter().find(|p| p.id == id)
    }

    /// Há algo andando: vale reler sozinho.
    pub fn ha_trabalho(&self) -> bool {
        self.pedidos
            .iter()
            .any(|p| Filtro::Andando.aceita(p.estado) && !p.estado.terminal())
    }
}

/// Os candidatos guardados no laudo.
pub fn candidatos(p: &Pedido) -> Vec<Candidato> {
    p.laudo
        .get("candidatos")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// As revisões de metadados esperando aprovação.
pub fn revisoes(p: &Pedido) -> Vec<Pendente> {
    p.laudo
        .get("revisao")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoEsteira {
    Filtro(Filtro),
    Selecionar(String),
    Tipo(Tipo),
    AlternarAuto,
    Buscar,
    TentarDeNovo(String),
    AceitarQuarentena(String),
    Cancelar(String),
    Escolher(String, String),
    TrocarFonte(String),
    ParaWishlist(String),
    MarcarRevisao(usize),
    /// Grava as marcadas (`true`) ou descarta todas (`false`).
    Revisar(String, bool),
    /// Escolhe a coleção da esteira e liga.
    EscolherColecao,
    Ligar(bool),
    Curar(bool),
    AbrirPasta(PathBuf),
    /// Configurações: escolhe a pasta (0 coleção, 1 recebidos, 2 prontos).
    EscolherPasta(u8),
    TaxaOpus(&'static str),
    CapaMax(u32),
    WishlistHoras(u32),
    /// Roda um perfil de conversão salvo (`audiophile converter --profile NOME`).
    RodarPerfil(String),
}

impl Casca {
    pub fn esteira_criar_campos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let e = self.esteira.campo_busca.clone();
        let sub = cx.subscribe_in(&e, window, |me: &mut Self, _, ev: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                me.executar_esteira(&AcaoEsteira::Buscar, w, cx);
            }
        });
        self.esteira.assinaturas.push(sub);
    }

    /// Relê pedidos (e a linha do tempo do selecionado) fora da linha da interface.
    pub fn esteira_recarregar(&mut self, cx: &mut Context<Self>) {
        if self.esteira.carregando {
            self.esteira.sujo = true;
            return;
        }
        self.esteira.carregando = true;
        self.esteira.sujo = false;
        let motor = self.motor.clone();
        let sel = self.esteira.sel.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let pedidos = motor.pedidos(LIMITE)?;
                    let linha = match &sel {
                        Some(id) => motor.linha_do_tempo(id).unwrap_or_default(),
                        None => Vec::new(),
                    };
                    Ok::<_, engine::Erro>((pedidos, linha))
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                let e = &mut me.esteira;
                e.carregando = false;
                e.lido = Some(Instant::now());
                match r {
                    Ok((pedidos, linha)) => {
                        e.erro = None;
                        e.pedidos = pedidos;
                        e.linha = linha;
                        // a seleção some com o pedido; sem seleção, o primeiro visível
                        if e.selecionado().is_none() {
                            e.sel = e.visiveis().first().map(|p| p.id.clone());
                            if e.sel.is_some() {
                                e.sujo = true;
                            }
                        }
                    }
                    Err(err) => e.erro = Some(err.to_string()),
                }
                me.esteira_marcas_padrao();
                if me.esteira.sujo && me.tela == Tela::Esteira {
                    me.esteira_recarregar(cx);
                } else if me.tela == Tela::Esteira && me.esteira.ha_trabalho() {
                    me.esteira_reler_depois(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn esteira_reler_depois(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELER).await;
            let _ = this.update(cx, |me, cx| {
                if me.tela == Tela::Esteira && !me.esteira.carregando {
                    me.esteira_recarregar(cx);
                }
            });
        })
        .detach();
    }

    /// Ao trocar de pedido, todas as revisões começam marcadas.
    fn esteira_marcas_padrao(&mut self) {
        let e = &mut self.esteira;
        if e.marcadas_de == e.sel {
            return;
        }
        e.marcadas_de = e.sel.clone();
        let n = e.selecionado().map_or(0, |p| revisoes(p).len());
        e.marcadas = (0..n).collect();
    }

    /// A tela abriu (ou um evento chegou com ela aberta).
    pub fn esteira_ao_mostrar(&mut self, cx: &mut Context<Self>) {
        let velho = self.esteira.lido.is_none_or(|l| l.elapsed() > RELER);
        if (self.esteira.sujo || velho) && !self.esteira.carregando {
            self.esteira_recarregar(cx);
        }
    }

    fn esteira_mandar(&mut self, c: Comando) {
        if !self.motor.esteira(c) {
            self.avisar("A esteira está desligada", true);
        }
    }

    pub fn executar_esteira(&mut self, a: &AcaoEsteira, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoEsteira::Filtro(f) => {
                self.esteira.filtro = *f;
                let i = Filtro::TODOS.iter().position(|x| x == f).unwrap_or(0) as f32;
                self.alvo("est_filtro", "smooth", i);
                self.mola("est_lista", || crate::mola::Mola::de("smooth", 0.0))
                    .saltar_para(0.0);
                self.alvo("est_lista", "smooth", 1.0);
                if self.esteira.selecionado().is_none_or(|p| !f.aceita(p.estado)) {
                    self.esteira.sel = self.esteira.visiveis().first().map(|p| p.id.clone());
                    self.esteira_recarregar(cx);
                }
            }
            AcaoEsteira::Selecionar(id) => {
                if self.esteira.sel.as_deref() != Some(id) {
                    self.esteira.sel = Some(id.clone());
                    self.esteira.linha.clear();
                    self.esteira_marcas_padrao();
                    self.mola("est_detalhe", || crate::mola::Mola::de("smooth", 0.0))
                        .saltar_para(0.0);
                    self.alvo("est_detalhe", "smooth", 1.0);
                    self.esteira_recarregar(cx);
                }
            }
            AcaoEsteira::Tipo(t) => self.esteira.tipo = *t,
            AcaoEsteira::AlternarAuto => self.esteira.auto = !self.esteira.auto,
            AcaoEsteira::Buscar => self.esteira_buscar(window, cx),
            AcaoEsteira::TentarDeNovo(id) => self.esteira_mandar(Comando::TentarDeNovo(id.clone())),
            AcaoEsteira::AceitarQuarentena(id) => self.esteira_mandar(Comando::AceitarQuarentena(id.clone())),
            AcaoEsteira::Cancelar(id) => self.esteira_mandar(Comando::Cancelar(id.clone())),
            AcaoEsteira::Escolher(id, c) => self.esteira_mandar(Comando::Escolher(id.clone(), c.clone())),
            AcaoEsteira::TrocarFonte(id) => self.esteira_mandar(Comando::TrocarFonte(id.clone(), None)),
            AcaoEsteira::ParaWishlist(id) => {
                self.esteira_mandar(Comando::ParaWishlist(id.clone()));
                self.avisar(
                    "Vai para a wishlist: a esteira tenta de novo de tempos em tempos",
                    false,
                );
            }
            AcaoEsteira::MarcarRevisao(i) => {
                if !self.esteira.marcadas.remove(i) {
                    self.esteira.marcadas.insert(*i);
                }
            }
            AcaoEsteira::Revisar(id, gravar) => {
                let aprovar: Vec<usize> = if *gravar {
                    self.esteira.marcadas.iter().copied().collect()
                } else {
                    Vec::new()
                };
                let n = aprovar.len();
                self.esteira_mandar(Comando::Revisar(id.clone(), aprovar));
                self.esteira.marcadas_de = None;
                self.avisar(
                    if *gravar {
                        format!("Gravando {n} revisão(ões) de metadados")
                    } else {
                        "Revisões descartadas: os arquivos ficam como estão".to_owned()
                    },
                    false,
                );
            }
            AcaoEsteira::EscolherColecao => {
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some("Coleção da esteira".into()),
                });
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(pastas))) = rx.await else { return };
                    let Some(pasta) = pastas.into_iter().next() else { return };
                    let _ = this.update(cx, |me, cx| {
                        let r = me.motor.mudar_config(|c| {
                            c.esteira.colecao = pasta;
                            c.esteira.ligada = true;
                        });
                        me.esteira_aplicar(r.map_err(|e| e.to_string()));
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoEsteira::Ligar(l) => {
                let l = *l;
                let r = self.motor.mudar_config(|c| c.esteira.ligada = l);
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::Curar(confirmar) => {
                self.esteira_mandar(Comando::Curar(*confirmar));
                self.avisar(
                    if *confirmar {
                        "Remoção confirmada: os Opus saem dos prontos (vão para a lixeira)"
                    } else {
                        "Curadoria rodando"
                    },
                    false,
                );
            }
            AcaoEsteira::AbrirPasta(p) => crate::config_ui::abrir_no_sistema(p),
            AcaoEsteira::EscolherPasta(qual) => {
                let qual = *qual;
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(
                        match qual {
                            0 => "Coleção da esteira",
                            1 => "Pasta de recebidos",
                            _ => "Pasta dos prontos (vai ao celular)",
                        }
                        .into(),
                    ),
                });
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(pastas))) = rx.await else { return };
                    let Some(pasta) = pastas.into_iter().next() else { return };
                    let _ = this.update(cx, |me, cx| {
                        let r = me.motor.mudar_config(|c| match qual {
                            0 => c.esteira.colecao = pasta,
                            1 => c.esteira.recebidos = pasta,
                            _ => c.esteira.prontos = pasta,
                        });
                        me.esteira_aplicar(r.map_err(|e| e.to_string()));
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoEsteira::TaxaOpus(t) => {
                let r = self.motor.mudar_config(|c| c.esteira.taxa_opus = (*t).to_owned());
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::CapaMax(n) => {
                let r = self.motor.mudar_config(|c| c.esteira.capa_max = *n);
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::RodarPerfil(nome) => self.rodar_perfil(nome.clone(), cx),
            AcaoEsteira::WishlistHoras(h) => {
                let r = self.motor.mudar_config(|c| c.esteira.wishlist_horas = *h as f64);
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
        }
        self.esteira.sujo = true;
        cx.notify();
    }

    /// Liga ou desliga a esteira conforme a configuração gravada.
    pub fn esteira_aplicar(&mut self, gravou: Result<(), String>) {
        if let Err(e) = gravou {
            self.avisar(format!("Não gravou a configuração: {e}"), true);
            return;
        }
        if self.motor.config().esteira.ligada {
            match self.motor.esteira_ligar() {
                Ok(true) => {}
                Ok(false) => self.avisar("Escolha a pasta da coleção para ligar a esteira", true),
                Err(e) => self.avisar(format!("A esteira não ligou: {e}"), true),
            }
        } else {
            self.motor.esteira_desligar();
        }
        self.esteira.sujo = true;
    }

    /// Os perfis moram no `audiophile` (linha de comando); o app roda o executável que vem junto e avisa no
    /// fim. Uma unidade desconectada é pulada por ele, sem erro.
    fn rodar_perfil(&mut self, nome: String, cx: &mut Context<Self>) {
        if !self.esteira.perfis_rodando.insert(nome.clone()) {
            return;
        }
        let exe = std::env::current_exe().ok().and_then(|e| {
            e.parent()
                .map(|p| p.join(if cfg!(windows) { "audiophile.exe" } else { "audiophile" }))
        });
        let Some(exe) = exe.filter(|e| e.is_file()) else {
            self.esteira.perfis_rodando.remove(&nome);
            self.avisar("Não achei o audiophile.exe ao lado do app para rodar o perfil", true);
            return;
        };
        self.avisar(format!("Perfil “{nome}” rodando"), false);
        let n = nome.clone();
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    let mut c = std::process::Command::new(exe);
                    c.args(["converter", "--profile", &n])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        c.creation_flags(0x0800_0000); // sem janela de console
                    }
                    c.status()
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.esteira.perfis_rodando.remove(&nome);
                match r {
                    Ok(s) if s.success() => me.avisar(format!("Perfil “{nome}” concluído"), false),
                    Ok(s) => me.avisar(
                        format!(
                            "Perfil “{nome}” terminou com problemas (código {}); detalhes: audiophile converter --profile",
                            s.code().unwrap_or(-1)
                        ),
                        true,
                    ),
                    Err(e) => me.avisar(format!("O perfil “{nome}” não rodou: {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn esteira_buscar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let consulta = self.esteira.campo_busca.read(cx).value().trim().to_owned();
        if consulta.is_empty() || self.esteira.buscando {
            return;
        }
        let (tipo, auto) = (self.esteira.tipo, self.esteira.auto);
        if self.esteira_pedir(consulta, tipo, auto, cx) {
            self.esteira.campo_busca.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Manda uma busca para a esteira e, quando o pedido existe, abre-o na tela Esteira. Falso se não
    /// deu para mandar (sem Soulseek ou esteira desligada; o aviso já foi dado).
    pub fn esteira_pedir(&mut self, consulta: String, tipo: Tipo, auto: bool, cx: &mut Context<Self>) -> bool {
        if !self.slsk.conectado() {
            self.avisar("Conecte ao Soulseek para buscar", true);
            return false;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let busca = Busca {
            consulta: consulta.clone(),
            tipo,
            auto,
            origem: "app".into(),
            ..Default::default()
        };
        if !self.motor.esteira(Comando::Pedir(busca, Some(tx))) {
            self.avisar("Ligue a esteira para buscar", true);
            return false;
        }
        self.esteira.buscando = true;
        // a resposta chega quando o pedido existe (a busca na rede leva alguns segundos)
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move {
                    rx.recv_timeout(Duration::from_secs(120))
                        .unwrap_or_else(|_| Err("a esteira não respondeu".into()))
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.esteira.buscando = false;
                match r {
                    Ok(id) => {
                        me.esteira.filtro = Filtro::Todos;
                        me.esteira.sel = Some(id);
                        me.esteira_recarregar(cx);
                    }
                    Err(e) => me.avisar(format!("A busca falhou: {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// "Baixar o álbum completo" de uma faixa ou álbum da coleção: a esteira busca a pasta inteira
    /// (artista + álbum). Sem esteira ligada, abre a busca do Soulseek com o mesmo termo.
    pub fn baixar_album_completo(&mut self, ai: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.colecao.clone() else { return };
        let Some(a) = c.albuns.get(ai) else { return };
        let artista = if a.artista.eq_ignore_ascii_case("Vários artistas") {
            String::new()
        } else {
            a.artista.clone()
        };
        let consulta = format!("{artista} {}", a.titulo).trim().to_owned();
        if consulta.is_empty() {
            self.avisar("Este álbum não tem nome para buscar", true);
            return;
        }
        if self.esteira.buscando {
            self.avisar("A esteira ainda está mandando a busca anterior", true);
            return;
        }
        if self.motor.esteira_ligada() && self.slsk.conectado() {
            let auto = self.esteira.auto;
            if self.esteira_pedir(consulta.clone(), Tipo::Album, auto, cx) {
                self.avisar(format!("Buscando o álbum “{}” no Soulseek…", a.titulo), false);
                self.ir(Tela::Esteira);
                self.esteira_ao_mostrar(cx);
            }
        } else {
            // sem esteira: a busca manual do Soulseek, onde dá para baixar a pasta inteira
            self.ir(Tela::Soulseek);
            self.executar_slsk(&crate::slsk_ui::AcaoSlsk::BuscarTermo(consulta), window, cx);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn pedido(estado: Estado, laudo: serde_json::Value) -> Pedido {
        Pedido {
            id: "1".into(),
            tipo: core_pipeline::pedidos::Tipo::Pasta,
            origem: "app".into(),
            estado,
            titulo: "t".into(),
            pasta_fonte: None,
            pasta_album: None,
            destino: None,
            arquivos: vec![],
            saidas: vec![],
            laudo,
            erro: String::new(),
            tentativas: 0,
            consulta: None,
            candidato: json!({}),
            criado: 0,
            atualizado: 0,
        }
    }

    #[test]
    fn filtros_repartem_os_estados() {
        for e in Estado::TODOS {
            // cada estado cai em exatamente um dos três recortes (o cancelado só em "Todos")
            let n = [Filtro::Andando, Filtro::Esperando, Filtro::Prontos]
                .iter()
                .filter(|f| f.aceita(e))
                .count();
            assert_eq!(n, usize::from(e != Estado::Cancelado), "{e:?}");
            assert!(Filtro::Todos.aceita(e));
        }
        assert!(Filtro::Esperando.aceita(Estado::Escolhendo));
        assert!(Filtro::Prontos.aceita(Estado::NoCelular));
        assert!(Filtro::Andando.aceita(Estado::Baixando));
    }

    #[test]
    fn laudo_vira_candidatos_e_revisoes() {
        let c = core_pipeline::busca::Candidato {
            id: "c0".into(),
            artista: "A".into(),
            ..Default::default()
        };
        let r = core_pipeline::metadados::Pendente {
            caminho: "x.flac".into(),
            campos: vec![("date".into(), "1999".into())],
            confianca: 0.7,
            ..Default::default()
        };
        let p = pedido(Estado::Escolhendo, json!({"candidatos": [c], "revisao": [r]}));
        assert_eq!(candidatos(&p)[0].id, "c0");
        assert_eq!(revisoes(&p)[0].campos[0].1, "1999");
        // laudo sem as chaves (ou quebrado): listas vazias, a tela não cai
        let vazio = pedido(Estado::Erro, json!({"candidatos": 3}));
        assert!(candidatos(&vazio).is_empty() && revisoes(&vazio).is_empty());
    }
}
