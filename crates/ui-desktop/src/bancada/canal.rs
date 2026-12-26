//! O canal de controle do app de verdade: `audiophile-desktop --portatil PERFIL --bancada`.
//!
//! Desligado por padrão. Só liga com `--bancada` junto de `--portatil`, e nunca com o perfil real
//! (`%APPDATA%\Audiophile`, `%LOCALAPPDATA%\Audiophile`). Escuta só em 127.0.0.1, numa porta livre, e
//! exige a senha gerada a cada abertura; porta e senha ficam em `PERFIL\bancada.json` (apagado ao sair).
//!
//! Protocolo: uma linha JSON por pedido, uma linha JSON por resposta.
//!   {"senha": "...", "cmd": "arvore"}
//!   {"senha": "...", "cmd": "acao", "acao": {"acao": "clicar", "alvo": "texto=Configurações"}}
//!   {"senha": "...", "cmd": "esperar", "texto": "Pronto", "ms": 5000}
//!   {"senha": "...", "cmd": "estado"}
//!   {"senha": "...", "cmd": "captura", "arquivo": "inicio.png"}
//!   {"senha": "...", "cmd": "sair"}
//! `tools/dev/bancada.py canal ...` fala esse protocolo.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{AnyWindowHandle, App, AppContext as _, AsyncApp, WeakEntity};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Acao, Arvore, entregar, passos};
use crate::app::Casca;

#[derive(Deserialize)]
struct Pedido {
    #[serde(default)]
    senha: String,
    cmd: String,
    #[serde(default)]
    acao: Option<Acao>,
    #[serde(default)]
    texto: String,
    #[serde(default)]
    ms: u64,
    #[serde(default)]
    arquivo: String,
    /// Na resposta de `acao`, a árvore depois dela (padrão: sim).
    #[serde(default)]
    sem_arvore: bool,
    /// Para `ir`: um caso da varredura (`tela:biblioteca`, `abrir:config:4`, `abrir:menu_faixa`).
    #[serde(default)]
    caso: String,
    /// Para `janela`: posição e tamanho da área do app, em pixels da tela.
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    largura: i32,
    #[serde(default)]
    altura: i32,
    /// Para `registro`: só as linhas depois deste número.
    #[serde(default)]
    desde: u64,
}

type Recado = (Pedido, std::sync::mpsc::Sender<Value>);

/// Diz por que o perfil não pode ter o canal (o real, ou fora de uma pasta própria).
pub fn recusa(perfil: &Path) -> Option<String> {
    let p = std::path::absolute(perfil).ok()?;
    let p = p.to_string_lossy().to_lowercase();
    let real = engine::Locais::padrao();
    for r in [
        real.dados.parent().map(Path::to_path_buf),
        real.config.parent().map(Path::to_path_buf),
    ]
    .into_iter()
    .flatten()
    {
        let r = std::path::absolute(&r).unwrap_or(r).to_string_lossy().to_lowercase();
        if p.starts_with(&r) || r.starts_with(&p) {
            return Some(format!("o canal da bancada não liga no perfil real ({r})"));
        }
    }
    None
}

fn senha_nova() -> Result<String, String> {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn iguais(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Liga o canal. A janela e a casca são as do app aberto.
pub fn ligar(
    perfil: &Path,
    janela: AnyWindowHandle,
    casca: WeakEntity<Casca>,
    cx: &mut App,
) -> Result<PathBuf, String> {
    if let Some(r) = recusa(perfil) {
        return Err(r);
    }
    gpui_kit::bancada::ligar(true);
    let senha = senha_nova()?;
    let ouvinte = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let porta = ouvinte.local_addr().map_err(|e| e.to_string())?.port();
    let arquivo = perfil.join("bancada.json");
    std::fs::write(
        &arquivo,
        json!({"porta": porta, "senha": senha, "pid": std::process::id()}).to_string(),
    )
    .map_err(|e| e.to_string())?;
    let (tx, rx) = async_channel::unbounded::<Recado>();
    std::thread::Builder::new()
        .name("bancada-canal".into())
        .spawn(move || {
            for c in ouvinte.incoming().flatten() {
                let tx = tx.clone();
                let senha = senha.clone();
                std::thread::spawn(move || atender_conexao(c, &senha, tx));
            }
        })
        .map_err(|e| e.to_string())?;
    let perfil = perfil.to_path_buf();
    let cfg = casca.update(cx, |me, _| me.motor.config()).map_err(|e| e.to_string())?;
    cx.spawn(async move |cx| {
        let mut casca = casca;
        while let Ok((pedido, resposta)) = rx.recv().await {
            // cada caso da galeria começa numa casca nova, com a configuração do começo (B3)
            if pedido.cmd == "ir"
                && let Err(e) = casca_nova(janela, &mut casca, &cfg, cx)
            {
                let _ = resposta.send(json!({"ok": false, "erro": e}));
                continue;
            }
            let v = atender(pedido, janela, &casca, &perfil, cx).await;
            let _ = resposta.send(v);
        }
    })
    .detach();
    Ok(arquivo)
}

/// Troca a casca da janela por outra recém-criada: nenhum diálogo, menu, painel ou aviso do caso anterior fica.
/// O banco do perfil é o mesmo (uma playlist que um caso trouxe continua lá).
fn casca_nova(
    janela: AnyWindowHandle,
    casca: &mut WeakEntity<Casca>,
    cfg: &engine::config::Config,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let (motor, hwnd) = casca
        .update(cx, |me, _| (me.motor.clone(), me.integracao.hwnd))
        .map_err(|e| e.to_string())?;
    motor.mudar_config(|c| *c = cfg.clone()).map_err(|e| e.to_string())?;
    *casca = cx
        .update_window(janela, |_, w, cx| {
            let j = super::sem_janela::montar(motor, w, cx);
            let nova = j.casca.clone();
            nova.update(cx, |me, _| me.integracao.hwnd = hwnd);
            w.replace_root(cx, |_, _| j);
            nova.downgrade()
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn atender_conexao(c: TcpStream, senha: &str, tx: async_channel::Sender<Recado>) {
    let Ok(mut saida) = c.try_clone() else { return };
    for linha in BufReader::new(c).lines() {
        let Ok(linha) = linha else { return };
        let v = match serde_json::from_str::<Pedido>(&linha) {
            Err(e) => json!({"ok": false, "erro": format!("pedido: {e}")}),
            Ok(p) if !iguais(&p.senha, senha) => {
                let _ = writeln!(saida, "{}", json!({"ok": false, "erro": "senha"}));
                return;
            }
            Ok(p) => {
                let (rtx, rrx) = std::sync::mpsc::channel();
                if tx.send_blocking((p, rtx)).is_err() {
                    return;
                }
                rrx.recv_timeout(Duration::from_secs(120))
                    .unwrap_or_else(|_| json!({"ok": false, "erro": "o app não respondeu em 120 s"}))
            }
        };
        if writeln!(saida, "{v}").is_err() {
            return;
        }
    }
}

async fn quadros(cx: &mut AsyncApp, janela: AnyWindowHandle, n: usize) {
    for _ in 0..n {
        let _ = cx.update_window(janela, |_, w, _| w.refresh());
        cx.background_executor().timer(Duration::from_millis(34)).await;
    }
}

fn arvore(cx: &mut AsyncApp, janela: AnyWindowHandle) -> Arvore {
    cx.update_window(janela, |_, w, _| Arvore::da_janela(w))
        .unwrap_or_default()
}

async fn atender(
    p: Pedido,
    janela: AnyWindowHandle,
    casca: &WeakEntity<Casca>,
    perfil: &Path,
    cx: &mut AsyncApp,
) -> Value {
    match p.cmd.as_str() {
        "arvore" => {
            quadros(cx, janela, 1).await;
            json!({"ok": true, "arvore": arvore(cx, janela)})
        }
        "acao" => {
            let Some(a) = p.acao else {
                return json!({"ok": false, "erro": "falta \"acao\""});
            };
            quadros(cx, janela, 1).await;
            let arv = arvore(cx, janela);
            let v = match passos(&arv, &a) {
                Ok(v) => v,
                Err(e) => return json!({"ok": false, "erro": e}),
            };
            for passo in v {
                if let super::Passo::Espera(d) = passo {
                    cx.background_executor().timer(d).await;
                    continue;
                }
                let _ = cx.update_window(janela, |_, w, cx| entregar(passo, w, cx));
                cx.background_executor().timer(Duration::from_millis(8)).await;
            }
            quadros(cx, janela, 3).await;
            if p.sem_arvore {
                json!({"ok": true})
            } else {
                json!({"ok": true, "arvore": arvore(cx, janela)})
            }
        }
        "esperar" => {
            let ate = std::time::Instant::now() + Duration::from_millis(p.ms.clamp(50, 120_000));
            loop {
                let arv = arvore(cx, janela);
                if arv.achar(&format!("texto={}", p.texto)).is_ok() {
                    return json!({"ok": true, "achou": true});
                }
                if std::time::Instant::now() > ate {
                    return json!({"ok": true, "achou": false});
                }
                quadros(cx, janela, 2).await;
            }
        }
        "estado" => match casca.update(cx, |me, _| estado(me)) {
            Ok(v) => json!({"ok": true, "estado": v}),
            Err(e) => json!({"ok": false, "erro": e.to_string()}),
        },
        "captura" => {
            quadros(cx, janela, 2).await;
            let hwnd = casca.update(cx, |me, _| me.integracao.hwnd).unwrap_or(0);
            let nome = Path::new(&p.arquivo)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".png"))
                .unwrap_or_else(|| "captura.png".into());
            let destino = perfil.join("capturas").join(nome);
            match capturar(hwnd, &destino) {
                Ok((w, h)) => json!({"ok": true, "arquivo": destino, "largura": w, "altura": h}),
                Err(e) => json!({"ok": false, "erro": e}),
            }
        }
        "casos" => json!({"ok": true, "casos": super::casos()}),
        "ir" => {
            // o mesmo preparo da varredura sem janela: fecha o que estiver aberto, volta ao Início e abre o caso
            for _ in 0..3 {
                let arv = arvore(cx, janela);
                if let Ok(v) = passos(
                    &arv,
                    &Acao::Teclas {
                        teclas: "escape".into(),
                    },
                ) {
                    for passo in v {
                        let _ = cx.update_window(janela, |_, w, cx| entregar(passo, w, cx));
                    }
                }
                quadros(cx, janela, 1).await;
            }
            let caso = p.caso.clone();
            let r = cx.update_window(janela, |_, w, cx| {
                casca.update(cx, |me, cx| {
                    me.executar(&crate::app::Acao::Ir(crate::app::Tela::Inicio), w, cx);
                    if let Some(t) = caso.strip_prefix("tela:") {
                        match crate::app::Tela::de_chave(t) {
                            Some(t) => me.executar(&crate::app::Acao::Ir(t), w, cx),
                            None => return Err(format!("tela \"{t}\" não existe")),
                        }
                    } else if let Some(k) = caso.strip_prefix("abrir:") {
                        me.abrir_para_captura_agora(k, w, cx);
                    } else {
                        return Err(format!("caso \"{caso}\" (tela:… ou abrir:…; veja \"casos\")"));
                    }
                    cx.notify();
                    Ok(())
                })
            });
            // diálogos que abrem depois de uma tarefa ou animação: alguns quadros a mais
            quadros(cx, janela, 10).await;
            match r {
                Ok(Ok(Ok(()))) => json!({"ok": true, "arvore": arvore(cx, janela)}),
                Ok(Ok(Err(e))) => json!({"ok": false, "erro": e}),
                Ok(Err(e)) | Err(e) => json!({"ok": false, "erro": e.to_string()}),
            }
        }
        "janela" => {
            let hwnd = casca.update(cx, |me, _| me.integracao.hwnd).unwrap_or(0);
            let r = posicionar(hwnd, p.x, p.y, p.largura, p.altura);
            quadros(cx, janela, 4).await;
            match r {
                Ok((l, a)) => json!({"ok": true, "largura": l, "altura": a}),
                Err(e) => json!({"ok": false, "erro": e}),
            }
        }
        // o registro desta abertura (docs/REGISTRO.md): a galeria e o canal são julgados como a varredura
        "registro" => {
            let depois = |l: &&str| {
                let n = l
                    .split(' ')
                    .nth(3)
                    .and_then(|k| k.rsplit('.').next()?.parse::<u64>().ok());
                n.is_some_and(|n| n > p.desde)
            };
            let t = engine::trilha::texto();
            json!({"ok": true, "registro": t.lines().filter(depois).collect::<Vec<_>>().join("\n")})
        }
        // derruba o app na linha da interface, com o mesmo erro do relato 18: o que fica para o relato?
        "cair" => {
            let _ = resposta_da_queda(cx);
            json!({"ok": true})
        }
        "sair" => {
            let _ = std::fs::remove_file(perfil.join("bancada.json"));
            cx.update(|cx| cx.quit());
            json!({"ok": true})
        }
        outro => {
            json!({"ok": false, "erro": format!("comando \"{outro}\" (arvore, acao, esperar, estado, captura, casos, ir, janela, registro, cair, sair)")})
        }
    }
}

/// O estado interno que a tela não mostra inteiro: tela, menus, fila, esteira, Soulseek, configuração.
pub fn estado(me: &Casca) -> Value {
    let cfg = me.motor.config();
    let pedidos: Vec<String> = me
        .motor
        .pedidos(30)
        .unwrap_or_default()
        .iter()
        .map(|p| format!("{p:?}"))
        .collect();
    json!({
        "tela": me.tela.chave(),
        "tela_anterior": me.tela_anterior.map(|t| t.chave()),
        "menu_aberto": me.menu.is_some(),
        "paleta_aberta": me.paleta.aberta,
        "capa_cheia": me.tocando.capa_cheia,
        "contagens": format!("{:?}", me.contagens),
        "fila": me.tocando.fila_len,
        "tocando": me.atual.as_ref().map(|a| format!("{a:?}")),
        "esteira": {
            "ligada": me.motor.esteira_ligada(),
            "atual": me.motor.esteira_atual(),
            "ocupada": me.motor.esteira_ocupada(),
            "pedidos": pedidos,
        },
        "soulseek": {"ligado": cfg.soulseek.ligado, "servidor": cfg.soulseek.servidor,
                     "porta": cfg.soulseek.porta_servidor},
        "rede_aparelhos": cfg.rede.ligada,
        "config": toml::to_string(&cfg).unwrap_or_default(),
    })
}

/// A janela como ela é na tela, tirada pelo próprio app (PrintWindow, sem depender de outro programa).
#[cfg(windows)]
pub fn capturar(hwnd: isize, destino: &Path) -> Result<(u32, u32), String> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    if hwnd == 0 {
        return Err("sem janela".into());
    }
    let h = HWND(hwnd as *mut _);
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) }.map_err(|e| e.to_string())?;
    let (w, ht) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let mut buf = vec![0u8; (w * ht * 4) as usize];
    unsafe {
        let tela = GetDC(Some(h));
        let mem = CreateCompatibleDC(Some(tela));
        let bmp = CreateCompatibleBitmap(tela, w, ht);
        let velho = SelectObject(mem, bmp.into());
        // PW_CLIENTONLY | PW_RENDERFULLCONTENT: o conteúdo do DirectX também
        let ok = PrintWindow(h, mem, PRINT_WINDOW_FLAGS(1 | 2)).as_bool();
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -ht,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let linhas = GetDIBits(
            mem,
            bmp,
            0,
            ht as u32,
            Some(buf.as_mut_ptr().cast()),
            &mut bi,
            DIB_RGB_COLORS,
        );
        SelectObject(mem, velho);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(Some(h), tela);
        if !ok || linhas == 0 {
            return Err("PrintWindow falhou".into());
        }
    }
    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    if let Some(p) = destino.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    image::save_buffer(destino, &buf, w as u32, ht as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok((w as u32, ht as u32))
}

#[cfg(not(windows))]
pub fn capturar(_: isize, _: &Path) -> Result<(u32, u32), String> {
    Err("captura só no Windows".into())
}

/// Põe a janela em (x, y) (pixels da tela) com a área do app em largura × altura em pixels lógicos (os do app,
/// multiplicados pela escala do Windows: o app tem tamanho mínimo lógico). Fora da área visível
/// (x negativo grande) a janela continua desenhando e o PrintWindow continua capturando.
#[cfg(windows)]
fn posicionar(hwnd: isize, x: i32, y: i32, largura: i32, altura: i32) -> Result<(i32, i32), String> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    };
    if hwnd == 0 {
        return Err("sem janela".into());
    }
    let h = HWND(hwnd as *mut _);
    let (mut fora, mut dentro) = (RECT::default(), RECT::default());
    unsafe {
        GetWindowRect(h, &mut fora).map_err(|e| e.to_string())?;
        GetClientRect(h, &mut dentro).map_err(|e| e.to_string())?;
    }
    // a moldura: o que a janela tem a mais que a área do app
    let mw = (fora.right - fora.left) - (dentro.right - dentro.left);
    let mh = (fora.bottom - fora.top) - (dentro.bottom - dentro.top);
    let dpi = unsafe { GetDpiForWindow(h) }.max(96) as i32;
    let (w, a) = if largura > 0 && altura > 0 {
        (largura * dpi / 96 + mw, altura * dpi / 96 + mh)
    } else {
        (fora.right - fora.left, fora.bottom - fora.top)
    };
    unsafe { SetWindowPos(h, None, x, y, w, a, SWP_NOZORDER | SWP_NOACTIVATE) }.map_err(|e| e.to_string())?;
    // o tamanho que ficou, em pixels lógicos (o app pode recusar menos que o mínimo dele)
    unsafe { GetClientRect(h, &mut dentro) }.map_err(|e| e.to_string())?;
    Ok((
        (dentro.right - dentro.left) * 96 / dpi,
        (dentro.bottom - dentro.top) * 96 / dpi,
    ))
}

#[cfg(not(windows))]
fn posicionar(_: isize, _: i32, _: i32, _: i32, _: i32) -> Result<(i32, i32), String> {
    Err("só no Windows".into())
}

/// Dois empréstimos da mesma célula, na linha da interface.
fn resposta_da_queda(cx: &mut AsyncApp) -> bool {
    cx.update(|_| {
        let c = std::cell::RefCell::new(0);
        let _um = c.borrow_mut();
        std::hint::black_box(&c).try_borrow().map(|x| *x).unwrap() == 0
    })
}
