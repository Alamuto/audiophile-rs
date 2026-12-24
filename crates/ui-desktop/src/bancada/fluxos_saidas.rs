//! "Converter o que falta" de uma saída extra, pela tela, com arquivos de verdade no perfil: a prévia conta certo,
//! a dúvida espera a pessoa, o que já estava na pasta sai igual, e mudar a capa refaz só o que o app gerou.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_pipeline::metadados::editor::{self, Campo, Edicao};
use engine::config::SaidaExtraCfg;
use engine::saidas::Situacao;

use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Tela};
use crate::telas::config::{AcaoConfig, Secao};
use crate::telas::esteira::AcaoEsteira;

/// Quatro segundos de silêncio, com título e (se houver) artista.
fn faixa(c: &Path, titulo: &str, artista: &str) -> Result<(), String> {
    let dados = 8_000u32 * 2 * 4;
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(36 + dados).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&[1, 0, 1, 0]);
    v.extend_from_slice(&8_000u32.to_le_bytes());
    v.extend_from_slice(&16_000u32.to_le_bytes());
    v.extend_from_slice(&[2, 0, 16, 0]);
    v.extend_from_slice(b"data");
    v.extend_from_slice(&dados.to_le_bytes());
    v.resize(v.len() + dados as usize, 0);
    std::fs::create_dir_all(c.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    std::fs::write(c, v).map_err(|e| e.to_string())?;
    let mut ed = Edicao::default();
    ed.campos.insert(Campo::Titulo, titulo.into());
    if !artista.is_empty() {
        ed.campos.insert(Campo::Artista, artista.into());
    }
    editor::aplicar(c, &ed).map(|_| ())
}

fn situacao(b: &mut Bancada) -> Situacao {
    let mut s = Situacao::default();
    b.com_casca(|me, _, _| s = me.motor.saidas_situacao().into_iter().next().unwrap_or_default());
    s
}

/// Desenha (e conta o segundo do relógio da tela) até `pronto`.
fn esperar(b: &mut Bancada, o_que: &str, pronto: impl Fn(&Situacao) -> bool) -> Result<(), String> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(30) {
        b.com_casca(|me, _, cx| {
            me.saidas_tique(cx);
        });
        b.quadros(2);
        if pronto(&situacao(b)) {
            // a contagem que a tela pediu acaba antes do próximo clique
            b.quadros(2);
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(format!("não chegou em “{o_que}”: {:?}", situacao(b)))
}

/// Clica no botão da linha e espera a lista ficar pronta.
fn abrir_previa(b: &mut Bancada, botao: &str) -> Result<(), String> {
    let onde = clicar_visivel(b, botao)?;
    let t = Instant::now();
    loop {
        b.quadros(2);
        let mut r = None;
        b.com_casca(|me, _, _| {
            r = me
                .saidas_ui
                .previa
                .as_ref()
                .and_then(|p| p.plano.as_ref().map(|p| p.as_ref().map(|_| ()).map_err(Clone::clone)));
        });
        match r {
            Some(r) => return r,
            None if t.elapsed() > Duration::from_secs(20) => {
                let mut tela = String::new();
                b.com_casca(|me, _, _| {
                    let p = me.saidas_ui.previa.is_some();
                    tela = format!("prévia aberta: {p}, diálogo: {}", me.dialogos.dialogo.is_some());
                });
                return Err(format!("a prévia não ficou pronta (clicou em {onde}; {tela})"));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn alheios(v: &[PathBuf]) -> BTreeMap<PathBuf, Vec<u8>> {
    v.iter()
        .map(|p| (p.clone(), std::fs::read(p).unwrap_or_default()))
        .collect()
}

pub fn faltam(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut raiz = PathBuf::new();
    let mut antes = None;
    b.com_casca(|me, _, _| {
        raiz = me.motor.locais().dados.join("bancada-saidas");
        antes = Some(me.motor.config());
    });
    let _ = std::fs::remove_dir_all(&raiz);
    let r = fazer(b, &raiz);
    b.com_casca(|me, w, cx| {
        if me.dialogos.dialogo.is_some() {
            me.executar(&app::Acao::Lista(crate::telas::playlists::AcaoLista::Fechar), w, cx);
        }
        me.saidas_ui.previa = None;
        // a seção seguinte abre no alto
        me.config.rolagem.set_offset(Default::default());
        if let Some(c) = antes {
            let _ = me.motor.mudar_config(|x| *x = engine::Config::clone(&c));
        }
        me.aviso = None;
        let _ = std::fs::remove_file(me.motor.locais().dados.join("saidas.json"));
        let _ = std::fs::remove_dir_all(me.motor.locais().dados.join("saidas"));
    });
    let _ = std::fs::remove_dir_all(&raiz);
    b.ir(Tela::Inicio);
    r.map(|()| None)
}

fn fazer(b: &mut Bancada, raiz: &Path) -> Result<(), String> {
    let (colecao, saida) = (raiz.join("colecao"), raiz.join("pen"));
    for i in 1..=6 {
        faixa(
            &colecao.join("Disco").join(format!("{i:02}.wav")),
            &format!("Canção {i}"),
            "Artista da Bancada",
        )?;
    }
    // o que a pessoa já tinha: a 2 solta na raiz, uma que pode ser a 3 (sem artista) e um arquivo no lugar da 4
    let meus = [
        saida.join("solta.wav"),
        saida.join("sem artista.wav"),
        saida.join("Disco").join("04.flac"),
    ];
    faixa(&meus[0], "Canção 2", "Artista da Bancada")?;
    faixa(&meus[1], "Canção 3", "")?;
    std::fs::create_dir_all(saida.join("Disco")).map_err(|e| e.to_string())?;
    std::fs::write(&meus[2], b"da pessoa").map_err(|e| e.to_string())?;
    let antes = alheios(&meus);

    b.com_casca(|me, w, cx| {
        me.motor.iniciar_saidas();
        me.saidas_ui.demo = None;
        let _ = me.motor.mudar_config(|c| {
            c.esteira.colecao = colecao.clone();
            c.esteira.saidas_extras = vec![SaidaExtraCfg {
                pasta: saida.clone(),
                formato: "flac".into(),
                ligada: true,
                ..Default::default()
            }];
        });
        me.executar(&app::Acao::Ir(Tela::Config), w, cx);
        me.executar(&app::Acao::Config(AcaoConfig::Secao(Secao::Esteira)), w, cx);
    });
    let conta = |tem, faltam, duvidas, refazer| {
        move |s: &Situacao| {
            s.andamento.is_none()
                && !s.na_fila
                && s.contagem
                    .as_ref()
                    .is_some_and(|c| (c.tem, c.faltam, c.duvidas, c.refazer) == (tem, faltam, duvidas, refazer))
        }
    };
    esperar(b, "2 de 6, faltam 3, 1 dúvida", conta(2, 3, 1, 0))?;

    abrir_previa(b, "saida_converter_0")?;
    // a dúvida vem primeiro; sem resposta ela não iria
    clicar_visivel(b, "saida_conv-0")?;
    b.quadros(2);
    clicar_visivel(b, "dlg_ok")?;
    esperar(b, "tudo convertido", conta(6, 0, 0, 0))?;
    for i in [1, 3, 5, 6] {
        let p = saida.join("Disco").join(format!("{i:02}.flac"));
        if std::fs::read(&p).map_or(true, |v| !v.starts_with(b"fLaC")) {
            return Err(format!("faltou converter {i:02}.flac"));
        }
    }
    if saida.join("Disco").join("02.flac").exists() {
        return Err("repetiu a que a pessoa já tinha solta".into());
    }

    // outra capa: só as quatro que o app gerou
    b.com_casca(|me, w, cx| me.executar(&app::Acao::Esteira(AcaoEsteira::CapaSaida(0, 600)), w, cx));
    esperar(b, "4 para refazer", conta(6, 0, 0, 4))?;
    abrir_previa(b, "saida_refazer_0")?;
    clicar_visivel(b, "dlg_ok")?;
    esperar(b, "refeitas", conta(6, 0, 0, 0))?;

    clicar_visivel(b, "emdia_saida_0")?;
    b.quadros(2);
    let mut ligou = false;
    b.com_casca(|me, _, _| ligou = me.motor.config().esteira.saidas_extras[0].manter_em_dia);
    if !ligou {
        return Err("“Manter em dia” não ligou".into());
    }
    if antes != alheios(&meus) {
        return Err("um arquivo da pessoa mudou".into());
    }
    Ok(())
}
