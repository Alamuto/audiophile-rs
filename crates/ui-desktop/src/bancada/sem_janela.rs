//! A interface inteira sem janela: `audiophile-desktop --bancada-sem-janela PEDIDO.json` (feature `bancada`).
//!
//! O GPUI roda com a plataforma de teste (executor determinístico, relógio simulado) e o DirectWrite de
//! verdade (as medidas de texto são as do app). Nada de sono nem de relógio real para esperar: os quadros
//! são pedidos à mão e o relógio só anda quando a bancada manda. Cada caso vira uma linha JSON em `saida`;
//! um pânico ou um travamento também (e o processo sai, para o orquestrador continuar do caso seguinte).

use std::borrow::Cow;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_model::trava::Trava as _;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, HeadlessAppContext, WindowHandle, px, size};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::falsos::{proxy_falso, soulseek_falso};
use super::maquina::{limitar_maquina, linha_atual, memoria_mb, pilha_de};
use super::modos::{aleatorio, roteiro, varrer};
use super::mundo::Cenario;
use super::{Acao, Arvore, entregar, passos};
use crate::app::{self, Casca, Tela};
use crate::ilhas;

/// O que o orquestrador (`tools/dev/bancada.py`) pede a um processo.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pedido {
    pub cenario: Cenario,
    /// Pasta do perfil deste processo (recriada).
    pub perfil: PathBuf,
    /// Arquivo JSONL onde cada caso vira uma linha (acrescenta).
    pub saida: PathBuf,
    /// `varrer` (todas as telas e diálogos), `aleatorio` (sequência reproduzível pela semente) ou
    /// `roteiro` (as ações de `roteiro`, na ordem).
    pub modo: String,
    /// Os casos da varredura (vazio = todos). O orquestrador manda um por processo: cada caso começa num app
    /// recém-aberto num perfil novo, sem nada do anterior (B3).
    pub casos: Vec<String>,
    /// Em cada caso da varredura, quantos elementos clicar (0 = nenhum, só olhar).
    pub explorar: usize,
    /// Passos do modo aleatório.
    pub passos: usize,
    /// Quadros medidos por caso.
    pub quadros: usize,
    pub roteiro: Vec<Acao>,
    /// Grava a árvore de cada caso (JSON) nesta pasta.
    pub arvores: Option<PathBuf>,
    /// Liga o Soulseek falso (servidor em 127.0.0.1, sem rede de verdade).
    pub soulseek_falso: bool,
    /// cortada (nada responde), lenta (responde depois de muito tempo) ou perda (metade cai no meio).
    pub rede: String,
    /// Segundos sem progresso até contar como travamento.
    pub limite_s: u64,
    /// Quanto o relógio salta depois de cada caso (segundos): cada temporizador periódico dispara
    /// uma vez por intervalo, então saltos grandes custam caro numa biblioteca grande.
    pub relogio_s: u64,
}

impl Default for Pedido {
    fn default() -> Self {
        Pedido {
            cenario: Cenario::default(),
            perfil: PathBuf::new(),
            saida: PathBuf::new(),
            modo: "varrer".into(),
            casos: Vec::new(),
            explorar: 0,
            passos: 200,
            quadros: 6,
            roteiro: Vec::new(),
            arvores: None,
            soulseek_falso: false,
            rede: "cortada".into(),
            limite_s: 60,
            relogio_s: 60,
        }
    }
}

pub(super) static SAIDA: Mutex<Option<std::fs::File>> = Mutex::new(None);
pub(super) static CASO: Mutex<String> = Mutex::new(String::new());
pub(super) static PROGRESSO: AtomicU64 = AtomicU64::new(0);
/// Sem placa de som: a saída é a nula, no tempo de verdade.
pub static MUDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Onde o caso está agora (entregar um evento, rodar as tarefas, desenhar): o travamento diz qual.
pub(super) static FASE: Mutex<&'static str> = Mutex::new("");

pub(super) fn fase(f: &'static str) {
    *FASE.trava() = f;
}
/// Os gestos do caso em andamento, cada um com a marca dele no registro.
static GESTOS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());
/// A primeira marca do caso em andamento.
static PRIMEIRA: AtomicU64 = AtomicU64::new(1);

/// O que o juiz precisa para achar no registro as linhas do caso; o próximo começa depois delas.
fn do_registro() -> serde_json::Value {
    let ate = super::ultima_marca();
    let de = PRIMEIRA.swap(ate + 1, Ordering::Relaxed);
    json!({"de": de, "ate": ate, "gestos": std::mem::take(&mut *GESTOS.trava())})
}

pub(super) static ERROS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(super) fn escrever(v: serde_json::Value) {
    if let Some(f) = SAIDA.trava().as_mut() {
        let _ = writeln!(f, "{v}");
        let _ = f.flush();
    }
}

pub(super) fn agora_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Guarda os avisos e erros do `tracing` do caso em andamento.
struct Coletor;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Coletor {
    fn on_event(&self, ev: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if *ev.metadata().level() > tracing::Level::WARN {
            return;
        }
        struct Msg(String);
        impl tracing::field::Visit for Msg {
            fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                if !self.0.is_empty() {
                    self.0.push(' ');
                }
                if f.name() == "message" {
                    self.0.push_str(&format!("{v:?}"));
                } else {
                    self.0.push_str(&format!("{}={v:?}", f.name()));
                }
            }
        }
        let mut m = Msg(String::new());
        ev.record(&mut m);
        let mut e = ERROS.trava();
        if e.len() < 50 {
            e.push(format!("{} {}: {}", ev.metadata().level(), ev.metadata().target(), m.0));
        }
    }
}

/// A raiz da janela com uma casca nova (como em `main`).
pub(super) fn montar(motor: engine::Motor, window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) -> ilhas::Janela {
    let view = cx.new(|cx| Casca::new(motor, None, window, cx));
    view.update(cx, |me, cx| window.focus(&me.foco, cx));
    let (estado, leitor) = {
        let c = view.read(cx);
        (c.barra.vis_estado.clone(), c.player.leitor_espectro())
    };
    let vis = cx.new(|_| ilhas::Visualizador::new(estado, leitor));
    let prog = cx.new(|cx| ilhas::Progresso::new(view.read(cx).barra.prog_estado.clone()));
    view.update(cx, |me, _| {
        me.barra.vis = Some(vis.downgrade());
        me.barra.prog = Some(prog.downgrade());
    });
    ilhas::Janela { casca: view, vis, prog }
}

/// O app sem janela, pronto para receber ações.
pub struct Bancada {
    pub cx: HeadlessAppContext,
    pub janela: WindowHandle<ilhas::Janela>,
    pub casca: Entity<Casca>,
    /// Tempo de cada quadro medido (ms), desde a última leitura.
    pub quadros_ms: Vec<f32>,
}

impl Bancada {
    fn h(&self) -> AnyWindowHandle {
        self.janela.into()
    }

    /// Um quadro: o relógio anda 16 ms, as tarefas prontas rodam e a janela desenha.
    pub fn quadro(&mut self) {
        fase("relógio e tarefas");
        self.cx.advance_clock(Duration::from_millis(16));
        self.cx.run_until_parked();
        let t = Instant::now();
        fase("desenhar");
        self.cx.bancada_desenhar(self.h());
        fase("");
        self.quadros_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        PROGRESSO.store(agora_s(), Ordering::Relaxed);
    }

    /// Vários quadros, dando tempo às linhas de execução do motor (que não são do executor) de responder.
    /// Avança o relógio falso em passos de 10 s, marcando progresso para o vigia não contar como travado.
    pub fn saltar(&mut self, segundos: u64) {
        fase("relógio acelerado");
        let mut falta = segundos;
        while falta > 0 {
            let d = falta.min(10);
            self.cx.advance_clock(Duration::from_secs(d));
            falta -= d;
            PROGRESSO.store(agora_s(), Ordering::Relaxed);
        }
    }

    pub fn quadros(&mut self, n: usize) {
        for _ in 0..n {
            self.quadro();
        }
    }

    pub fn arvore(&mut self) -> Arvore {
        self.cx
            .update_window(self.h(), |_, window, _| Arvore::da_janela(window))
            .unwrap_or_default()
    }

    /// Cada linha de texto do último quadro, com a área e a parte à vista (na árvore, a de dentro de um elemento
    /// interativo só soma no texto dele).
    pub fn textos(&mut self) -> Vec<gpui_kit::bancada::Texto> {
        self.cx
            .update_window(self.h(), |_, window, _| {
                window.bancada_quadro().map(|q| q.textos.clone()).unwrap_or_default()
            })
            .unwrap_or_default()
    }

    /// O tamanho da janela agora.
    pub fn tamanho(&mut self) -> gpui_kit::Size<gpui_kit::Pixels> {
        self.cx
            .update_window(self.h(), |_, window, _| window.viewport_size())
            .unwrap_or_default()
    }

    pub fn redimensionar(&mut self, tamanho: gpui_kit::Size<gpui_kit::Pixels>) {
        let h = self.h();
        self.cx.bancada_redimensionar(h, tamanho);
        self.quadros(3);
    }

    /// Executa uma ação e desenha o quadro seguinte.
    pub fn acao(&mut self, a: &Acao) -> Result<(), String> {
        // um diálogo recém-aberto ignora o mouse por um instante (`listas::Guarda`): a pessoa também espera
        let (mut cedo, mut dialogo) = (false, false);
        self.com_casca(|me, _, cx| {
            dialogo = me.dialogos.dialogo.is_some();
            cedo = me.dialogos.dialogo.is_some() && me.dialogos.guarda.cedo(cx.background_executor().now());
        });
        if cedo {
            self.cx.advance_clock(Duration::from_millis(400));
            self.quadro();
        }
        let arv = self.arvore();
        let v = passos(&arv, a)?;
        let alvo = a.alvo().and_then(|x| arv.achar(x).ok());
        GESTOS.trava().push(json!({
            "marca": super::marcar(a.gesto()), "gesto": a.gesto(), "alvo": alvo.map(|e| &e.nome),
            "papel": alvo.map(|e| &e.papel), "texto": alvo.map(|e| &e.texto),
            "dialogo": dialogo,
            // só de um alvo que aceita o clique, e que o recebe, se espera uma resposta
            "vale": alvo.is_some_and(|e| !e.coberto && e.acoes.iter().any(|x| x == "clicar")),
        }));
        for p in v {
            if let super::Passo::Espera(d) = p {
                std::thread::sleep(d);
                self.cx.advance_clock(d);
                self.cx.run_until_parked();
                continue;
            }
            fase("entregar o evento");
            let _ = self.cx.update_window(self.h(), |_, window, cx| entregar(p, window, cx));
            fase("tarefas depois do evento");
            self.cx.run_until_parked();
        }
        self.quadros(2);
        Ok(())
    }

    pub fn com_casca(&mut self, f: impl FnOnce(&mut Casca, &mut gpui_kit::Window, &mut gpui_kit::Context<Casca>)) {
        let casca = self.casca.clone();
        let _ = self.cx.update_window(self.h(), |_, window, cx| {
            casca.update(cx, |me, cx| {
                f(me, window, cx);
                cx.notify();
            })
        });
        self.cx.run_until_parked();
    }

    /// A configuração de agora.
    pub fn casca_config(&mut self) -> engine::config::Config {
        let mut c = engine::config::Config::default();
        self.com_casca(|me, _, _| c = engine::config::Config::clone(&me.motor.config()));
        c
    }

    /// Fecha menus e diálogos e volta à tela.
    pub fn ir(&mut self, tela: Tela) {
        for _ in 0..3 {
            let _ = self.acao(&Acao::Teclas {
                teclas: "escape".into(),
            });
        }
        self.com_casca(|me, w, cx| {
            if let Some(d) = me.dialogos.dialogo.as_ref().filter(|_| !me.dialogos.dialogo_fechando) {
                tracing::error!(dialogo = d.regra().0, "três Esc não fecharam o diálogo");
            }
            me.executar(&app::Acao::Ir(tela), w, cx)
        });
    }

    pub fn abrir(&mut self, qual: &str) {
        let q = qual.to_owned();
        self.com_casca(move |me, w, cx| me.abrir_para_captura_agora(&q, w, cx));
    }
}

/// Abre o app sem janela no perfil do cenário.
pub fn iniciar(p: &Pedido) -> Result<Bancada, String> {
    let c = &p.cenario;
    if c.idioma == "longo" {
        i18n::definir("pt-BR");
        i18n::pseudo_longo(true);
    } else {
        i18n::definir(&c.idioma);
    }
    let locais = super::mundo::preparar(&p.perfil, c)?;
    crate::sistema::PORTATIL.store(true, Ordering::Relaxed);
    let _ = crate::sistema::PASTA_PORTATIL.set(p.perfil.clone());
    // disco: o núcleo lê isto ao abrir o banco (core-store, `AUDIOPHILE_BANCADA_DISCO`)
    // SAFETY: ainda não há outras linhas de execução lendo o ambiente
    unsafe {
        std::env::set_var("AUDIOPHILE_BANCADA_DISCO", &c.disco);
        // nenhuma requisição HTTP sai do PC: o proxy é falso (ou nem existe)
        // "cortada" também passa por ele: a porta morta leva ~2 s para recusar no Windows, ele fecha na hora
        let porta = proxy_falso(&p.rede).unwrap_or(9);
        for v in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            std::env::set_var(v, format!("http://127.0.0.1:{porta}"));
        }
        std::env::remove_var("NO_PROXY");
        std::env::remove_var("no_proxy");
    }
    if p.soulseek_falso {
        soulseek_falso(&locais)?;
    }
    // o registro de verdade, no perfil de teste: tools/dev/registro-prova.py confere o que cada clique deixou nele
    let _ = engine::trilha::ligar(&locais.logs());
    let motor = engine::Motor::abrir(locais).map_err(|e| e.to_string())?;
    // "ligar aparelhos" na exploração: o servidor só no loopback (docs/TESTES.md, "Só loopback")
    motor.usar_rede_aparelhos(sync::ponto::Rede::Loopback);
    if p.soulseek_falso {
        let _ = motor.soulseek_senha("bancada");
    }
    let texto = gpui_windows::sistema_de_texto().map_err(|e| e.to_string())?;
    let mut cx = HeadlessAppContext::with_platform(texto, Arc::new(crate::assets::Recursos), || Ok(None));
    gpui_kit::bancada::ligar(true);
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::zoom::aplicar(
            &motor.config().interface.tamanho,
            motor.config().interface.tamanho_texto,
        );
        let _ = cx
            .text_system()
            .add_fonts(crate::assets::FONTE.iter().map(|f| Cow::Borrowed(*f)).collect());
        crate::render::atalhos(cx);
    });
    let _ = crate::tokens::recarregar(motor.config().interface.tamanho_texto);
    let tema = crate::aparencia::ModoTema::de_chave(&c.tema);
    let janela = cx
        .open_window(size(px(c.largura), px(c.altura)), move |window, cx| {
            let j = montar(motor, window, cx);
            cx.new(|_| j)
        })
        .map_err(|e| e.to_string())?;
    let casca = cx
        .update_window(janela.into(), |root, _, cx| {
            root.downcast::<ilhas::Janela>().map(|j| j.read(cx).casca.clone())
        })
        .map_err(|e| e.to_string())?
        .map_err(|_| "a raiz não é a Janela".to_string())?;
    cx.simulate_window_scale_factor_change(janela.into(), c.escala);
    let mut b = Bancada {
        cx,
        janela,
        casca,
        quadros_ms: Vec::new(),
    };
    b.com_casca(move |me, w, _| {
        me.aparencia.papeis_de = Casca::papeis_do_modo(tema, w);
        me.aparencia.papeis_para = me.aparencia.papeis_de;
        me.aparencia.modo_tema = tema;
    });
    b.quadros(4);
    Ok(b)
}

pub(super) fn medir(b: &mut Bancada) -> serde_json::Value {
    let mut q = std::mem::take(&mut b.quadros_ms);
    q.sort_by(f32::total_cmp);
    let p = |f: f32| {
        q.get(((q.len() as f32 - 1.0) * f).round() as usize)
            .copied()
            .unwrap_or(0.0)
    };
    let (mem, privada) = memoria_mb();
    json!({"quadro_p50_ms": p(0.5), "quadro_p95_ms": p(0.95), "quadro_max_ms": p(1.0), "quadros": q.len(),
           "memoria_mb": mem, "privada_mb": privada})
}

pub(super) fn linha(b: &mut Bancada, p: &Pedido, caso: &str, extra: serde_json::Value, arv: &Arvore) {
    let erros: Vec<String> = std::mem::take(&mut *ERROS.trava());
    // o que se repetiu neste caso é contado nele
    engine::trilha::fechar_repetidas();
    let mut v = json!({
        "cenario": p.cenario.nome, "caso": caso, "medidas": medir(b),
        "elementos": arv.elementos.len(), "acionaveis": arv.acionaveis().count(),
        "registro": do_registro(),
        "encurtados": arv.encurtados, "problemas": arv.problemas, "excecoes": arv.excecoes, "erros": erros,
        // o que o app tentou fazer fora do processo (Explorer, link, outro programa): bloqueado e anotado
        "bloqueados": gpui_kit::bancada::bloqueados(),
    });
    // os problemas de acesso reprovam o caso
    let graves: Vec<String> = arv
        .problemas
        .iter()
        .filter(|p| super::GRAVES.contains(&p.tipo.as_str()))
        .map(|p| format!("{} {} “{}” {:?}", p.tipo, p.onde, p.texto, p.area))
        .collect();
    if !graves.is_empty() {
        v["acesso"] = json!(format!(
            "{} de acesso: {}",
            graves.len(),
            graves[..graves.len().min(6)].join("; ")
        ));
    }
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    escrever(v);
    if let Some(dir) = &p.arvores {
        let _ = std::fs::create_dir_all(dir);
        let nome: String = caso
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        if let Ok(s) = serde_json::to_string(arv) {
            let _ = std::fs::write(dir.join(format!("{}-{nome}.json", p.cenario.nome)), s);
        }
    }
}

/// `--bancada-sem-janela PEDIDO.json`. Devolve o código de saída.
pub fn rodar(arquivo: &str) -> i32 {
    let p: Pedido = match std::fs::read_to_string(arquivo)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
    {
        Ok(p) => p,
        Err(e) => {
            eprintln!("pedido {arquivo}: {e}");
            return 2;
        }
    };
    if p.modo == "preparar" {
        // só monta o perfil (o app de verdade abre nele com `--portatil`)
        return match super::mundo::preparar(&p.perfil, &p.cenario) {
            Ok(_) => 0,
            Err(e) => {
                eprintln!("{e}");
                3
            }
        };
    }
    if p.modo == "casos" {
        // a lista dos casos, para o orquestrador repartir
        return match serde_json::to_string(&super::casos()).map(|s| std::fs::write(&p.saida, s)) {
            Ok(Ok(())) => 0,
            e => {
                eprintln!("{e:?}");
                3
            }
        };
    }
    match std::fs::OpenOptions::new().create(true).append(true).open(&p.saida) {
        Ok(f) => *SAIDA.trava() = Some(f),
        Err(e) => {
            eprintln!("saida {}: {e}", p.saida.display());
            return 2;
        }
    }
    {
        use tracing_subscriber::layer::SubscriberExt as _;
        let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry().with(Coletor));
    }
    let cenario = p.cenario.nome.clone();
    std::panic::set_hook(Box::new(move |info| {
        let caso = CASO.trava().clone();
        let onde = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        escrever(
            json!({"cenario": cenario, "caso": caso, "panico": format!("{msg} ({onde})"),
                        "pilha": std::backtrace::Backtrace::force_capture().to_string(), "registro": do_registro()}),
        );
        std::process::exit(101);
    }));
    // bibliotecas enormes demoram para montar no build de depuração: mais prazo, proporcional
    let limite = p.limite_s + p.cenario.faixas as u64 / 4000;
    let cenario = p.cenario.nome.clone();
    let principal = linha_atual();
    PROGRESSO.store(agora_s(), Ordering::Relaxed);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if agora_s().saturating_sub(PROGRESSO.load(Ordering::Relaxed)) > limite {
                let caso = CASO.trava().clone();
                let f = *FASE.trava();
                escrever(json!({"cenario": cenario, "caso": caso,
                                "travou": format!("{limite} s sem um quadro (preso em: {f})"),
                                "pilha": pilha_de(principal), "registro": do_registro()}));
                // as últimas linhas são as que contam; quem travou pode estar com a trava do registro na mão
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    engine::trilha::gravar_ja();
                    let _ = tx.send(());
                });
                let _ = rx.recv_timeout(Duration::from_secs(2));
                std::process::exit(102);
            }
        }
    });
    limitar_maquina(&p.cenario);
    MUDO.store(true, Ordering::Relaxed);
    let t0 = Instant::now();
    let mut b = match iniciar(&p) {
        Ok(b) => b,
        Err(e) => {
            escrever(json!({"cenario": p.cenario.nome, "caso": "abrir", "falhou": e}));
            return 3;
        }
    };
    let abrir_ms = t0.elapsed().as_millis();
    let arv = b.arvore();
    linha(&mut b, &p, "abrir", json!({"abrir_ms": abrir_ms}), &arv);
    match p.modo.as_str() {
        "aleatorio" => aleatorio(&mut b, &p),
        "roteiro" => roteiro(&mut b, &p),
        _ => varrer(&mut b, &p),
    }
    escrever(json!({"cenario": p.cenario.nome, "fim": true, "total_ms": t0.elapsed().as_millis()}));
    engine::trilha::gravar_ja();
    // sair sem desmontar: o motor e as linhas de execução dele não precisam fechar com cuidado aqui
    std::process::exit(0)
}
