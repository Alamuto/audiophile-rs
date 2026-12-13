//! Nicotine+: o `config` (opção a opção, as mesmas que a R3 espelhou em `ConfigSoulseek`), a senha
//! (passa de arquivo para arquivo, nunca aparece), a fila de downloads que não terminou e o histórico
//! das conversas.
//!
//! Como no Dopamine, uma opção só entra onde o app novo ainda está no padrão.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Debug;
use std::path::{Path, PathBuf};

use serde_json::Value;
use slsk_client::config::{Agrupar, Amigo, Desejo, Limite, Pasta};
use slsk_client::filtro::Filtros;

use super::pyval::ler_ini;
use super::{Alvo, Estado, Relatorio};
use crate::config::Config;

const O: &str = "nicotine";
const AREA: &str = "Configurações";

fn por<T: PartialEq + Debug>(rel: &mut Relatorio, chave: &str, atual: &mut T, padrao: T, novo: T, mostrar: bool) {
    let ver = |v: &T| {
        if mostrar {
            format!("{v:?}")
        } else {
            i18n::tr!("(não mostrado)").to_string()
        }
    };
    if *atual == novo {
        rel.item(O, AREA, chave, Estado::JaTinha, ver(&novo));
    } else if *atual == padrao {
        let det = ver(&novo);
        *atual = novo;
        rel.item(O, AREA, chave, Estado::Importado, det);
    } else {
        rel.item(
            O,
            AREA,
            chave,
            Estado::JaTinha,
            i18n::trf!(
                "ficou a escolha do app novo ({atual}); o Nicotine+ tinha {nic}",
                atual = ver(atual),
                nic = ver(&novo)
            ),
        );
    }
}

macro_rules! campo {
    ($a:expr, $chave:expr, $($c:ident).+, $novo:expr) => {{
        let novo = $novo;
        let padrao = Config::default().soulseek.$($c).+;
        por(&mut $a.rel, $chave, &mut $a.config.soulseek.$($c).+, padrao, novo, true);
    }};
    ($a:expr, $chave:expr, $($c:ident).+, $novo:expr, oculto) => {{
        let novo = $novo;
        let padrao = Config::default().soulseek.$($c).+;
        por(&mut $a.rel, $chave, &mut $a.config.soulseek.$($c).+, padrao, novo, false);
    }};
}

fn ler_config(dir: &Path) -> Option<BTreeMap<String, Value>> {
    let texto = std::fs::read_to_string(dir.join("config").join("config")).ok()?;
    let mut m = BTreeMap::new();
    for (secao, chaves) in ler_ini(&texto) {
        for (k, v) in chaves {
            m.insert(format!("{secao}.{k}"), v);
        }
    }
    Some(m)
}

pub fn resumo(dir: &Path) -> String {
    let Some(c) = ler_config(dir) else {
        return i18n::tr!("configuração ilegível").into();
    };
    let n = |k: &str| c.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    let downloads = std::fs::read(dir.join("downloads.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .map_or(0, |v| v.len());
    i18n::trf!(
        "{c} pastas compartilhadas, {a} amigos, {d} downloads na lista",
        c = n("transfers.shared"),
        a = n("server.userlist"),
        d = downloads
    )
}

/// `${NICOTINE_DATA_HOME}` e companhia, como o Nicotine+ expande.
fn pasta(v: &Value, dados: &Path) -> Option<PathBuf> {
    let s = v.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    let s = s
        .replace("${NICOTINE_DATA_HOME}", &dados.to_string_lossy())
        .replace("${NICOTINE_HOME}", &dados.to_string_lossy());
    Some(PathBuf::from(s))
}

fn textos(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn pastas(v: &Value) -> Vec<Pasta> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let p = p.as_array()?;
                    Some(Pasta {
                        nome: p.first()?.as_str()?.to_string(),
                        caminho: PathBuf::from(p.get(1)?.as_str()?),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn limite(v: &Value) -> Limite {
    match v.as_str() {
        Some("primary") => Limite::Principal,
        Some("alternative") => Limite::Alternativo,
        _ => Limite::Sem,
    }
}

fn agrupar(v: &Value) -> Agrupar {
    match v.as_str() {
        Some("user_grouping") => Agrupar::Usuario,
        Some("folder_grouping") => Agrupar::Pasta,
        _ => Agrupar::Nada,
    }
}

fn filtros(v: &Value) -> Filtros {
    let a = v.as_array().cloned().unwrap_or_default();
    let s = |i: usize| a.get(i).and_then(Value::as_str).unwrap_or_default().to_string();
    let b = |i: usize| a.get(i).and_then(Value::as_bool).unwrap_or(false);
    Filtros {
        incluir: s(0),
        excluir: s(1),
        tamanho: s(2),
        bitrate: s(3),
        vaga_livre: b(4),
        pais: s(5),
        tipo: s(6),
        duracao: s(7),
        so_publicos: b(8),
    }
}

/// Opções da janela GTK do Nicotine+ (cores, fontes, abas, colunas, posição) ou das partes dele que
/// não existem aqui.
fn descartada(k: &str) -> Option<&'static str> {
    let (secao, chave) = k.split_once('.')?;
    Some(match secao {
        "ui" | "columns" | "userbrowse" => {
            i18n::tr!("aparência da janela do Nicotine+ (o app novo tem o próprio tema)")
        }
        "urls" => i18n::tr!("o app novo abre links no navegador do sistema"),
        "players" => i18n::tr!("o \"tocando agora\" do app novo é o próprio player (formato em Conversas)"),
        "plugins" => {
            i18n::tr!("os plugins do Nicotine+ não vêm; a ponte com o Audiophile antigo agora é o próprio app")
        }
        "words" => i18n::tr!("censura e troca de palavras não existem no app novo"),
        "logging" if chave.ends_with("dir") || chave.ends_with("timestamp") || chave.starts_with("debug") => {
            i18n::tr!("o app novo guarda os históricos e logs na pasta de dados dele")
        }
        "logging" if chave == "logcollapsed" => {
            i18n::tr!("o app novo guarda os históricos e logs na pasta de dados dele")
        }
        "transfers" if chave.ends_with("doubleclick") || chave.ends_with("expanded") => {
            i18n::tr!("comportamento de clique e árvore da janela do Nicotine+")
        }
        "transfers" if chave == "downloadregexp" => i18n::tr!("calculado a partir dos filtros de download"),
        "searches" if chave == "expand_searches" || chave == "filters_visible" => {
            i18n::tr!("comportamento da janela do Nicotine+")
        }
        "server" if chave == "ctcpmsgs" => i18n::tr!("o app novo não responde CTCP"),
        "notifications" if chave == "notification_tab_colors" => {
            i18n::tr!("as abas do app novo mostram o não lido de outro jeito")
        }
        "userinfo" if chave == "pic" => return None,
        _ => return None,
    })
}

pub fn importar(dir: &Path, a: &mut Alvo<'_>) {
    let Some(c) = ler_config(dir) else {
        a.rel.item(
            O,
            AREA,
            "config",
            Estado::Falhou,
            i18n::tr!("arquivo ausente ou ilegível"),
        );
        return;
    };
    let mut tratadas: HashSet<String> = HashSet::new();
    let mut tem = |k: &str| -> Option<Value> {
        tratadas.insert(k.to_string());
        c.get(k).cloned()
    };

    // conta
    if let Some(v) = tem("server.server")
        && let Some(arr) = v.as_array()
    {
        if let Some(h) = arr.first().and_then(Value::as_str) {
            campo!(a, "server.server", servidor, h.to_string());
        }
        if let Some(p) = arr.get(1).and_then(Value::as_u64) {
            campo!(a, "server.server (porta)", porta_servidor, p as u16);
        }
    }
    if let Some(v) = tem("server.login") {
        let u = v.as_str().unwrap_or_default().to_string();
        if !u.is_empty() {
            campo!(a, "server.login", usuario, u, oculto);
        }
    }
    if let Some(v) = tem("server.passw") {
        let s = v.as_str().unwrap_or_default().to_string();
        if s.is_empty() {
            a.rel.item(O, AREA, "server.passw", Estado::JaTinha, i18n::tr!("vazia"));
        } else if a.cred.soulseek.senha == s {
            a.rel.item(
                O,
                AREA,
                "server.passw",
                Estado::JaTinha,
                i18n::tr!("a mesma (não mostrada)"),
            );
        } else if a.cred.soulseek.senha.is_empty() {
            a.cred.soulseek.senha = s;
            a.rel.item(
                O,
                AREA,
                "server.passw",
                Estado::Importado,
                i18n::tr!("guardada nas credenciais (não aparece aqui)"),
            );
        } else {
            a.rel.item(
                O,
                AREA,
                "server.passw",
                Estado::JaTinha,
                i18n::tr!("o app novo já tem outra senha; ficou a dele (não mostrada)"),
            );
        }
    }
    if let Some(v) = tem("server.interface") {
        campo!(
            a,
            "server.interface",
            interface,
            v.as_str().unwrap_or_default().to_string()
        );
    }
    if let Some(v) = tem("server.portrange")
        && let Some(arr) = v.as_array()
        && let (Some(de), Some(ate)) = (arr.first().and_then(Value::as_u64), arr.get(1).and_then(Value::as_u64))
    {
        campo!(a, "server.portrange", porta_de, de as u16);
        campo!(a, "server.portrange (fim)", porta_ate, ate as u16);
    }
    if let Some(v) = tem("server.upnp").and_then(|v| v.as_bool()) {
        campo!(a, "server.upnp", mapear_porta, v);
    }
    if let Some(v) = tem("server.auto_connect_startup").and_then(|v| v.as_bool()) {
        campo!(a, "server.auto_connect_startup", conectar_ao_iniciar, v);
    }
    if let Some(v) = tem("server.autoreply") {
        campo!(
            a,
            "server.autoreply",
            resposta_automatica,
            v.as_str().unwrap_or_default().to_string()
        );
    }
    if let Some(v) = tem("server.autoaway").and_then(|v| v.as_u64()) {
        campo!(a, "server.autoaway", ausente_apos, v as u32);
    }
    if let Some(v) = tem("server.away").and_then(|v| v.as_bool()) {
        campo!(a, "server.away", ausente, v);
    }
    if let Some(v) = tem("server.private_chatrooms").and_then(|v| v.as_bool()) {
        campo!(a, "server.private_chatrooms", salas_privadas, v);
    }
    if let Some(v) = tem("server.autojoin") {
        juntar_lista(
            &mut a.rel,
            "server.autojoin",
            &mut a.config.soulseek.salas_ao_entrar,
            textos(&v),
        );
    }
    if let Some(v) = tem("server.banlist") {
        juntar_lista(&mut a.rel, "server.banlist", &mut a.config.soulseek.banidos, textos(&v));
    }
    if let Some(v) = tem("server.ignorelist") {
        juntar_lista(
            &mut a.rel,
            "server.ignorelist",
            &mut a.config.soulseek.ignorados,
            textos(&v),
        );
    }
    for (k, alvo) in [("server.ipignorelist", 0), ("server.ipblocklist", 1)] {
        if let Some(Value::Object(m)) = tem(k) {
            let destino = if alvo == 0 {
                &mut a.config.soulseek.ips_ignorados
            } else {
                &mut a.config.soulseek.ips_bloqueados
            };
            let mut novos = 0;
            for (ip, quem) in m {
                if let std::collections::btree_map::Entry::Vacant(e) = destino.entry(ip) {
                    e.insert(quem.as_str().unwrap_or_default().to_string());
                    novos += 1;
                }
            }
            let e = if novos > 0 { Estado::Importado } else { Estado::JaTinha };
            a.rel.item(O, AREA, k, e, i18n::trf!("{n} novos", n = novos));
        }
    }
    if let Some(v) = tem("server.userlist") {
        amigos(&v, a);
    }
    if let Some(v) = tem("server.autosearch") {
        let mut novos = 0;
        for t in textos(&v) {
            if !a
                .config
                .soulseek
                .busca
                .desejos
                .iter()
                .any(|d| d.termo.eq_ignore_ascii_case(&t))
            {
                a.config.soulseek.busca.desejos.push(Desejo {
                    termo: t,
                    automatico: false,
                    adicionado: a.agora.max(0) as u64,
                    filtros: None,
                    ignorados: Vec::new(),
                });
                novos += 1;
            }
        }
        let e = if novos > 0 { Estado::Importado } else { Estado::JaTinha };
        a.rel.item(
            O,
            AREA,
            i18n::tr!("server.autosearch (wishlist)"),
            e,
            i18n::trf!("{n} termos novos", n = novos),
        );
    }

    // transferências
    if let Some(v) = tem("transfers.incompletedir").and_then(|v| pasta(&v, dir)) {
        campo!(a, "transfers.incompletedir", transferencias.pasta_incompletos, v);
    }
    if let Some(v) = tem("transfers.downloaddir").and_then(|v| pasta(&v, dir)) {
        campo!(a, "transfers.downloaddir", transferencias.pasta_downloads, v);
    }
    if let Some(v) = tem("transfers.uploaddir").and_then(|v| pasta(&v, dir)) {
        campo!(a, "transfers.uploaddir", transferencias.pasta_recebidos, v);
    }
    let bools: [(&str, u8); 14] = [
        ("transfers.usernamesubfolders", 0),
        ("transfers.preferfriends", 1),
        ("transfers.fifoqueue", 2),
        ("transfers.usecustomban", 3),
        ("transfers.usecustomgeoblock", 4),
        ("transfers.reveal_buddy_shares", 5),
        ("transfers.reveal_trusted_shares", 6),
        ("transfers.friendsnolimits", 7),
        ("transfers.geoblock", 8),
        ("transfers.remotedownloads", 9),
        ("transfers.autoclear_downloads", 10),
        ("transfers.autoclear_uploads", 11),
        ("transfers.rescanonstartup", 12),
        ("transfers.enablefilters", 13),
    ];
    for (k, n) in bools {
        let Some(v) = tem(k).and_then(|v| v.as_bool()) else {
            continue;
        };
        match n {
            0 => campo!(a, k, transferencias.subpasta_por_usuario, v),
            1 => campo!(a, k, transferencias.amigos_primeiro, v),
            2 => campo!(a, k, transferencias.fila_em_ordem, v),
            3 => campo!(a, k, transferencias.usar_motivo_banido, v),
            4 => campo!(a, k, transferencias.usar_motivo_pais, v),
            5 => campo!(a, k, transferencias.revelar_amigos, v),
            6 => campo!(a, k, transferencias.revelar_confianca, v),
            7 => campo!(a, k, transferencias.amigos_sem_limite, v),
            8 => campo!(a, k, transferencias.bloqueio_paises, v),
            9 => campo!(a, k, transferencias.envio_remoto, v),
            10 => campo!(a, k, transferencias.limpar_downloads, v),
            11 => campo!(a, k, transferencias.limpar_envios, v),
            12 => campo!(a, k, transferencias.reescanear_ao_iniciar, v),
            _ => campo!(a, k, transferencias.filtros_download_ligados, v),
        }
    }
    let numeros: [(&str, u8); 9] = [
        ("transfers.uploadbandwidth", 0),
        ("transfers.uploadslots", 1),
        ("transfers.uploadlimit", 2),
        ("transfers.uploadlimitalt", 3),
        ("transfers.downloadlimit", 4),
        ("transfers.downloadlimitalt", 5),
        ("transfers.queuelimit", 6),
        ("transfers.filelimit", 7),
        ("transfers.uploadallowed", 8),
    ];
    for (k, n) in numeros {
        let Some(v) = tem(k).and_then(|v| v.as_u64()) else {
            continue;
        };
        let v = v as u32;
        match n {
            0 => campo!(a, k, transferencias.banda_envio, v),
            1 => campo!(a, k, transferencias.vagas, v),
            2 => campo!(a, k, transferencias.envio_kib, v),
            3 => campo!(a, k, transferencias.envio_alt_kib, v),
            4 => campo!(a, k, transferencias.download_kib, v),
            5 => campo!(a, k, transferencias.download_alt_kib, v),
            6 => campo!(a, k, transferencias.fila_mb, v),
            7 => campo!(a, k, transferencias.fila_arquivos, v),
            _ => campo!(a, k, transferencias.quem_envia, v),
        }
    }
    if let Some(v) = tem("transfers.useupslots").and_then(|v| v.as_bool()) {
        campo!(a, "transfers.useupslots", transferencias.vagas_por_banda, !v);
    }
    if let Some(v) = tem("transfers.limitby").and_then(|v| v.as_bool()) {
        campo!(a, "transfers.limitby", transferencias.limite_por_transferencia, !v);
    }
    if let Some(v) = tem("transfers.use_upload_speed_limit") {
        campo!(
            a,
            "transfers.use_upload_speed_limit",
            transferencias.limite_envio,
            limite(&v)
        );
    }
    if let Some(v) = tem("transfers.use_download_speed_limit") {
        campo!(
            a,
            "transfers.use_download_speed_limit",
            transferencias.limite_download,
            limite(&v)
        );
    }
    for (k, n) in [
        ("transfers.customban", 0),
        ("transfers.customgeoblock", 1),
        ("transfers.afterfinish", 2),
        ("transfers.afterfolder", 3),
    ] {
        let Some(v) = tem(k) else { continue };
        let v = v.as_str().unwrap_or_default().to_string();
        match n {
            0 => campo!(a, k, transferencias.motivo_banido, v),
            1 => campo!(a, k, transferencias.motivo_pais, v),
            2 => campo!(a, k, transferencias.ao_terminar, v),
            _ => campo!(a, k, transferencias.ao_terminar_pasta, v),
        }
    }
    if let Some(v) = tem("transfers.geoblockcc") {
        campo!(a, "transfers.geoblockcc", transferencias.paises_bloqueados, textos(&v));
    }
    if let Some(v) = tem("transfers.groupdownloads") {
        campo!(
            a,
            "transfers.groupdownloads",
            transferencias.agrupar_downloads,
            agrupar(&v)
        );
    }
    if let Some(v) = tem("transfers.groupuploads") {
        campo!(a, "transfers.groupuploads", transferencias.agrupar_envios, agrupar(&v));
    }
    if let Some(v) = tem("transfers.downloadfilters") {
        let f: Vec<(String, bool)> = v
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        let x = x.as_array()?;
                        Some((
                            x.first()?.as_str()?.to_string(),
                            x.get(1).and_then(Value::as_bool).unwrap_or(true),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        campo!(a, "transfers.downloadfilters", transferencias.filtros_download, f);
    }
    for (k, n) in [
        ("transfers.shared", 0),
        ("transfers.buddyshared", 1),
        ("transfers.trustedshared", 2),
    ] {
        let Some(v) = tem(k) else { continue };
        let destino = match n {
            0 => &mut a.config.soulseek.transferencias.compartilhadas,
            1 => &mut a.config.soulseek.transferencias.so_amigos,
            _ => &mut a.config.soulseek.transferencias.de_confianca,
        };
        for p in pastas(&v) {
            let ja = destino.iter().any(|x| {
                core_store::migracao::chave_caminho(&x.caminho.to_string_lossy())
                    == core_store::migracao::chave_caminho(&p.caminho.to_string_lossy())
            });
            let nome = format!("{} ({})", p.nome, p.caminho.display());
            if ja {
                a.rel.item(O, AREA, format!("{k}: {nome}"), Estado::JaTinha, "");
            } else {
                destino.push(p);
                a.rel.item(
                    O,
                    AREA,
                    format!("{k}: {nome}"),
                    Estado::Importado,
                    i18n::tr!("o índice é refeito na próxima leitura"),
                );
            }
        }
    }

    // busca
    for (k, n) in [
        ("searches.maxresults", 0),
        ("searches.max_displayed_results", 1),
        ("searches.min_search_chars", 2),
    ] {
        let Some(v) = tem(k).and_then(|v| v.as_u64()) else {
            continue;
        };
        let v = v as u32;
        match n {
            0 => campo!(a, k, busca.max_resultados, v),
            1 => campo!(a, k, busca.max_mostrados, v),
            _ => campo!(a, k, busca.min_caracteres, v),
        }
    }
    for (k, n) in [
        ("searches.enable_history", 0),
        ("searches.enablefilters", 1),
        ("searches.private_search_results", 2),
        ("searches.search_results", 3),
    ] {
        let Some(v) = tem(k).and_then(|v| v.as_bool()) else {
            continue;
        };
        match n {
            0 => campo!(a, k, busca.historico_ligado, v),
            1 => campo!(a, k, busca.filtros_ligados, v),
            2 => campo!(a, k, busca.mostrar_privados, v),
            _ => campo!(a, k, busca.responder, v),
        }
    }
    if let Some(v) = tem("searches.group_searches") {
        campo!(a, "searches.group_searches", busca.agrupar, agrupar(&v));
    }
    if let Some(v) = tem("searches.defilter") {
        if v.as_array().is_some_and(|x| !x.is_empty()) {
            campo!(a, "searches.defilter", busca.filtros_padrao, filtros(&v));
        } else {
            a.rel
                .item(O, AREA, "searches.defilter", Estado::JaTinha, i18n::tr!("vazio"));
        }
    }
    if let Some(v) = tem("searches.history") {
        juntar_lista(
            &mut a.rel,
            "searches.history",
            &mut a.config.soulseek.busca.historico,
            textos(&v),
        );
    }
    for (k, campo_n) in [
        ("searches.filterin", "incluir"),
        ("searches.filterout", "excluir"),
        ("searches.filtersize", "tamanho"),
        ("searches.filterbr", "bitrate"),
        ("searches.filtercc", "pais"),
        ("searches.filtertype", "tipo"),
        ("searches.filterlength", "duracao"),
    ] {
        let Some(v) = tem(k) else { continue };
        let dest = a
            .config
            .soulseek
            .busca
            .historico_filtros
            .entry(campo_n.to_string())
            .or_default();
        let mut l = dest.clone();
        juntar_lista(&mut a.rel, k, &mut l, textos(&v));
        *dest = l;
    }

    // perfil e interesses
    if let Some(v) = tem("userinfo.descr") {
        campo!(
            a,
            "userinfo.descr",
            perfil.descricao,
            v.as_str().unwrap_or_default().to_string()
        );
    }
    if let Some(v) = tem("userinfo.pic") {
        if let Some(p) = pasta(&v, dir) {
            campo!(a, "userinfo.pic", perfil.imagem, p);
        } else {
            a.rel.item(O, AREA, "userinfo.pic", Estado::JaTinha, i18n::tr!("vazio"));
        }
    }
    if let Some(v) = tem("interests.likes") {
        juntar_lista(
            &mut a.rel,
            "interests.likes",
            &mut a.config.soulseek.interesses.gosta,
            textos(&v),
        );
    }
    if let Some(v) = tem("interests.dislikes") {
        juntar_lista(
            &mut a.rel,
            "interests.dislikes",
            &mut a.config.soulseek.interesses.nao_gosta,
            textos(&v),
        );
    }

    // conversas
    for (k, n) in [
        ("privatechat.store", 0),
        ("logging.privatechat", 1),
        ("logging.chatrooms", 2),
        ("logging.transfers", 3),
        ("words.tab", 4),
    ] {
        let Some(v) = tem(k).and_then(|v| v.as_bool()) else {
            continue;
        };
        match n {
            0 => campo!(a, k, conversas.reabrir_privadas, v),
            1 => campo!(a, k, conversas.guardar_privadas, v),
            2 => campo!(a, k, conversas.guardar_salas, v),
            3 => campo!(a, k, conversas.registrar_transferencias, v),
            _ => campo!(a, k, conversas.completar, v),
        }
    }
    for (k, n) in [
        ("logging.readroomlines", 0),
        ("logging.readprivatelines", 1),
        ("words.characters", 2),
    ] {
        let Some(v) = tem(k).and_then(|v| v.as_u64()) else {
            continue;
        };
        let v = v as u32;
        match n {
            0 => campo!(a, k, conversas.linhas_salas, v),
            1 => campo!(a, k, conversas.linhas_privadas, v),
            _ => campo!(a, k, conversas.completar_minimo, v),
        }
    }
    let mut abertas = textos(&tem("privatechat.users").unwrap_or_default());
    abertas.extend(textos(&tem("logging.private_chats").unwrap_or_default()));
    abertas.sort();
    abertas.dedup();
    juntar_lista(
        &mut a.rel,
        "privatechat.users",
        &mut a.config.soulseek.conversas.abertas,
        abertas,
    );
    tem("logging.rooms");

    // notificações
    for (k, n) in [
        ("notifications.notification_window_title", 0),
        ("notifications.notification_popup_sound", 1),
        ("notifications.notification_popup_file", 2),
        ("notifications.notification_popup_folder", 3),
        ("notifications.notification_popup_private_message", 4),
        ("notifications.notification_popup_chatroom", 5),
        ("notifications.notification_popup_chatroom_mention", 6),
        ("notifications.notification_popup_wish", 7),
    ] {
        let Some(v) = tem(k).and_then(|v| v.as_bool()) else {
            continue;
        };
        match n {
            0 => campo!(a, k, notificacoes.titulo_da_janela, v),
            1 => campo!(a, k, notificacoes.som, v),
            2 => campo!(a, k, notificacoes.arquivo_baixado, v),
            3 => campo!(a, k, notificacoes.pasta_baixada, v),
            4 => campo!(a, k, notificacoes.mensagem_privada, v),
            5 => campo!(a, k, notificacoes.sala, v),
            6 => campo!(a, k, notificacoes.mencao_sala, v),
            _ => campo!(a, k, notificacoes.desejo_encontrado, v),
        }
    }

    // estatísticas: somam (são contagens de outra janela de tempo)
    let st: Vec<u64> = [
        "statistics.since_timestamp",
        "statistics.started_downloads",
        "statistics.completed_downloads",
        "statistics.downloaded_size",
        "statistics.started_uploads",
        "statistics.completed_uploads",
        "statistics.uploaded_size",
    ]
    .iter()
    .map(|k| tem(k).and_then(|v| v.as_u64()).unwrap_or(0))
    .collect();
    if st.iter().skip(1).any(|&x| x > 0) && !a.ja_trouxe(O, "estatisticas", "statistics") {
        let e = &mut a.config.soulseek.estatisticas;
        if st[0] > 0 && (e.desde == 0 || st[0] < e.desde) {
            e.desde = st[0];
        }
        e.downloads_iniciados += st[1];
        e.downloads_concluidos += st[2];
        e.baixado += st[3];
        e.envios_iniciados += st[4];
        e.envios_concluidos += st[5];
        e.enviado += st[6];
        let resumo = i18n::trf!("{d} downloads e {e} envios somados", d = st[2], e = st[5]);
        a.rel.item(O, AREA, "statistics", Estado::Juntado, resumo.clone());
        a.marcar(O, "estatisticas", &resumo);
    }

    // o resto: da janela do Nicotine+ ou desconhecido (nada some calado)
    for k in c.keys().filter(|k| !tratadas.contains(*k)) {
        match descartada(k) {
            Some(porque) => a.rel.item(O, AREA, k.clone(), Estado::Descartado, porque),
            None => a.rel.item(
                O,
                AREA,
                k.clone(),
                Estado::Descartado,
                i18n::tr!("opção que o app novo não tem"),
            ),
        }
    }

    fila_de_downloads(dir, a);
    historicos(dir, a);
    if dir.join("publicfiles.dbn").is_file() {
        a.rel.item(
            O,
            i18n::tr!("Compartilhamento"),
            i18n::tr!("índice das pastas compartilhadas (*.dbn)"),
            Estado::Absorvido,
            i18n::tr!("o app novo refaz o índice dele lendo as mesmas pastas"),
        );
    }
    if dir.join("uploads.json").is_file() {
        a.rel.item(
            O,
            i18n::tr!("Transferências"),
            "uploads.json",
            Estado::Descartado,
            i18n::tr!("envios em andamento recomeçam quando quem pediu pedir de novo"),
        );
    }
}

/// Junta uma lista de textos (sem repetir, sem diferença de maiúsculas).
fn juntar_lista(rel: &mut Relatorio, chave: &str, destino: &mut Vec<String>, novos: Vec<String>) {
    let mut n = 0;
    for x in novos {
        if !destino.iter().any(|d| d.eq_ignore_ascii_case(&x)) {
            destino.push(x);
            n += 1;
        }
    }
    let e = if n > 0 { Estado::Importado } else { Estado::JaTinha };
    rel.item(O, AREA, chave, e, i18n::trf!("{n} novos", n = n));
}

fn amigos(v: &Value, a: &mut Alvo<'_>) {
    let mut novos = 0;
    for linha in v.as_array().into_iter().flatten() {
        let Some(l) = linha.as_array() else { continue };
        let Some(nome) = l.first().and_then(Value::as_str) else {
            continue;
        };
        if a.config
            .soulseek
            .amigos
            .iter()
            .any(|x| x.nome.eq_ignore_ascii_case(nome))
        {
            continue;
        }
        let b = |i: usize| l.get(i).and_then(Value::as_bool).unwrap_or(false);
        a.config.soulseek.amigos.push(Amigo {
            nome: nome.to_string(),
            nota: l.get(1).and_then(Value::as_str).unwrap_or_default().to_string(),
            avisar: b(2),
            prioridade: b(3),
            confiavel: b(4),
            visto: 0,
            pais: l
                .get(6)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim_start_matches("flag_")
                .to_uppercase(),
        });
        novos += 1;
    }
    let e = if novos > 0 { Estado::Importado } else { Estado::JaTinha };
    a.rel.item(
        O,
        AREA,
        i18n::tr!("server.userlist (amigos)"),
        e,
        i18n::trf!("{n} novos", n = novos),
    );
}

/// `downloads.json`: `[usuário, arquivo, pasta, estado, tamanho, feito, atributos]`. O que não terminou
/// entra na fila do app novo (retomado de onde parou, se o arquivo parcial estiver na pasta de
/// incompletos); o que terminou já está na coleção.
fn fila_de_downloads(dir: &Path, a: &mut Alvo<'_>) {
    const AREA_T: &str = "Transferências";
    let Some(v) = std::fs::read(dir.join("downloads.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
    else {
        return;
    };
    let lista = a.locais.dados.join("soulseek").join("transferencias.json");
    let mut g = slsk_client::download::ler_lista(&lista);
    let mut l = slsk_client::download::Lista::novo(g.downloads.iter().map(|t| t.id).max().unwrap_or(0) + 1);
    l.carregar(std::mem::take(&mut g.downloads));
    let (mut terminados, mut novos, mut ja) = (0, 0, 0);
    for d in &v {
        let Some(x) = d.as_array() else { continue };
        let s = |i: usize| x.get(i).and_then(Value::as_str).unwrap_or_default();
        if s(3) == "Finished" {
            terminados += 1;
            continue;
        }
        let (usuario, caminho) = (s(0), s(1));
        if usuario.is_empty() || caminho.is_empty() {
            continue;
        }
        if l.achar(usuario, caminho).is_some() {
            ja += 1;
            continue;
        }
        let tamanho = x.get(4).and_then(Value::as_u64).unwrap_or(0);
        l.adicionar(usuario, caminho, PathBuf::from(s(2)), tamanho, Vec::new());
        a.rel.item(
            O,
            AREA_T,
            format!("{usuario}: {caminho}"),
            Estado::Importado,
            i18n::tr!("volta para a fila de downloads"),
        );
        novos += 1;
    }
    if terminados > 0 {
        a.rel.item(
            O,
            AREA_T,
            i18n::trf!("{n} downloads concluídos", n = terminados),
            Estado::JaTinha,
            i18n::tr!("os arquivos já estão nas pastas; a lista de concluídos do Nicotine+ não vem"),
        );
    }
    if ja > 0 {
        a.rel.item(
            O,
            AREA_T,
            i18n::trf!("{n} downloads", n = ja),
            Estado::JaTinha,
            i18n::tr!("já estavam na fila do app novo"),
        );
    }
    if novos > 0 {
        g.downloads = l.itens.into_values().collect();
        if let Err(e) = slsk_client::download::gravar_lista(&lista, &g) {
            a.rel
                .item(O, AREA_T, "transferencias.json", Estado::Falhou, e.to_string());
        }
    }
}

/// Os históricos de conversa (`logs/private`, `logs/rooms`): o app novo lê o mesmo formato; um arquivo
/// que o app novo já tem não é tocado.
fn historicos(dir: &Path, a: &mut Alvo<'_>) {
    const AREA_C: &str = "Conversas";
    let destino = a.locais.dados.join("soulseek").join("conversas");
    for (sub, para) in [("private", "privadas"), ("rooms", "salas")] {
        let origem = dir.join("logs").join(sub);
        let Ok(it) = std::fs::read_dir(&origem) else { continue };
        let (mut novos, mut ja) = (0, 0);
        for e in it.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "log") {
                continue;
            }
            let alvo = destino.join(para).join(e.file_name());
            if alvo.exists() {
                ja += 1;
                continue;
            }
            let _ = std::fs::create_dir_all(alvo.parent().unwrap_or(&destino));
            match std::fs::copy(&p, &alvo) {
                Ok(_) => novos += 1,
                Err(err) => a
                    .rel
                    .item(O, AREA_C, p.display().to_string(), Estado::Falhou, err.to_string()),
            }
        }
        if novos + ja > 0 {
            let e = if novos > 0 { Estado::Importado } else { Estado::JaTinha };
            a.rel.item(
                O,
                AREA_C,
                sub,
                e,
                i18n::trf!("{n} históricos copiados, {j} já existiam", n = novos, j = ja),
            );
        }
    }
}
