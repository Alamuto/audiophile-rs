//! A coleção no Verificador, pela tela e com arquivos de verdade: do atalho das Configurações ao resultado guardado,
//! sem conferir de novo ao reabrir, e com o FLAC falso valendo menos no resto do app.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Casca, Tela};
use crate::telas::config::{AcaoConfig, Secao};
use crate::telas::verificador::{Filtro, Modo};

/// (nome, até onde o som vai, em Hz)
const FAIXAS: &[(&str, Option<f32>)] = &[
    ("01 Inteira", None),
    ("02 De um MP3 antigo", Some(16_000.0)),
    ("03 Outra inteira", None),
    ("04 Na dúvida", Some(20_100.0)),
    ("05 De outro MP3", Some(16_000.0)),
];

/// Quatro segundos de chiado, cortado acima de `corte` como um conversor com perdas corta.
fn chiado(c: &Path, corte: Option<f32>, semente: u32) -> std::io::Result<()> {
    const TAXA: u32 = 44_100;
    const MEIO: i32 = 100;
    let mut x = semente | 1;
    let mut cru: Vec<f32> = (0..TAXA * 4)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32 / u32::MAX as f32 - 0.5) * 0.8
        })
        .collect();
    if let Some(f) = corte {
        let w = 2.0 * std::f32::consts::PI * f / TAXA as f32;
        let filtro: Vec<f32> = (-MEIO..=MEIO)
            .map(|n| {
                let janela = 0.42
                    + 0.5 * (std::f32::consts::PI * n as f32 / MEIO as f32).cos()
                    + 0.08 * (2.0 * std::f32::consts::PI * n as f32 / MEIO as f32).cos();
                let s = if n == 0 {
                    w / std::f32::consts::PI
                } else {
                    (w * n as f32).sin() / (std::f32::consts::PI * n as f32)
                };
                s * janela
            })
            .collect();
        cru = cru
            .windows(filtro.len())
            .map(|v| v.iter().zip(&filtro).map(|(a, b)| a * b).sum())
            .collect();
    }
    let dados = cru.len() as u32 * 2;
    let mut v = b"RIFF".to_vec();
    v.extend((36 + dados).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend([1, 0, 1, 0]);
    v.extend(TAXA.to_le_bytes());
    v.extend((TAXA * 2).to_le_bytes());
    v.extend([2, 0, 16, 0]);
    v.extend(b"data");
    v.extend(dados.to_le_bytes());
    for s in cru {
        v.extend(((s.clamp(-1.0, 1.0) * 32_000.0) as i16).to_le_bytes());
    }
    std::fs::create_dir_all(c.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(c, v)
}

fn raiz(me: &Casca) -> PathBuf {
    me.motor.locais().dados.join("bancada-conferencia")
}

/// Põe a pasta na coleção, com as cinco faixas.
fn por(me: &mut Casca) -> Result<PathBuf, String> {
    let pasta = raiz(me);
    tirar(me, &pasta);
    let mut faixas = Vec::new();
    for (i, (nome, corte)) in FAIXAS.iter().enumerate() {
        let c = pasta.join(format!("{nome}.wav"));
        chiado(&c, *corte, 0x9E37_79B9 ^ (i as u32 + 1)).map_err(|e| e.to_string())?;
        faixas.push(core_store::Faixa {
            caminho: c.to_string_lossy().into_owned(),
            nome_arquivo: format!("{nome}.wav"),
            tamanho: std::fs::metadata(&c).map_or(0, |m| m.len()),
            titulo: (*nome).into(),
            artistas: ";Artista Conferido;".into(),
            album: "Conferir".into(),
            chave_album: ";conferir;;artista conferido;".into(),
            formato: "wav".into(),
            duracao_ms: 4_000,
            taxa: 44_100,
            bits: 16,
            leitura_ok: true,
            ..Default::default()
        });
    }
    me.motor
        .mudar_config(|c| c.biblioteca.pastas.push(pasta.clone()))
        .and_then(|()| {
            me.motor.com_banco(|x| {
                let id = x.adicionar_pasta(&pasta.to_string_lossy())?;
                x.gravar_faixas(id, &faixas)
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(pasta)
}

fn tirar(me: &mut Casca, pasta: &Path) {
    me.motor.conferencia_parar();
    let alvo = pasta.to_string_lossy().into_owned();
    let _ = me.motor.mudar_config(|c| c.biblioteca.pastas.retain(|p| p != pasta));
    let _ = me.motor.com_banco(|x| {
        for p in x.pastas()?.into_iter().filter(|p| p.caminho == alvo) {
            x.remover_pasta(p.id)?;
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(pasta);
}

/// Para as capturas: a conferência parada, com um FLAC falso aberto.
pub fn captura(me: &mut Casca, cx: &mut gpui_kit::Context<Casca>) {
    let Ok(pasta) = por(me) else { return };
    let nunca = std::sync::atomic::AtomicBool::new(false);
    for (nome, _) in FAIXAS.iter().skip(1) {
        me.motor
            .conferir_arquivo(&pasta.join(format!("{nome}.wav")), false, &nunca);
    }
    me.verificador = Default::default();
    me.tela = Tela::Verificador;
    me.verificador_contar(cx);
}

/// Para as capturas: um arquivo solto aberto, tocando um trecho.
pub fn captura_do_trecho(me: &mut Casca) {
    let Ok(pasta) = por(me) else { return };
    let caminho = pasta.join(format!("{}.wav", FAIXAS[1].0));
    let nunca = std::sync::atomic::AtomicBool::new(false);
    let resultado = me.motor.conferir_arquivo(&caminho, false, &nunca);
    me.trecho.demo(&caminho.to_string_lossy(), Tela::Verificador);
    me.verificador = Default::default();
    me.verificador.modo = Modo::Arquivos;
    me.verificador.itens = vec![crate::telas::verificador::Item { caminho, resultado }];
    me.verificador.sel = Some(0);
    // os botões ficam embaixo do espectro
    me.verificador.rolagem.scroll_to_bottom();
    me.tela = Tela::Verificador;
}

/// Espera (até 30 s, com quadros) `pronto` valer.
fn ate(b: &mut Bancada, oque: &str, mut pronto: impl FnMut(&mut Casca) -> bool) -> Result<(), String> {
    let t = Instant::now();
    loop {
        b.quadros(4);
        let mut sim = false;
        b.com_casca(|me, _, _| sim = pronto(me));
        if sim {
            return Ok(());
        }
        if t.elapsed() > Duration::from_secs(30) {
            return Err(format!("não chegou a: {oque}"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn colecao(b: &mut Bancada) -> Result<Option<String>, String> {
    if std::env::var("AUDIOPHILE_BANCADA_DISCO").as_deref() == Ok("cheio") {
        return Ok(Some("as faixas do fluxo não cabem no banco cheio".into()));
    }
    let mut pasta = Err(String::new());
    let mut novas = false;
    b.com_casca(|me, w, cx| {
        novas = me.motor.config().biblioteca.conferir_novas;
        pasta = por(me);
        me.verificador = Default::default();
        me.carregar_colecao(cx);
        me.executar(&app::Acao::Ir(Tela::Config), w, cx);
        me.executar(&app::Acao::Config(AcaoConfig::Secao(Secao::Colecao)), w, cx);
    });
    let pasta = pasta?;
    let r = fazer(b, &pasta);
    b.com_casca(|me, _, cx| {
        tirar(me, &pasta);
        let _ = me.motor.mudar_config(|c| c.biblioteca.conferir_novas = novas);
        me.verificador = Default::default();
        me.aviso = None;
        me.carregar_colecao(cx);
    });
    b.ir(Tela::Inicio);
    r.map(|()| None)
}

/// Quantas da pasta estão em cada filtro.
fn contas(me: &Casca, pasta: &Path) -> [usize; 3] {
    let v = &me.verificador;
    [Filtro::Falsos, Filtro::Suspeitos, Filtro::Bons].map(|f| {
        v.colecao
            .iter()
            .filter(|i| i.caminho.starts_with(pasta) && i.no_filtro(f))
            .count()
    })
}

fn fazer(b: &mut Bancada, pasta: &Path) -> Result<(), String> {
    let bytes = |p: &Path| std::fs::read(p).unwrap_or_default();
    let falso = pasta.join("02 De um MP3 antigo.wav");
    let antes = bytes(&falso);
    clicar_visivel(b, "cfg_verificador")?;
    b.quadros(4);
    let mut onde = None;
    b.com_casca(|me, _, _| onde = Some((me.tela, me.verificador.modo)));
    if onde != Some((Tela::Verificador, Modo::Colecao)) {
        return Err(format!("o atalho devia abrir a coleção no Verificador; abriu {onde:?}"));
    }
    ate(b, "a coleção contada", |me| {
        me.verificador.resumo.is_some_and(|r| r.total >= FAIXAS.len())
    })?;
    clicar_visivel(b, "verif_colecao")?;
    ate(b, "tudo conferido", |me| {
        me.motor.conferencia_andamento().is_none()
            && !me.motor.conferencia_esperando()
            && me.verificador.resumo.is_some_and(|r| r.conferidas == r.total)
    })?;
    let mut c = [0; 3];
    b.com_casca(|me, _, _| c = contas(me, pasta));
    if c != [2, 1, 0] {
        return Err(format!("esperava 2 FLAC falsos e 1 suspeito; achei {c:?}"));
    }

    // o resto do app sabe: o falso não conta mais como sem perdas
    ate(b, "a coleção relida com os falsos", |me| {
        me.colecao.as_ref().is_some_and(|c| {
            c.faixas
                .iter()
                .filter(|f| Path::new(&f.caminho).starts_with(pasta) && f.fonte_kbps > 0)
                .count()
                == 2
        })
    })?;

    // sem plugin e sem Soulseek: avisa, e nada fica "pedido"
    clicar_visivel(b, "verif_pedir_falsos")?;
    b.quadros(3);
    let mut estado = (0, false);
    b.com_casca(|me, _, _| estado = (me.verificador.pedidos.len(), me.aviso.is_some()));
    if estado != (0, true) {
        return Err(format!("sem de onde trazer, devia só avisar: {estado:?}"));
    }

    // "Está bom" e o Desfazer
    clicar_visivel(b, "verif_f_susp")?;
    ate(b, "o filtro dos suspeitos", |me| {
        me.verificador.filtro() == Filtro::Suspeitos
    })?;
    b.quadros(3);
    // a linha é achada pelo arquivo: a posição muda com a ordem em que a coleção foi lida
    let mut linha = None;
    b.com_casca(|me, _, _| {
        let v = &me.verificador;
        linha = v
            .visiveis()
            .into_iter()
            .find(|i| v.lista()[*i].caminho.starts_with(pasta));
    });
    let Some(linha) = linha else {
        return Err("o suspeito não está na lista filtrada".into());
    };
    clicar_visivel(b, &format!("verif_marca-{linha}"))?;
    b.quadros(3);
    clicar_visivel(b, "verif_bom_marcados")?;
    b.quadros(3);
    b.com_casca(|me, _, _| c = contas(me, pasta));
    if c != [2, 0, 1] {
        return Err(format!("“Estão bons” devia tirar o suspeito da lista; ficou {c:?}"));
    }
    clicar_visivel(b, "aviso_desfazer")?;
    b.quadros(3);
    b.com_casca(|me, _, _| c = contas(me, pasta));
    if c != [2, 1, 0] {
        return Err(format!("Desfazer devia trazer o suspeito de volta; ficou {c:?}"));
    }

    // fechar e abrir: está tudo guardado, e nada é conferido de novo
    b.com_casca(|me, _, _| me.verificador = Default::default());
    ate(b, "o guardado de volta", |me| {
        me.verificador.resumo.is_some_and(|r| r.conferidas == r.total)
    })?;
    let mut andou = false;
    b.com_casca(|me, _, _| {
        andou = me.motor.conferencia_andamento().is_some();
        c = contas(me, pasta);
    });
    if andou || c != [2, 1, 0] {
        return Err(format!("reabrir devia só mostrar o guardado (andando: {andou}, {c:?})"));
    }
    if bytes(&falso) != antes {
        return Err("conferir mudou o arquivo da pessoa".into());
    }

    clicar_visivel(b, "verif_novas")?;
    b.quadros(2);
    let mut ligou = false;
    b.com_casca(|me, _, _| ligou = me.motor.config().biblioteca.conferir_novas);
    if !ligou {
        return Err("“Conferir as novas sozinho” não ligou".into());
    }
    b.com_casca(|me, _, _| drop(me.motor.conferencia_novas(false)));
    Ok(())
}
