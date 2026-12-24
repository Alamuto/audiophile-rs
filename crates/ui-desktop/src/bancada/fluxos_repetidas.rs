//! Os fluxos da tela Repetidas, com arquivos de verdade no perfil: escolher é um clique sem pergunta (muitos
//! seguidos, sem esperar), desfazer devolve tudo, a ação em massa pergunta uma vez, e o teclado basta.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Acao;
use super::fluxos::clicar_visivel;
use super::sem_janela::Bancada;
use crate::app::{self, Tela};
use crate::telas::repetidas::AcaoRepetidas;

const GRUPOS: usize = 14;
const LISTA: &str = "Repetidas (bancada)";

/// Tudo o que o "Desfazer" tem de devolver: os arquivos, as avaliações e a playlist.
#[derive(Debug, PartialEq)]
struct Retrato {
    arquivos: BTreeMap<PathBuf, u64>,
    avaliacoes: Vec<core_store::AvaliacaoSalva>,
    playlist: Vec<String>,
    faixas: Vec<(i64, String)>,
}

fn arquivos(d: &Path, v: &mut BTreeMap<PathBuf, u64>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            arquivos(&p, v);
        } else {
            v.insert(p, e.metadata().map_or(0, |m| m.len()));
        }
    }
}

fn retrato(b: &mut Bancada, pasta: &Path) -> Retrato {
    let mut a = BTreeMap::new();
    arquivos(pasta, &mut a);
    let mut r = Retrato {
        arquivos: a,
        avaliacoes: Vec::new(),
        playlist: Vec::new(),
        faixas: Vec::new(),
    };
    let raiz = pasta.to_string_lossy().into_owned();
    b.com_casca(|me, _, _| {
        let _ = me.motor.com_banco(|x| {
            r.avaliacoes = x.avaliacoes()?;
            r.avaliacoes.retain(|a| a.caminho.starts_with(&raiz));
            if let Some(p) = x.playlists()?.into_iter().find(|p| p.nome == LISTA) {
                r.playlist = x.faixas_da_playlist(p.id)?;
            }
            Ok(())
        });
        if let Ok(c) = me.motor.colecao() {
            r.faixas = c
                .faixas
                .iter()
                .filter(|f| f.caminho.starts_with(&raiz))
                .map(|f| (f.id, f.caminho.clone()))
                .collect();
            r.faixas.sort();
        }
    });
    r
}

/// Põe `GRUPOS` músicas repetidas (duas ou três versões) no perfil e abre a tela só com elas.
fn preparar(b: &mut Bancada) -> Result<PathBuf, String> {
    let mut pasta = PathBuf::new();
    b.com_casca(|me, _, _| pasta = me.motor.locais().dados.join("bancada-repetidas").join("musica"));
    limpar(b, &pasta);
    let mut faixas = Vec::new();
    for g in 0..GRUPOS {
        for (n, album) in ["Disco", "Coletânea", "Ao Vivo"].iter().take(2 + g % 2).enumerate() {
            let c = pasta.join(album).join(format!("{:02} Repetida {g:02}.wav", g + 1));
            super::fluxos_verif::wav(&c).map_err(|e| e.to_string())?;
            let tamanho = std::fs::metadata(&c).map_or(0, |m| m.len());
            faixas.push(core_store::Faixa {
                caminho: c.to_string_lossy().into_owned(),
                nome_arquivo: c.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                tamanho,
                titulo: format!("Repetida {g:02}"),
                artistas: ";Artista Repetido;".into(),
                album: (*album).into(),
                chave_album: format!(";{album};;artista repetido;"),
                formato: "wav".into(),
                duracao_ms: 25_000,
                taxa: 44_100,
                bits: if n == 1 { 24 } else { 16 },
                leitura_ok: true,
                ..Default::default()
            });
        }
    }
    std::fs::write(pasta.join("Ao Vivo").join("cover.jpg"), b"capa").map_err(|e| e.to_string())?;
    let mut r = Ok(());
    b.com_casca(|me, w, cx| {
        r = me
            .motor
            .mudar_config(|c| c.biblioteca.pastas.push(pasta.clone()))
            .and_then(|()| {
                me.motor.com_banco(|x| {
                    let id = x.adicionar_pasta(&pasta.to_string_lossy())?;
                    x.gravar_faixas(id, &faixas)?;
                    let c = |i: usize| faixas[i].caminho.clone();
                    // 16 bits com nota e na playlist: ficar com a de 24 bits leva tudo para ela
                    x.definir_nota(&[c(0)], 5)?;
                    x.definir_amada(&[c(2)], true)?;
                    let p = x.criar_playlist(LISTA, None, "")?;
                    x.definir_faixas_da_playlist(p, &[c(2), c(0), c(3)])
                })
            })
            .map_err(|e| e.to_string());
        me.repetidas_ui = Default::default();
        me.repetidas_ui.so_de = Some(pasta.to_string_lossy().into_owned());
        me.carregar_colecao(cx);
        me.executar(&app::Acao::Ir(Tela::Repetidas), w, cx);
        if me.dialogos.dialogo.is_some() {
            me.executar(&app::Acao::Lista(crate::telas::playlists::AcaoLista::Fechar), w, cx);
        }
    });
    r?;
    // a coleção relê ao fundo
    let mut n = 0;
    for _ in 0..200 {
        b.quadro();
        n = abertos(b).len();
        if n == GRUPOS {
            break;
        }
    }
    if n != GRUPOS {
        return Err(format!("esperava {GRUPOS} grupos, há {n}"));
    }
    Ok(pasta)
}

fn limpar(b: &mut Bancada, pasta: &Path) {
    b.com_casca(|me, _, _| {
        let raiz = pasta.to_string_lossy().into_owned();
        let _ = me.motor.mudar_config(|c| c.biblioteca.pastas.retain(|p| p != pasta));
        let _ = me.motor.com_banco(|x| {
            for p in x.pastas()?.into_iter().filter(|p| p.caminho == raiz) {
                x.remover_pasta(p.id)?;
            }
            for p in x.playlists()?.into_iter().filter(|p| p.nome == LISTA) {
                x.apagar_playlist(p.id)?;
            }
            Ok(())
        });
        let _ = std::fs::remove_file(me.motor.locais().dados.join("repetidas.json"));
        me.repetidas_ui = Default::default();
        me.aviso = None;
    });
    if let Some(d) = pasta.parent().filter(|d| d.ends_with("bancada-repetidas")) {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// (chave do grupo, id da sugerida) de cada grupo em aberto, na ordem da tela.
fn abertos(b: &mut Bancada) -> Vec<(i64, i64)> {
    let mut v = Vec::new();
    b.com_casca(|me, _, _| {
        v = me
            .repetidas()
            .unwrap_or_default()
            .iter()
            .map(|g| (g.chave(), g.sugerida))
            .collect();
    });
    v
}

fn sem_dialogo(b: &mut Bancada, quando: &str) -> Result<(), String> {
    let mut aberto = false;
    b.com_casca(|me, _, _| aberto = me.dialogos.dialogo.is_some() && !me.dialogos.dialogo_fechando);
    if aberto {
        return Err(format!("abriu um diálogo {quando}"));
    }
    Ok(())
}

/// Desenha até a fila esvaziar.
fn esperar(b: &mut Bancada) -> Result<(), String> {
    for _ in 0..400 {
        b.quadro();
        let mut falta = 1;
        b.com_casca(|me, _, _| falta = me.repetidas_ui.na_fila() + usize::from(me.repetidas_ui.lote.is_some()));
        if falta == 0 {
            return Ok(());
        }
    }
    Err("a fila das repetidas não terminou".into())
}

/// Depois de desfazer: a fila vazia e a coleção relida (um grupo só volta à lista com as faixas dele de volta na
/// coleção, 0,8 s de relógio de verdade depois da última escolha).
fn assentar(b: &mut Bancada) -> Result<(), String> {
    esperar(b)?;
    let ate = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < ate {
        b.quadro();
        let mut falta = true;
        b.com_casca(|me, _, _| falta = me.repetidas_ui.vai_reler() || me.carregando);
        if !falta {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Err("a coleção não foi relida depois de desfazer".into())
}

fn iguais(antes: &Retrato, agora: &Retrato) -> Result<(), String> {
    if antes == agora {
        return Ok(());
    }
    Err(format!(
        "o Desfazer não devolveu tudo:\nantes {antes:#?}\nagora {agora:#?}"
    ))
}

pub(super) fn com_mundo(
    b: &mut Bancada,
    fazer: impl FnOnce(&mut Bancada, &Path) -> Result<(), String>,
) -> Result<Option<String>, String> {
    // sem lugar no banco não dá nem para pôr as repetidas nele
    if std::env::var("AUDIOPHILE_BANCADA_DISCO").as_deref() == Ok("cheio") {
        return Ok(Some("as repetidas do fluxo não cabem no banco cheio".into()));
    }
    let pasta = preparar(b)?;
    let r = fazer(b, &pasta);
    limpar(b, &pasta);
    b.com_casca(|me, _, cx| me.carregar_colecao(cx));
    b.ir(Tela::Inicio);
    r.map(|()| None)
}

/// Doze grupos resolvidos em cliques seguidos, sem esperar o anterior e sem nenhum diálogo; a lista não anda
/// debaixo do mouse; desfazer pelo cartão e por Ctrl Z devolve tudo.
pub fn fila(b: &mut Bancada) -> Result<Option<String>, String> {
    com_mundo(b, |b, pasta| {
        let antes = retrato(b, pasta);
        let v = abertos(b);
        for (n, (_, fica)) in v.iter().take(12).enumerate() {
            // o de baixo não pode mudar de lugar com o clique
            let vizinho = v.get(n + 1).map(|(_, id)| format!("rep_ficar-{id}"));
            clicar_visivel(b, &format!("rep_ficar-{fica}"))?;
            sem_dialogo(b, "ao escolher uma versão")?;
            if let Some(z) = &vizinho {
                let y = b.arvore().achar(z)?.area[1];
                b.quadros(3);
                let y2 = b.arvore().achar(z)?.area[1];
                if (y - y2).abs() > 1.0 {
                    return Err(format!("a lista andou {} px debaixo do mouse", y2 - y));
                }
            }
        }
        if abertos(b).len() != GRUPOS - 12 {
            return Err("os grupos escolhidos deviam sair da lista na hora".into());
        }
        esperar(b)?;
        let depois = retrato(b, pasta);
        if depois.faixas.len() != antes.faixas.len() - (12 + 6) {
            return Err(format!("sobraram {} faixas", depois.faixas.len()));
        }
        if depois
            .playlist
            .iter()
            .any(|c| !depois.arquivos.contains_key(Path::new(c)))
        {
            return Err("a playlist aponta para um arquivo que saiu".into());
        }
        // o aviso traz o Desfazer da última; o resto por Ctrl Z
        clicar_visivel(b, "aviso_desfazer")?;
        assentar(b)?;
        if abertos(b).len() != GRUPOS - 11 {
            return Err("o Desfazer do aviso devia devolver um grupo".into());
        }
        for _ in 0..11 {
            b.acao(&Acao::Teclas {
                teclas: "ctrl-z".into(),
            })?;
        }
        assentar(b)?;
        sem_dialogo(b, "ao desfazer")?;
        if abertos(b) != v {
            return Err("desfazer tudo devia devolver os grupos na mesma ordem".into());
        }
        iguais(&antes, &retrato(b, pasta))
    })
}

/// "Ficar com as sugeridas" pergunta uma vez, resolve todos e volta inteiro com um "Desfazer".
pub fn lote(b: &mut Bancada) -> Result<Option<String>, String> {
    com_mundo(b, |b, pasta| {
        let antes = retrato(b, pasta);
        clicar_visivel(b, "rep_sugeridas")?;
        b.quadros(2);
        let mut texto = String::new();
        b.com_casca(|me, _, _| {
            if let Some(crate::dialogos::Dialogo::Fazer { titulo, texto: t, .. }) = &me.dialogos.dialogo {
                texto = format!("{titulo} {t}");
            }
        });
        if !texto.contains(&GRUPOS.to_string()) || !texto.contains(&(GRUPOS + GRUPOS / 2).to_string()) {
            return Err(format!("a pergunta devia dizer quantas músicas e arquivos: “{texto}”"));
        }
        b.acao(&Acao::Teclas { teclas: "enter".into() })?;
        esperar(b)?;
        sem_dialogo(b, "depois da confirmação do lote")?;
        let depois = retrato(b, pasta);
        if !abertos(b).is_empty() || depois.faixas.len() != GRUPOS {
            return Err(format!(
                "o lote devia deixar {GRUPOS} faixas, há {}",
                depois.faixas.len()
            ));
        }
        // fica sempre a de 24 bits
        if depois.faixas.iter().any(|(_, c)| !c.contains("Colet")) {
            return Err("o lote devia ficar com a de melhor qualidade".into());
        }
        clicar_visivel(b, "aviso_desfazer")?;
        esperar(b)?;
        iguais(&antes, &retrato(b, pasta))
    })
}

/// Só com o teclado: ↓ entra na lista, Enter resolve e segue para o próximo, I ignora, Ctrl Z desfaz.
pub fn teclado(b: &mut Bancada) -> Result<Option<String>, String> {
    com_mundo(b, |b, pasta| {
        let antes = retrato(b, pasta);
        let tecla = |b: &mut Bancada, t: &str| b.acao(&Acao::Teclas { teclas: t.into() });
        let v = abertos(b);
        tecla(b, "down")?;
        for _ in 0..4 {
            tecla(b, "enter")?;
            sem_dialogo(b, "ao resolver pelo teclado")?;
        }
        tecla(b, "i")?;
        tecla(b, "right")?;
        tecla(b, "1")?;
        esperar(b)?;
        let agora = abertos(b);
        if agora != v[6..] {
            return Err(format!(
                "deviam sobrar os últimos {}, sobraram {}",
                v.len() - 6,
                agora.len()
            ));
        }
        // o ignorado aparece no filtro dele
        b.com_casca(|me, w, cx| me.executar(&app::Acao::Repetidas(AcaoRepetidas::Filtro(3)), w, cx));
        if abertos(b).iter().map(|x| x.0).collect::<Vec<_>>() != [v[4].0] {
            return Err("o grupo ignorado devia estar em Ignoradas".into());
        }
        b.com_casca(|me, w, cx| me.executar(&app::Acao::Repetidas(AcaoRepetidas::Filtro(0)), w, cx));
        for _ in 0..6 {
            tecla(b, "ctrl-z")?;
        }
        assentar(b)?;
        let agora = abertos(b);
        if agora != v {
            return Err(format!(
                "desfazer devia devolver os grupos na mesma ordem:\nantes {v:?}\nagora {agora:?}"
            ));
        }
        iguais(&antes, &retrato(b, pasta))
    })
}
