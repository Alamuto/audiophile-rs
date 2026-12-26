//! Feedback (AFAZERES, item 2): o estado da aba, as ações e o envio. Montar, guardar e entregar são do motor
//! (`engine::relato`); aqui nada sai sem a prévia, a não ser o relatório de queda de quem ligou o automático.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::time::Duration;

use engine::relato::{Andamento, Correio, ErroRelato, EstadoFeedback, Gravidade, Rascunho, Relato, Tipo};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{AppContext, Context, Entity, ScrollHandle, Window};

use crate::app::{Acao, Casca, Tela};
use crate::dialogos::Dialogo;
use crate::sons::Som;

/// De quanto em quanto tempo a fila tenta sair (e o andamento é perguntado).
const DE_NOVO: Duration = Duration::from_secs(30 * 60);
/// Dias de uso até o cartão do Início pedir a opinião.
const DIAS_CARTAO: i64 = 7;

/// As perguntas de cada tipo. O primeiro texto vai para o desenvolvedor, o segundo é o da tela.
pub struct Pergunta {
    pub tipo: Tipo,
    para_mim: &'static str,
    pub titulo: &'static str,
    pub dica: &'static str,
}

const PERGUNTAS: [Pergunta; 7] = [
    Pergunta {
        tipo: Tipo::Problema,
        para_mim: "O que aconteceu",
        titulo: tr_chave!("O que aconteceu?"),
        dica: tr_chave!("A busca ficou girando e não trouxe nada"),
    },
    Pergunta {
        tipo: Tipo::Problema,
        para_mim: "O que estava fazendo",
        titulo: tr_chave!("O que você estava fazendo?"),
        dica: tr_chave!("Tinha acabado de entrar na conta e procurei um álbum"),
    },
    Pergunta {
        tipo: Tipo::Problema,
        para_mim: "O que esperava",
        titulo: tr_chave!("O que você esperava?"),
        dica: tr_chave!("Opcional"),
    },
    Pergunta {
        tipo: Tipo::Ideia,
        para_mim: "O que queria fazer",
        titulo: tr_chave!("O que você queria fazer?"),
        dica: tr_chave!("Ouvir uma playlist sem as faixas ao vivo"),
    },
    Pergunta {
        tipo: Tipo::Ideia,
        para_mim: "Por quê",
        titulo: tr_chave!("Por que isso ajudaria?"),
        dica: tr_chave!("Opcional"),
    },
    Pergunta {
        tipo: Tipo::Opiniao,
        para_mim: "Comentário",
        titulo: tr_chave!("O que está funcionando e o que atrapalha?"),
        dica: tr_chave!("Escreva do seu jeito"),
    },
    Pergunta {
        tipo: Tipo::Opiniao,
        para_mim: "O que mais faz falta",
        titulo: tr_chave!("O que mais faz falta, vindo do Spotify ou de outro app?"),
        dica: tr_chave!("Opcional"),
    },
];

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoFeedback {
    Tipo(Tipo),
    Gravidade(Gravidade),
    Nota(u8),
    Musicas,
    /// Monta o relato e mostra a prévia.
    Rever,
    Enviar,
    Salvar,
    /// "Relatar isso" num aviso de erro.
    Relatar(String),
    /// O relatório de uma queda: ver antes, ou mandar já.
    Queda {
        ver: bool,
    },
    /// A chave única dos dados anônimos.
    Dados,
    Cartao(bool),
    Ver(String),
    Esquecer(String),
    /// O último tirado da lista volta.
    Devolver,
    NovoCodigo,
    VoltarCodigo(String),
}

/// Um relato pronto, na prévia.
pub struct Pronto {
    pub relato: Relato,
    pub texto: Entity<TextareaState>,
    /// Já saiu (ou está na fila): só para ler.
    pub enviado: bool,
}

pub struct FeedbackUi {
    pub tipo: Tipo,
    gravidade: Option<Gravidade>,
    pub nota: Option<u8>,
    /// Um campo por pergunta, na ordem de [`PERGUNTAS`].
    pub campos: Vec<Entity<TextareaState>>,
    contato: Entity<InputState>,
    com_musicas: bool,
    /// O registro da queda da sessão anterior, até a pessoa responder.
    pub queda: Option<String>,
    tirado: Option<engine::relato::Tirado>,
    pub pronto: Option<Pronto>,
    /// Montando ou mandando: os botões esperam.
    pub ocupado: bool,
    pub estado: EstadoFeedback,
    /// Há receptor para onde mandar.
    pub ligado: bool,
    pub rolagem: ScrollHandle,
}

impl FeedbackUi {
    pub fn novo(correio: &Correio, window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let campos = PERGUNTAS
            .iter()
            .map(|p| cx.new(|cx| TextareaState::new(window, cx).placeholder(i18n::tr(p.dica))))
            .collect();
        Self {
            rolagem: ScrollHandle::new(),
            tipo: Tipo::Problema,
            gravidade: None,
            nota: None,
            campos,
            contato: cx
                .new(|cx| InputState::new(window, cx).placeholder(tr!("E-mail, só se quiser resposta (opcional)"))),
            com_musicas: false,
            queda: None,
            tirado: None,
            pronto: None,
            ocupado: false,
            estado: correio.comecar(),
            ligado: correio.ligado(),
        }
    }
}

fn segundos() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Casca {
    /// Ao abrir o app: a queda da sessão anterior, a fila que ficou e o andamento dos envios.
    pub fn feedback_iniciar(&mut self, queda: Option<String>, cx: &mut Context<Self>) {
        if let Some(q) = queda {
            self.feedback.queda = Some(q);
            if self.motor.config().feedback.dados_anonimos && self.feedback.ligado {
                self.mandar_queda(true, cx);
            } else {
                self.abrir_dialogo_simples(Dialogo::Queda);
            }
        }
        if !self.feedback.ligado {
            return;
        }
        cx.tarefa(async move |this, cx| {
            loop {
                let Ok(correio) = this.update(cx, |me, _| me.motor.correio()) else {
                    return;
                };
                let e = cx
                    .background_executor()
                    .rodar(async move {
                        let _ = correio.entregar();
                        correio.atualizar();
                        correio.estado()
                    })
                    .await;
                let vivo = this.update(cx, |me, cx| {
                    if me.feedback.estado != e {
                        let antes = std::mem::take(&mut me.feedback.estado.envios);
                        me.notificar_relatos(&antes, &e.envios);
                        me.feedback.estado = e;
                        cx.notify();
                    }
                });
                if vivo.is_err() {
                    return;
                }
                cx.background_executor().timer(DE_NOVO).await;
            }
        })
        .detach();
    }

    /// O cartão do Início: uma vez só, depois de uma semana de uso.
    pub fn cartao_feedback(&self) -> bool {
        let e = &self.feedback.estado;
        !e.cartao_visto && e.desde > 0 && segundos() - e.desde >= DIAS_CARTAO * 24 * 3600
    }

    /// O que só a interface sabe do momento.
    fn retrato(&self) -> Vec<(std::borrow::Cow<'static, str>, String)> {
        use engine::soulseek::Estado;
        let slsk = match &self.slsk.estado {
            Estado::Conectado { .. } => "conectado".to_owned(),
            Estado::Recusado { motivo } => format!("recusado: {motivo}"),
            Estado::SemPorta { erro } => format!("sem porta: {erro}"),
            outro => engine::trilha::nome_da_acao(outro),
        };
        let porta = match &self.slsk.porta {
            Some(Ok(_)) => "aberta",
            Some(Err(_)) => "o roteador não abriu",
            None => "sem resposta",
        };
        [
            ("tela", self.tela.chave().to_owned()),
            ("Soulseek", slsk),
            (
                "conta do Soulseek confirmada",
                self.slsk
                    .conta_ativa
                    .map_or("sem resposta", |a| if a { "sim" } else { "não" })
                    .to_owned(),
            ),
            ("porta do Soulseek", porta.to_owned()),
            (
                "outro programa do Soulseek",
                self.slsk.outro_programa.unwrap_or("nenhum visto").to_owned(),
            ),
            (
                "pedidos andando na esteira",
                self.esteira
                    .contagem(crate::telas::esteira::Filtro::Andando)
                    .to_string(),
            ),
            (
                "aberto há (min)",
                (crate::render::segundos_desde_inicio() as u64 / 60).to_string(),
            ),
        ]
        .map(|(n, t)| (n.into(), t))
        .to_vec()
    }

    /// O estado da interface por inteiro, para o começo do registro.
    fn detalhe_do_relato(&self) -> Vec<(String, String)> {
        let i = &self.inst;
        let mut v = vec![
            (
                "tela".to_owned(),
                format!(
                    "{} (antes: {})",
                    self.tela.chave(),
                    self.tela_anterior.map_or("-", Tela::chave)
                ),
            ),
            (
                "som".to_owned(),
                format!(
                    "{:?}, volume {:.0}, mudo {}, repetir {:?}, aleatório {}, crossfade {:.1} s, falhas {}",
                    i.estado,
                    i.volume * 100.0,
                    i.mudo,
                    i.repetir,
                    i.aleatorio,
                    i.crossfade_s,
                    i.falhas
                ),
            ),
            ("saída de som".to_owned(), engine::trilha::acao(&i.saida).1),
            ("equalizador".to_owned(), format!("{:?}", i.equalizador)),
            ("fila".to_owned(), self.tocando.fila_len.to_string()),
            ("abas".to_owned(), self.abas.abertas().count().to_string()),
            (
                "coleção montada em (ms)".to_owned(),
                self.colecao_ms.map_or("-".into(), |m| format!("{m:.0}")),
            ),
            ("coleção relendo".to_owned(), self.carregando.to_string()),
        ];
        v.extend(crate::registro_ui::janela_agora());
        v
    }

    fn rascunho(&self, cx: &Context<Self>) -> Rascunho {
        let f = &self.feedback;
        Rascunho {
            tipo: f.tipo,
            gravidade: f.gravidade.filter(|_| f.tipo == Tipo::Problema),
            nota: f.nota.filter(|_| f.tipo == Tipo::Opiniao),
            contato: f.contato.read(cx).value().to_string(),
            campos: PERGUNTAS
                .iter()
                .zip(&f.campos)
                .filter(|(p, _)| p.tipo == f.tipo)
                .map(|(p, c)| (p.para_mim.into(), c.read(cx).value().to_string()))
                .collect(),
            com_dados: self.motor.config().feedback.dados_anonimos,
            com_musicas: f.com_musicas,
            registro: None,
            retrato: self.retrato(),
            detalhe: self.detalhe_do_relato(),
            legenda: Vec::new(),
            sistema: String::new(),
        }
    }

    fn rascunho_queda(&self) -> Rascunho {
        Rascunho {
            tipo: Tipo::Queda,
            gravidade: None,
            nota: None,
            contato: String::new(),
            campos: Vec::new(),
            // a pessoa mandou este, ou deixou a chave ligada
            com_dados: true,
            com_musicas: false,
            registro: self.feedback.queda.clone(),
            // o retrato é o de agora, não o da queda: só o que não muda de uma sessão para a outra
            retrato: Vec::new(),
            detalhe: Vec::new(),
            legenda: Vec::new(),
            sistema: String::new(),
        }
    }

    /// Monta fora da interface (os nomes da coleção inteira são procurados no registro) e mostra a prévia.
    fn abrir_previa(&mut self, r: Rascunho, window: &mut Window, cx: &mut Context<Self>) {
        if self.feedback.ocupado {
            return;
        }
        self.feedback.ocupado = true;
        let motor = self.motor.clone();
        cx.tarefa_em(window, async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.montar_relato(r) })
                .await;
            let _ = this.update_in(cx, |me, window, cx| {
                me.feedback.ocupado = false;
                match r {
                    Ok(r) => me.mostrar_relato(r, false, window, cx),
                    Err(e) => me.falha_relato(&e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mostrar_relato(&mut self, r: Relato, enviado: bool, window: &mut Window, cx: &mut Context<Self>) {
        let previa = r.previa();
        let texto = cx.new(|cx| TextareaState::new(window, cx));
        texto.update(cx, |s, cx| s.set_value(previa, window, cx));
        self.feedback.pronto = Some(Pronto {
            relato: r,
            texto,
            enviado,
        });
        self.abrir_dialogo_simples(Dialogo::Relato);
    }

    fn falha_relato(&mut self, e: &ErroRelato) {
        let texto = match e {
            ErroRelato::Pessoal(o) => trf!(
                "Não mandei: sobrou algo pessoal no relato ({o}). Desligue os dados anônimos e tente de novo.",
                o = o
            ),
            e => trf!("Não deu: {e}", e = e),
        };
        self.avisar(texto, true);
    }

    /// Guarda na fila e entrega já. Sem internet, sai sozinho depois.
    fn guardar_e_entregar(&mut self, r: Relato, cx: &mut Context<Self>) {
        self.feedback.ocupado = true;
        let correio = self.motor.correio();
        cx.tarefa(async move |this, cx| {
            let id = r.id.clone();
            let (r, e) = cx
                .background_executor()
                .rodar(async move {
                    let g = correio.guardar(&r);
                    if g.is_ok() {
                        let _ = correio.entregar();
                    }
                    (g, correio.estado())
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.feedback.ocupado = false;
                me.feedback.estado = e;
                if let Err(e) = r {
                    me.falha_relato(&e);
                    cx.notify();
                    return;
                }
                let envio = me.feedback.estado.envios.iter().find(|x| x.id == id);
                match envio.map(|x| (x.andamento, x.numero)) {
                    Some((Andamento::Recebido, Some(n))) => {
                        me.avisar(
                            trf!(
                                "Recebido, obrigado. O número do seu relato é {n}; o andamento aparece em Meus envios.",
                                n = n
                            ),
                            false,
                        );
                        me.tocar_som(Som::Chegou);
                    }
                    Some((Andamento::Recusado, _)) => me.avisar(
                        tr!("O relato foi recusado. Salve em arquivo e mande do seu jeito."),
                        true,
                    ),
                    _ => me.avisar(
                        tr!("Sem resposta agora. O relato ficou guardado e sai sozinho quando der."),
                        false,
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mandar_queda(&mut self, automatico: bool, cx: &mut Context<Self>) {
        let r = self.rascunho_queda();
        self.feedback.queda = None;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.montar_relato(r) })
                .await;
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(r) => {
                        if automatico {
                            me.avisar(
                                tr!("O app fechou sozinho da última vez. Estou mandando o relatório anônimo, como você pediu."),
                                false,
                            );
                        }
                        me.guardar_e_entregar(r, cx);
                    }
                    Err(e) => me.falha_relato(&e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn salvar_relato(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.feedback.pronto else { return };
        let texto = p.relato.previa();
        let nome = format!("audiophile-relato-{}.txt", &p.relato.id[..8]);
        let pasta = dirs_documentos();
        let rx = cx.prompt_for_new_path(&pasta, Some(&nome));
        cx.tarefa(async move |this, cx| {
            let Ok(Ok(Some(p))) = rx.await else { return };
            let r = std::fs::write(&p, texto);
            let _ = this.update(cx, |me, cx| {
                match r {
                    Ok(()) => {
                        crate::app::mostrar_na_pasta(&p.to_string_lossy());
                        me.avisar(tr!("Relato salvo"), false);
                    }
                    Err(e) => me.avisar(trf!("Não deu: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn executar_feedback(&mut self, a: &AcaoFeedback, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoFeedback::Tipo(t) => self.feedback.tipo = *t,
            AcaoFeedback::Gravidade(g) => {
                self.feedback.gravidade = (self.feedback.gravidade != Some(*g)).then_some(*g);
            }
            AcaoFeedback::Nota(n) => {
                self.feedback.nota = (self.feedback.nota != Some(*n)).then_some(*n);
            }
            AcaoFeedback::Musicas => self.feedback.com_musicas = !self.feedback.com_musicas,
            AcaoFeedback::Rever => {
                let r = self.rascunho(cx);
                if r.nota.is_none() && r.campos.iter().all(|(_, t)| t.trim().is_empty()) {
                    self.avisar(tr!("Escreva ao menos uma frase para eu entender."), false);
                    self.tocar_som(Som::Atencao);
                } else {
                    self.abrir_previa(r, window, cx);
                }
            }
            AcaoFeedback::Enviar => {
                if let Some(p) = self.feedback.pronto.take().filter(|p| !p.enviado) {
                    self.fechar_dialogo(window, cx);
                    if p.relato.tipo == Tipo::Queda {
                        self.feedback.queda = None;
                    } else {
                        self.limpar_formulario(p.relato.tipo, window, cx);
                    }
                    self.guardar_e_entregar(p.relato, cx);
                }
            }
            AcaoFeedback::Salvar => self.salvar_relato(cx),
            AcaoFeedback::Relatar(erro) => {
                self.aviso = None;
                self.feedback.rolagem.set_offset(Default::default());
                self.feedback.tipo = Tipo::Problema;
                let t = trf!("Apareceu este erro: {erro}", erro = erro);
                self.feedback.campos[0].update(cx, |s, cx| s.set_value(t, window, cx));
                self.ir_pela_aba(Tela::Feedback, window, cx);
                self.feedback.campos[1].update(cx, |s, cx| s.focus(window, cx));
            }
            AcaoFeedback::Queda { ver: true } => {
                let r = self.rascunho_queda();
                self.abrir_previa(r, window, cx);
            }
            AcaoFeedback::Queda { ver: false } => {
                self.fechar_dialogo(window, cx);
                self.mandar_queda(false, cx);
            }
            AcaoFeedback::Dados => {
                let _ = self
                    .motor
                    .mudar_config(|c| c.feedback.dados_anonimos = !c.feedback.dados_anonimos);
            }
            AcaoFeedback::Cartao(abrir) => {
                self.motor.correio().cartao_visto();
                self.feedback.estado.cartao_visto = true;
                if *abrir {
                    self.feedback.tipo = Tipo::Opiniao;
                    self.ir_pela_aba(Tela::Feedback, window, cx);
                }
            }
            AcaoFeedback::Ver(id) => {
                if let Some(r) = self.motor.correio().ler(id) {
                    self.mostrar_relato(r, true, window, cx);
                }
            }
            AcaoFeedback::Esquecer(id) => {
                let c = self.motor.correio();
                self.feedback.tirado = c.tirar(id);
                self.feedback.estado = c.estado();
                if self.feedback.tirado.is_some() {
                    self.avisar_com_desfazer(tr!("Relato fora da lista"), Acao::Feedback(AcaoFeedback::Devolver));
                }
            }
            AcaoFeedback::Devolver => {
                let Some(t) = self.feedback.tirado.take() else { return };
                let c = self.motor.correio();
                if let Err(e) = c.devolver(&t) {
                    self.avisar(trf!("Não deu para desfazer: {e}", e = e), true);
                }
                self.feedback.estado = c.estado();
            }
            AcaoFeedback::VoltarCodigo(antes) => {
                let c = self.motor.correio();
                c.voltar_codigo(antes);
                self.feedback.estado = c.estado();
            }
            AcaoFeedback::NovoCodigo => {
                let c = self.motor.correio();
                let antes = c.estado().instalacao;
                c.novo_codigo();
                self.feedback.estado = c.estado();
                self.avisar_com_desfazer(
                    tr!("Código trocado: os próximos relatos não se ligam aos anteriores."),
                    Acao::Feedback(AcaoFeedback::VoltarCodigo(antes)),
                );
            }
        }
        cx.notify();
    }

    fn limpar_formulario(&mut self, tipo: Tipo, window: &mut Window, cx: &mut Context<Self>) {
        for (p, c) in PERGUNTAS.iter().zip(self.feedback.campos.clone()) {
            if p.tipo == tipo {
                c.update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        self.feedback.gravidade = None;
        self.feedback.nota = None;
        self.feedback.com_musicas = false;
    }

    /// Estados prontos para as capturas (`--abrir feedback…`), sem nada real.
    #[cfg(feature = "bancada")]
    pub fn feedback_demo(&mut self, qual: &str, window: &mut Window, cx: &mut Context<Self>) {
        use engine::relato::Envio;
        self.feedback.ligado = !qual.ends_with("_desligado");
        let envio = |n: u64, tipo, titulo: &str, andamento, versao: &str| Envio {
            id: format!("{n:032x}"),
            tipo,
            titulo: titulo.into(),
            criado: segundos() - n as i64 * 90_000,
            andamento,
            numero: (andamento != Andamento::NaFila).then_some(130 - n),
            versao: versao.into(),
        };
        match qual {
            "feedback_queda" => {
                self.feedback.queda =
                    Some("18/12 10:02:11.001 PASSO tela soulseek\n18/12 10:02:12.000 QUEDA exemplo\n".into());
                self.abrir_dialogo_simples(Dialogo::Queda);
            }
            "feedback_previa" => {
                let mut r = self.rascunho(cx);
                r.campos = vec![("O que aconteceu".into(), "A busca não trouxe nada.".into())];
                self.abrir_previa(r, window, cx);
            }
            "feedback_erro" => {
                self.ir(Tela::Inicio);
                self.avisar(tr!("Não deu para abrir a pasta"), true);
                return;
            }
            "feedback_cartao" => {
                self.feedback.estado.desde = segundos() - 8 * 24 * 3600;
                self.feedback.estado.cartao_visto = false;
                self.ir(Tela::Inicio);
                return;
            }
            "feedback_opiniao" => {
                self.feedback.tipo = Tipo::Opiniao;
                self.feedback.nota = Some(4);
            }
            _ => {
                self.feedback.estado.envios = vec![
                    envio(1, Tipo::Problema, "A busca não trouxe nada", Andamento::NaFila, ""),
                    envio(
                        2,
                        Tipo::Ideia,
                        "Playlist sem as faixas ao vivo",
                        Andamento::Andamento,
                        "",
                    ),
                    envio(3, Tipo::Queda, "", Andamento::Resolvido, "1.0.11"),
                ];
                if qual.starts_with("feedback_fim") {
                    let y = gpui_kit::px(-2000.0);
                    self.feedback.rolagem.set_offset(gpui_kit::point(gpui_kit::px(0.0), y));
                }
            }
        }
        self.ir(Tela::Feedback);
    }
}

/// A pasta pessoal, para o "Salvar em arquivo" começar num lugar conhecido.
fn dirs_documentos() -> std::path::PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .map(|p| {
            let d = p.join("Documents");
            if d.is_dir() { d } else { p }
        })
        .unwrap_or_default()
}
