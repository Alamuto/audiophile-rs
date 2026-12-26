//! As saídas extras em Configurações › Esteira: a situação de cada uma, a prévia de "Converter o que falta" e
//! os botões de pausar, retomar e cancelar. O trabalho é do motor (`engine::saidas`).

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use engine::config::SaidaExtraCfg;
use engine::saidas::{Plano, Tipo};
use gpui_kit::{Context, UniformListScrollHandle, Window};
use i18n::tr;

use crate::app::{Casca, Tela};
use crate::dialogos::Dialogo;
use crate::telas::config::Secao;

/// A conta da linha se refaz sozinha depois disto, com a tela aberta.
const DE_NOVO: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoSaida {
    /// a prévia do que falta (ou do que dá para refazer)
    Previa(String, Tipo),
    /// na prévia: converter (`true`) ou já tenho (`false`) a faixa `n` da lista
    Escolher(usize, bool),
    /// o mesmo para todas as que estão em dúvida
    EscolherDuvidas(bool),
    Pausar(String),
    Retomar(String),
    Cancelar(String),
    EmDia(usize),
}

/// A lista aberta para conferir.
pub struct Previa {
    pub chave: String,
    pub tipo: Tipo,
    pub plano: Option<Result<Plano, String>>,
    /// etiquetas lidas, e de quantas
    pub lidas: Arc<(AtomicUsize, AtomicUsize)>,
    parar: Arc<AtomicBool>,
    pub rolagem: UniformListScrollHandle,
}

impl Drop for Previa {
    fn drop(&mut self) {
        // fechou antes de terminar: a leitura do disco para
        self.parar.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct SaidasUi {
    pub previa: Option<Previa>,
    /// a última conta de cada saída, e como ela estava configurada
    vistas: HashMap<String, (SaidaExtraCfg, Instant)>,
    /// contando agora
    pub contando: Option<String>,
    /// telas de exemplo das capturas (nada é lido do disco)
    pub demo: Option<Vec<engine::saidas::Situacao>>,
}

impl Casca {
    pub fn executar_saidas(&mut self, a: &AcaoSaida, _window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoSaida::Previa(chave, tipo) => self.saidas_previa(chave.clone(), *tipo, cx),
            AcaoSaida::Escolher(i, converter) => {
                let Some((chave, it)) = self.saidas_ui.previa.as_mut().and_then(|p| {
                    let Some(Ok(pl)) = &mut p.plano else { return None };
                    Some((p.chave.clone(), pl.itens.get_mut(*i)?))
                }) else {
                    return;
                };
                it.escolha = Some(*converter);
                let rel = [it.rel.clone()];
                // "converter" numa que não tem parecida é o normal: não precisa ficar guardado
                let escolha = (!*converter || !it.parecidas.is_empty()).then_some(*converter);
                self.motor.saida_decidir(&chave, &rel, escolha);
            }
            AcaoSaida::EscolherDuvidas(converter) => {
                let Some(p) = self.saidas_ui.previa.as_mut() else {
                    return;
                };
                let Some(Ok(pl)) = &mut p.plano else { return };
                let mut rels = Vec::new();
                for it in pl.itens.iter_mut().filter(|i| i.em_duvida()) {
                    it.escolha = Some(*converter);
                    rels.push(it.rel.clone());
                }
                self.motor.saida_decidir(&p.chave, &rels, Some(*converter));
            }
            AcaoSaida::Pausar(k) => self.motor.saida_pausar(k),
            AcaoSaida::Retomar(k) => self.motor.saida_retomar(k),
            AcaoSaida::Cancelar(k) => {
                self.motor.saida_cancelar(k);
                self.saidas_ui.vistas.remove(k);
                self.avisar(tr!("Conversão cancelada. O que já foi convertido fica na pasta"), false);
            }
            AcaoSaida::EmDia(i) => {
                let cfg = self.motor.config().esteira.saidas_extras.get(*i).cloned();
                let Some(s) = cfg else { return };
                let ligar = !s.manter_em_dia;
                if ligar && !s.ligada {
                    // manter em dia é da saída ligada
                    self.executar(
                        &crate::app::Acao::Esteira(crate::telas::esteira::AcaoEsteira::LigarSaida(*i)),
                        _window,
                        cx,
                    );
                }
                if let Err(e) = self.motor.saida_manter_em_dia(*i, ligar) {
                    self.avisar(i18n::trf!("Não gravou a configuração: {e}", e = e), true);
                }
            }
        }
        cx.notify();
    }

    fn saidas_previa(&mut self, chave: String, tipo: Tipo, cx: &mut Context<Self>) {
        let parar = Arc::new(AtomicBool::new(false));
        let lidas = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        self.saidas_ui.previa = Some(Previa {
            chave: chave.clone(),
            tipo,
            plano: None,
            lidas: lidas.clone(),
            parar: parar.clone(),
            rolagem: UniformListScrollHandle::new(),
        });
        self.abrir_dialogo_simples(Dialogo::Saida);
        let motor = self.motor.clone();
        let (p2, l2) = (parar.clone(), lidas);
        let fim = Arc::new(AtomicBool::new(false));
        let fim2 = fim.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    motor.saida_conferir(&chave, &p2, &|n, de| {
                        l2.0.store(n, Ordering::Relaxed);
                        l2.1.store(de, Ordering::Relaxed);
                    })
                })
                .await;
            fim2.store(true, Ordering::Relaxed);
            let _ = this.update(cx, |me, cx| {
                // outra prévia pode ter tomado o lugar
                if let Some(p) = me.saidas_ui.previa.as_mut().filter(|p| Arc::ptr_eq(&p.parar, &parar)) {
                    p.plano = Some(r.map_err(|e| e.to_string()).map(|mut pl| {
                        // as dúvidas primeiro; as que a pessoa já tem no fim
                        pl.itens.sort_by_key(|i| (!i.em_duvida(), i.escolha == Some(false)));
                        pl
                    }));
                    cx.notify();
                }
            });
        })
        .detach();
        // o "lendo 300 de 1.150" anda enquanto lê
        cx.tarefa(async move |this, cx| {
            while !fim.load(Ordering::Relaxed) {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// O botão principal da prévia. Falso quando não há o que fazer.
    pub fn saidas_confirmar(&mut self) -> bool {
        let Some(p) = &self.saidas_ui.previa else { return false };
        let Some(Ok(pl)) = &p.plano else { return false };
        let n = match p.tipo {
            Tipo::Refazer => pl.refazer.len(),
            _ => pl.contagem().faltam,
        };
        if n == 0 {
            return false;
        }
        self.motor.saida_comecar(&p.chave, p.tipo);
        self.saidas_ui.previa = None;
        true
    }

    /// O relógio de 1 s: com a seção aberta, refaz a conta das saídas que mudaram; com uma conversão andando,
    /// redesenha.
    pub fn saidas_tique(&mut self, cx: &mut Context<Self>) -> bool {
        // fechou a prévia: a leitura para e a conta da linha volta a andar, com o que a pessoa respondeu
        if !matches!(self.dialogos.dialogo, Some(Dialogo::Saida))
            && let Some(p) = self.saidas_ui.previa.take()
        {
            self.saidas_ui.vistas.remove(&p.chave);
        }
        if self.tela != Tela::Config || self.config.secao != Secao::Esteira || self.saidas_ui.demo.is_some() {
            return false;
        }
        let sits = self.motor.saidas_situacao();
        let andando = sits.iter().any(|s| s.andamento.is_some() || s.na_fila);
        if self.saidas_ui.contando.is_some() || andando || self.saidas_ui.previa.is_some() {
            return andando;
        }
        let cfgs = self.motor.config().esteira.saidas_extras.clone();
        let vencida = sits.into_iter().zip(cfgs).find(|(s, c)| {
            s.problema.is_none()
                && self
                    .saidas_ui
                    .vistas
                    .get(&s.chave)
                    .is_none_or(|(antes, t)| antes != c || t.elapsed() > DE_NOVO)
        });
        let Some((s, c)) = vencida else { return false };
        self.saidas_ui.vistas.insert(s.chave.clone(), (c, Instant::now()));
        self.saidas_ui.contando = Some(s.chave.clone());
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            cx.background_executor()
                .rodar(async move {
                    let _ = motor.saida_conferir(&s.chave, &AtomicBool::new(false), &|_, _| {});
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.saidas_ui.contando = None;
                cx.notify();
            });
        })
        .detach();
        true
    }

    /// Saídas de exemplo para as capturas: nada é lido nem convertido.
    #[cfg(feature = "bancada")]
    pub fn saidas_demo(&mut self, qual: &str) {
        use engine::saidas::{Andamento, Contagem, Item, Situacao};
        let _ = self.motor.mudar_config(|c| {
            c.esteira.saidas_extras = ["Pen drive", "Carro"]
                .iter()
                .map(|n| SaidaExtraCfg {
                    pasta: std::path::Path::new("E:\\Exemplo").join(n),
                    qualidade: "320k".into(),
                    ..Default::default()
                })
                .collect();
        });
        let mut v = vec![
            Situacao {
                chave: "a".into(),
                contagem: Some(Contagem {
                    total: 1300,
                    tem: 1240,
                    faltam: 57,
                    duvidas: 3,
                    refazer: 212,
                }),
                ultima: Some(1_766_000_000),
                ultima_n: 14,
                ..Default::default()
            },
            Situacao {
                chave: "b".into(),
                contagem: Some(Contagem {
                    total: 1300,
                    tem: 900,
                    faltam: 400,
                    ..Default::default()
                }),
                trabalho: Some(engine::saidas::Trabalho {
                    tipo: Tipo::Faltam,
                    pausado: true,
                }),
                erro: Some(tr!("falta espaço no disco da saída: libere espaço e retome").into()),
                ..Default::default()
            },
        ];
        if qual == "saidas_andando" {
            v[0].andamento = Some(Arc::new(Andamento::de_exemplo(Tipo::Faltam)));
            v[1].na_fila = true;
            v[1].erro = None;
        }
        self.saidas_ui.demo = Some(v);
        if qual == "saidas_previa" || qual == "saidas_refazer" {
            let item = |i: usize, parecidas: &[&str]| Item {
                rel: format!("Artista {}/Disco/{i:02} Faixa.flac", i / 10),
                origem: Default::default(),
                destino: Default::default(),
                titulo: format!("Faixa {i}"),
                artista: format!("Artista {}", i / 10),
                tamanho: 30_000_000,
                bytes: 9_000_000,
                parecidas: parecidas.iter().map(|s| (*s).to_owned()).collect(),
                escolha: None,
                apagada: false,
            };
            let mut itens = vec![item(1, &["Artista 0 - Faixa 1.mp3"]), item(2, &["faixa 2 (1).mp3"])];
            itens.extend((3..60).map(|i| item(i, &[])));
            let refazer = (0..40).map(|i| item(i, &[])).collect();
            self.saidas_ui.previa = Some(Previa {
                chave: "a".into(),
                tipo: if qual == "saidas_refazer" {
                    Tipo::Refazer
                } else {
                    Tipo::Faltam
                },
                plano: Some(Ok(Plano {
                    total: 1300,
                    tem: 1241,
                    reconhecidas: 1102,
                    itens,
                    refazer,
                    mexidas: 2,
                    livre: Some(48_000_000_000),
                })),
                lidas: Arc::default(),
                parar: Arc::default(),
                rolagem: UniformListScrollHandle::new(),
            });
            self.abrir_dialogo_simples(Dialogo::Saida);
        }
    }
}
