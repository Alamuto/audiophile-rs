//! A esteira na interface (R4.8): pedidos, o detalhe de um pedido (candidatos, download, laudo,
//! revisão de metadados, linha do tempo) e a busca que cria pedidos. O trabalho todo é do motor; aqui
//! só se lê o banco (fora da linha da interface) e se mandam [`Comando`]s.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use core_pipeline::busca::{Candidato, Tipo};
use core_pipeline::estados::Estado;
use core_pipeline::metadados::Pendente;
use core_pipeline::pedidos::{Evento, Pedido};
use engine::esteira::Comando;
use gpui_kit::{Context, PathPromptOptions, Window};

use crate::app::{Casca, Tela};
use crate::telas::slsk::plural;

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
            Filtro::Andando => tr!("Andando"),
            Filtro::Esperando => tr!("Esperando você"),
            Filtro::Prontos => tr!("Na coleção"),
            Filtro::Todos => tr!("Todos"),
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
    /// Revisões de metadados marcadas para gravar (índices), do pedido selecionado.
    pub marcadas: BTreeSet<usize>,
    pub marcadas_de: Option<String>,
    /// Perfis de conversão rodando agora (pelo `audiophile.exe` ao lado do app).
    pub perfis_rodando: BTreeSet<String>,
}

impl EsteiraUi {
    pub fn novo() -> Self {
        Self {
            filtro: Filtro::Andando,
            sel: None,
            pedidos: Vec::new(),
            linha: Vec::new(),
            sujo: true,
            carregando: false,
            lido: None,
            erro: None,
            marcadas: BTreeSet::new(),
            marcadas_de: None,
            perfis_rodando: BTreeSet::new(),
        }
    }

    pub fn visiveis(&self) -> Vec<&Pedido> {
        self.pedidos.iter().filter(|p| self.filtro.aceita(p.estado)).collect()
    }

    pub fn contagem(&self, f: Filtro) -> usize {
        self.pedidos.iter().filter(|p| f.aceita(p.estado)).count()
    }

    /// Os que esperam uma decisão e podem ser revistos ou cancelados juntos. A quarentena pede um olhar em cada um, e
    /// a wishlist espera de propósito.
    pub fn em_espera(&self) -> Vec<String> {
        let vale = |e: Estado| matches!(e, Estado::Escolhendo | Estado::SemResultado | Estado::Erro);
        let v = self.pedidos.iter().filter(|p| vale(p.estado));
        v.map(|p| p.id.clone()).collect()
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
    TentarDeNovo(String),
    /// Pergunta antes de mexer em todos os que esperam (`true`: procurar de novo; `false`: cancelar).
    PerguntarTodos(bool),
    Todos(bool),
    AceitarQuarentena(String),
    Cancelar(String),
    Escolher(String, String),
    TrocarFonte(String),
    /// Leva à tela da conta do Soulseek (o pedido espera por ela).
    ConfigurarSoulseek,
    ParaWishlist(String),
    MarcarRevisao(usize),
    /// Grava as marcadas (`true`) ou descarta todas (`false`).
    Revisar(String, bool),
    /// Escolhe a coleção da esteira e liga.
    EscolherColecao,
    Ligar(bool),
    /// Traz o que está no link copiado.
    ColarLink,
    Curar(bool),
    AbrirPasta(PathBuf),
    /// Configurações: escolhe a pasta (0 coleção, 1 recebidos, 2 prontos).
    EscolherPasta(u8),
    /// Formato dos prontos (`opus`, `mp3`, `m4a`).
    FormatoProntos(&'static str),
    /// Saídas extras: acrescentar (escolhe a pasta), tirar, formato, ligar/desligar, trocar a pasta.
    AdicionarSaida,
    RemoverSaida(usize),
    FormatoSaida(usize, &'static str),
    /// Qualidade dos prontos (`V0`, `320k`...; no Opus, a taxa) e de uma saída extra.
    QualidadeProntos(&'static str),
    QualidadeSaida(usize, &'static str),
    /// Capa embutida de uma saída extra (0 = original).
    CapaSaida(usize, u32),
    LigarSaida(usize),
    /// Desfaz o "Tirar esta saída".
    DevolverSaida(usize, Box<engine::config::SaidaExtraCfg>),
    PastaSaida(usize),
    CapaMax(u32),
    WishlistHoras(u32),
    /// Roda um perfil de conversão salvo (`audiophile converter --profile NOME`).
    RodarPerfil(String),
}

impl Casca {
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
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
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
        cx.tarefa(async move |this, cx| {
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
            self.recusar(tr!("A esteira está desligada"));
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
            AcaoEsteira::PerguntarTodos(rever) => {
                let n = self.esteira.em_espera().len();
                let (icone, titulo, texto, botao) = if *rever {
                    (
                        "rotate-ccw",
                        trf!("Procurar de novo {n} pedidos?", n = n),
                        tr!(
                            "Cada um volta ao começo: primeiro o site do link e os seus plugins, depois o Soulseek. Com muitos pedidos, pode levar horas."
                        ),
                        tr!("Rever todos"),
                    )
                } else {
                    (
                        "x",
                        trf!("Cancelar {n} pedidos?", n = n),
                        tr!("Só os que esperam você. A wishlist, a quarentena e a sua coleção ficam como estão."),
                        tr!("Cancelar todos"),
                    )
                };
                self.abrir_dialogo_simples(crate::dialogos::Dialogo::Fazer {
                    icone,
                    titulo,
                    texto: texto.to_owned(),
                    botao: botao.to_owned(),
                    acao: Box::new(crate::app::Acao::Esteira(AcaoEsteira::Todos(*rever))),
                });
            }
            AcaoEsteira::Todos(rever) => {
                for id in self.esteira.em_espera() {
                    self.esteira_mandar(if *rever {
                        Comando::TentarDeNovo(id)
                    } else {
                        Comando::Cancelar(id)
                    });
                }
            }
            AcaoEsteira::TentarDeNovo(id) => self.esteira_mandar(Comando::TentarDeNovo(id.clone())),
            AcaoEsteira::AceitarQuarentena(id) => self.esteira_mandar(Comando::AceitarQuarentena(id.clone())),
            AcaoEsteira::Cancelar(id) => self.esteira_mandar(Comando::Cancelar(id.clone())),
            AcaoEsteira::Escolher(id, c) => self.esteira_mandar(Comando::Escolher(id.clone(), c.clone())),
            AcaoEsteira::TrocarFonte(id) => self.esteira_mandar(Comando::TrocarFonte(id.clone(), None)),
            AcaoEsteira::ConfigurarSoulseek => self.ir_pela_aba(crate::app::Tela::Soulseek, window, cx),
            AcaoEsteira::ColarLink => self.colar_link(cx),
            AcaoEsteira::ParaWishlist(id) => {
                self.esteira_mandar(Comando::ParaWishlist(id.clone()));
                self.avisar(
                    tr!("Vai para a wishlist: a esteira tenta de novo de tempos em tempos"),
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
                        trf!("Gravando {n} revisão(ões) de metadados", n = n)
                    } else {
                        tr!("Revisões descartadas: os arquivos ficam como estão").to_owned()
                    },
                    false,
                );
            }
            AcaoEsteira::EscolherColecao => {
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(tr!("Coleção da esteira").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        let Ok(Ok(Some(pastas))) = r else { return };
                        let Some(pasta) = pastas.into_iter().next() else { return };
                        let cfg = me.motor.config();
                        if cfg.biblioteca.colecao.as_os_str().is_empty() && !cfg.biblioteca.pastas.is_empty() {
                            // pastas separadas (quem não juntou): como até a 1.1.0, só a da esteira muda
                            let r = me.motor.mudar_config(|c| {
                                c.esteira.colecao = pasta;
                                c.esteira.ligada = true;
                            });
                            me.esteira_aplicar(r.map_err(|e| e.to_string()));
                        } else {
                            // a pasta da coleção (1.1.1): a esteira, a biblioteca e o Soulseek passam a usar ela
                            me.colecao_escolhida(pasta, cx);
                        }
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
                        tr!("Remoção confirmada: as cópias do celular vão para a lixeira")
                    } else {
                        tr!("Curadoria rodando")
                    },
                    false,
                );
            }
            AcaoEsteira::AbrirPasta(p) => crate::telas::config::abrir_no_sistema(p),
            AcaoEsteira::EscolherPasta(qual) => {
                let qual = *qual;
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(
                        match qual {
                            0 => tr!("Coleção da esteira"),
                            1 => tr!("Pasta de recebidos"),
                            _ => tr!("Pasta Para o celular"),
                        }
                        .into(),
                    ),
                });
                cx.tarefa(async move |this, cx| {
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
            AcaoEsteira::FormatoProntos(f) => {
                let r = self.motor.mudar_config(|c| {
                    if c.esteira.formato_prontos != *f {
                        // a qualidade de um formato não serve ao outro: volta à padrão
                        c.esteira.qualidade_prontos.clear();
                    }
                    c.esteira.formato_prontos = (*f).to_owned();
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::RemoverSaida(i) => {
                let i = *i;
                // o que estava convertendo para: devolvida, a saída espera a pessoa retomar
                if let Some(s) = self.motor.saidas_situacao().get(i) {
                    self.motor.saida_pausar(&s.chave);
                }
                let mut tirada = None;
                let r = self.motor.mudar_config(|c| {
                    if i < c.esteira.saidas_extras.len() {
                        tirada = Some(c.esteira.saidas_extras.remove(i));
                    }
                });
                let gravou = r.is_ok();
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
                if let Some(s) = tirada.filter(|_| gravou) {
                    self.avisar_com_desfazer(
                        tr!("Saída tirada da lista. Os arquivos continuam na pasta"),
                        crate::app::Acao::Esteira(AcaoEsteira::DevolverSaida(i, Box::new(s))),
                    );
                }
            }
            AcaoEsteira::DevolverSaida(i, s) => {
                let r = self.motor.mudar_config(|c| {
                    let i = (*i).min(c.esteira.saidas_extras.len());
                    c.esteira.saidas_extras.insert(i, (**s).clone());
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::FormatoSaida(i, f) => {
                let (i, f) = (*i, *f);
                let r = self.motor.mudar_config(|c| {
                    if let Some(s) = c.esteira.saidas_extras.get_mut(i)
                        && s.formato != f
                    {
                        s.formato = f.to_owned();
                        s.qualidade.clear();
                    }
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::QualidadeProntos(q) => {
                let r = self.motor.mudar_config(|c| {
                    if c.esteira.formato_prontos.is_empty() || c.esteira.formato_prontos == "opus" {
                        c.esteira.taxa_opus = (*q).to_owned();
                    } else {
                        c.esteira.qualidade_prontos = (*q).to_owned();
                    }
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::QualidadeSaida(i, q) => {
                let (i, q) = (*i, *q);
                let r = self.motor.mudar_config(|c| {
                    if let Some(s) = c.esteira.saidas_extras.get_mut(i) {
                        s.qualidade = q.to_owned();
                    }
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::CapaSaida(i, n) => {
                let (i, n) = (*i, *n);
                let r = self.motor.mudar_config(|c| {
                    if let Some(s) = c.esteira.saidas_extras.get_mut(i) {
                        s.capa_max = n;
                    }
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::LigarSaida(i) => {
                let i = *i;
                let r = self.motor.mudar_config(|c| {
                    if let Some(s) = c.esteira.saidas_extras.get_mut(i) {
                        s.ligada = !s.ligada;
                        // o "manter em dia" é da saída ligada
                        s.manter_em_dia &= s.ligada;
                    }
                });
                self.esteira_aplicar(r.map_err(|e| e.to_string()));
            }
            AcaoEsteira::AdicionarSaida | AcaoEsteira::PastaSaida(_) => {
                let qual = match a {
                    AcaoEsteira::PastaSaida(i) => Some(*i),
                    _ => None,
                };
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(tr!("Pasta da saída extra (ex.: o arquivo em MP3)").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let Ok(Ok(Some(pastas))) = rx.await else { return };
                    let Some(pasta) = pastas.into_iter().next() else { return };
                    let _ = this.update(cx, |me, cx| {
                        if let Some(p) = engine::saidas::problema_ao_escolher(&me.motor.config(), &pasta, qual) {
                            me.recusar(p.texto());
                            cx.notify();
                            return;
                        }
                        let r = me.motor.mudar_config(|c| match qual {
                            Some(i) => {
                                if let Some(s) = c.esteira.saidas_extras.get_mut(i) {
                                    s.pasta = pasta;
                                }
                            }
                            None => c.esteira.saidas_extras.push(engine::config::SaidaExtraCfg {
                                pasta,
                                ..Default::default()
                            }),
                        });
                        me.esteira_aplicar(r.map_err(|e| e.to_string()));
                        cx.notify();
                    });
                })
                .detach();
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
            self.avisar(trf!("Não gravou a configuração: {e}", e = e), true);
            return;
        }
        if self.motor.config().esteira.ligada {
            match self.motor.esteira_ligar() {
                Ok(true) => {}
                Ok(false) => self.recusar(tr!("Escolha a pasta da coleção para ligar a esteira")),
                Err(e) => self.avisar(trf!("A esteira não ligou: {e}", e = e), true),
            }
        } else {
            self.motor.esteira_desligar();
        }
        self.esteira.sujo = true;
    }

    /// Os perfis moram no `audiophile` (linha de comando); o app roda o executável que vem junto e avisa no
    /// fim. Uma unidade desconectada é pulada por ele, sem erro.
    fn rodar_perfil(&mut self, nome: String, cx: &mut Context<Self>) {
        if crate::sistema::bancada_bloqueia(&format!("rodar o perfil {nome}")) {
            return;
        }
        if !self.esteira.perfis_rodando.insert(nome.clone()) {
            return;
        }
        let exe = std::env::current_exe().ok().and_then(|e| {
            e.parent()
                .map(|p| p.join(if cfg!(windows) { "audiophile.exe" } else { "audiophile" }))
        });
        let Some(exe) = exe.filter(|e| e.is_file()) else {
            self.esteira.perfis_rodando.remove(&nome);
            self.avisar(
                tr!("Não achei o audiophile.exe ao lado do app para rodar o perfil"),
                true,
            );
            return;
        };
        self.avisar(trf!("Perfil “{nome}” rodando", nome = nome), false);
        let n = nome.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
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
                    Ok(s) if s.success() => me.avisar(trf!("Perfil “{nome}” concluído", nome = nome), false),
                    Ok(s) => me.avisar(
                        trf!("Perfil “{nome}” terminou com problemas (código {a0}); detalhes: audiophile converter --profile", nome = nome, a0 = s.code().unwrap_or(-1)),
                        true,
                    ),
                    Err(e) => me.avisar(trf!("O perfil “{nome}” não rodou: {e}", nome = nome, e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Manda uma busca para a esteira (um álbum que falta, pedido pelo menu de contexto); quando o
    /// pedido existe, ele fica selecionado na tela Esteira. Falso se não
    /// deu para mandar (sem Soulseek ou esteira desligada; o aviso já foi dado).
    pub fn esteira_pedir(&mut self, consulta: String, tipo: Tipo, auto: bool, cx: &mut Context<Self>) -> bool {
        let sem_rede = core_pipeline::esteira::e_link(&consulta) || self.motor.traz_por_plugin();
        if !sem_rede && !self.slsk.conectado() {
            self.recusar(tr!("Conecte ao Soulseek para buscar"));
            return false;
        }
        let (pedir, rx) = engine::esteira::pedir_do_app(&consulta, tipo, auto);
        if !self.motor.esteira(pedir) {
            self.recusar(tr!("Ligue a esteira para buscar"));
            return false;
        }
        // a resposta chega quando o pedido existe (a busca na rede leva alguns segundos)
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    rx.recv_timeout(Duration::from_secs(120))
                        .unwrap_or_else(|_| Err(tr!("a esteira não respondeu").into()))
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(id) => {
                        me.popular_chegou(&consulta, &id);
                        me.esteira.sel = Some(id);
                        me.esteira.sujo = true;
                    }
                    Err(e) => me.avisar(trf!("A busca falhou: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// A pasta, o título e o termo de busca ("artista álbum") de um álbum da coleção.
    fn album_para_esteira(&self, ai: usize) -> Option<(PathBuf, String, String)> {
        let c = self.colecao.as_ref()?;
        let a = c.albuns.get(ai)?;
        let pasta = PathBuf::from(&c.faixas[*a.faixas.first()?].caminho)
            .parent()?
            .to_path_buf();
        let artista = if a.artista.eq_ignore_ascii_case(core_library::colecao::varios_artistas()) {
            ""
        } else {
            a.artista.as_str()
        };
        let consulta = format!("{artista} {}", a.titulo).trim().to_owned();
        Some((pasta, a.titulo.clone(), consulta))
    }

    /// As ações da esteira sobre a coleção (menu de contexto) precisam dela ligada e do Soulseek.
    /// Sem isso, com um álbum só, abre a busca do Soulseek com o termo, para baixar à mão.
    fn esteira_pronta_para(&mut self, ais: &[usize], window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.motor.esteira_ligada() && self.slsk.conectado() {
            return true;
        }
        let falta = if !self.motor.esteira_ligada() {
            tr!("A esteira está desligada")
        } else {
            tr!("O Soulseek não está conectado")
        };
        match ais {
            [ai] => {
                if let Some((_, _, consulta)) = self.album_para_esteira(*ai) {
                    self.avisar(
                        trf!("{falta}: abrindo a busca do Soulseek para você escolher", falta = falta),
                        false,
                    );
                    self.ir(Tela::Soulseek);
                    self.executar(
                        &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::BuscarTermo(consulta)),
                        window,
                        cx,
                    );
                }
            }
            _ => self.recusar(trf!("{falta}: ligue a esteira e conecte ao Soulseek", falta = falta)),
        }
        false
    }

    /// "Completar o álbum": a esteira procura as faixas que faltam (pelo MusicBrainz) no Soulseek.
    pub fn completar_albuns(&mut self, ais: &[usize], window: &mut Window, cx: &mut Context<Self>) {
        if !self.esteira_pronta_para(ais, window, cx) {
            return;
        }
        let mut n = 0;
        for &ai in ais {
            if let Some((pasta, titulo, _)) = self.album_para_esteira(ai)
                && self.motor.esteira(Comando::CompletarAlbum(pasta, Some(titulo)))
            {
                n += 1;
            }
        }
        self.avisar(
            trf!(
                "Completando {a0}: a esteira busca o álbum e baixa só as faixas que faltam (acompanhe na tela Esteira)",
                a0 = plural(n, tr!("álbum"), tr!("álbuns"))
            ),
            false,
        );
        self.esteira.sujo = true;
    }

    /// "Achar versão melhor": a esteira busca uma fonte melhor que a da coleção e troca (a antiga vai
    /// para a lixeira).
    pub fn melhorar_albuns(&mut self, ais: &[usize], window: &mut Window, cx: &mut Context<Self>) {
        if !self.esteira_pronta_para(ais, window, cx) {
            return;
        }
        let mut n = 0;
        for &ai in ais {
            if let Some((pasta, titulo, _)) = self.album_para_esteira(ai)
                && self.motor.esteira(Comando::Melhorar(pasta, Some(titulo), false))
            {
                n += 1;
            }
        }
        self.avisar(
            trf!(
                "Procurando versão melhor de {a0}: acompanhe na tela Esteira",
                a0 = plural(n, tr!("álbum"), tr!("álbuns"))
            ),
            false,
        );
        self.esteira.sujo = true;
    }

    /// "Álbuns que faltam": os álbuns de estúdio do artista (MusicBrainz) que a coleção não tem, num
    /// diálogo onde cada um pode ser pedido à esteira.
    pub fn albuns_que_faltam(&mut self, artista: String, window: &mut Window, cx: &mut Context<Self>) {
        use crate::dialogos::Dialogo;
        self.dialogos.mostrar(Dialogo::Faltam {
            artista: artista.clone(),
            lista: None,
            pedidos: BTreeSet::new(),
        });
        self.alvo("dialogo", "smooth", 1.0);
        let _ = window;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let a = artista.clone();
            let r = cx
                .background_executor()
                .rodar(async move {
                    use core_pipeline::busca::faltando::{MusicBrainz, albuns_que_faltam};
                    core_meta::musicbrainz::definir_contato(&motor.config().esteira.contato_musicbrainz);
                    let tenho = |x: &str, y: &str| motor.ja_tenho(x, y, "").is_ok_and(|j| j.na_colecao);
                    albuns_que_faltam(&MusicBrainz, &a, &tenho)
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                if let Some(Dialogo::Faltam { artista: x, lista, .. }) = me.dialogos.dialogo.as_mut()
                    && *x == artista
                {
                    *lista = Some(r);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Pede à esteira um álbum que falta (o i-ésimo do diálogo).
    pub fn pedir_que_falta(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        use crate::dialogos::Dialogo;
        let Some(Dialogo::Faltam {
            artista,
            lista: Some(Ok(lista)),
            pedidos,
        }) = self.dialogos.dialogo.as_ref()
        else {
            return;
        };
        let Some(a) = lista.get(i) else { return };
        if pedidos.contains(&i) {
            return;
        }
        let consulta = format!("{artista} {}", a.titulo);
        if !(self.motor.esteira_ligada() && (self.slsk.conectado() || self.motor.traz_por_plugin())) {
            self.fechar_dialogo(window, cx);
            self.esteira_pronta_para(&[], window, cx);
            self.ir(Tela::Soulseek);
            self.executar(
                &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::BuscarTermo(consulta)),
                window,
                cx,
            );
            return;
        }
        let titulo = a.titulo.clone();
        if self.esteira_pedir(consulta, Tipo::Album, true, cx) {
            if let Some(Dialogo::Faltam { pedidos, .. }) = self.dialogos.dialogo.as_mut() {
                pedidos.insert(i);
            }
            self.avisar(
                trf!("“{titulo}” pedido: a esteira busca e baixa", titulo = titulo),
                false,
            );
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

/// R7.11: o que o botão direito (no PC) ou o dedo segurado (no celular) sobre a capa ou o nome abre.
#[derive(Clone, Debug, PartialEq)]
pub enum AlvoEsteira {
    Faixa(i64),
    Album(usize),
    AlbumDaFaixa(i64),
    Artista(String),
}

impl Casca {
    /// Os álbuns da coleção de um artista (o principal do álbum, sem caixa nem acento).
    pub fn albuns_do_artista(&self, nome: &str) -> Vec<usize> {
        let Some(c) = &self.colecao else { return Vec::new() };
        let alvo = crate::app::dobrar(nome);
        c.albuns
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                core_library::delimitado::de_delimitado(&a.artista)
                    .iter()
                    .any(|x| crate::app::dobrar(x) == alvo)
                    || crate::app::dobrar(&a.artista) == alvo
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Um menu curto só com a esteira: completar o álbum, a discografia, ou achar versão melhor.
    pub fn menu_esteira(&mut self, alvo: AlvoEsteira, x: f32, y: f32) {
        use crate::app::Acao;
        use crate::dialogos::ItemSuspenso;
        let Some(c) = self.colecao.clone() else { return };
        let album_da_faixa = |id: i64| self.por_id.get(&id).map(|&fi| c.faixas[fi].album_idx);
        let valido = |a: &str| !a.is_empty() && !a.eq_ignore_ascii_case(core_library::colecao::varios_artistas());
        let mut itens = Vec::new();
        match alvo {
            AlvoEsteira::Faixa(id) => {
                let Some(ai) = album_da_faixa(id) else { return };
                itens.push(
                    ItemSuspenso::novo("sparkles", tr!("Procurar versão melhor"), Acao::VersaoMelhor(vec![ai]))
                        .com_secao(tr!("Esteira")),
                );
                itens.push(ItemSuspenso::novo(
                    "download",
                    tr!("Completar o álbum"),
                    Acao::CompletarAlbuns(vec![ai]),
                ));
                let a = c.albuns[ai].artista.clone();
                if valido(&a) {
                    itens.push(ItemSuspenso::novo(
                        "disc-3",
                        trf!("Completar a discografia de {a}", a = a),
                        Acao::AlbunsQueFaltam(a),
                    ));
                }
            }
            AlvoEsteira::AlbumDaFaixa(id) => {
                if let Some(ai) = album_da_faixa(id) {
                    self.menu_esteira(AlvoEsteira::Album(ai), x, y);
                }
                return;
            }
            AlvoEsteira::Album(ai) => {
                if ai >= c.albuns.len() {
                    return;
                }
                itens.push(
                    ItemSuspenso::novo("download", tr!("Completar o álbum"), Acao::CompletarAlbuns(vec![ai]))
                        .com_secao(tr!("Esteira")),
                );
                itens.push(ItemSuspenso::novo(
                    "sparkles",
                    tr!("Procurar versão melhor"),
                    Acao::VersaoMelhor(vec![ai]),
                ));
                let a = c.albuns[ai].artista.clone();
                if valido(&a) {
                    itens.push(ItemSuspenso::novo(
                        "disc-3",
                        trf!("Completar a discografia de {a}", a = a),
                        Acao::AlbunsQueFaltam(a),
                    ));
                }
            }
            AlvoEsteira::Artista(nome) => {
                if !valido(&nome) {
                    return;
                }
                let ais = self.albuns_do_artista(&nome);
                itens.push(
                    ItemSuspenso::novo("disc-3", tr!("Completar a discografia"), Acao::AlbunsQueFaltam(nome))
                        .com_secao(tr!("Esteira")),
                );
                if !ais.is_empty() {
                    itens.push(ItemSuspenso::novo(
                        "download",
                        if ais.len() == 1 {
                            tr!("Completar o álbum").to_owned()
                        } else {
                            trf!("Completar os {a0} álbuns", a0 = ais.len())
                        },
                        Acao::CompletarAlbuns(ais.clone()),
                    ));
                    itens.push(ItemSuspenso::novo(
                        "sparkles",
                        tr!("Procurar versão melhor de tudo"),
                        Acao::VersaoMelhor(ais),
                    ));
                }
            }
        }
        self.abrir_suspenso(itens, x, y, 340.0);
    }
}
