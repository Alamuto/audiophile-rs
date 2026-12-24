//! A tela Verificações: versões melhores, dados e metadados e letras, só pelos plugins da pessoa (o motor é
//! `engine::verificacoes`). "Verificar agora" com progresso, pausar e cancelar; a agenda (desligada, diária,
//! semanal, com o PC parado e na tomada); os resultados pendentes com filtros e ações em massa; as trocas feitas,
//! com desfazer.

pub(crate) mod desenho;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use engine::verificacoes::agenda::Agenda;
use engine::verificacoes::metadados::CampoV;
use engine::verificacoes::{Estado, Parte, Progresso, Tipo};
use gpui_kit::{Context, ScrollHandle};
use i18n::{tr, trf};

use crate::app::Casca;

/// Resultados por página.
pub const PAGINA: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoVerif {
    Verificar,
    /// esquece o que já foi verificado e verifica tudo
    DeNovo,
    Pausar(bool),
    Cancelar,
    /// 0 todas · 1 versões · 2 metadados · 3 letras
    Filtro(usize),
    MostrarMais,
    Aceitar(String),
    AceitarCampo(String, CampoV),
    Ignorar(String),
    Nunca(String),
    /// marca (ou desmarca) a faixa como instrumental
    Instrumental(String, bool),
    AceitarTodas,
    IgnorarTodas,
    NuncaTodas,
    /// desfaz a troca (o ID do pedido)
    Desfazer(String),
    /// o "Desfazer" de ignorar, nunca mais e instrumental (e a marca de instrumental a tirar)
    Voltar(engine::verificacoes::Volta, Option<String>),
    Agenda(Agenda),
    /// muda a hora da agenda (+1 ou -1)
    Hora(i8),
    Ligar(Tipo),
    Sozinho(Tipo),
    EsquecerNunca,
}

#[derive(Default)]
pub struct VerificacoesUi {
    pub rodando: Option<Arc<Progresso>>,
    pub filtro: usize,
    pub mostrando: usize,
    /// o que o motor guardou (relido depois de cada ação)
    pub estado: Option<Estado>,
    pub rolagem: ScrollHandle,
    /// os resultados sendo aplicados agora (não clica duas vezes)
    pub fazendo: Vec<String>,
    /// a última vez que a agenda foi conferida
    agenda_vista: Option<Instant>,
    /// o último toque no teclado ou no mouse (o contador do sistema) e quando ele mudou
    toque: Option<(u32, Instant)>,
}

impl VerificacoesUi {
    /// O tipo do filtro atual.
    pub fn tipo_do_filtro(&self) -> Option<Tipo> {
        match self.filtro {
            1 => Some(Tipo::Versoes),
            2 => Some(Tipo::Metadados),
            3 => Some(Tipo::Letras),
            _ => None,
        }
    }

    pub fn rodando_agora(&self) -> Option<Arc<Progresso>> {
        self.rodando.clone().filter(|p| !p.fim.load(Ordering::Relaxed))
    }
}

/// O contador do último toque no teclado ou no mouse (Windows).
#[cfg(windows)]
fn ultimo_toque() -> Option<u32> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut l = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: a estrutura é só números, com o tamanho certo; a função apenas a preenche.
    unsafe { GetLastInputInfo(&mut l).as_bool().then_some(l.dwTime) }
}

#[cfg(not(windows))]
fn ultimo_toque() -> Option<u32> {
    None
}

impl Casca {
    /// Relê o que o motor guardou.
    pub fn verificacoes_reler(&mut self) {
        self.verificacoes_ui.estado = Some(self.motor.verificacoes());
    }

    /// Os minutos sem ninguém mexer no PC: o contador do sistema parado desde quando o app o viu mudar.
    fn minutos_parado(&mut self) -> u64 {
        let agora = Instant::now();
        match (ultimo_toque(), self.verificacoes_ui.toque) {
            (Some(t), Some((antes, desde))) if t == antes => desde.elapsed().as_secs() / 60,
            (Some(t), _) => {
                self.verificacoes_ui.toque = Some((t, agora));
                0
            }
            (None, _) => 0,
        }
    }

    /// O relógio de 1 s da casca: a cada minuto confere a agenda; na hora, começa sozinha.
    pub fn verificacoes_tique(&mut self, cx: &mut Context<Self>) -> bool {
        let parado = self.minutos_parado();
        let u = &mut self.verificacoes_ui;
        if u.agenda_vista.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return false;
        }
        u.agenda_vista = Some(Instant::now());
        if u.rodando_agora().is_some() || self.motor.config().verificacoes.agenda == Agenda::Desligado {
            return false;
        }
        if self.motor.verificacoes_devida(parado) {
            tracing::info!("verificação da biblioteca pela agenda");
            self.verificacoes_comecar(cx);
            return true;
        }
        false
    }

    fn verificacoes_comecar(&mut self, cx: &mut Context<Self>) {
        if self.verificacoes_ui.rodando_agora().is_some() {
            return;
        }
        let p = Arc::new(Progresso::default());
        self.verificacoes_ui.rodando = Some(p.clone());
        let (motor, p2) = (self.motor.clone(), p.clone());
        std::thread::Builder::new()
            .name("verificacoes".into())
            .spawn(move || motor.verificar(&p2))
            .ok();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let fim = p.fim.load(Ordering::Relaxed);
                let ok = this
                    .update(cx, |me, cx| {
                        // os achados aparecem enquanto roda
                        me.verificacoes_reler();
                        if fim {
                            me.verificacoes_fim(&p);
                        }
                        cx.notify();
                    })
                    .is_ok();
                if fim || !ok {
                    break;
                }
            }
        })
        .detach();
    }

    fn verificacoes_fim(&mut self, p: &Progresso) {
        let r = p.resumo.trava().clone().unwrap_or_default();
        let achados = r.versoes + r.metadados + r.letras;
        let texto = if r.cancelada {
            trf!("Verificação cancelada: {n} resultado(s)", n = achados)
        } else if achados == 0 {
            tr!("Verificação concluída: nada a melhorar").to_owned()
        } else {
            trf!("Verificação concluída: {n} resultado(s) para revisar", n = achados)
        };
        if !r.cancelada {
            self.notificar_fim(&texto, crate::app::Tela::Verificacoes, achados > 0);
        }
        self.avisar(texto, false);
    }

    /// Faz `f` com o motor fora da linha da interface e relê no fim, avisando o resultado.
    fn verificacoes_fazer(
        &mut self,
        ids: Vec<String>,
        cx: &mut Context<Self>,
        f: impl FnOnce(&engine::Motor) -> Result<String, String> + Send + 'static,
    ) {
        if ids.iter().any(|i| self.verificacoes_ui.fazendo.contains(i)) {
            return;
        }
        self.verificacoes_ui.fazendo.extend(ids.iter().cloned());
        let motor = self.motor.clone();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { f(&motor) }).await;
            let _ = this.update(cx, |me, cx| {
                me.verificacoes_ui.fazendo.retain(|x| !ids.contains(x));
                me.verificacoes_reler();
                match r {
                    Ok(t) if !t.is_empty() => me.avisar(t, false),
                    Ok(_) => {}
                    Err(e) => me.avisar(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ids_do_filtro(&self) -> Vec<String> {
        let tipo = self.verificacoes_ui.tipo_do_filtro();
        self.verificacoes_ui
            .estado
            .as_ref()
            .map(|e| {
                e.pendentes
                    .iter()
                    .filter(|x| tipo.is_none_or(|t| x.tipo() == t))
                    .map(|x| x.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn executar_verificacoes(&mut self, a: &AcaoVerif, cx: &mut Context<Self>) {
        match a {
            AcaoVerif::Verificar => self.verificacoes_comecar(cx),
            AcaoVerif::DeNovo => {
                if self.verificacoes_ui.rodando_agora().is_none() {
                    self.motor.verificacoes_esquecer_feitas();
                    self.verificacoes_comecar(cx);
                }
            }
            AcaoVerif::Pausar(sim) => {
                if let Some(p) = self.verificacoes_ui.rodando_agora() {
                    p.pausar.store(*sim, Ordering::Relaxed);
                }
            }
            AcaoVerif::Cancelar => {
                if let Some(p) = self.verificacoes_ui.rodando_agora() {
                    p.cancelar.store(true, Ordering::Relaxed);
                    p.pausar.store(false, Ordering::Relaxed);
                }
            }
            AcaoVerif::Filtro(i) => {
                self.verificacoes_ui.filtro = *i;
                self.verificacoes_ui.mostrando = PAGINA;
                self.verificacoes_ui.rolagem.set_offset(Default::default());
            }
            AcaoVerif::MostrarMais => {
                self.verificacoes_ui.mostrando = self.verificacoes_ui.mostrando.max(PAGINA) + PAGINA;
            }
            AcaoVerif::Aceitar(id) => {
                let id2 = id.clone();
                self.verificacoes_fazer(vec![id.clone()], cx, move |m| m.verificacao_aceitar(&id2, &Parte::Tudo));
            }
            AcaoVerif::AceitarCampo(id, c) => {
                let (id2, c) = (id.clone(), *c);
                self.verificacoes_fazer(vec![id.clone()], cx, move |m| {
                    m.verificacao_aceitar(&id2, &Parte::Campos(vec![c]))
                });
            }
            AcaoVerif::Ignorar(id) => {
                let v = self.motor.verificacao_ignorar(std::slice::from_ref(id));
                self.verificacoes_reler();
                self.avisar_com_desfazer(
                    tr!("Ignorado"),
                    crate::app::Acao::Verificacoes(AcaoVerif::Voltar(v, None)),
                );
            }
            AcaoVerif::Nunca(id) => {
                let v = self.motor.verificacao_nunca(std::slice::from_ref(id));
                self.verificacoes_reler();
                self.avisar_com_desfazer(
                    tr!("Não vou sugerir isto de novo"),
                    crate::app::Acao::Verificacoes(AcaoVerif::Voltar(v, None)),
                );
            }
            AcaoVerif::Instrumental(caminho, sim) => {
                let v = self.motor.verificacao_instrumental(caminho, *sim);
                self.verificacoes_reler();
                if *sim {
                    self.avisar_com_desfazer(
                        tr!("Marcada como instrumental: sem letra está ok"),
                        crate::app::Acao::Verificacoes(AcaoVerif::Voltar(v, Some(caminho.clone()))),
                    );
                } else {
                    self.avisar_com_desfazer(
                        tr!("Desmarcada: a próxima verificação procura a letra"),
                        crate::app::Acao::Verificacoes(AcaoVerif::Instrumental(caminho.clone(), true)),
                    );
                }
            }
            AcaoVerif::Voltar(v, instrumental) => {
                if let Some(c) = instrumental {
                    self.motor.verificacao_instrumental(c, false);
                }
                self.motor.verificacao_voltar(v);
                self.verificacoes_reler();
            }
            AcaoVerif::AceitarTodas => {
                let ids = self.ids_do_filtro();
                let tipo = self.verificacoes_ui.tipo_do_filtro();
                self.verificacoes_fazer(ids, cx, move |m| {
                    let (ok, falhas) = m.verificacao_aceitar_todas(tipo);
                    match falhas.first() {
                        None => Ok(trf!("{n} aceito(s)", n = ok)),
                        Some(e) => Err(trf!("{n} aceito(s), {f} não: {e}", n = ok, f = falhas.len(), e = e)),
                    }
                });
            }
            AcaoVerif::IgnorarTodas => {
                let ids = self.ids_do_filtro();
                let v = self.motor.verificacao_ignorar(&ids);
                self.verificacoes_reler();
                self.avisar_com_desfazer(
                    trf!("{n} resultado(s) ignorado(s)", n = ids.len()),
                    crate::app::Acao::Verificacoes(AcaoVerif::Voltar(v, None)),
                );
            }
            AcaoVerif::NuncaTodas => {
                let ids = self.ids_do_filtro();
                let v = self.motor.verificacao_nunca(&ids);
                self.verificacoes_reler();
                self.avisar_com_desfazer(
                    trf!("{n} resultado(s) não voltam mais", n = ids.len()),
                    crate::app::Acao::Verificacoes(AcaoVerif::Voltar(v, None)),
                );
            }
            AcaoVerif::Desfazer(pedido) => {
                let p = pedido.clone();
                self.verificacoes_fazer(vec![format!("troca:{pedido}")], cx, move |m| m.verificacao_desfazer(&p));
            }
            AcaoVerif::Agenda(ag) => {
                let ag = *ag;
                let _ = self.motor.mudar_config(|c| c.verificacoes.agenda = ag);
            }
            AcaoVerif::Hora(d) => {
                let d = *d;
                let _ = self.motor.mudar_config(|c| {
                    c.verificacoes.hora = (i16::from(c.verificacoes.hora) + i16::from(d)).rem_euclid(24) as u8;
                });
            }
            AcaoVerif::Ligar(t) => {
                let t = *t;
                let _ = self.motor.mudar_config(|c| {
                    let v = &mut c.verificacoes;
                    match t {
                        Tipo::Versoes => v.versoes = !v.versoes,
                        Tipo::Metadados => v.metadados = !v.metadados,
                        Tipo::Letras => v.letras = !v.letras,
                    }
                });
            }
            AcaoVerif::Sozinho(t) => {
                let t = *t;
                let _ = self.motor.mudar_config(|c| {
                    let v = &mut c.verificacoes;
                    match t {
                        Tipo::Versoes => v.versoes_sozinho = !v.versoes_sozinho,
                        Tipo::Metadados => v.metadados_sozinho = !v.metadados_sozinho,
                        Tipo::Letras => v.letras_sozinho = !v.letras_sozinho,
                    }
                });
            }
            AcaoVerif::EsquecerNunca => {
                let n = self.motor.verificacao_esquecer_nunca();
                self.verificacoes_reler();
                self.avisar(trf!("{n} recusa(s) esquecida(s)", n = n), false);
            }
        }
        cx.notify();
    }
}
