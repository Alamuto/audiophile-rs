//! Audiophile para computador: a interface GPUI (R2.2, a casca).
//!
//!   audiophile-desktop                     abre o app
//!   audiophile-desktop --tela NOME         abre numa tela (inicio, albuns, tocando, config…)
//!   audiophile-desktop --pacote NOME       usa o pacote de tema temas/NOME nesta execução
//!   audiophile-desktop --tema NOME         força o tema nesta execução (escuro, claro, preto)
//!   audiophile-desktop --buscar TEXTO      paleta aberta já com a busca (capturas)
//!   audiophile-desktop --paleta            abre com a paleta de comandos aberta (capturas)
//!   audiophile-desktop --tocar             começa a tocar a fila restaurada (capturas)
//!   audiophile-desktop --volume N          volume nesta execução, 0 a 100
//!   audiophile-desktop --album N           abre o N-ésimo álbum da grade (capturas)
//!   audiophile-desktop --filtro TEXTO      já filtra a tela da coleção (capturas)
//!   audiophile-desktop --menu-ordem        abre com o menu de ordem dos álbuns aberto (capturas)
//!   audiophile-desktop --menu-ctx          abre o menu de contexto do primeiro álbum (capturas)
//!   audiophile-desktop --arquivo CAMINHO   põe a pasta do arquivo na fila, parada nele (capturas)
//!   audiophile-desktop --em SEGUNDOS       posição na faixa do --arquivo
//!   audiophile-desktop --painel letra|fila painel do "Tocando agora"
//!   audiophile-desktop --capa-cheia        abre na capa cheia (capturas)
//!   audiophile-desktop --mini              abre o miniplayer (capturas)
//!   audiophile-desktop --mini-trocar       idem, e troca o formato 2 s depois (build com `bancada`)
//!   audiophile-desktop --demo              roteiro automático; imprime a medida dos quadros e fecha
//!   audiophile-desktop --estresse          o mesmo roteiro em volta sem fim, trocando de faixa e buscando
//!   audiophile-desktop --portatil P --bancada  liga o canal de controle da bancada (só no build com a feature `bancada`, docs/BANCADA.md)

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate i18n;

mod abas;
mod acesso_ui;
mod aparencia;
mod app;
mod assets;
// a bancada de testes (docs/BANCADA.md): só num build próprio, nunca nos pacotes publicados
#[cfg(feature = "bancada")]
mod bancada;
mod capa;
mod capas_lru;
mod cor;
mod dialogos;
mod ilhas;
mod instalar_ui;
mod instancia;
mod integracao;
mod layout;
mod menu_ctx;
mod mola;
mod pacote;
mod registro_ui;
mod reindexar;
mod render;
mod sessao;
mod sistema;
mod sons;
mod telas;
mod tokens;
mod trecho_ui;
mod zoom;

use std::borrow::Cow;
use std::time::Instant;

use gpui_kit::component::TitleBar;
use gpui_kit::{App, AppContext, Bounds, WindowBounds, WindowOptions, px, size};

fn arg(nome: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == nome).and_then(|i| a.get(i + 1).cloned())
}

fn tem(nome: &str) -> bool {
    std::env::args().any(|x| x == nome)
}

fn main() {
    // a bancada de testes sem janela (docs/BANCADA.md): só no programa compilado com a feature `bancada`
    #[cfg(feature = "bancada")]
    if let Some(p) = arg("--bancada-sem-janela") {
        std::process::exit(bancada::sem_janela::rodar(&p));
    }
    // R11: a volta a uma cópia do banco, pedida por um app que está saindo. Não abre nada além daquele arquivo
    if let Some(b) = arg("--so-voltar") {
        for _ in 0..60 {
            if core_store::copias::atender_volta(std::path::Path::new(&b)).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        return;
    }
    // R8.10: árabe, persa e hebraico ainda saem com as letras invertidas no GPUI (questionário R8, item 11)
    i18n::sem_escrita_da_direita();
    // `--portatil PASTA`: banco, config e sessão numa pasta só (capturas e testes sem tocar nos dados reais)
    let locais = arg("--portatil")
        .map(|d| engine::Locais::em(std::path::Path::new(&d)))
        .unwrap_or_else(engine::Locais::padrao);
    let portatil = arg("--portatil").is_some();
    // o canal de controle da bancada: só num perfil de teste (`--portatil`), nunca no real
    let canal = tem("--bancada");
    if canal {
        let recusa = match arg("--portatil") {
            None => Some("--bancada só funciona com --portatil PASTA".to_string()),
            #[cfg(feature = "bancada")]
            Some(p) => bancada::canal::recusa(std::path::Path::new(&p)),
            #[cfg(not(feature = "bancada"))]
            Some(_) => Some("este programa foi compilado sem a bancada (cargo build --features bancada)".to_string()),
        };
        if let Some(r) = recusa {
            eprintln!("{r}");
            std::process::exit(2);
        }
    }
    sistema::PORTATIL.store(portatil, std::sync::atomic::Ordering::Relaxed);
    if let Some(p) = arg("--portatil") {
        let _ = sistema::PASTA_PORTATIL.set(std::path::PathBuf::from(p));
    }
    // R8.8: instalar, desinstalar e o fim da atualização rodam antes de tudo e não abrem janela
    if tem("--instalar") || tem("--desinstalar") || arg("--desinstalar-fim").is_some() {
        i18n::definir(
            &engine::config::Config::ler(&locais.config)
                .unwrap_or_default()
                .interface
                .idioma,
        );
        let pid = arg("--esperar").and_then(|p| p.parse::<u32>().ok());
        if let Some(d) = arg("--desinstalar-fim") {
            instalar_ui::rodar_desinstalar_fim(std::path::Path::new(&d), pid);
        }
        if tem("--desinstalar") {
            instalar_ui::rodar_desinstalar();
        }
        let repassar: Vec<String> = arg("--portatil")
            .map(|p| vec!["--portatil".into(), p])
            .unwrap_or_default();
        instalar_ui::rodar_instalar(pid, &repassar);
    }
    let instalado = tem("--instalado");
    if instalado {
        // o pacote baixado e a cópia extraída já não servem (a cópia pode estar saindo: espera um pouco)
        let pasta = locais.dados.join("atualizacoes");
        let _ = engine::trilha::em_fundo("limpar-atualizacao", move || {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let _ = std::fs::remove_dir_all(pasta);
        });
    }
    let instalado_de = arg("--instalado-de");
    // `--minimizado`: o comando do "Iniciar com o Windows"
    let minimizado = tem("--minimizado");
    // R8.7: `--migrar aplicar|trocar|desfazer --esperar PID`: a cópia aberta pelo assistente espera a
    // outra fechar, faz a migração antes de abrir o banco e segue aberta na seção Migração.
    let migrou = arg("--migrar").map(|cmd| {
        if let Some(pid) = arg("--esperar").and_then(|p| p.parse::<u32>().ok()) {
            sistema::esperar_processo(pid, 20_000);
        }
        migrar(&locais, &cmd)
    });
    // R9 (questionário R8, 8a): uma janela por perfil. Com o app aberto, abrir um arquivo manda o arquivo
    // para ela e abrir o app de novo traz a janela; esta cópia fecha. Vale também para a cópia aberta depois
    // de instalar, atualizar ou migrar: a anterior já fechou, e esta precisa se registrar como a aberta.
    let solto = std::env::args().skip(1).find(|x| {
        !x.starts_with("--") && {
            let p = std::path::Path::new(x);
            p.is_file() && core_library::tags::e_audio(p)
        }
    });
    {
        let pedido = match &solto {
            Some(a) => instancia::Pedido::Abrir(std::path::absolute(a).unwrap_or_else(|_| a.into())),
            None => instancia::Pedido::Mostrar,
        };
        if instancia::reivindicar(&locais.dados, &pedido) {
            return;
        }
    }
    let onde_logs = locais.logs();
    // a guarda dos logs vive até o fim do `main`; soltá-la descarrega o que falta
    let (motor, logs) = abrir_motor(locais, canal);
    // depois de abrir: a queda da sessão anterior, lida uma vez só, precisa de um app aberto para ser mostrada
    let queda = engine::trilha::ligar(&onde_logs);
    engine::trilha::passo(
        "app.abriu",
        &[
            ("versao", env!("CARGO_PKG_VERSION").into()),
            ("portatil", portatil.into()),
            ("caiu_antes", queda.is_some().into()),
            ("com_arquivo", solto.is_some().into()),
        ],
    );
    engine::vigia::ligar(std::time::Duration::from_millis(2500));
    // antes de qualquer janela ou do painel de mídia: o Windows guarda a identidade na primeira vez
    sistema::registrar_identidade((!portatil).then(|| motor.locais().dados.clone()).as_deref());
    // a galeria da bancada no pseudo-idioma longo (docs/BANCADA.md): só com o canal, num perfil de teste
    // com o canal da bancada, "ligar aparelhos" fica no loopback (docs/TESTES.md, "Só loopback")
    #[cfg(feature = "bancada")]
    if canal {
        // `--so-relay`: parear com o emulador. Só conexões de saída: nenhuma porta aberta, o firewall não pergunta
        motor.usar_rede_aparelhos(if std::env::args().any(|a| a == "--so-relay") {
            sync::ponto::Rede::SoRelay
        } else {
            sync::ponto::Rede::Loopback
        });
    }
    #[cfg(feature = "bancada")]
    if canal && std::env::var_os("AUDIOPHILE_BANCADA_LONGO").is_some() {
        i18n::pseudo_longo(true);
    }
    let barra_do_sistema = motor.config().interface.barra_do_sistema;
    let nome_pacote = arg("--pacote").unwrap_or_else(|| motor.config().interface.pacote.clone());
    pacote::definir((!nome_pacote.trim().is_empty()).then(|| motor.locais().temas().join(nome_pacote.trim())));
    if let Some(a) = tokens::recarregar(motor.config().interface.tamanho_texto) {
        pacote::avisar(a);
    }
    // R7.13: o layout.toml do pacote (posição, ordem e presença das peças)
    for a in layout::recarregar() {
        pacote::avisar(a);
    }
    let tela = arg("--tela").and_then(|t| app::Tela::de_chave(&t));
    let tema = arg("--tema").map(|t| aparencia::ModoTema::de_chave(&t));
    let busca = arg("--buscar");
    let paleta = tem("--paleta") || busca.is_some();
    let demo = tem("--demo");
    let estresse = tem("--estresse");
    // R8.6: "Abrir com" passa o arquivo como argumento solto (`solto`, acima): põe a pasta na fila e toca
    // só o arquivo ("Abrir com"): entra no mesmo lote dos que outras cópias mandarem logo em seguida
    let de_fora = solto.clone().filter(|_| arg("--arquivo").is_none() && !tem("--tocar"));
    let tocar = tem("--tocar") || (solto.is_some() && de_fora.is_none());
    let album = arg("--album").and_then(|v| v.parse::<usize>().ok());
    let filtro = arg("--filtro");
    let menu_ordem = tem("--menu-ordem");
    let menu_ctx = tem("--menu-ctx");
    // depois de migrar, de instalar ou de atualizar, o app abre na seção que conta o que houve
    let secao = if migrou.is_some() {
        telas::config::Secao::TODAS.last().copied()
    } else {
        instalado.then_some(telas::config::Secao::Sistema)
    };
    // capturas da R2.5: menu_playlist, mais, nome, regras, nova_regras, apagar, faltando
    #[cfg(feature = "bancada")]
    let abrir = arg("--abrir");
    let arquivo = arg("--arquivo").or(solto.filter(|_| de_fora.is_none()));
    let em = arg("--em").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let painel = arg("--painel");
    let capa_cheia = tem("--capa-cheia");
    #[cfg(feature = "bancada")]
    let mini_trocar = tem("--mini-trocar");
    #[cfg(not(feature = "bancada"))]
    let mini_trocar = false;
    let mini = tem("--mini") || mini_trocar;
    let volume = arg("--volume").and_then(|v| v.parse::<f32>().ok());

    let banco = motor.locais().banco();
    // a guarda dos logs fica aqui até o fim; a janela que não abre a solta antes de avisar
    let logs = std::rc::Rc::new(std::cell::Cell::new(logs));
    let logs_da_janela = logs.clone();
    gpui_kit::application()
        .with_assets(assets::Recursos)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            zoom::aplicar(
                &motor.config().interface.tamanho,
                motor.config().interface.tamanho_texto,
            );
            let _ = cx
                .text_system()
                .add_fonts(assets::FONTE.iter().map(|f| Cow::Borrowed(*f)).collect());
            let do_pacote = pacote::fontes();
            if !do_pacote.is_empty()
                && cx
                    .text_system()
                    .add_fonts(do_pacote.into_iter().map(Cow::Owned).collect())
                    .is_err()
            {
                pacote::avisar(tr!("Uma fonte do pacote de tema não carregou; usando a Figtree.").into());
            }
            render::atalhos(cx);
            let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
            let base = if barra_do_sistema {
                WindowOptions {
                    titlebar: Some(gpui_kit::TitlebarOptions {
                        title: Some(tr!("Audiophile").into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                }
            } else {
                TitleBar::window_options()
            };
            let opcoes = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.0), px(600.0))),
                focus: true,
                ..base
            };
            let aberto = gpui_kit::open_window(opcoes, cx, move |window, cx| {
                let view = cx.new(|cx| app::Casca::new(motor, tela, window, cx));
                view.update(cx, |me, cx| {
                    if let Some(m) = tema {
                        me.aparencia.papeis_de = app::Casca::papeis_do_modo(m, window);
                        me.aparencia.papeis_para = me.aparencia.papeis_de;
                        me.aparencia.modo_tema = m;
                    }
                    if demo || estresse {
                        me.demo.inicio = Some((Instant::now(), 0));
                    }
                    if estresse {
                        me.demo.estresse = Some(0);
                    }
                    me.feedback_iniciar(queda, cx);
                    // o que chegou com o app fechado (ou numa revisão interrompida) completa as listas do Spotify
                    me.motor.spotify_completar_atras();
                    window.focus(&me.foco, cx);
                    if let Some(q) = &filtro {
                        me.colecao_ui.filtros.insert(me.tela, q.clone());
                    }
                    me.sincronizar_filtro(window, cx);
                    me.colecao_ui.album_inicial = album;
                    me.colecao_ui.menu_inicial = menu_ctx;
                    me.config.secao_inicial = secao;
                    #[cfg(feature = "bancada")]
                    {
                        me.abrir_inicial = abrir.clone();
                    }
                    if menu_ordem {
                        me.executar(&app::Acao::AlternarMenuOrdem, window, cx);
                    }
                    if let Some(a) = &arquivo {
                        me.preparar_arquivo(std::path::Path::new(a), em);
                    }
                    if let Some(a) = &de_fora {
                        me.abrir_de_fora(std::path::absolute(a).unwrap_or_else(|_| a.into()), cx);
                    }
                    if let Some(p) = &painel {
                        me.tocando.painel = telas::tocando::Painel::de_chave(p);
                    }
                    if capa_cheia {
                        me.executar(&app::Acao::AlternarCapaCheia, window, cx);
                    }
                    if mini {
                        me.executar(&app::Acao::AlternarMini, window, cx);
                    }
                    #[cfg(feature = "bancada")]
                    if mini_trocar {
                        me.abrir_para_captura_agora("mini_trocar", window, cx);
                    }
                    let _ = tokens::t();
                    if minimizado {
                        // depois do primeiro quadro, para a área de notificação pegar o WM_SIZE
                        window.on_next_frame(|w, _| w.minimize_window());
                    }
                    if let Some(a) = pacote::avisos().into_iter().next() {
                        me.avisar(a, true);
                    }
                    if let Some(v) = volume {
                        me.definir_volume(v / 100.0);
                    }
                    // R8.8: o aviso depois de instalar ou atualizar; senão, procura versão nova ao abrir
                    if instalado {
                        let onde = std::env::current_exe()
                            .ok()
                            .and_then(|e| e.parent().map(|p| p.display().to_string()))
                            .unwrap_or_default();
                        me.avisar(
                            match &instalado_de {
                                Some(de) if de != engine::atualizacoes::VERSAO => trf!(
                                    "Atualizado da {de} para a {v}",
                                    de = de,
                                    v = engine::atualizacoes::VERSAO
                                ),
                                _ => trf!("Instalado em {onde}", onde = onde),
                            },
                            false,
                        );
                    } else if !demo && !estresse && (!portatil || instalar_ui::em_teste()) {
                        me.atualizacoes_procurar(true, false, cx);
                    }
                    if tocar {
                        me.player.tocar();
                    }
                    if paleta {
                        me.abrir_paleta(window, cx);
                        if let Some(q) = &busca {
                            me.paleta.campo.update(cx, |s, cx| s.set_value(q.clone(), window, cx));
                            me.atualizar_paleta(cx);
                        }
                    }
                });
                // o "fechar" da janela é um só e mora em `iniciar_integracao` (registrar outro aqui o substitui)
                // R8.9: a casca em cache e o visualizador como ilha por cima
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
                cx.new(|_| ilhas::Janela { casca: view, vis, prog })
            });
            match aberto {
                Err(e) => nao_abriu(
                    tr!("Não deu para abrir a janela."),
                    &e.to_string(),
                    &onde_logs,
                    logs_da_janela.take(),
                    canal,
                ),
                #[cfg(feature = "bancada")]
                Ok((h, j)) if canal => {
                    let casca = j.read(cx).casca.downgrade();
                    let perfil = sistema::PASTA_PORTATIL.get().cloned().unwrap_or_default();
                    match bancada::canal::ligar(&perfil, h, casca, cx) {
                        Ok(a) => eprintln!("bancada: canal em {}", a.display()),
                        Err(e) => {
                            eprintln!("bancada: {e}");
                            cx.quit();
                        }
                    }
                }
                Ok(_) => {}
            }
            cx.activate(true);
        });
    // saiu pelo caminho normal: um pânico numa linha à parte não conta como queda
    engine::trilha::encerrar();
    // "Voltar a uma cópia" (Configurações): outro processo espera este sair e faz a troca, para a versão anterior já
    // achar o banco dela. Se ele não conseguir, a volta acontece na próxima abertura
    if core_store::copias::volta_pedida(&banco).is_some()
        && let Ok(exe) = std::env::current_exe()
    {
        let _ = std::process::Command::new(exe).arg("--so-voltar").arg(&banco).spawn();
    }
}

/// Liga os logs e abre a biblioteca; se ela não abre, avisa e sai. `sem_caixa`: a bancada e os testes, sem ninguém
/// para fechar a mensagem.
fn abrir_motor(locais: engine::Locais, sem_caixa: bool) -> (engine::Motor, Option<impl Sized>) {
    // os logs do app em logs/ (a CLI liga os dela): sem isto o Diagnóstico ia sem o que o app fez. Antes de abrir a
    // biblioteca: se ela não abre, é no log que fica o porquê
    let onde_logs = locais.logs();
    let logs = {
        // sem conseguir ler a configuração, os logs saem no padrão e quem diz o erro é o `Motor::abrir`
        let c = engine::config::Config::ler(&locais.config).unwrap_or_default();
        // R7.12: o idioma antes de qualquer texto (`--idioma en` só para capturas e testes)
        i18n::definir(&arg("--idioma").unwrap_or_else(|| c.interface.idioma.clone()));
        engine::logs::ligar(&onde_logs, c.filtro_de_log(), c.logs.dias, false).ok()
    };
    tracing::info!("audiophile-desktop {}", env!("CARGO_PKG_VERSION"));
    match engine::Motor::abrir(locais) {
        Ok(m) => (m, logs),
        Err(e) => nao_abriu(
            tr!("Não deu para abrir a biblioteca."),
            &e.to_string(),
            &onde_logs,
            logs,
            sem_caixa,
        ),
    }
}

/// O texto de uma falha que não deixa o app abrir: o que foi, o erro e onde está o registro.
fn texto_nao_abriu(o_que: &str, erro: &str, logs: &std::path::Path) -> String {
    format!(
        "{o_que}\n\n{erro}\n\n{}",
        trf!("Nada foi apagado. Os detalhes estão em {pasta}", pasta = logs.display())
    )
}

/// O app não consegue abrir: anota no log, diz à pessoa e sai (no release não há console: sem isto ele sumia calado).
fn nao_abriu(o_que: &str, erro: &str, pasta_logs: &std::path::Path, logs: impl Sized, sem_caixa: bool) -> ! {
    tracing::error!(erro, "o app não abriu: {o_que}");
    // o arquivo recebe a linha antes da caixa: quem fecha pelo Gerenciador também deixa o registro
    drop(logs);
    let texto = texto_nao_abriu(o_que, erro, pasta_logs);
    if sem_caixa {
        eprintln!("{texto}");
    } else {
        instalar_ui::mensagem(&texto, true, false);
    }
    std::process::exit(1)
}

/// Roda um passo da migração no perfil, antes do motor abrir, e guarda o texto para a seção Migração.
fn migrar(locais: &engine::Locais, cmd: &str) -> String {
    use engine::migracao::{self, Origens};
    let o = Origens::achar();
    let r = match cmd {
        "aplicar" => migracao::aplicar(locais, &o).map(|r| r.texto()),
        "trocar" => {
            let exe = std::env::current_exe().unwrap_or_default();
            migracao::trocar(locais, &o, &exe, &mut migracao::troca::RegistroWindows, false).map(|r| r.texto())
        }
        "desfazer" => migracao::desfazer(locais, None)
            .map(|p| i18n::trf!("Perfil devolvido ao ponto de volta ({p}).", p = p.display())),
        _ => Ok(String::new()),
    };
    let texto = r.unwrap_or_else(|e| i18n::trf!("Não deu: {e}", e = e));
    let pasta = migracao::pasta_pontos(locais);
    let _ = std::fs::create_dir_all(&pasta);
    let _ = std::fs::write(pasta.join("ultimo.txt"), &texto);
    texto
}

#[cfg(test)]
mod testes {
    use std::process::Command;

    /// Um perfil que não abre (o arquivo do banco não é um banco), pelo mesmo programa que a pessoa abre: ele tem de
    /// sair com erro, dizer o que houve e deixar o porquê em `logs/`. O teste roda a si mesmo como processo filho.
    #[test]
    fn biblioteca_que_nao_abre_deixa_registro_e_mensagem() {
        const PERFIL: &str = "AUDIOPHILE_TESTE_NAO_ABRE";
        if let Ok(d) = std::env::var(PERFIL) {
            super::abrir_motor(engine::Locais::em(std::path::Path::new(&d)), true);
            // chegar aqui é a falha: o motor abriu um banco estragado
            std::process::exit(0);
        }
        for (idioma, frase) in [
            ("pt-BR", "Não deu para abrir a biblioteca."),
            ("en", "Couldn't open the library."),
        ] {
            let d = std::env::temp_dir().join(format!("audiophile-nao-abre-{}-{idioma}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let locais = engine::Locais::em(&d);
            std::fs::create_dir_all(&locais.dados).unwrap();
            let mut c = engine::config::Config::default();
            c.interface.idioma = idioma.into();
            c.gravar(&locais.config).unwrap();
            let lixo = "isto não é um banco ".repeat(500);
            std::fs::write(locais.banco(), &lixo).unwrap();
            let s = Command::new(std::env::current_exe().unwrap())
                .args(["biblioteca_que_nao_abre", "--nocapture"])
                .env(PERFIL, &d)
                .output()
                .unwrap();
            let texto = String::from_utf8_lossy(&s.stderr);
            assert_eq!(s.status.code(), Some(1), "{texto}");
            assert!(texto.contains(frase), "{texto}");
            assert!(texto.contains(&locais.logs().display().to_string()), "{texto}");
            let registro: String = std::fs::read_dir(locais.logs())
                .unwrap()
                .flatten()
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .collect();
            assert!(
                registro.contains("ERROR") && registro.contains("o app não abriu"),
                "o log devia ter o porquê: {registro}"
            );
            // e nada foi apagado
            assert_eq!(std::fs::read_to_string(locais.banco()).unwrap(), lixo);
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
