//! Ouvir um trecho em Repetidas e no Verificador: a fila volta igual em todo fim (parar, trocar, sair da tela, arquivo
//! ruim, acabar sozinho), e nada do trecho vai para o histórico nem para a sessão gravada.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use core_audio::fila::{Item, Repetir};
use core_audio::player::Estado;

use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Casca, Tela};
use crate::telas::verificador::AcaoVerificador;

/// `s` segundos de um tom, em WAV.
pub(super) fn tom(c: &Path, s: u32) -> Result<(), String> {
    let n = 44_100 * s;
    let mut v = Vec::with_capacity(44 + n as usize * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + n * 2).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&44_100u32.to_le_bytes());
    v.extend_from_slice(&88_200u32.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(n * 2).to_le_bytes());
    for i in 0..n {
        let x = (i as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin();
        v.extend_from_slice(&((x * 8000.0) as i16).to_le_bytes());
    }
    std::fs::create_dir_all(c.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    std::fs::write(c, v).map_err(|e| e.to_string())
}

/// Desenha até `pronto` valer (o som anda no tempo de verdade).
pub(super) fn ate(b: &mut Bancada, oque: &str, mut pronto: impl FnMut(&mut Casca) -> bool) -> Result<(), String> {
    let t = Instant::now();
    loop {
        b.quadro();
        let mut sim = false;
        b.com_casca(|me, _, _| sim = pronto(me));
        if sim {
            return Ok(());
        }
        if t.elapsed() > Duration::from_secs(20) {
            let mut e = String::new();
            b.com_casca(|me, _, _| {
                e = format!(
                    "{:?}, aviso {:?}",
                    me.player.instantaneo(),
                    me.aviso.as_ref().map(|a| &a.texto)
                );
            });
            return Err(format!("não chegou a: {oque} ({e})"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// O que o trecho não pode mudar.
#[derive(Debug, Clone, PartialEq)]
struct Fila {
    itens: Vec<Item>,
    pos: Option<usize>,
    repetir: Repetir,
    aleatorio: bool,
}

fn fila(b: &mut Bancada) -> (Fila, Estado, f64) {
    let mut r = None;
    b.com_casca(|me, _, _| {
        let (itens, pos) = me.player.fila();
        let i = me.player.instantaneo();
        r = Some((
            Fila {
                itens,
                pos,
                repetir: i.repetir,
                aleatorio: i.aleatorio,
            },
            i.estado,
            i.posicao,
        ));
    });
    r.expect("a casca respondeu")
}

/// A fila está igual, no estado certo, e perto do segundo em que estava.
fn conferir(b: &mut Bancada, quando: &str, antes: &(Fila, Estado, f64), estado: Estado) -> Result<(), String> {
    conferir_desde(b, quando, antes, estado, None)
}

/// `livre`: quando `antes` foi lido, se de lá para cá a fila pôde tocar o tempo todo (o trecho nem começou).
fn conferir_desde(
    b: &mut Bancada,
    quando: &str,
    antes: &(Fila, Estado, f64),
    estado: Estado,
    livre: Option<std::time::Instant>,
) -> Result<(), String> {
    let agora = fila(b);
    if agora.0 != antes.0 {
        return Err(format!(
            "{quando}: a fila mudou\nantes {:?}\nagora {:?}",
            antes.0, agora.0
        ));
    }
    if agora.1 != estado {
        return Err(format!("{quando}: esperava {estado:?}, está {:?}", agora.1));
    }
    let andou = agora.2 - antes.2;
    // tocando, a música anda junto com o relógio: num PC lento, os quadros entre as duas leituras levam segundos
    let teto = match (estado, livre) {
        (Estado::Tocando, Some(desde)) => desde.elapsed().as_secs_f64() + 0.5,
        _ => 1.5,
    };
    if !(-0.1..teto).contains(&andou) {
        return Err(format!(
            "{quando}: a música estava em {:.2} s e foi a {:.2} s",
            antes.2, agora.2
        ));
    }
    Ok(())
}

fn no_ar(me: &Casca, c: &Path) -> bool {
    me.trecho.de(c).is_some_and(|x| x.falta.is_some() && x.feito > 0.0)
}

/// Põe três faixas tocando, com repetir e aleatório.
fn tocar_fila(b: &mut Bancada, faixas: &[PathBuf]) -> Result<(), String> {
    b.com_casca(|me, _, _| {
        let itens = faixas.iter().map(Item::arquivo).collect();
        me.player.definir_repetir(Repetir::Tudo);
        me.player.tocar_fila(itens, 1);
        me.player.definir_aleatorio(true);
    });
    ate(b, "a fila tocando", |me| {
        let i = me.player.instantaneo();
        i.estado == Estado::Tocando && i.posicao > 0.2
    })
}

fn arrumar(b: &mut Bancada) {
    b.com_casca(|me, _, _| {
        me.parar_trecho(false);
        me.player.definir_aleatorio(false);
        me.player.definir_repetir(Repetir::Desligado);
        me.player.limpar_fila();
        me.aviso = None;
    });
}

pub fn repetidas(b: &mut Bancada) -> Result<Option<String>, String> {
    super::fluxos_repetidas::com_mundo(b, |b, pasta| {
        let r = fazer_repetidas(b, pasta);
        arrumar(b);
        r
    })
}

fn fazer_repetidas(b: &mut Bancada, pasta: &Path) -> Result<(), String> {
    let faixa = |album: &str, n: usize| pasta.join(album).join(format!("{:02} Repetida {:02}.wav", n + 1, n));
    let (um, dois) = (faixa("Disco", 0), faixa("Coletânea", 0));
    let curta = faixa("Disco", 1);
    let da_fila: Vec<PathBuf> = (5..8).map(|n| faixa("Disco", n)).collect();
    tom(&um, 40)?;
    tom(&dois, 40)?;
    tom(&curta, 2)?;
    for c in &da_fila {
        tom(c, 60)?;
    }
    let mut ids = Vec::new();
    b.com_casca(|me, _, _| {
        let id = |c: &Path| {
            let c = c.to_string_lossy();
            let f = me.colecao.as_ref()?.faixas.iter().find(|f| f.caminho == c)?;
            Some(f.id)
        };
        ids = [&um, &dois, &curta].into_iter().filter_map(|c| id(c)).collect();
    });
    let [id1, id2, id3] = ids[..] else {
        return Err("as repetidas não estão na coleção".into());
    };
    let botao = |id: i64| format!("rep_tocar-{id}");

    tocar_fila(b, &da_fila)?;
    let antes = fila(b);
    clicar_visivel(b, &botao(id1))?;
    ate(b, "o trecho da primeira cópia", |me| no_ar(me, &um))?;
    let antes = (antes.0, antes.1, fila(b).2);
    conferir(b, "com o trecho tocando", &antes, Estado::Pausado)?;

    // o app fechado agora guarda a fila de verdade
    let mut guardada = Vec::new();
    b.com_casca(|me, _, _| {
        me.salvar();
        guardada = crate::sessao::Sessao::ler(&me.motor.locais().dados).itens;
    });
    if guardada.len() != 3 || guardada.iter().any(|(_, c)| *c == um.to_string_lossy()) {
        return Err(format!("a sessão gravada no meio do trecho: {guardada:?}"));
    }

    // troca na hora, ida e volta
    for (id, c, outra) in [(id2, &dois, &um), (id1, &um, &dois), (id2, &dois, &um)] {
        clicar_visivel(b, &botao(id))?;
        ate(b, "a outra cópia", |me| no_ar(me, c) && me.trecho.de(outra).is_none())?;
        conferir(b, "ao trocar de cópia", &antes, Estado::Pausado)?;
    }
    clicar_visivel(b, &botao(id2))?;
    b.quadro();
    conferir(b, "ao parar", &antes, Estado::Tocando)?;

    // sair da tela
    clicar_visivel(b, &botao(id1))?;
    ate(b, "o trecho de novo", |me| no_ar(me, &um))?;
    let antes = (antes.0, antes.1, fila(b).2);
    b.ir(Tela::Inicio);
    conferir(b, "ao sair da tela", &antes, Estado::Tocando)?;

    // pausada antes, pausada depois; a curta acaba sozinha
    b.com_casca(|me, _, _| me.player.pausar());
    b.ir(Tela::Repetidas);
    let antes = fila(b);
    clicar_visivel(b, &botao(id3))?;
    ate(b, "o trecho curto", |me| no_ar(me, &curta))?;
    ate(b, "o fim do trecho curto", |me| me.trecho.de(&curta).is_none())?;
    conferir(b, "no fim do trecho", &antes, Estado::Pausado)?;

    // estragado e sumido: aviso, e a fila volta
    b.com_casca(|me, _, _| me.player.tocar());
    std::fs::write(&um, b"isto nao e musica").map_err(|e| e.to_string())?;
    std::fs::remove_file(&dois).map_err(|e| e.to_string())?;
    for (id, c) in [(id1, &um), (id2, &dois)] {
        b.com_casca(|me, _, _| me.aviso = None);
        let desde = std::time::Instant::now();
        let antes = fila(b);
        clicar_visivel(b, &botao(id))?;
        ate(b, "o aviso do arquivo ruim", |me| {
            me.aviso.is_some() && me.trecho.de(c).is_none()
        })?;
        conferir_desde(b, "com o arquivo ruim", &antes, Estado::Tocando, Some(desde))?;
    }

    // tocar outra coisa de verdade ganha do trecho
    clicar_visivel(b, &botao(id3))?;
    b.com_casca(|me, _, _| me.player.tocar_fila(vec![Item::arquivo(&da_fila[2])], 0));
    ate(b, "a escolha do usuário", |me| {
        me.trecho.de(&curta).is_none() && me.player.instantaneo().estado == Estado::Tocando
    })?;
    b.quadros(10);
    if fila(b).0.itens.len() != 1 {
        return Err("a fila que a pessoa escolheu durante o trecho não ficou".into());
    }

    let mut contadas = Vec::new();
    b.com_casca(|me, _, _| {
        let h = me.motor.com_banco(|x| x.historico(1000)).unwrap_or_default();
        contadas = h.into_iter().map(|r| PathBuf::from(r.caminho)).collect();
    });
    if contadas.iter().any(|c| [&um, &dois, &curta].contains(&c)) {
        return Err("o trecho entrou no histórico".into());
    }
    Ok(())
}

pub fn verificador(b: &mut Bancada) -> Result<Option<String>, String> {
    let mut pasta = PathBuf::new();
    b.com_casca(|me, _, _| pasta = me.motor.locais().dados.join("bancada-trecho"));
    let _ = std::fs::remove_dir_all(&pasta);
    let r = fazer_verificador(b, &pasta);
    arrumar(b);
    b.com_casca(|me, _, _| me.verificador = Default::default());
    b.ir(Tela::Inicio);
    let _ = std::fs::remove_dir_all(&pasta);
    r.map(|()| None)
}

/// Arquivos soltos, fora da coleção: tocam aqui mesmo.
fn fazer_verificador(b: &mut Bancada, pasta: &Path) -> Result<(), String> {
    let (boa, outra, ruim) = (
        pasta.join("1 boa.wav"),
        pasta.join("2 outra.wav"),
        pasta.join("3 ruim.wav"),
    );
    let da_fila: Vec<PathBuf> = (0..3).map(|n| pasta.join("fila").join(format!("{n}.wav"))).collect();
    tom(&boa, 40)?;
    tom(&outra, 40)?;
    std::fs::write(&ruim, b"isto nao e musica").map_err(|e| e.to_string())?;
    for c in &da_fila {
        tom(c, 60)?;
    }
    let abrir = |b: &mut Bancada, c: &Path| {
        let v = vec![c.to_path_buf()];
        b.com_casca(|me, w, cx| {
            me.verificador = Default::default();
            me.executar(&app::Acao::Verificador(AcaoVerificador::Abrir(v)), w, cx);
        });
        ate(b, "o arquivo conferido", |me| {
            me.tela == Tela::Verificador
                && me.verificador.aberto().is_some_and(|i| {
                    let x = &me.verificador.lista()[i];
                    x.caminho == c && x.resultado.is_some()
                })
        })
    };
    tocar_fila(b, &da_fila)?;
    abrir(b, &boa)?;
    let antes = fila(b);
    clicar_visivel(b, "verif_ouvir")?;
    ate(b, "o trecho do arquivo solto", |me| no_ar(me, &boa))?;
    conferir(b, "com o trecho tocando", &antes, Estado::Pausado)?;
    clicar_visivel(b, "verif_ouvir")?;
    b.quadro();
    conferir(b, "ao parar", &antes, Estado::Tocando)?;

    // outro arquivo aberto: o trecho do anterior para
    clicar_visivel(b, "verif_ouvir")?;
    ate(b, "o trecho de novo", |me| no_ar(me, &boa))?;
    let antes = fila(b);
    abrir(b, &outra)?;
    let mut parou = false;
    b.com_casca(|me, _, _| parou = me.trecho.de(&boa).is_none());
    let agora = fila(b);
    if !parou || agora.0 != antes.0 || agora.1 != Estado::Tocando {
        return Err(format!("ao abrir outro arquivo: parou {parou}, fila {agora:?}"));
    }

    abrir(b, &ruim)?;
    b.com_casca(|me, _, _| me.aviso = None);
    let desde = std::time::Instant::now();
    let antes = fila(b);
    clicar_visivel(b, "verif_ouvir")?;
    ate(b, "o aviso do arquivo ruim", |me| {
        me.aviso.is_some() && me.trecho.de(&ruim).is_none()
    })?;
    conferir_desde(b, "com o arquivo ruim", &antes, Estado::Tocando, Some(desde))
}
