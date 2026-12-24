//! As abas novas como quem tem trabalho repetido: tirar um plugin e voltar atrás, conferir uma pasta inteira no
//! Verificador, responder às dúvidas de uma importação. Nada disso abre diálogo, salvo a ação em massa (uma vez).

use super::Acao;
use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Tela};
use crate::dialogos::Dialogo;
use crate::telas::playlists::AcaoLista;

fn sem_dialogo(b: &mut Bancada, quando: &str) -> Result<(), String> {
    let mut aberto = false;
    b.com_casca(|me, _, _| aberto = me.dialogos.dialogo.is_some() && !me.dialogos.dialogo_fechando);
    if aberto {
        return Err(format!("abriu um diálogo {quando}"));
    }
    Ok(())
}

fn teclas(b: &mut Bancada, t: &str) -> Result<(), String> {
    b.acao(&Acao::Teclas { teclas: t.into() }).map(|_| ())
}

fn fechar_dialogo(b: &mut Bancada) {
    b.com_casca(|me, w, cx| {
        if me.dialogos.dialogo.is_some() {
            me.executar(&app::Acao::Lista(AcaoLista::Fechar), w, cx);
        }
        me.aviso = None;
    });
    b.quadros(4);
}

/// Espera (com quadros) até `pronto` valer.
fn ate(b: &mut Bancada, oque: &str, mut pronto: impl FnMut(&mut app::Casca) -> bool) -> Result<(), String> {
    for _ in 0..300 {
        b.quadro();
        let mut sim = false;
        b.com_casca(|me, _, _| sim = pronto(me));
        if sim {
            return Ok(());
        }
    }
    Err(format!("não chegou a: {oque}"))
}

/// Configurações › Plugins: "Remover" tira na hora e o "Desfazer" do aviso devolve o mesmo plugin.
pub fn plugin_desfazer(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut pasta = std::path::PathBuf::new();
    let mut preparo = Ok(());
    b.com_casca(|me, _, _| {
        pasta = me
            .motor
            .plugins()
            .dados_de("x")
            .with_file_name("")
            .join("../instalados/bancada");
        let ficha = serde_json::json!({
            "id": "bancada", "name": "Plugin da Bancada", "version": "1.0.0", "args": ["{file}"], "kind": "lyrics",
            "executable": { engine::plugins::ficha::plataforma(): "motor" },
        });
        preparo = std::fs::create_dir_all(&pasta)
            .and_then(|()| std::fs::write(pasta.join("extension.json"), ficha.to_string()))
            .and_then(|()| std::fs::write(pasta.join("motor"), b"x"))
            .map_err(|e| e.to_string());
    });
    preparo?;
    let r = (|| {
        let tem = |b: &mut Bancada| {
            let mut n = false;
            b.com_casca(|me, _, _| {
                n = me.motor.plugins().listar().iter().any(|p| p.ficha.id == "bancada");
            });
            n
        };
        if !tem(b) {
            let lido = std::fs::read_to_string(pasta.join("extension.json")).map_err(|e| e.to_string())?;
            return Err(format!(
                "o plugin da bancada não foi lido: {:?}",
                engine::plugins::Ficha::ler(&lido).err()
            ));
        }
        b.com_casca(|me, w, cx| {
            me.plugins.quadro = None;
            me.abrir_para_captura_agora("plugins", w, cx);
        });
        b.quadros(8);
        fechar_dialogo(b);
        clicar_visivel(b, "plugin_tirar-0")?;
        b.quadros(4);
        sem_dialogo(b, "ao remover um plugin")?;
        if tem(b) {
            return Err("Remover devia tirar o plugin na hora".into());
        }
        clicar_visivel(b, "aviso_desfazer")?;
        b.quadros(4);
        if !tem(b) {
            return Err("Desfazer devia devolver o plugin".into());
        }
        Ok(None)
    })();
    let _ = std::fs::remove_dir_all(&pasta);
    b.com_casca(|me, _, _| me.plugins.quadro = None);
    b.ir(Tela::Inicio);
    r
}

/// O Verificador com uma pasta de 40 arquivos: confere todos, ↓ anda, Limpar some com tudo sem perguntar e o
/// "Desfazer" devolve a lista com o que já tinha sido conferido.
pub fn verificador(b: &mut Bancada) -> Result<Option<String>, String> {
    use crate::telas::verificador::AcaoVerificador;
    const N: usize = 40;
    let mut pasta = std::path::PathBuf::new();
    // pasta só dela: a captura `verificador_pasta` enche "bancada-verificador" e pode ter rodado antes
    b.com_casca(|me, _, _| pasta = me.motor.locais().dados.join("bancada-verificador-fluxo"));
    for i in 0..N {
        super::fluxos_verif::wav(&pasta.join(format!("{i:02}.wav"))).map_err(|e| e.to_string())?;
    }
    let r = (|| {
        fechar_dialogo(b);
        let abrir = pasta.clone();
        b.com_casca(|me, w, cx| {
            me.verificador = Default::default();
            me.executar(&app::Acao::Verificador(AcaoVerificador::Abrir(vec![abrir])), w, cx);
        });
        ate(b, "os 40 na lista", |me| me.verificador.itens.len() == N)?;
        ate(b, "todos conferidos", |me| me.verificador.feitos() == N)?;
        for _ in 0..25 {
            teclas(b, "down")?;
        }
        let mut sel = None;
        b.com_casca(|me, _, _| sel = me.verificador.sel);
        if sel != Some(25) {
            return Err(format!("↓ 25 vezes devia abrir o 26º arquivo, abriu {sel:?}"));
        }
        clicar_visivel(b, "verif_limpar")?;
        b.quadros(2);
        sem_dialogo(b, "ao limpar o Verificador")?;
        let mut n = N;
        b.com_casca(|me, _, _| n = me.verificador.itens.len());
        if n != 0 {
            return Err("Limpar devia esvaziar a lista".into());
        }
        clicar_visivel(b, "aviso_desfazer")?;
        b.quadros(3);
        let mut depois = (0, None);
        b.com_casca(|me, _, _| depois = (me.verificador.feitos(), me.verificador.sel));
        if depois != (N, Some(25)) {
            return Err(format!("Desfazer devia devolver a lista conferida, voltou {depois:?}"));
        }
        Ok(None)
    })();
    b.com_casca(|me, _, _| me.verificador = Default::default());
    b.ir(Tela::Inicio);
    let _ = std::fs::remove_dir_all(&pasta);
    r
}

/// A página falsa dos testes com mais `n` vídeos (cópias do primeiro, com outro id e outro título).
fn pagina_com_mais(n: usize) -> Result<String, String> {
    const PAGINA: &str = include_str!("../../../core-meta/testes/youtube_pagina.html");
    const VIDEO: &str = "{\"lockupViewModel\"";
    let ini = PAGINA.find(VIDEO).ok_or("a página falsa mudou de formato")?;
    let fim = PAGINA[ini + 1..]
        .find(VIDEO)
        .map(|f| ini + 1 + f)
        .ok_or("a página falsa só tem um vídeo")?;
    let video = &PAGINA[ini..fim];
    let mais: String = (0..n)
        .map(|i| {
            video
                .replace("vid00000001", &format!("vidmais000{i}"))
                .replace("Manhã", &format!("Canção {i}"))
        })
        .collect();
    Ok(format!("{}{mais}{}", &PAGINA[..ini], &PAGINA[ini..]))
}

/// Põe em dúvida as primeiras que faltam da playlist trazida; devolve os IDs do que há para conferir.
fn por_duvidas(me: &mut app::Casca) -> Vec<i64> {
    const N: usize = 6;
    let mut ids = Vec::new();
    me.spotify.sujo = true;
    me.spotify.outro = false;
    let Some(c) = me.colecao.clone().filter(|c| c.faixas.len() > N) else {
        return ids;
    };
    let _ = me.motor.com_banco(|x| {
        let mut v = x.spotify_abertos()?;
        v.truncate(N);
        for (n, i) in v.iter_mut().enumerate() {
            i.situacao = engine::spotify::SituacaoSpotify::Conferir;
            i.candidatos = vec![c.faixas[n].caminho.clone()];
        }
        x.spotify_resolver(&v)?;
        ids = x.spotify_a_conferir(100)?.iter().map(|i| i.id).collect();
        Ok(())
    });
    ids
}

/// Para as capturas `youtube_duvidas` e `verificador_pasta` (as telas cheias, sem rede).
pub fn captura(me: &mut app::Casca, qual: &str, w: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<app::Casca>) {
    if qual == "youtube_duvidas" {
        me.spotify.previa = None;
        me.abrir_para_captura_agora("youtube_andamento", w, cx);
        por_duvidas(me);
        return;
    }
    if qual == "verificador_colecao" {
        super::fluxos_conferencia::captura(me, cx);
        return;
    }
    if qual == "verificador_trecho" {
        super::fluxos_conferencia::captura_do_trecho(me);
        return;
    }
    let pasta = me.motor.locais().dados.join("bancada-verificador");
    for i in 0..30 {
        let _ = super::fluxos_verif::wav(&pasta.join(format!("{i:02} Faixa da pasta.wav")));
    }
    let _ = std::fs::write(pasta.join("99 Cortada.flac"), b"isto nao e um flac");
    let acao = crate::telas::verificador::AcaoVerificador::Abrir(vec![pasta]);
    me.executar(&app::Acao::Verificador(acao), w, cx);
}

/// Seis dúvidas de uma playlist trazida: três respostas seguidas sem diálogo, voltar atrás em todas (aviso e
/// Ctrl Z), e "Ficar com as sugeridas" com uma pergunta só, também desfeita.
pub fn duvidas(b: &mut Bancada) -> Result<Option<String>, String> {
    fechar_dialogo(b);
    // a página falsa só tem três vídeos: mais cinco, para sobrar dúvida depois de três respostas
    let mut arq = std::path::PathBuf::new();
    b.com_casca(|me, _, _| arq = me.motor.locais().dados.join("bancada-duvidas.html"));
    std::fs::write(&arq, pagina_com_mais(5)?).map_err(|e| e.to_string())?;
    b.abrir(&format!("youtube_andamento:{}", arq.display()));
    b.quadros(6);
    let mut ids = Vec::new();
    let mut playlist = None;
    b.com_casca(|me, _, _| {
        ids = por_duvidas(me);
        playlist = me
            .listas
            .playlists
            .iter()
            .find(|p| p.nome == "Domingo de Sol")
            .map(|p| p.id);
    });
    let Some(pl) = playlist.filter(|_| ids.len() >= 4) else {
        return Err(format!(
            "a playlist trazida devia ter dúvidas bastantes, tem {}",
            ids.len()
        ));
    };
    let total = ids.len();
    let faixas = |b: &mut Bancada| {
        let mut v = Vec::new();
        b.com_casca(|me, _, _| v = me.motor.com_banco(|x| x.faixas_da_playlist(pl)).unwrap_or_default());
        v
    };
    let faltam = move |n: usize| {
        move |me: &mut app::Casca| {
            me.motor.spotify_a_conferir(100).map_or(0, |v| v.len()) == n
                && me.spotify.quadro.as_ref().is_some_and(|q| q.andamento.conferir == n)
        }
    };
    let antes = faixas(b);
    ate(b, "as dúvidas na tela", faltam(total))?;
    for id in &ids[..3] {
        clicar_visivel(b, &format!("sp_e{id}_0"))?;
        sem_dialogo(b, "ao responder uma dúvida")?;
    }
    ate(b, "três respondidas", faltam(total - 3))?;
    if faixas(b).len() != antes.len() + 3 {
        return Err("as três respostas deviam entrar na playlist".into());
    }
    clicar_visivel(b, "aviso_desfazer")?;
    ate(b, "a última desfeita", faltam(total - 2))?;
    teclas(b, "ctrl-z")?;
    teclas(b, "ctrl-z")?;
    ate(b, "todas desfeitas", faltam(total))?;
    if faixas(b) != antes {
        return Err("desfazer devia deixar a playlist como era".into());
    }
    clicar_visivel(b, "sp_todas_sugeridas")?;
    b.quadros(3);
    let mut pergunta = false;
    b.com_casca(|me, _, _| pergunta = matches!(me.dialogos.dialogo, Some(Dialogo::Fazer { .. })));
    if !pergunta {
        return Err("a ação em massa devia perguntar uma vez".into());
    }
    teclas(b, "enter")?;
    ate(b, "todas respondidas", faltam(0))?;
    sem_dialogo(b, "depois da ação em massa")?;
    clicar_visivel(b, "aviso_desfazer")?;
    ate(b, "o lote desfeito", faltam(total))?;
    if faixas(b) != antes {
        return Err("desfazer o lote devia deixar a playlist como era".into());
    }
    b.ir(Tela::Inicio);
    Ok(None)
}

/// A tela da playlist fica vazia quando o banco não responde; "Tirar as que faltam" não pode gravar esse vazio. E os
/// Salvos: pôr e tirar uma faixa deixa as outras como estavam.
pub fn listas_sem_leitura(b: &mut Bancada) -> Result<Option<String>, String> {
    fechar_dialogo(b);
    let mut pl = None;
    b.com_casca(|me, _, _| {
        me.recarregar_listas();
        pl = me
            .listas
            .playlists
            .iter()
            .find(|p| p.nome == super::mundo::PLAYLIST_FALTANDO)
            .map(|p| p.id);
    });
    let Some(pl) = pl else {
        return Ok(Some("sem biblioteca".into()));
    };
    let faixas = |b: &mut Bancada| {
        let mut v = Vec::new();
        b.com_casca(|me, _, _| v = me.motor.com_banco(|x| x.faixas_da_playlist(pl)).unwrap_or_default());
        v
    };
    let antes = faixas(b);
    let mut ha = Vec::new();
    b.com_casca(|me, w, cx| {
        ha = antes
            .iter()
            .filter(|c| me.indice_do_caminho(c).is_some())
            .cloned()
            .collect();
        me.listas.sel = Some(pl);
        me.listas.itens = Default::default();
        me.executar_lista(&AcaoLista::TirarFaltando, w, cx);
    });
    let depois = faixas(b);
    // volta como era, para os outros fluxos
    b.com_casca(|me, w, cx| me.executar_lista(&AcaoLista::DevolverFaixas(pl, antes.clone()), w, cx));
    if ha.is_empty() || ha.len() == antes.len() {
        return Err("a playlist da bancada devia ter faixas na coleção e faltando".into());
    }
    if depois != ha {
        return Err(format!(
            "deviam ficar as {} da coleção, ficaram {}",
            ha.len(),
            depois.len()
        ));
    }
    let mut salvos = (0, 0, Vec::new());
    b.com_casca(|me, _, _| {
        salvos.0 = me.salvar_caminhos(&ha);
        salvos.1 = me.salvar_caminhos(&ha);
        if let Some(id) = me.id_salvos() {
            let _ = me.motor.com_banco(|x| x.tirar_da_playlist(id, &ha[0]));
            salvos.2 = me.motor.com_banco(|x| x.faixas_da_playlist(id)).unwrap_or_default();
            let _ = me.motor.com_banco(|x| x.apagar_playlist(id));
        }
        me.recarregar_listas();
        me.ler_salvas();
    });
    if salvos != (ha.len(), 0, ha[1..].to_vec()) {
        return Err(format!("Salvos: {salvos:?}"));
    }
    b.ir(Tela::Inicio);
    Ok(None)
}
