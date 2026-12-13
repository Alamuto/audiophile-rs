//! O Audiophile antigo, em Python: o hub (pedidos com a linha do tempo, reputação dos pares, a
//! configuração da esteira) e o conversor (pastas, contato do MusicBrainz, chave do AcoustID).
//!
//! Os estados dos pedidos têm os mesmos nomes dos dois lados (a R4 portou a máquina de estados); só
//! `sem_celular` virou `pronto`. Os horários passam de segundos (REAL) para milissegundos.

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use core_store::esteira::{EventoSalvo, PedidoSalvo};
use serde_json::Value;

use super::{Alvo, Estado, Origens, Relatorio};
use crate::config::Config;

const O: &str = "audiophile";

fn abrir(hub: &Path) -> Option<rusqlite::Connection> {
    rusqlite::Connection::open_with_flags(
        hub.join("hub.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
}

pub fn resumo(o: &Origens) -> String {
    let mut partes = Vec::new();
    if let Some(c) = o.hub.as_deref().and_then(abrir) {
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM requests", [], |r| r.get(0))
            .unwrap_or(0);
        partes.push(i18n::trf!("{n} pedidos", n = n));
    }
    if o.conversor.is_some() {
        partes.push(i18n::tr!("configuração do conversor").to_string());
    }
    partes.join(", ")
}

fn estado(s: &str) -> String {
    match s {
        "sem_celular" => "pronto".into(),
        outro => outro.into(),
    }
}

fn ms(s: f64) -> i64 {
    (s * 1000.0).round() as i64
}

pub fn importar(o: &Origens, a: &mut Alvo<'_>) {
    if let Some(h) = &o.hub {
        match abrir(h) {
            Some(c) => {
                pedidos(&c, a);
                reputacao(&c, a);
                resto_do_banco(&c, a);
            }
            None => a.rel.item(
                O,
                "Pedidos",
                "hub.sqlite3",
                Estado::Falhou,
                i18n::tr!("não deu para abrir o banco"),
            ),
        }
        match std::fs::read(h.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Map<String, Value>>(&b).ok())
        {
            Some(cfg) => config_hub(&cfg, a),
            None => a.rel.item(
                O,
                AREA,
                "config.json",
                Estado::Falhou,
                i18n::tr!("arquivo ausente ou ilegível"),
            ),
        }
        for (arq, porque) in [
            (
                "playlists.json",
                i18n::tr!("o estado da ponte de playlists é refeito pela curadoria do app novo"),
            ),
            (
                "library.json",
                i18n::tr!("o índice \"já tenho\" é a própria biblioteca do app novo"),
            ),
            (
                "lyrics-cache.sqlite",
                i18n::tr!("as letras são buscadas de novo quando faltarem (LRCLIB)"),
            ),
            (
                "pairing.json",
                i18n::tr!("o pareamento novo é pelo QR do app novo (canal iroh)"),
            ),
            (
                "local-client.json",
                i18n::tr!("a ponte com o Dopamine não existe mais (o player é o próprio app)"),
            ),
        ] {
            if h.join(arq).is_file() {
                a.rel
                    .item(O, i18n::tr!("Arquivos do hub"), arq, Estado::Absorvido, porque);
            }
        }
    }
    if let Some(casa) = &o.conversor {
        conversor(casa, a);
    }
}

fn pedidos(c: &rusqlite::Connection, a: &mut Alvo<'_>) {
    const AREA_P: &str = "Pedidos";
    let r = c.prepare(
        "SELECT id, kind, origin, state, title, src_dir, album_dir, files, outputs, report, error, attempts,
                created, updated, query, candidate, idem_key FROM requests ORDER BY created",
    );
    let Ok(mut st) = r else {
        a.rel
            .item(O, AREA_P, "requests", Estado::Falhou, i18n::tr!("tabela ilegível"));
        return;
    };
    let v: Vec<PedidoSalvo> = st
        .query_map([], |r| {
            Ok(PedidoSalvo {
                id: r.get(0)?,
                tipo: r.get(1)?,
                origem: r.get(2)?,
                estado: estado(&r.get::<_, String>(3)?),
                titulo: r.get(4)?,
                pasta_fonte: r.get(5)?,
                pasta_album: r.get(6)?,
                destino: None,
                arquivos: r.get(7)?,
                saidas: r.get(8)?,
                laudo: r.get(9)?,
                erro: r.get(10)?,
                tentativas: r.get::<_, i64>(11)?.max(0) as u32,
                criado: ms(r.get(12)?),
                atualizado: ms(r.get(13)?),
                consulta: r.get(14)?,
                candidato: r.get::<_, Option<String>>(15)?.unwrap_or_else(|| "{}".into()),
                chave_idem: r.get(16)?,
            })
        })
        .map(|l| l.flatten().collect())
        .unwrap_or_default();
    let mut ev = c
        .prepare("SELECT ts, from_state, to_state, reason, data FROM request_events WHERE request_id = ?1 ORDER BY id")
        .ok();
    for p in v {
        let eventos: Vec<EventoSalvo> = ev
            .as_mut()
            .and_then(|s| {
                s.query_map([&p.id], |r| {
                    Ok(EventoSalvo {
                        quando: ms(r.get(0)?),
                        de: r.get::<_, Option<String>>(1)?.map(|x| estado(&x)),
                        para: estado(&r.get::<_, String>(2)?),
                        motivo: r.get(3)?,
                        dados: r.get(4)?,
                    })
                })
                .ok()
                .map(|l| l.flatten().collect())
            })
            .unwrap_or_default();
        let nome = format!("{} ({}, {})", p.titulo, p.estado, p.origem);
        match a.banco.importar_pedido(&p, &eventos) {
            Ok(true) => a.rel.item(
                O,
                AREA_P,
                nome,
                Estado::Importado,
                i18n::trf!("com {n} eventos da linha do tempo", n = eventos.len()),
            ),
            Ok(false) => a.rel.item(
                O,
                AREA_P,
                nome,
                Estado::JaTinha,
                i18n::tr!("o app novo já tem este pedido"),
            ),
            Err(e) => a.rel.item(O, AREA_P, nome, Estado::Falhou, e.to_string()),
        }
    }
}

fn reputacao(c: &rusqlite::Connection, a: &mut Alvo<'_>) {
    const AREA_R: &str = "Reputação dos pares";
    if a.ja_trouxe(O, "reputacao", i18n::tr!("entregas e falhas por usuário")) {
        return;
    }
    let Ok(mut st) = c.prepare("SELECT user, ok, failed, updated FROM peer_stats") else {
        return;
    };
    let v: Vec<(String, i64, i64, f64)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map(|l| l.flatten().collect())
        .unwrap_or_default();
    let mut n = 0;
    for (u, ok, falhas, quando) in &v {
        match a
            .banco
            .juntar_reputacao(u, (*ok).max(0) as u32, (*falhas).max(0) as u32, ms(*quando))
        {
            Ok(()) => n += 1,
            Err(e) => a.rel.item(O, AREA_R, u.clone(), Estado::Falhou, e.to_string()),
        }
    }
    let resumo = i18n::trf!("{n} usuários somados", n = n);
    a.rel.item(
        O,
        AREA_R,
        i18n::tr!("entregas e falhas por usuário"),
        Estado::Juntado,
        resumo.clone(),
    );
    a.marcar(O, "reputacao", &resumo);
}

fn resto_do_banco(c: &rusqlite::Connection, a: &mut Alvo<'_>) {
    let n = |t: &str| -> i64 {
        c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
            .unwrap_or(0)
    };
    for (t, area, porque) in [
        (
            "searches",
            "Pedidos",
            i18n::tr!("buscas antigas e seus candidatos vencem; uma busca nova traz os de agora"),
        ),
        (
            "devices",
            "Aparelhos",
            i18n::tr!("os aparelhos pareiam de novo pelo QR do app novo (outro canal, outra chave)"),
        ),
        ("nonces", "Aparelhos", i18n::tr!("controle interno do canal antigo")),
    ] {
        let q = n(t);
        if q > 0 {
            a.rel.item(
                O,
                area,
                i18n::trf!("{t} ({q})", t = t, q = q),
                Estado::Descartado,
                porque,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------- configurações

const AREA: &str = "Configurações";

fn por<T: PartialEq + Debug>(rel: &mut Relatorio, chave: &str, atual: &mut T, padrao: T, novo: T) {
    if *atual == novo {
        rel.item(O, AREA, chave, Estado::JaTinha, format!("{novo:?}"));
    } else if *atual == padrao {
        let det = format!("{novo:?}");
        *atual = novo;
        rel.item(O, AREA, chave, Estado::Importado, det);
    } else {
        rel.item(
            O,
            AREA,
            chave,
            Estado::JaTinha,
            i18n::trf!(
                "ficou a escolha do app novo ({atual}); o antigo tinha {velho}",
                atual = format!("{atual:?}"),
                velho = format!("{novo:?}")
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

const ABSORVIDAS_HUB: &[(&str, &str)] = &[
    (
        "nicotine_data_dir",
        "o Soulseek é do próprio app novo (a migração do Nicotine+ traz o resto)",
    ),
    (
        "syncthing_config",
        "a sincronia com o celular é a do app novo (R5), sem Syncthing",
    ),
    (
        "syncthing_folder_id",
        "a sincronia com o celular é a do app novo (R5), sem Syncthing",
    ),
    (
        "sync_poll_seconds",
        "a sincronia nova avisa na hora, sem consultar de tempos em tempos",
    ),
    ("api_enabled", "o celular fala com o PC pelo canal iroh do app novo"),
    ("api_port", "o celular fala com o PC pelo canal iroh do app novo"),
    ("api_hosts", "o celular fala com o PC pelo canal iroh do app novo"),
    ("phone_access", "o celular fala com o PC pelo canal iroh do app novo"),
    ("phone_mailbox", "a fila de pedidos sem rede é a do canal novo (R5)"),
    ("phone_devices", "os aparelhos pareiam de novo pelo QR do app novo"),
    ("dopamine_playlists_dir", "as playlists são as do próprio app novo"),
    ("dopamine_db", "o uso das faixas vem na migração do Dopamine"),
];

fn config_hub(cfg: &serde_json::Map<String, Value>, a: &mut Alvo<'_>) {
    let b = |k: &str| cfg.get(k).and_then(Value::as_bool);
    let s = |k: &str| cfg.get(k).and_then(Value::as_str).map(str::to_string);
    let f = |k: &str| cfg.get(k).and_then(Value::as_f64);
    let mut tratadas: Vec<&str> = Vec::new();
    for (k, porque) in ABSORVIDAS_HUB {
        if cfg.contains_key(*k) {
            a.rel.item(O, AREA, format!("hub.{k}"), Estado::Absorvido, *porque);
            tratadas.push(k);
        }
    }
    let pasta = |k: &str| s(k).filter(|x| !x.is_empty()).map(PathBuf::from);
    if let Some(p) = pasta("flacs_dir") {
        campo!(a, "hub.flacs_dir", esteira.colecao, p);
    }
    if let Some(p) = pasta("prontos_dir") {
        campo!(a, "hub.prontos_dir", esteira.prontos, p);
    }
    if let Some(p) = pasta("staging_dir") {
        campo!(a, "hub.staging_dir", esteira.recebidos, p);
    }
    if let Some(p) = pasta("do_celular_dir") {
        campo!(a, "hub.do_celular_dir", esteira.do_celular, p);
    }
    tratadas.extend(["flacs_dir", "prontos_dir", "staging_dir", "do_celular_dir"]);
    if let Some(v) = b("enabled") {
        let pronta =
            !a.config.esteira.colecao.as_os_str().is_empty() && !a.config.esteira.prontos.as_os_str().is_empty();
        campo!(a, "hub.enabled", esteira.ligada, v && pronta);
        tratadas.push("enabled");
    }
    if let Some(v) = s("bitrate") {
        campo!(a, "hub.bitrate", esteira.taxa_opus, v);
        tratadas.push("bitrate");
    }
    if let Some(v) = cfg.get("max_cover").and_then(Value::as_u64) {
        campo!(a, "hub.max_cover", esteira.capa_max, v as u32);
        tratadas.push("max_cover");
    }
    for (k, n) in [
        ("verify_integrity", 0u8),
        ("fake_flac_check", 1),
        ("fake_flac_quarantine", 2),
        ("import_normalize", 3),
        ("genre_normalize", 4),
        ("lyrics_lrc", 5),
        ("lyrics_online", 6),
        ("playlists_sync", 7),
        ("propagate_removal", 8),
        ("library_json", 9),
        ("pc_stats", 10),
        ("keep_awake", 11),
    ] {
        let Some(v) = b(k) else { continue };
        let chave = format!("hub.{k}");
        match n {
            0 => campo!(a, &chave, esteira.verificar, v),
            1 => campo!(a, &chave, esteira.flac_falso, v),
            2 => campo!(a, &chave, esteira.quarentena_flac_falso, v),
            3 => campo!(a, &chave, esteira.organizar_arquivos, v),
            4 => campo!(a, &chave, esteira.organizar_generos, v),
            5 => campo!(a, &chave, esteira.letras_lrc, v),
            6 => campo!(a, &chave, esteira.letras_online, v),
            7 => campo!(a, &chave, esteira.playlists_celular, v),
            8 => campo!(a, &chave, esteira.remocao_propagada, v),
            9 => campo!(a, &chave, esteira.biblioteca_json, v),
            10 => campo!(a, &chave, esteira.estatisticas_pc, v),
            _ => campo!(a, &chave, esteira.manter_acordado, v),
        }
        tratadas.push(k);
    }
    if let Some(v) = f("wishlist_hours") {
        campo!(a, "hub.wishlist_hours", esteira.wishlist_horas, v);
        tratadas.push("wishlist_hours");
    }
    if let Some(v) = f("loose_quiet_seconds") {
        campo!(
            a,
            "hub.loose_quiet_seconds",
            esteira.silencio_soltos_s,
            v.max(0.0) as u64
        );
        tratadas.push("loose_quiet_seconds");
    }
    for k in cfg.keys().filter(|k| !tratadas.contains(&k.as_str())) {
        a.rel.item(
            O,
            AREA,
            format!("hub.{k}"),
            Estado::Descartado,
            i18n::tr!("opção que o app novo não tem"),
        );
    }
}

fn conversor(casa: &Path, a: &mut Alvo<'_>) {
    let Some(cfg) = std::fs::read(casa.join(".audio_converter_gui_settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Map<String, Value>>(&b).ok())
    else {
        a.rel.item(
            O,
            AREA,
            ".audio_converter_gui_settings.json",
            Estado::Falhou,
            i18n::tr!("arquivo ilegível"),
        );
        return;
    };
    let b = |k: &str| cfg.get(k).and_then(Value::as_bool);
    let s = |k: &str| {
        cfg.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .filter(|x| !x.is_empty())
    };
    let mut tratadas: Vec<&str> = Vec::new();
    if let Some(p) = s("input_dir") {
        campo!(a, "conversor.input_dir", esteira.colecao, PathBuf::from(p));
    }
    if let Some(p) = s("output_dir") {
        campo!(a, "conversor.output_dir", esteira.prontos, PathBuf::from(p));
    }
    tratadas.extend(["input_dir", "output_dir"]);
    if let Some(v) = s("contact") {
        campo!(a, "conversor.contact", esteira.contato_musicbrainz, v);
        tratadas.push("contact");
    }
    if cfg.contains_key("acoustid_api_key") {
        let k = s("acoustid_api_key").unwrap_or_default();
        if k.is_empty() {
            a.rel.item(
                O,
                AREA,
                "conversor.acoustid_api_key",
                Estado::JaTinha,
                i18n::tr!("vazia"),
            );
        } else if a.cred.acoustid.chave.is_empty() {
            a.cred.acoustid.chave = k;
            a.rel.item(
                O,
                AREA,
                "conversor.acoustid_api_key",
                Estado::Importado,
                i18n::tr!("guardada nas credenciais (não aparece aqui)"),
            );
        } else if a.cred.acoustid.chave == k {
            a.rel.item(
                O,
                AREA,
                "conversor.acoustid_api_key",
                Estado::JaTinha,
                i18n::tr!("a mesma (não mostrada)"),
            );
        } else {
            a.rel.item(
                O,
                AREA,
                "conversor.acoustid_api_key",
                Estado::JaTinha,
                i18n::tr!("o app novo já tem outra chave; ficou a dele"),
            );
        }
        tratadas.push("acoustid_api_key");
    }
    if let Some(v) = b("fetch_missing") {
        campo!(a, "conversor.fetch_missing", esteira.completar_metadados, v);
        tratadas.push("fetch_missing");
    }
    if let Some(v) = b("review_uncertain") {
        campo!(a, "conversor.review_uncertain", esteira.revisar_incertas, v);
        tratadas.push("review_uncertain");
    }
    if let Some(v) = s("bitrate") {
        campo!(a, "conversor.bitrate", esteira.taxa_opus, v);
    }
    tratadas.push("bitrate");
    for (k, porque) in [
        (
            "format",
            i18n::tr!("a esteira converte para Opus; outros formatos pelo `audiophile converter` ou pelos perfis"),
        ),
        (
            "quality",
            i18n::tr!("a esteira usa a taxa (bitrate); outros ajustes pelos perfis"),
        ),
        ("workers", i18n::tr!("o app novo escolhe pelo número de núcleos")),
        ("threads", i18n::tr!("o app novo escolhe pelo número de núcleos")),
        ("ext", i18n::tr!("a extensão segue o formato")),
        ("rename_pattern", i18n::tr!("a esteira organiza pelos nomes da coleção")),
        ("recursive", i18n::tr!("a esteira sempre lê as subpastas")),
        ("overwrite", i18n::tr!("a esteira só reconverte o que mudou")),
        ("tags", i18n::tr!("a esteira sempre copia as tags")),
        (
            "art",
            i18n::tr!("a esteira sempre embute a capa (tamanho em hub.max_cover)"),
        ),
        (
            "verbose",
            i18n::tr!("os logs do app novo têm nível em Configurações › Avançado"),
        ),
        ("normalize", i18n::tr!("o ReplayGain vai nas tags; o player normaliza")),
        (
            "target_lufs",
            i18n::tr!("o ReplayGain vai nas tags; o player normaliza"),
        ),
        ("update", i18n::tr!("a esteira só reconverte o que mudou")),
        ("folder_cover", i18n::tr!("a capa da pasta vem junto quando existe")),
        ("always_reencode", i18n::tr!("a esteira só reconverte o que mudou")),
        ("replaygain", i18n::tr!("a esteira sempre calcula o ReplayGain")),
        ("max_cover", i18n::tr!("vem de hub.max_cover")),
        ("playlists", i18n::tr!("vem de hub.playlists_sync")),
        ("tray", i18n::tr!("a bandeja é do app novo (Configurações › Sistema)")),
        ("notify", i18n::tr!("os avisos são do app novo")),
        ("advanced", i18n::tr!("estado da janela do conversor antigo")),
        ("theme", i18n::tr!("o tema é o do app novo")),
        ("watch", i18n::tr!("a esteira vigia as pastas sempre que está ligada")),
        ("auto_output", i18n::tr!("a saída é a pasta dos prontos")),
    ] {
        if cfg.contains_key(k) {
            a.rel.item(O, AREA, format!("conversor.{k}"), Estado::Absorvido, porque);
            tratadas.push(k);
        }
    }
    for k in cfg.keys().filter(|k| !tratadas.contains(&k.as_str())) {
        a.rel.item(
            O,
            AREA,
            format!("conversor.{k}"),
            Estado::Descartado,
            i18n::tr!("opção que o app novo não tem"),
        );
    }
    if casa.join(".audio_converter_profiles.json").is_file() {
        a.rel.item(
            O,
            AREA,
            ".audio_converter_profiles.json",
            Estado::Absorvido,
            i18n::tr!("o app novo lê os mesmos perfis (Configurações › Esteira › Perfis)"),
        );
    }
    if casa.join(".audio_converter_cache.sqlite").is_file() {
        a.rel.item(
            O,
            AREA,
            ".audio_converter_cache.sqlite",
            Estado::Absorvido,
            i18n::tr!("o cache de buscas do MusicBrainz é refeito pelo app novo"),
        );
    }
}
