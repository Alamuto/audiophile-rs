//! O plano da fila de downloads: começar numa hora marcada, o que fazer quando ela acabar e o aviso de
//! pouco espaço.

pub(crate) mod desenho;

use crate::dialogos::Recado;
use crate::registro_ui::Ouvir as _;
use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use engine::soulseek::Pedido;
use engine::soulseek::cliente::transferencia::Falha;
use engine::soulseek::cliente::transferencia::{EstadoTransf, IdTransf, Transferencia};
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Entity, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca, Tela};
use crate::dialogos::Dialogo;
use crate::sons::Som;
use crate::telas::slsk::{bytes, plural};

/// Abaixo disto o app avisa.
const POUCO_ESPACO: u64 = 2 * 1024 * 1024 * 1024;
const PASSO: Duration = Duration::from_secs(2);
const VER_ESPACO: Duration = Duration::from_secs(30);
/// Tempo para desistir antes de o app fechar.
const ESPERA_FECHAR: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AoTerminar {
    #[default]
    Nada,
    Avisar,
    AbrirPasta,
    Fechar,
}

impl AoTerminar {
    pub const TODOS: [AoTerminar; 4] = [Self::Nada, Self::Avisar, Self::AbrirPasta, Self::Fechar];
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoDownloads {
    /// Abre o diálogo do plano.
    Plano,
    AoTerminar(AoTerminar),
    /// Desiste da hora marcada e começa já.
    ComecarJa,
    CopiarFalhas,
    FecharJa,
}

#[derive(Debug, Default, PartialEq)]
pub struct Resumo {
    pub feitos: usize,
    pub falhas: usize,
    pub bytes: u64,
}

impl Resumo {
    pub fn texto(&self) -> String {
        let mut s = trf!(
            "{a0} · {a1}",
            a0 = plural(self.feitos, tr!("baixado"), tr!("baixados")),
            a1 = bytes(self.bytes)
        );
        if self.falhas > 0 {
            s.push_str(" · ");
            s.push_str(&plural(self.falhas, tr!("falhou"), tr!("falharam")));
        }
        s
    }
}

/// Acompanha a fila e diz, uma vez só, quando ela acabou.
#[derive(Default)]
struct Vigia {
    vistos: HashSet<IdTransf>,
    /// as que uma tentativa da esteira pediu: se falham, ela tenta outra fonte e conta o fim da história
    da_esteira: HashSet<IdTransf>,
    /// quantas falharam na última fila sem ninguém cancelar e fora da esteira
    falhas_soltas: usize,
}

impl Vigia {
    pub fn olhar(&mut self, mapa: &BTreeMap<IdTransf, Transferencia>) -> Option<Resumo> {
        let antes = self.vistos.len();
        self.vistos.extend(
            mapa.values()
                .filter(|t| t.estado.na_fila() || t.estado.ativa())
                .map(|t| t.id),
        );
        let pendente = mapa.values().any(|t| t.estado.na_fila() || t.estado.ativa());
        if pendente || antes == 0 {
            return None;
        }
        let mut r = Resumo::default();
        self.falhas_soltas = 0;
        let da_esteira = std::mem::take(&mut self.da_esteira);
        for id in std::mem::take(&mut self.vistos) {
            match mapa.get(&id).map(|t| (&t.estado, t.tamanho)) {
                Some((EstadoTransf::Concluida, n)) => {
                    r.feitos += 1;
                    r.bytes += n;
                }
                Some((EstadoTransf::Falhou(f), _)) => {
                    r.falhas += 1;
                    if *f != Falha::Cancelada && !da_esteira.contains(&id) {
                        self.falhas_soltas += 1;
                    }
                }
                // pausado ou tirado da lista: não terminou nem falhou
                _ => {}
            }
        }
        (r.feitos + r.falhas > 0).then_some(r)
    }
}

#[derive(Default)]
pub struct DownloadsUi {
    pub depois: AoTerminar,
    pub hora: Option<Entity<InputState>>,
    pub pouco_espaco: Option<u64>,
    avisou_espaco: bool,
    viu_espaco: Option<Instant>,
    vigia: Vigia,
    fechar_em: Option<Instant>,
    /// A fila acabou e a esteira ainda trabalha: fecha quando ela parar.
    fechar_depois: bool,
}

/// O pedido da esteira está baixando este arquivo?
fn pediu(p: &core_pipeline::pedidos::Pedido, usuario: &str, caminho: &str) -> bool {
    p.estado == core_pipeline::estados::Estado::Baixando
        && p.laudo.get("download").is_some_and(|d| {
            d.get("usuario").and_then(|u| u.as_str()) == Some(usuario)
                && d.get("caminhos")
                    .and_then(|c| c.as_array())
                    .is_some_and(|c| c.iter().any(|x| x.as_str() == Some(caminho)))
        })
}

impl Casca {
    /// O laço que acompanha a fila. Uma vez, na abertura.
    pub fn downloads_vigiar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.tarefa_em(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(PASSO).await;
                if this
                    .update_in(cx, |me, window, cx| me.downloads_passo(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn downloads_passo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let marcada = self.downloads_hora();
        if marcada.is_some_and(|h| crate::telas::playlists::agora_s() >= h) {
            self.downloads_comecar(cx);
        }
        self.downloads_espaco(cx);
        self.catalogo_ronda(cx);
        for t in self.slsk.downloads.values() {
            if (t.estado.na_fila() || t.estado.ativa())
                && !self.downloads_ui.vigia.da_esteira.contains(&t.id)
                && self.esteira.pedidos.iter().any(|p| pediu(p, &t.usuario, &t.caminho))
            {
                self.downloads_ui.vigia.da_esteira.insert(t.id);
            }
        }
        if let Some(r) = self.downloads_ui.vigia.olhar(&self.slsk.downloads) {
            self.downloads_acabou(&r, cx);
        }
        if self.downloads_ui.fechar_depois && !self.motor.esteira_ocupada() {
            self.downloads_ui.fechar_depois = false;
            self.downloads_ui.fechar_em = Some(Instant::now() + ESPERA_FECHAR);
            self.abrir_dialogo_simples(Dialogo::Fazer {
                icone: "power",
                titulo: tr!("Fechando o Audiophile").into(),
                texto: tr!("Os downloads terminaram. O app fecha em 30 segundos, como você pediu.").into(),
                botao: tr!("Fechar agora").into(),
                acao: Box::new(Acao::Downloads(AcaoDownloads::FecharJa)),
            });
            cx.notify();
        }
        if let Some(t) = self.downloads_ui.fechar_em {
            // cancelar o diálogo cancela o fechamento
            let aberto = !self.dialogos.dialogo_fechando
                && matches!(&self.dialogos.dialogo, Some(Dialogo::Fazer { acao, .. })
                    if **acao == Acao::Downloads(AcaoDownloads::FecharJa));
            if !aberto {
                self.downloads_ui.fechar_em = None;
            } else if Instant::now() >= t {
                self.executar(&Acao::Downloads(AcaoDownloads::FecharJa), window, cx);
            }
        }
    }

    /// A hora marcada (época, em segundos).
    fn downloads_hora(&self) -> Option<i64> {
        Some(self.motor.config().soulseek.transferencias.comecar_em).filter(|h| *h > 0)
    }

    fn downloads_comecar(&mut self, cx: &mut Context<Self>) {
        let _ = self.motor.soulseek_mudar(|c| c.transferencias.comecar_em = 0);
        let ids: Vec<IdTransf> = self
            .slsk
            .downloads
            .values()
            .filter(|t| t.estado == EstadoTransf::Pausada)
            .map(|t| t.id)
            .collect();
        if !ids.is_empty() {
            self.motor.soulseek_pedir(Pedido::RetomarDownloads(ids));
            self.avisar(tr!("Os downloads começaram"), false);
            self.tocar_som(Som::Enviado);
        }
        cx.notify();
    }

    fn downloads_espaco(&mut self, cx: &mut Context<Self>) {
        let baixando = self
            .slsk
            .downloads
            .values()
            .any(|t| t.estado.na_fila() || t.estado.ativa());
        let u = &mut self.downloads_ui;
        if !baixando {
            u.pouco_espaco = None;
            u.avisou_espaco = false;
            u.viu_espaco = None;
            return;
        }
        if u.viu_espaco.is_some_and(|t| t.elapsed() < VER_ESPACO) {
            return;
        }
        u.viu_espaco = Some(Instant::now());
        let livre = core_pipeline::conversao::plano::espaco_livre(&self.slsk_pasta_downloads());
        let pouco = livre.filter(|n| *n < POUCO_ESPACO);
        if pouco != self.downloads_ui.pouco_espaco {
            self.downloads_ui.pouco_espaco = pouco;
            cx.notify();
        }
        if let Some(n) = pouco
            && !std::mem::replace(&mut self.downloads_ui.avisou_espaco, true)
        {
            self.avisar(trf!("Só restam {a0} no disco dos downloads", a0 = bytes(n)), true);
        }
    }

    fn downloads_acabou(&mut self, r: &Resumo, cx: &mut Context<Self>) {
        self.notificar_downloads(r.feitos, self.downloads_ui.vigia.falhas_soltas);
        // vale para uma fila só: a próxima começa sem ação marcada
        match std::mem::take(&mut self.downloads_ui.depois) {
            AoTerminar::Nada => {}
            AoTerminar::Avisar => {
                self.tocar_som(Som::Chegou);
                self.mostrar_aviso(trf!("Downloads terminados: {a0}", a0 = r.texto()), None, r.falhas > 0);
                if let Some(s) = &self.sistema {
                    s.notificar(tr!("Downloads terminados"), &r.texto(), "soulseek");
                }
            }
            AoTerminar::AbrirPasta if r.feitos > 0 => {
                self.executar_pasta(self.slsk_pasta_downloads());
            }
            // com falha, a pessoa precisa ver a lista
            AoTerminar::Fechar if r.falhas == 0 => self.downloads_ui.fechar_depois = true,
            AoTerminar::Fechar | AoTerminar::AbrirPasta => {
                self.mostrar_aviso(
                    trf!("O app ficou aberto porque algo não baixou: {a0}", a0 = r.texto()),
                    None,
                    true,
                );
            }
        }
        cx.notify();
    }

    fn executar_pasta(&self, p: std::path::PathBuf) {
        crate::telas::config::abrir_no_sistema(&p);
    }

    pub fn executar_downloads(&mut self, a: &AcaoDownloads, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoDownloads::Plano => {
                let atual = self
                    .downloads_hora()
                    .map(engine::soulseek::hora_local)
                    .unwrap_or_default();
                let e = cx.new(|cx| {
                    let mut s = InputState::new(window, cx).placeholder("22:30");
                    s.set_value(atual, window, cx);
                    s
                });
                self.downloads_ui.hora = Some(e);
                self.abrir_dialogo_simples(Dialogo::PlanoDownloads);
            }
            AcaoDownloads::AoTerminar(d) => self.downloads_ui.depois = *d,
            AcaoDownloads::ComecarJa => self.downloads_comecar(cx),
            AcaoDownloads::CopiarFalhas => {
                let v: Vec<String> = self
                    .slsk
                    .downloads
                    .values()
                    .filter_map(|t| match &t.estado {
                        EstadoTransf::Falhou(f) => {
                            Some(format!("{}\t{}\t{}", t.usuario, t.caminho, i18n::traduzir(&f.texto())))
                        }
                        _ => None,
                    })
                    .collect();
                cx.write_to_clipboard(ClipboardItem::new_string(v.join("\n")));
                self.avisar(
                    trf!(
                        "Copiado: {a0}",
                        a0 = plural(v.len(), tr!("download que falhou"), tr!("downloads que falharam"))
                    ),
                    false,
                );
            }
            AcaoDownloads::FecharJa => {
                crate::instancia::largar(&self.motor.locais().dados);
                self.salvar();
                self.motor.sinal(engine::servicos::Sinal::Parou);
                cx.quit();
            }
        }
        cx.notify();
    }

    /// Confirma o diálogo: guarda a hora (vazia: sem hora) e põe a fila para esperar.
    pub fn downloads_confirmar_plano(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = self
            .downloads_ui
            .hora
            .as_ref()
            .map(|e| e.read(cx).value().trim().to_owned())
            .unwrap_or_default();
        if texto.is_empty() {
            if self.downloads_hora().is_some() {
                self.downloads_comecar(cx);
            }
            self.fechar_dialogo(window, cx);
            return;
        }
        let Some(quando) = engine::soulseek::proxima_hora(&texto) else {
            self.dialogos.recado = Some(Recado::Erro(tr!("Escreva a hora assim: 22:30").into()));
            cx.notify();
            return;
        };
        if let Err(e) = self.motor.soulseek_mudar(|c| c.transferencias.comecar_em = quando) {
            self.dialogos.recado = Some(Recado::Erro(trf!("Não deu para gravar: {e}", e = e)));
            cx.notify();
            return;
        }
        let ids: Vec<IdTransf> = self
            .slsk
            .downloads
            .values()
            .filter(|t| t.estado.na_fila() || t.estado.ativa())
            .map(|t| t.id)
            .collect();
        self.motor.soulseek_pedir(Pedido::PausarDownloads(ids));
        self.avisar(
            trf!(
                "A fila começa às {a0}. Deixe o app aberto.",
                a0 = engine::soulseek::hora_local(quando)
            ),
            false,
        );
        self.tela_ou_manter(Tela::Soulseek);
        self.fechar_dialogo(window, cx);
    }

    fn tela_ou_manter(&mut self, t: Tela) {
        if self.tela != t {
            self.ir(t);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn t(id: IdTransf, estado: EstadoTransf) -> Transferencia {
        Transferencia {
            id,
            usuario: "u".into(),
            caminho: format!("a\\{id}.flac"),
            local: Default::default(),
            tamanho: 10,
            feito: 0,
            velocidade: 0,
            estado,
            adicionada: 0,
            token: None,
            segundos: 0,
            atributos: Vec::new(),
            arquivo: None,
        }
    }

    #[test]
    fn a_fila_acaba_uma_vez_so_e_pausar_nao_conta() {
        let mapa = |v: Vec<Transferencia>| v.into_iter().map(|x| (x.id, x)).collect::<BTreeMap<_, _>>();
        let mut v = Vigia::default();
        assert_eq!(
            v.olhar(&mapa(vec![t(1, EstadoTransf::Concluida)])),
            None,
            "antiga não conta"
        );
        assert_eq!(
            v.olhar(&mapa(vec![
                t(2, EstadoTransf::Transferindo),
                t(3, EstadoTransf::Pedindo)
            ])),
            None
        );
        let fim = mapa(vec![
            t(1, EstadoTransf::Concluida),
            t(2, EstadoTransf::Concluida),
            t(3, EstadoTransf::Falhou(Falha::Cancelada)),
        ]);
        assert_eq!(
            v.olhar(&fim),
            Some(Resumo {
                feitos: 1,
                falhas: 1,
                bytes: 10
            })
        );
        assert_eq!(v.falhas_soltas, 0, "a que a pessoa cancelou não é notícia");
        assert_eq!(v.olhar(&fim), None);
        // uma falha da esteira e uma solta: só a solta é notícia
        v.olhar(&mapa(vec![t(5, EstadoTransf::Pedindo), t(6, EstadoTransf::Pedindo)]));
        v.da_esteira.insert(5);
        let caiu = |id| t(id, EstadoTransf::Falhou(Falha::UsuarioSaiu));
        assert_eq!(v.olhar(&mapa(vec![caiu(5), caiu(6)])).map(|r| r.falhas), Some(2));
        assert_eq!(v.falhas_soltas, 1);
        v.olhar(&mapa(vec![t(4, EstadoTransf::Pedindo)]));
        assert_eq!(v.olhar(&mapa(vec![t(4, EstadoTransf::Pausada)])), None);
    }
}
