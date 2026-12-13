//! Dopamine "Busca": uso das faixas (e o backup das notas), pastas, faixas tiradas da coleção, playlists,
//! a fila e as ~100 configurações do `config.json`, uma a uma.
//!
//! Configuração: o valor do Dopamine só entra onde o app novo ainda está no padrão; se o usuário já
//! escolheu outra coisa aqui, fica a escolha dele (o relatório diz qual ficou).

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::path::{Path, PathBuf};

use core_store::migracao::UsoImportado;
use serde_json::Value;

use super::{Alvo, Estado, Relatorio};
use crate::config::Config;

const O: &str = "dopamine";

/// Ticks do .NET (100 ns desde 01/01/0001) para segundos Unix.
pub fn ticks_para_unix(t: i64) -> i64 {
    if t <= 621_355_968_000_000_000 {
        return 0;
    }
    (t - 621_355_968_000_000_000) / 10_000_000
}

fn abrir(dir: &Path) -> Option<rusqlite::Connection> {
    rusqlite::Connection::open_with_flags(
        dir.join("Dopamine.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
}

pub fn resumo(dir: &Path) -> String {
    let Some(c) = abrir(dir) else {
        return i18n::tr!("banco ilegível").into();
    };
    let q = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
    let faixas = q("SELECT COUNT(*) FROM Track");
    let uso = q(
        "SELECT COUNT(*) FROM Track WHERE COALESCE(NewRating,0) > 0 OR COALESCE(Rating,0) > 0 OR Love > 0
         OR PlayCount > 0 OR SkipCount > 0",
    );
    i18n::trf!("{faixas} faixas, {uso} com uso", faixas = faixas, uso = uso)
}

/// Nota do Dopamine para estrelas: `NewRating` vai de 0 a 10 (meias estrelas); o `Rating` antigo de 0 a 5.
fn estrelas(nova: i64, antiga: i64) -> u32 {
    if nova > 0 {
        ((nova + 1) / 2).clamp(0, 5) as u32
    } else {
        antiga.clamp(0, 5) as u32
    }
}

pub fn importar(dir: &Path, musica: Option<&Path>, a: &mut Alvo<'_>) {
    let Some(c) = abrir(dir) else {
        a.rel.item(
            O,
            "Banco",
            "Dopamine.db",
            Estado::Falhou,
            i18n::tr!("não deu para abrir o banco"),
        );
        return;
    };
    uso(&c, musica, a);
    pastas(&c, a);
    removidas(&c, a);
    fila(&c, a);
    playlists(musica, a);
    match std::fs::read(dir.join("config.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Map<String, Value>>(&b).ok())
    {
        Some(cfg) => configuracoes(&cfg, a),
        None => a.rel.item(
            O,
            "Configurações",
            "config.json",
            Estado::Falhou,
            i18n::tr!("arquivo ausente ou ilegível"),
        ),
    }
    if dir.join("Curation").join("curation-rules.json").is_file() {
        a.rel.item(
            O,
            "Curadoria",
            "curation-rules.json",
            Estado::Absorvido,
            i18n::tr!("a curadoria agora é da esteira (remoção propagada, playlists e estatísticas para o celular)"),
        );
    }
}

fn uso(c: &rusqlite::Connection, musica: Option<&Path>, a: &mut Alvo<'_>) {
    const AREA: &str = "Uso das faixas";
    if a.ja_trouxe(O, "uso", i18n::tr!("notas, amei, tocadas e puladas")) {
        return;
    }
    let mut por: HashMap<String, UsoImportado> = HashMap::new();
    let r = c.prepare(
        "SELECT Path, COALESCE(NewRating,0), COALESCE(Rating,0), COALESCE(Love,0), COALESCE(PlayCount,0),
                COALESCE(SkipCount,0), COALESCE(DateLastPlayed,0), COALESCE(DateAdded,0) FROM Track",
    );
    let Ok(mut st) = r else {
        a.rel
            .item(O, AREA, "Track", Estado::Falhou, i18n::tr!("tabela Track ilegível"));
        return;
    };
    let linhas = st.query_map([], |r| {
        Ok(UsoImportado {
            caminho: r.get(0)?,
            nota: estrelas(r.get(1)?, r.get(2)?),
            amada: r.get::<_, i64>(3)? > 0,
            tocadas: r.get::<_, i64>(4)?.max(0) as u32,
            puladas: r.get::<_, i64>(5)?.max(0) as u32,
            tocada_em: ticks_para_unix(r.get(6)?),
            adicionada_em: ticks_para_unix(r.get(7)?),
        })
    });
    if let Ok(l) = linhas {
        for u in l.flatten() {
            por.insert(core_store::migracao::chave_caminho(&u.caminho), u);
        }
    }
    // o backup das notas que o Dopamine guarda à parte (o mesmo do "Exportar avaliações")
    let mut do_backup = 0;
    if let Some(m) = musica {
        let arq = m.join("Ratings").join("ratings-backup.json");
        if let Some(v) = std::fs::read(&arq)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        {
            for x in v["ratings"].as_array().into_iter().flatten() {
                let Some(caminho) = x["trackPath"].as_str() else {
                    continue;
                };
                let nota = estrelas(x["rating"].as_i64().unwrap_or(0), 0);
                let amada = x["love"].as_i64().unwrap_or(0) > 0;
                let e = por
                    .entry(core_store::migracao::chave_caminho(caminho))
                    .or_insert_with(|| UsoImportado {
                        caminho: caminho.to_string(),
                        ..Default::default()
                    });
                if nota > e.nota || (amada && !e.amada) {
                    do_backup += 1;
                }
                e.nota = e.nota.max(nota);
                e.amada |= amada;
            }
        }
    }
    let v: Vec<UsoImportado> = por.into_values().collect();
    match a.banco.juntar_uso(&v) {
        Ok(r) => {
            let resumo = i18n::trf!(
                "{n} faixas com uso: {m} juntadas, {i} já iguais, {f} fora da coleção",
                n = r.com_uso,
                m = r.mudaram,
                i = r.iguais,
                f = r.nao_achadas.len()
            );
            a.rel.item(
                O,
                AREA,
                i18n::tr!("notas, amei, tocadas e puladas"),
                Estado::Juntado,
                resumo.clone(),
            );
            if do_backup > 0 {
                a.rel.item(
                    O,
                    AREA,
                    "ratings-backup.json",
                    Estado::Juntado,
                    i18n::trf!("{n} notas que só o backup tinha", n = do_backup),
                );
            }
            a.rel.item(
                O,
                AREA,
                i18n::tr!("data em que cada faixa entrou"),
                Estado::Juntado,
                i18n::tr!("fica a mais antiga (o \"Chegou agora\" não muda de uma vez)"),
            );
            for c in &r.nao_achadas {
                a.rel.item(
                    O,
                    AREA,
                    c.clone(),
                    Estado::Descartado,
                    i18n::tr!("faixa fora da coleção (apagada ou movida)"),
                );
            }
            a.marcar(O, "uso", &resumo);
        }
        Err(e) => a.rel.item(
            O,
            AREA,
            i18n::tr!("notas, amei, tocadas e puladas"),
            Estado::Falhou,
            e.to_string(),
        ),
    }
}

fn pastas(c: &rusqlite::Connection, a: &mut Alvo<'_>) {
    const AREA: &str = "Pastas da coleção";
    let Ok(mut st) = c.prepare("SELECT Path, COALESCE(ShowInCollection,1) FROM Folder") else {
        return;
    };
    let v: Vec<(String, i64)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map(|l| l.flatten().collect())
        .unwrap_or_default();
    for (p, mostrar) in v {
        let ja = a.config.biblioteca.pastas.iter().any(|x| {
            core_store::migracao::chave_caminho(&x.to_string_lossy()) == core_store::migracao::chave_caminho(&p)
        });
        if ja {
            a.rel.item(O, AREA, p, Estado::JaTinha, "");
        } else if mostrar == 0 {
            a.rel.item(
                O,
                AREA,
                p,
                Estado::Descartado,
                i18n::tr!("estava escondida da coleção no Dopamine"),
            );
        } else {
            a.config.biblioteca.pastas.push(PathBuf::from(&p));
            let _ = a.banco.adicionar_pasta(&p);
            a.rel.item(
                O,
                AREA,
                p,
                Estado::Importado,
                i18n::tr!("entra na próxima leitura da coleção"),
            );
        }
    }
}

fn removidas(c: &rusqlite::Connection, a: &mut Alvo<'_>) {
    const AREA: &str = "Faixas tiradas da coleção";
    let Ok(mut st) = c.prepare("SELECT Path FROM RemovedTrack") else {
        return;
    };
    let v: Vec<String> = st
        .query_map([], |r| r.get(0))
        .map(|l| l.flatten().collect())
        .unwrap_or_default();
    if v.is_empty() {
        a.rel.item(O, AREA, i18n::tr!("nenhuma"), Estado::JaTinha, "");
        return;
    }
    let mapa = a.banco.mapa_caminhos().unwrap_or_default();
    let caminhos: Vec<String> = v
        .iter()
        .filter_map(|c| mapa.get(&core_store::migracao::chave_caminho(c)).cloned())
        .collect();
    let agora_ns = a.agora.saturating_mul(1_000_000_000);
    match a.banco.remover_da_colecao(&caminhos, agora_ns) {
        Ok(n) => a.rel.item(
            O,
            AREA,
            i18n::trf!("{n} faixas", n = v.len()),
            Estado::Importado,
            i18n::trf!("{n} tiradas daqui também (os arquivos ficam)", n = n),
        ),
        Err(e) => a.rel.item(
            O,
            AREA,
            i18n::trf!("{n} faixas", n = v.len()),
            Estado::Falhou,
            e.to_string(),
        ),
    }
}

fn fila(c: &rusqlite::Connection, a: &mut Alvo<'_>) {
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM QueuedTrack", [], |r| r.get(0))
        .unwrap_or(0);
    if n > 0 {
        a.rel.item(
            O,
            "Fila",
            i18n::trf!("{n} faixas na fila", n = n),
            Estado::Descartado,
            i18n::tr!("o app novo guarda a própria fila; a do Dopamine não substitui a dele"),
        );
    }
}

/// Nome de playlist para comparar: minúsculas, só letras e números.
fn chave_nome(s: &str) -> String {
    let k: String = s
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if k.is_empty() { s.trim().to_lowercase() } else { k }
}

/// Só arquivos de playlist de verdade (`.json`, `.txt` e `.csv` na pasta são outras coisas) e não
/// escondidos.
fn e_playlist(p: &Path) -> bool {
    let escondido = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    !escondido && matches!(ext.as_str(), "m3u" | "m3u8" | "xspf")
}

fn playlists(musica: Option<&Path>, a: &mut Alvo<'_>) {
    const AREA: &str = "Playlists";
    // as do Dopamine (pasta própria; subpasta = pasta de playlists) e as da raiz de cada pasta da coleção
    let mut achadas: Vec<(PathBuf, Option<String>)> = Vec::new();
    if let Some(m) = musica {
        let raiz = m.join("Playlists");
        for e in std::fs::read_dir(&raiz).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                let pasta = p.file_name().map(|n| n.to_string_lossy().into_owned());
                for f in std::fs::read_dir(&p).into_iter().flatten().flatten() {
                    if e_playlist(&f.path()) {
                        achadas.push((f.path(), pasta.clone()));
                    }
                }
            } else if e_playlist(&p) {
                achadas.push((p, None));
            }
        }
    }
    let mut de_album = 0usize;
    for raiz in a.config.biblioteca.pastas.clone() {
        for e in std::fs::read_dir(&raiz).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_file() && e_playlist(&p) {
                achadas.push((p, None));
            } else if p.is_dir() {
                de_album += std::fs::read_dir(&p)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|f| e_playlist(&f.path()))
                    .count();
            }
        }
    }
    if de_album > 0 {
        a.rel.item(
            O,
            AREA,
            i18n::trf!("{n} listas dentro das pastas de álbum", n = de_album),
            Estado::Descartado,
            i18n::tr!(
                "são a ordem do próprio álbum (vêm da extração do CD), não playlists suas; o álbum já toca nessa ordem"
            ),
        );
    }
    if achadas.is_empty() {
        return;
    }
    let existentes: HashSet<String> = a
        .banco
        .playlists()
        .map(|v| v.into_iter().map(|p| chave_nome(&p.nome)).collect())
        .unwrap_or_default();
    let col = colecao(a);
    let mut pastas_criadas: HashMap<String, i64> = a
        .banco
        .pastas_playlist()
        .map(|v| v.into_iter().map(|p| (p.nome, p.id)).collect())
        .unwrap_or_default();
    let mut vistas: HashSet<String> = HashSet::new();
    for (arq, pasta) in achadas {
        let nome_arq = arq
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let chave = chave_nome(&nome_arq);
        if existentes.contains(&chave) || !vistas.insert(chave) {
            a.rel.item(
                O,
                AREA,
                nome_arq,
                Estado::JaTinha,
                i18n::tr!("o app novo já tem uma playlist com este nome"),
            );
            continue;
        }
        let pasta_id = pasta.as_ref().map(|n| {
            *pastas_criadas
                .entry(n.clone())
                .or_insert_with(|| a.banco.criar_pasta_playlist(n, None).unwrap_or(0))
        });
        match importar_playlist(&arq, &col, pasta_id.filter(|&i| i > 0), a) {
            Ok((achadas, faltando)) => {
                let det = if faltando.is_empty() {
                    i18n::trf!("{n} faixas", n = achadas)
                } else {
                    i18n::trf!(
                        "{n} faixas; {f} fora da coleção: {quais}",
                        n = achadas,
                        f = faltando.len(),
                        quais = faltando.join(", ")
                    )
                };
                a.rel.item(O, AREA, nome_arq, Estado::Importado, det);
            }
            Err(e) => a.rel.item(O, AREA, nome_arq, Estado::Falhou, e),
        }
    }
}

fn colecao(a: &Alvo<'_>) -> core_library::colecao::Colecao {
    let c = &a.config;
    let linhas = a.banco.linhas_colecao_por(&c.biblioteca.albuns_por).unwrap_or_default();
    let raizes: Vec<String> = a
        .banco
        .pastas()
        .map(|v| v.into_iter().filter(|p| p.na_colecao).map(|p| p.caminho).collect())
        .unwrap_or_default();
    let seps: Vec<&str> = c.biblioteca.separadores_artista.iter().map(String::as_str).collect();
    let exc: Vec<&str> = c.biblioteca.nao_separar.iter().map(String::as_str).collect();
    core_library::colecao::Colecao::montar(linhas, &seps, &exc, &raizes)
}

/// A mesma leitura do "Importar playlist" da tela (`Motor::importar_playlist`).
fn importar_playlist(
    arq: &Path,
    col: &core_library::colecao::Colecao,
    pasta: Option<i64>,
    a: &mut Alvo<'_>,
) -> Result<(usize, Vec<String>), String> {
    use core_library::playlist_io::{Formato, NaColecao, ler, resolver};
    let formato = Formato::do_caminho(arq).ok_or_else(|| i18n::tr!("formato desconhecido").to_string())?;
    let bytes = std::fs::read(arq).map_err(|e| e.to_string())?;
    let texto = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
    let (nome, entradas) = ler(&texto, formato, Some(arq));
    let r = resolver(
        nome,
        &entradas,
        col.faixas.iter().map(|f| NaColecao {
            caminho: &f.caminho,
            titulo: f.titulo_ou_arquivo(),
            artistas: &f.artistas,
        }),
    );
    let nome = arq
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .or(r.nome.clone())
        .unwrap_or_else(|| i18n::tr!("Playlist importada").into());
    if a.banco
        .playlist_igual(&nome, &r.caminhos)
        .map_err(|e| e.to_string())?
        .is_some()
    {
        return Ok((r.caminhos.len(), r.faltando));
    }
    let id = a.banco.criar_playlist(&nome, pasta, "").map_err(|e| e.to_string())?;
    a.banco
        .definir_faixas_da_playlist(id, &r.caminhos)
        .map_err(|e| e.to_string())?;
    Ok((r.caminhos.len(), r.faltando))
}

// ---------------------------------------------------------------------------------------- configurações

const AREA_CFG: &str = "Configurações";

/// Põe `novo` em `atual` se `atual` ainda for o padrão do app novo.
fn por<T: PartialEq + Debug>(rel: &mut Relatorio, chave: &str, atual: &mut T, padrao: T, novo: T) {
    if *atual == novo {
        rel.item(O, AREA_CFG, chave, Estado::JaTinha, format!("{novo:?}"));
    } else if *atual == padrao {
        let det = format!("{novo:?}");
        *atual = novo;
        rel.item(O, AREA_CFG, chave, Estado::Importado, det);
    } else {
        rel.item(
            O,
            AREA_CFG,
            chave,
            Estado::JaTinha,
            i18n::trf!(
                "ficou a escolha do app novo ({atual}); o Dopamine tinha {dop}",
                atual = format!("{atual:?}"),
                dop = format!("{novo:?}")
            ),
        );
    }
}

macro_rules! campo {
    ($a:expr, $chave:expr, $($c:ident).+, $novo:expr) => {{
        let novo = $novo;
        let padrao = Config::default().$($c).+;
        por(&mut $a.rel, $chave, &mut $a.config.$($c).+, padrao, novo);
    }};
}

fn lista_colchetes(s: &str) -> Vec<String> {
    s.split(['[', ']'])
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

fn tamanho_capa(px: i64) -> String {
    match px {
        ..=110 => "pequena",
        111..=160 => "media",
        _ => "grande",
    }
    .into()
}

/// As configurações que mudaram de lugar ou de sentido, com o porquê.
const ABSORVIDAS: &[(&str, &str)] = &[
    ("theme", "os temas e pacotes do app novo (Aparência)"),
    ("showWelcome", "o app novo tem as próprias boas-vindas"),
    (
        "skipRemovedFilesDuringRefresh",
        "faixas tiradas da coleção nunca voltam sozinhas",
    ),
    (
        "showArtistImagesAsBackground",
        "a página do artista do app novo já usa a foto",
    ),
    (
        "showAllFoldersInCollection",
        "as pastas da coleção estão em Configurações › Biblioteca",
    ),
    (
        "showArtistsPage",
        "a lateral da R7 tem seções próprias (esconda em Configurações › Interface)",
    ),
    (
        "showGenresPage",
        "a lateral da R7 tem seções próprias (esconda em Configurações › Interface)",
    ),
    (
        "showAlbumsPage",
        "a lateral da R7 tem seções próprias (esconda em Configurações › Interface)",
    ),
    (
        "showTracksPage",
        "a lateral da R7 tem seções próprias (esconda em Configurações › Interface)",
    ),
    (
        "showPlaylistsPage",
        "a lateral da R7 tem seções próprias (esconda em Configurações › Interface)",
    ),
    (
        "showFoldersPage",
        "a lateral da R7 tem seções próprias (esconda em Configurações › Interface)",
    ),
    (
        "downloadArtistInformationFromLastFm",
        "junto com showArtistImages (MusicBrainz e Wikidata, sem chave)",
    ),
    ("playbackControlsLoop", "o app novo guarda repetir na sessão"),
    ("playbackControlsShuffle", "o app novo guarda o aleatório na sessão"),
    ("playerType", "o app novo abre na janela cheia e lembra o miniplayer"),
    ("useGaplessPlayback", "o motor novo toca sempre sem intervalo"),
    (
        "logReplayGainAtTrackStart",
        "o ganho aplicado aparece na cadeia de áudio do Tocando",
    ),
    (
        "showSquareImages",
        "capas por tipo da R7 (artista redondo, álbum quadrado)",
    ),
    ("useCompactYearView", "a grade nova mostra o ano sempre"),
    ("useCompactTotalDuration", "a duração total segue o formato do idioma"),
    ("showRichLyrics", "a letra sincronizada do app novo é sempre a rica"),
    (
        "richLyricsLineCount",
        "a letra do app novo mostra as linhas que couberem",
    ),
    ("richLyricsFontSize", "tamanho da letra em Configurações › Tocando"),
    (
        "showRefreshNotificationAtStartup",
        "o app novo avisa da leitura da coleção na própria barra",
    ),
    (
        "normalizeGenresAutomatically",
        "a esteira organiza os gêneros ao importar",
    ),
    ("curateCollectionAutomatically", "a curadoria é da esteira"),
    ("enableAudiofiloIntegration", "a integração agora é o próprio app"),
    (
        "enableLastFmScrobbling",
        "liga sozinho quando você entrar no Last.fm em Serviços",
    ),
];

/// Estado de tela do Dopamine (o que estava selecionado, larguras de painéis, posições de janela).
fn e_estado_de_tela(k: &str) -> bool {
    k.ends_with("PaneWidthPercent")
        || k.contains("TabSelected")
        || k.contains("TabOpened")
        || k == "selectedCollectionPage"
        || k == "fullPlayerPositionSizeMaximized"
        || k == "coverPlayerPosition"
        || k == "tracksPageColumnsOrder"
}

fn configuracoes(cfg: &serde_json::Map<String, Value>, a: &mut Alvo<'_>) {
    let b = |k: &str| cfg.get(k).and_then(Value::as_bool);
    let i = |k: &str| cfg.get(k).and_then(Value::as_i64);
    let f = |k: &str| cfg.get(k).and_then(Value::as_f64);
    let s = |k: &str| cfg.get(k).and_then(Value::as_str).map(str::to_string);
    let mut tratadas: HashSet<&str> = HashSet::new();
    let mut usar = |k: &'static str| {
        tratadas.insert(k);
    };

    for (k, porque) in ABSORVIDAS {
        if cfg.contains_key(*k) {
            a.rel.item(O, AREA_CFG, *k, Estado::Absorvido, *porque);
            usar(k);
        }
    }

    if let Some(v) = s("language") {
        campo!(a, "language", interface.idioma, v);
        usar("language");
    }
    if let Some(v) = b("useSystemTitleBar") {
        campo!(a, "useSystemTitleBar", interface.barra_do_sistema, v);
        usar("useSystemTitleBar");
    }
    if let Some(v) = i("fontSize") {
        // 13 é o padrão do Dopamine; a escala do app novo vai de 0,9 a 1,2
        let escala = ((v as f32 / 13.0) * 20.0).round() / 20.0;
        campo!(a, "fontSize", interface.tamanho_texto, escala.clamp(0.9, 1.2));
        usar("fontSize");
    }
    if let (Some(sis), Some(claro)) = (b("followSystemTheme"), b("useLightBackgroundTheme")) {
        let tema = if sis {
            "sistema"
        } else if claro {
            "claro"
        } else {
            "escuro"
        };
        campo!(
            a,
            "followSystemTheme + useLightBackgroundTheme",
            interface.tema,
            tema.to_string()
        );
        usar("followSystemTheme");
        usar("useLightBackgroundTheme");
    }
    if let Some(v) = b("followSystemColor") {
        if v {
            campo!(a, "followSystemColor", interface.acento, "sistema".to_string());
        } else {
            a.rel.item(O, AREA_CFG, "followSystemColor", Estado::JaTinha, "false");
        }
        usar("followSystemColor");
    }
    if let Some(v) = b("checkForUpdates") {
        campo!(a, "checkForUpdates", atualizacoes.verificar, v);
        usar("checkForUpdates");
    }
    if let Some(v) = b("checkForUpdatesIncludesPreReleases") {
        campo!(a, "checkForUpdatesIncludesPreReleases", atualizacoes.pre_lancamentos, v);
        usar("checkForUpdatesIncludesPreReleases");
    }
    if let Some(v) = b("followAlbumCoverColor") {
        campo!(a, "followAlbumCoverColor", interface.cor_da_capa, v);
        usar("followAlbumCoverColor");
    }
    if let Some(v) = b("downloadMissingAlbumCovers") {
        campo!(a, "downloadMissingAlbumCovers", servicos.baixar_capas, v);
        usar("downloadMissingAlbumCovers");
    }
    if let Some(v) = b("showArtistImages") {
        campo!(a, "showArtistImages", servicos.imagens_de_artistas, v);
        usar("showArtistImages");
    }
    if let Some(v) = b("downloadLyricsOnline") {
        campo!(a, "downloadLyricsOnline", servicos.baixar_letras, v);
        usar("downloadLyricsOnline");
    }
    if let Some(v) = b("refreshCollectionAutomatically") {
        campo!(a, "refreshCollectionAutomatically", biblioteca.observar_pastas, v);
        usar("refreshCollectionAutomatically");
    }
    if let Some(v) = f("volume") {
        campo!(a, "volume", audio.volume, (v.clamp(0.0, 1.0) * 100.0).round() as u8);
        usar("volume");
    }
    if let Some(v) = b("enableDiscordRichPresence") {
        if v && a.config.discord.id_aplicativo.is_empty() {
            a.rel.item(
                O,
                AREA_CFG,
                "enableDiscordRichPresence",
                Estado::Absorvido,
                i18n::tr!("o app novo precisa do ID do seu aplicativo do Discord (Configurações › Serviços)"),
            );
        } else {
            campo!(a, "enableDiscordRichPresence", discord.ligado, v);
        }
        usar("enableDiscordRichPresence");
    }
    // Last.fm: a sessão do Dopamine vale só para a chave de API dele; o app novo usa a sua
    if let Some(u) = s("lastFmUsername").filter(|u| !u.is_empty()) {
        campo!(a, "lastFmUsername", lastfm.usuario, u);
    }
    usar("lastFmUsername");
    if cfg.contains_key("lastFmSessionKey") {
        a.rel.item(
            O,
            AREA_CFG,
            "lastFmSessionKey",
            Estado::Descartado,
            i18n::tr!(
                "a sessão do Last.fm é ligada à chave de API do Dopamine; entre de novo em Configurações › Serviços"
            ),
        );
        usar("lastFmSessionKey");
    }
    if cfg.contains_key("lastFmPassword") {
        a.rel.item(
            O,
            AREA_CFG,
            "lastFmPassword",
            Estado::Descartado,
            i18n::tr!("o app novo não guarda a senha do Last.fm, só a sessão"),
        );
        usar("lastFmPassword");
    }
    // ListenBrainz: o token é da conta, vale em qualquer app
    let token = s("listenbrainzToken").unwrap_or_default();
    if cfg.contains_key("listenbrainzToken") {
        if token.is_empty() {
            a.rel
                .item(O, AREA_CFG, "listenbrainzToken", Estado::JaTinha, i18n::tr!("vazio"));
        } else if a.cred.listenbrainz.token.is_empty() {
            a.cred.listenbrainz.token = token.clone();
            a.rel.item(
                O,
                AREA_CFG,
                "listenbrainzToken",
                Estado::Importado,
                i18n::tr!("guardado nas credenciais (não aparece aqui)"),
            );
        } else {
            a.rel.item(
                O,
                AREA_CFG,
                "listenbrainzToken",
                Estado::JaTinha,
                i18n::tr!("o app novo já tem um token"),
            );
        }
        usar("listenbrainzToken");
    }
    if let Some(u) = s("listenbrainzUsername") {
        if !u.is_empty() {
            campo!(a, "listenbrainzUsername", listenbrainz.usuario, u);
        } else {
            a.rel
                .item(O, AREA_CFG, "listenbrainzUsername", Estado::JaTinha, i18n::tr!("vazio"));
        }
        usar("listenbrainzUsername");
    }
    if let Some(v) = b("enableListenbrainzScrobbling") {
        let v = v && (!token.is_empty() || !a.cred.listenbrainz.token.is_empty());
        campo!(a, "enableListenbrainzScrobbling", listenbrainz.ligado, v);
        usar("enableListenbrainzScrobbling");
    }
    for (k, ap) in [
        ("showIconInNotificationArea", 0),
        ("minimizeToNotificationArea", 1),
        ("closeToNotificationArea", 2),
        ("invertNotificationAreaIconColor", 3),
        ("showAlbumArtOnDockIcon", 4),
    ] {
        if let Some(v) = b(k) {
            match ap {
                0 => campo!(a, k, sistema.icone_na_bandeja, v),
                1 => campo!(a, k, sistema.minimizar_para_bandeja, v),
                2 => campo!(a, k, sistema.fechar_para_bandeja, v),
                3 => campo!(a, k, sistema.inverter_icone, v),
                _ => campo!(a, k, sistema.capa_no_icone, v),
            }
            usar(k);
        }
    }
    if let Some(v) = b("showRating") {
        campo!(a, "showRating", avaliacao.mostrar_estrelas, v);
        usar("showRating");
    }
    if let Some(v) = b("showLove") {
        campo!(a, "showLove", avaliacao.mostrar_amei, v);
        usar("showLove");
    }
    if let Some(v) = b("saveRatingToAudioFiles") {
        campo!(a, "saveRatingToAudioFiles", avaliacao.gravar_nos_arquivos, v);
        usar("saveRatingToAudioFiles");
    }
    if let Some(v) = s("tracksPageVisibleColumns") {
        let mut sem_par = Vec::new();
        let cols: Vec<String> = v
            .split(';')
            .filter(|x| !x.is_empty())
            .filter_map(|c| {
                let n = match c {
                    "rating" => "nota",
                    "artists" => "artista",
                    "album" => "album",
                    "duration" => "duracao",
                    "year" => "ano",
                    "playcount" | "plays" => "tocadas",
                    "dateadded" | "added" => "adicionada",
                    "bitrate" | "quality" => "qualidade",
                    outro => {
                        sem_par.push(outro.to_string());
                        return None;
                    }
                };
                Some(n.to_string())
            })
            .collect();
        campo!(a, "tracksPageVisibleColumns", vista.colunas_faixas, cols);
        if !sem_par.is_empty() {
            a.rel.item(
                O,
                AREA_CFG,
                i18n::trf!("tracksPageVisibleColumns: {c}", c = sem_par.join(", ")),
                Estado::Absorvido,
                i18n::tr!("o número da faixa já aparece em toda lista de álbum"),
            );
        }
        usar("tracksPageVisibleColumns");
    }
    if let Some(v) = b("showAlbumOnNowPlayingPage") {
        campo!(a, "showAlbumOnNowPlayingPage", tocando.mostrar_album, v);
        usar("showAlbumOnNowPlayingPage");
    }
    if let Some(v) = b("showWaveProgress") {
        campo!(a, "showWaveProgress", interface.barra_onda, v);
        usar("showWaveProgress");
    }
    if let Some(v) = b("useThickSliders") {
        campo!(a, "useThickSliders", interface.barras_grossas, v);
        usar("useThickSliders");
    }
    if let Some(v) = b("showAudioVisualizer") {
        campo!(a, "showAudioVisualizer", interface.visualizador, v);
        usar("showAudioVisualizer");
    }
    if let Some(v) = s("audioVisualizerStyle") {
        let e = match v.as_str() {
            "lines" => "linhas",
            "bars" => "barras",
            _ => "chamas",
        };
        campo!(a, "audioVisualizerStyle", interface.visualizador_estilo, e.to_string());
        usar("audioVisualizerStyle");
    }
    if let Some(v) = i("audioVisualizerFrameRate") {
        let fps = match v {
            ..=15 => 10,
            16..=45 => 30,
            _ => 60,
        };
        campo!(a, "audioVisualizerFrameRate", interface.visualizador_fps, fps);
        usar("audioVisualizerFrameRate");
    }
    if let Some(v) = b("keepPlaybackControlsVisibleOnNowPlayingPage") {
        campo!(
            a,
            "keepPlaybackControlsVisibleOnNowPlayingPage",
            tocando.controles_sempre,
            v
        );
        usar("keepPlaybackControlsVisibleOnNowPlayingPage");
    }
    if let Some(v) = b("showStopButton") {
        campo!(a, "showStopButton", interface.botao_parar, v);
        usar("showStopButton");
    }
    if let (Some(ta), Some(t), Some(p)) = (
        b("albumsDefinedByTitleAndArtist"),
        b("albumsDefinedByTitle"),
        b("albumsDefinedByFolders"),
    ) {
        let por_o = if p {
            "pasta"
        } else if t && !ta {
            "titulo"
        } else {
            "titulo_artista"
        };
        campo!(a, "albumsDefinedBy*", biblioteca.albuns_por, por_o.to_string());
        usar("albumsDefinedByTitleAndArtist");
        usar("albumsDefinedByTitle");
        usar("albumsDefinedByFolders");
    }
    if let Some(v) = b("rememberPlaybackStateAfterRestart") {
        campo!(a, "rememberPlaybackStateAfterRestart", audio.lembrar_sessao, v);
        usar("rememberPlaybackStateAfterRestart");
    }
    if let Some(v) = s("artistSplitSeparators") {
        campo!(
            a,
            "artistSplitSeparators",
            biblioteca.separadores_artista,
            lista_colchetes(&v)
        );
        usar("artistSplitSeparators");
    }
    if let Some(v) = s("artistSplitExceptions") {
        campo!(a, "artistSplitExceptions", biblioteca.nao_separar, lista_colchetes(&v));
        usar("artistSplitExceptions");
    }
    if let Some(v) = s("sortPrefixes") {
        campo!(a, "sortPrefixes", biblioteca.prefixos_ordem, lista_colchetes(&v));
        usar("sortPrefixes");
    }
    if let (Some(usa), Some(seg)) = (b("useCrossfade"), f("crossfadeDuration")) {
        campo!(
            a,
            "useCrossfade + crossfadeDuration",
            audio.crossfade_s,
            if usa { seg as f32 } else { 0.0 }
        );
        usar("useCrossfade");
        usar("crossfadeDuration");
    }
    if let Some(v) = s("preferredAudioOutputDeviceId") {
        if v.is_empty() {
            a.rel.item(
                O,
                AREA_CFG,
                "preferredAudioOutputDeviceId",
                Estado::JaTinha,
                i18n::tr!("a saída padrão do sistema"),
            );
        } else {
            a.rel.item(
                O,
                AREA_CFG,
                "preferredAudioOutputDeviceId",
                Estado::Descartado,
                i18n::tr!("o ID de saída do Dopamine (navegador) não vale no WASAPI; escolha em Configurações › Áudio"),
            );
        }
        usar("preferredAudioOutputDeviceId");
    }
    if let Some(v) = b("audioEqualizerEnabled") {
        campo!(a, "audioEqualizerEnabled", audio.eq_ligado, v);
        usar("audioEqualizerEnabled");
    }
    if let Some(v) = s("audioEqualizerGains") {
        let ganhos: Vec<f32> = v.split(';').filter_map(|x| x.trim().parse().ok()).collect();
        if ganhos.len() == 10 {
            campo!(a, "audioEqualizerGains", audio.equalizador, ganhos);
        } else {
            a.rel.item(
                O,
                AREA_CFG,
                "audioEqualizerGains",
                Estado::Descartado,
                i18n::tr!("não tem as 10 bandas"),
            );
        }
        usar("audioEqualizerGains");
    }
    if let Some(v) = s("audioEqualizerPreset") {
        if v == "flat" || v.is_empty() {
            a.rel
                .item(O, AREA_CFG, "audioEqualizerPreset", Estado::JaTinha, "Plano");
        } else {
            a.rel.item(
                O,
                AREA_CFG,
                "audioEqualizerPreset",
                Estado::Absorvido,
                i18n::tr!("as bandas vieram em audioEqualizerGains"),
            );
        }
        usar("audioEqualizerPreset");
    }
    if let (Some(usa), Some(modo)) = (b("useReplayGainNormalization"), s("replayGainMode")) {
        let rg = if !usa {
            "desligado"
        } else if modo == "album" {
            "album"
        } else {
            "faixa"
        };
        campo!(
            a,
            "useReplayGainNormalization + replayGainMode",
            audio.replaygain,
            rg.to_string()
        );
        usar("useReplayGainNormalization");
        usar("replayGainMode");
    }
    if let Some(v) = f("replayGainPreAmp") {
        campo!(a, "replayGainPreAmp", audio.preamp_db, (v as f32).clamp(-15.0, 15.0));
        usar("replayGainPreAmp");
    }
    if let Some(v) = b("replayGainPreventClipping") {
        campo!(a, "replayGainPreventClipping", audio.evitar_corte, v);
        usar("replayGainPreventClipping");
    }
    if let Some(v) = b("jumpToPlayingSong") {
        campo!(a, "jumpToPlayingSong", vista.pular_para_tocando, v);
        usar("jumpToPlayingSong");
    }
    if let Some(v) = b("rememberScrollPosition") {
        campo!(a, "rememberScrollPosition", vista.lembrar_rolagem, v);
        usar("rememberScrollPosition");
    }
    if let Some(v) = i("albumCoverSize") {
        campo!(a, "albumCoverSize", vista.capa, tamanho_capa(v));
        usar("albumCoverSize");
    }
    if let Some(v) = i("playlistCoverSize") {
        campo!(a, "playlistCoverSize", vista.capa_playlist, tamanho_capa(v));
        usar("playlistCoverSize");
    }
    if let Some(v) = b("useCompactTrackListView") {
        campo!(a, "useCompactTrackListView", vista.faixas_compactas, v);
        usar("useCompactTrackListView");
    }
    if let Some(v) = b("miniPlayerAlwaysOnTop") {
        campo!(a, "miniPlayerAlwaysOnTop", tocando.mini_no_topo, v);
        usar("miniPlayerAlwaysOnTop");
    }
    if let Some(v) = b("miniPlayerLockPosition") {
        campo!(a, "miniPlayerLockPosition", tocando.mini_travado, v);
        usar("miniPlayerLockPosition");
    }
    if let Some(v) = b("miniPlayerAlwaysShowSong") {
        campo!(a, "miniPlayerAlwaysShowSong", tocando.mini_sempre_musica, v);
        usar("miniPlayerAlwaysShowSong");
    }
    if let Some(v) = b("useFuzzySearch") {
        campo!(a, "useFuzzySearch", biblioteca.busca_aproximada, v);
        usar("useFuzzySearch");
    }
    if let Some(v) = b("hideDuplicateTracks") {
        campo!(a, "hideDuplicateTracks", biblioteca.esconder_duplicadas, v);
        usar("hideDuplicateTracks");
    }

    // o resto: estado de tela, ou desconhecido (nada some calado)
    let mut resto: Vec<&String> = cfg.keys().filter(|k| !tratadas.contains(k.as_str())).collect();
    resto.sort();
    for k in resto {
        if e_estado_de_tela(k) {
            a.rel.item(
                O,
                AREA_CFG,
                k.clone(),
                Estado::Descartado,
                i18n::tr!(
                    "estado de tela do Dopamine (o que estava aberto, larguras, posição); o app novo lembra o dele"
                ),
            );
        } else {
            a.rel.item(
                O,
                AREA_CFG,
                k.clone(),
                Estado::Descartado,
                i18n::tr!("configuração que o app novo não conhece"),
            );
        }
    }
}
