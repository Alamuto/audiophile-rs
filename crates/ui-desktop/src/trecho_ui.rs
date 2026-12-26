//! Ouvir um trecho só para conferir ou comparar (Repetidas, Verificador): começa no clímax e dura no máximo
//! [`PREVIA`], como no Descobrir. Toca num player à parte: o da fila só pausa e volta, então itens, posição, segundo,
//! repetição, aleatório, histórico e a sessão gravada nunca ficam sabendo do trecho.

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_audio::decodificar::{Decodificador, ErroDecodificar};
use core_audio::fila::Item;
use core_audio::player::{Estado, EventoAudio, Player};
use core_audio::saida::Abridor;
use gpui_kit::Context;

use crate::app::{Acao, Casca, Tela, erro_ao_tocar};
use crate::telas::descobrir::{PREVIA, inicio_da_previa, ler_onda};

/// O que o player sabe tocar; das outras, quem cuida é o programa do sistema.
const TOCA: &[&str] = &[
    "flac", "mp3", "m4a", "mp4", "m4b", "aac", "alac", "ogg", "oga", "opus", "wav", "aif", "aiff",
];

/// A saída da fila e a dos trechos. Na bancada sem janela, as duas são mudas.
pub fn abridores() -> (Box<dyn Abridor>, Box<dyn Abridor>) {
    #[cfg(feature = "bancada")]
    if crate::bancada::sem_janela::MUDO.load(std::sync::atomic::Ordering::Relaxed) {
        let nulo = || Box::new(core_audio::saida::AbridorNulo::novo(true));
        return core_audio::saida::em_turnos(nulo(), nulo());
    }
    engine::audio::abridores()
}

/// Como o botão mostra o trecho dele.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoAr {
    /// Segundos que faltam (`None`: ainda achando o melhor ponto).
    pub falta: Option<f64>,
    /// De 0 a 1, quanto já tocou.
    pub feito: f32,
}

struct Atual {
    caminho: PathBuf,
    /// Sair desta tela para o trecho.
    tela: Tela,
    /// A fila tocava quando o primeiro trecho começou: volta a tocar no fim.
    tocava: bool,
    /// Começo e fim do trecho, em segundos (`None`: preparando).
    janela: Option<(f64, f64)>,
    pos: f64,
    desenhado: Instant,
}

pub struct Trecho {
    saida: Option<Box<dyn Abridor>>,
    /// Nasce no primeiro trecho.
    player: Option<Player>,
    /// Vai no id do item: o que chega atrasado de um trecho já trocado não vale.
    vez: i64,
    atual: Option<Atual>,
}

/// O que se descobriu do arquivo antes de tocar.
enum Preparo {
    Pronto {
        item: Item,
        janela: (f64, f64),
    },
    /// O app não toca este tipo de arquivo.
    NoSistema,
    Falhou(String),
}

impl Trecho {
    pub fn novo(saida: Box<dyn Abridor>) -> Self {
        Self {
            saida: Some(saida),
            player: None,
            vez: 0,
            atual: None,
        }
    }

    /// Para as capturas: a 12 s do começo, sem som nenhum.
    #[cfg(feature = "bancada")]
    pub fn demo(&mut self, caminho: &str, tela: Tela) {
        self.atual = Some(Atual {
            caminho: caminho.into(),
            tela,
            tocava: false,
            janela: Some((60.0, 90.0)),
            pos: 72.0,
            desenhado: Instant::now(),
        });
    }

    /// O trecho deste arquivo, se é ele que toca.
    pub fn de(&self, caminho: &Path) -> Option<NoAr> {
        let a = self.atual.as_ref().filter(|a| a.caminho == caminho)?;
        Some(match a.janela {
            Some((ini, fim)) => NoAr {
                falta: Some((fim - a.pos).max(0.0).ceil()),
                feito: ((a.pos - ini) / (fim - ini).max(0.1)).clamp(0.0, 1.0) as f32,
            },
            None => NoAr {
                falta: None,
                feito: 0.0,
            },
        })
    }
}

/// De onde até onde toca.
fn janela(inicio: f64, duracao: Option<f64>) -> (f64, f64) {
    let fim = inicio + PREVIA.as_secs_f64();
    (inicio, duracao.filter(|d| *d > inicio).map_or(fim, |d| fim.min(d)))
}

fn preparar(cache: &Path, caminho: &Path) -> Preparo {
    if !caminho.exists() {
        return Preparo::Falhou("não existe".into());
    }
    let ext = caminho
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !TOCA.contains(&ext.as_str()) {
        return Preparo::NoSistema;
    }
    let duracao = match core_model::protecao::sem_panico(|| Decodificador::abrir(caminho).map(|d| d.duracao())) {
        Ok(Ok(d)) => d,
        Ok(Err(ErroDecodificar::SemCodec(_))) => return Preparo::NoSistema,
        Ok(Err(e)) => return Preparo::Falhou(e.to_string()),
        Err(e) => return Preparo::Falhou(e.to_string()),
    };
    let inicio = inicio_da_previa(ler_onda(cache, caminho).as_ref(), duracao.unwrap_or(0.0));
    Preparo::Pronto {
        item: engine::audio::item_do_arquivo(caminho),
        janela: janela(inicio, duracao),
    }
}

impl Casca {
    /// Toca um trecho de `caminho`; se é o que já toca, para. `vizinhas`: as outras cópias, que vão sendo
    /// analisadas para a troca ser na hora.
    pub fn ouvir_trecho(&mut self, caminho: &Path, vizinhas: &[PathBuf], cx: &mut Context<Self>) {
        let tocava = match self.trecho.atual.take() {
            Some(a) if a.caminho == caminho => {
                self.trecho.atual = Some(a);
                self.parar_trecho(true);
                return;
            }
            Some(a) => a.tocava,
            None => self.player.instantaneo().estado == Estado::Tocando,
        };
        if let Some(p) = &self.trecho.player {
            p.parar();
        }
        self.player.pausar();
        if self.inst.exclusivo {
            self.player.soltar_saida();
        }
        self.inst = self.player.instantaneo();
        self.pos_ref = (self.inst.posicao, Instant::now());
        self.trecho.vez += 1;
        let vez = self.trecho.vez;
        self.trecho.atual = Some(Atual {
            caminho: caminho.to_path_buf(),
            tela: self.tela,
            tocava,
            janela: None,
            pos: 0.0,
            desenhado: Instant::now(),
        });
        let cache = self.motor.locais().dados.join("ondas");
        let (c, p) = (cache.clone(), caminho.to_path_buf());
        cx.tarefa(async move |this, cx| {
            let r = cx.background_executor().rodar(async move { preparar(&c, &p) }).await;
            let _ = this.update(cx, |me, cx| {
                me.comecar_trecho(vez, r, cx);
                cx.notify();
            });
        })
        .detach();
        let vizinhas: Vec<PathBuf> = vizinhas.iter().filter(|v| *v != caminho).take(4).cloned().collect();
        if !vizinhas.is_empty() {
            cx.background_executor()
                .rodar(async move {
                    for v in vizinhas {
                        let _ = ler_onda(&cache, &v);
                    }
                })
                .detach();
        }
        cx.notify();
    }

    fn comecar_trecho(&mut self, vez: i64, r: Preparo, cx: &mut Context<Self>) {
        if self.trecho.vez != vez {
            return;
        }
        let Some(caminho) = self.trecho.atual.as_ref().map(|a| a.caminho.clone()) else {
            return;
        };
        match r {
            Preparo::NoSistema => {
                self.parar_trecho(true);
                crate::telas::config::abrir_no_sistema(&caminho);
            }
            Preparo::Falhou(m) => self.falhou_trecho(&caminho, &m),
            Preparo::Pronto { mut item, janela } => {
                item.id = vez;
                self.player_do_trecho(cx);
                let Some(p) = &self.trecho.player else { return };
                let audio = &self.motor.config().audio;
                crate::telas::config::aplicar_audio(p, audio);
                p.definir_crossfade(0.0);
                p.definir_exclusivo(self.inst.exclusivo);
                p.definir_manter_taxa(self.inst.manter_taxa);
                p.definir_dispositivo(self.inst.dispositivo.clone());
                p.definir_volume(self.inst.volume);
                p.definir_mudo(self.inst.mudo);
                p.preparar(vec![item], 0, janela.0);
                p.tocar();
                if let Some(a) = &mut self.trecho.atual {
                    a.janela = Some(janela);
                    a.pos = janela.0;
                }
            }
        }
    }

    fn player_do_trecho(&mut self, cx: &mut Context<Self>) {
        let Some(saida) = self.trecho.saida.take() else { return };
        let (tx, rx) = async_channel::unbounded();
        self.trecho.player = Some(Player::novo(saida, move |e| {
            let _ = tx.try_send(e);
        }));
        cx.tarefa(async move |this, cx| {
            while let Ok(e) = rx.recv().await {
                if this.update(cx, |me, cx| me.evento_do_trecho(e, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn evento_do_trecho(&mut self, e: EventoAudio, cx: &mut Context<Self>) {
        let (Some(a), Some(p)) = (&mut self.trecho.atual, &self.trecho.player) else {
            return;
        };
        let Some((ini, fim)) = a.janela else { return };
        let i = p.instantaneo();
        if i.faixa.as_ref().is_some_and(|f| f.item.id == self.trecho.vez) {
            a.pos = i.posicao.max(ini);
        }
        match e {
            // o erro atrasado de um trecho já trocado não é deste
            EventoAudio::Erro { caminho, mensagem } if caminho.as_ref().is_none_or(|c| *c == a.caminho) => {
                let c = a.caminho.clone();
                if caminho.is_some() {
                    self.falhou_trecho(&c, &mensagem);
                } else {
                    self.parar_trecho(true);
                    self.avisar_com_detalhe(erro_ao_tocar(None), Some(mensagem), true);
                }
            }
            EventoAudio::FimDaFila if i.estado == Estado::Parado => {
                if a.pos - ini < 0.3 && fim - ini > 1.0 {
                    // o arquivo acaba antes do que promete
                    let c = a.caminho.clone();
                    self.falhou_trecho(&c, "acabou antes da hora");
                } else {
                    self.parar_trecho(true);
                }
            }
            _ if a.pos >= fim => self.parar_trecho(true),
            _ if a.desenhado.elapsed() >= Duration::from_millis(200) => a.desenhado = Instant::now(),
            _ => return,
        }
        cx.notify();
    }

    fn falhou_trecho(&mut self, caminho: &Path, mensagem: &str) {
        self.parar_trecho(true);
        let detalhe = format!("{}: {mensagem}", caminho.display());
        self.notificar_nao_tocou(crate::app::nome_do_arquivo(Some(caminho)));
        self.mostrar_aviso(erro_ao_tocar(Some(caminho)), Some(detalhe), true);
    }

    /// Para o trecho. `voltar`: a fila volta a tocar, se tocava antes dele; senão fica pausada onde estava.
    pub fn parar_trecho(&mut self, voltar: bool) {
        let Some(a) = self.trecho.atual.take() else { return };
        if let Some(p) = &self.trecho.player {
            p.parar();
        }
        if voltar && a.tocava {
            self.player.tocar();
        }
        self.inst = self.player.instantaneo();
        self.pos_ref = (self.inst.posicao, Instant::now());
    }

    /// A cada quadro: sair da tela, ou fechar o arquivo no Verificador, para o trecho.
    pub fn seguir_trecho(&mut self) {
        let Some(a) = &self.trecho.atual else { return };
        let v = &self.verificador;
        let fechado = self.tela == Tela::Verificador
            && v.aberto()
                .and_then(|i| v.lista().get(i))
                .is_none_or(|i| i.caminho != a.caminho);
        if a.tela != self.tela || fechado {
            self.parar_trecho(true);
        }
    }

    /// Depois de mexer no player da fila: tocar outra coisa de verdade vale mais que o trecho, e o volume é o mesmo.
    pub fn trecho_seguir_player(&mut self) {
        if self.trecho.atual.is_none() {
            return;
        }
        if self.inst.estado == Estado::Tocando {
            self.parar_trecho(false);
        } else if let Some(p) = &self.trecho.player {
            p.definir_volume(self.inst.volume);
            p.definir_mudo(self.inst.mudo);
        }
    }

    /// O trecho de uma das cópias de uma música repetida.
    pub fn trecho_da_copia(&self, ids: &[i64], id: i64) -> Option<Acao> {
        let c = self.colecao.as_ref()?;
        let de = |id: &i64| Some(PathBuf::from(&c.faixas.get(*self.por_id.get(id)?)?.caminho));
        Some(Acao::Trecho {
            caminho: de(&id)?,
            vizinhas: ids.iter().filter(|x| **x != id).filter_map(de).collect(),
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_trecho_dura_no_maximo_a_previa_e_nao_passa_do_fim() {
        assert_eq!(janela(60.0, Some(200.0)), (60.0, 90.0));
        assert_eq!(janela(60.0, Some(75.0)), (60.0, 75.0));
        assert_eq!(janela(0.0, None), (0.0, 30.0));
        assert_eq!(inicio_da_previa(None, 200.0), 60.0);
    }

    #[test]
    fn o_que_nao_toca_aqui_vai_para_o_sistema_e_o_estragado_avisa() {
        let d = std::env::temp_dir().join(format!("trecho-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let por = |n: &str| {
            let p = d.join(n);
            std::fs::write(&p, b"nada de audio aqui").unwrap();
            p
        };
        assert!(matches!(preparar(&d, &por("a.ape")), Preparo::NoSistema));
        assert!(matches!(preparar(&d, &por("a.flac")), Preparo::Falhou(_)));
        assert!(matches!(preparar(&d, &d.join("sumiu.flac")), Preparo::Falhou(_)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
