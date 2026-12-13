//! A migração inteira sobre origens de mentira: simular não muda nada, aplicar traz tudo uma vez só,
//! segredos não aparecem no relatório e desfazer devolve o perfil como era.

use std::path::{Path, PathBuf};

use core_store::{Banco, Faixa};

use super::*;

const SENHA: &str = "senha-do-soulseek-de-teste";
const TOKEN: &str = "token-listenbrainz-de-teste";
const CHAVE: &str = "chave-acoustid-de-teste";
// ticks do .NET de 01/01/2020 00:00 UTC
const TICKS_2020: i64 = 637_134_336_000_000_000;

fn raiz_teste(nome: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("audiophile-migra-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(&r).unwrap();
    r
}

fn dopamine(raiz: &Path, faixa: &str) {
    let d = raiz.join("Dopamine");
    std::fs::create_dir_all(&d).unwrap();
    let c = rusqlite::Connection::open(d.join("Dopamine.db")).unwrap();
    c.execute_batch(
        "CREATE TABLE Folder (FolderID INTEGER PRIMARY KEY, Path TEXT, SafePath TEXT, ShowInCollection INTEGER);
         CREATE TABLE Track (TrackID INTEGER PRIMARY KEY, Path TEXT, Rating INTEGER, NewRating INT, Love INTEGER,
            PlayCount INTEGER, SkipCount INTEGER, DateLastPlayed INTEGER, DateAdded INTEGER);
         CREATE TABLE RemovedTrack (TrackID INTEGER PRIMARY KEY, Path TEXT);
         CREATE TABLE QueuedTrack (QueuedTrackID INTEGER PRIMARY KEY, Path TEXT);",
    )
    .unwrap();
    c.execute(
        "INSERT INTO Track (Path, Rating, NewRating, Love, PlayCount, SkipCount, DateLastPlayed, DateAdded)
         VALUES (?1, NULL, 8, 1, 5, 2, ?2, ?2)",
        rusqlite::params![faixa.to_uppercase(), TICKS_2020],
    )
    .unwrap();
    c.execute(
        "INSERT INTO Track (Path, Rating, NewRating, Love, PlayCount, SkipCount, DateLastPlayed, DateAdded)
         VALUES ('Z:\\sumiu.flac', NULL, 0, 0, 1, 0, 0, 0)",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO Folder (Path, ShowInCollection) VALUES ('Z:\\outra', 1)",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO QueuedTrack (Path) VALUES ('x')", []).unwrap();
    std::fs::write(
        d.join("config.json"),
        format!(
            r#"{{"volume": 0.5, "language": "pt-BR", "replayGainMode": "album", "useReplayGainNormalization": true,
                "listenbrainzToken": "{TOKEN}", "enableListenbrainzScrobbling": true, "lastFmSessionKey": "sessao",
                "artistSplitSeparators": "[feat.][ft.][&]", "albumsRightPaneWidthPercent": 30, "chaveInventada": 1}}"#
        ),
    )
    .unwrap();
    let m = raiz.join("Musica-Dopamine").join("Playlists");
    std::fs::create_dir_all(m.join("Festa")).unwrap();
    std::fs::write(m.join("Festa").join("Sexta.m3u"), format!("{faixa}\r\n")).unwrap();
}

fn nicotine(raiz: &Path) {
    let d = raiz.join("nicotine").join("config");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("config"),
        format!(
            "[server]\nserver = ('server.slsknet.org', 2242)\nlogin = fulano\npassw = {SENHA}\n\
             userlist = [['amiga', 'nota', True, False, True, '', 'flag_BR']]\nautosearch = ['radiohead kid a']\n\
             banlist = ['chato']\n[transfers]\nuploadslots = 5\nshared = [('musica', 'D:\\\\m')]\n\
             incompletedir = ${{NICOTINE_DATA_HOME}}\\incomplete\n[ui]\ndark_mode = True\n\
             [statistics]\nsince_timestamp = 100\ncompleted_downloads = 7\nstarted_downloads = 8\n"
        ),
    )
    .unwrap();
    std::fs::write(
        raiz.join("nicotine").join("downloads.json"),
        r#"[["bia", "@@x\\A\\01.flac", "D:\\in", "Queued", 10, 0, {}], ["bia", "@@x\\A\\02.flac", "D:\\in", "Finished", 10, 10, {}]]"#,
    )
    .unwrap();
}

fn hub(raiz: &Path) {
    let d = raiz.join("hub");
    std::fs::create_dir_all(&d).unwrap();
    let c = rusqlite::Connection::open(d.join("hub.sqlite3")).unwrap();
    c.execute_batch(
        "CREATE TABLE requests (id TEXT PRIMARY KEY, kind TEXT, origin TEXT, state TEXT, title TEXT, src_dir TEXT,
            album_dir TEXT, files TEXT DEFAULT '[]', outputs TEXT DEFAULT '[]', report TEXT DEFAULT '{}',
            error TEXT DEFAULT '', attempts INTEGER DEFAULT 0, created REAL, updated REAL, query TEXT,
            search_id TEXT, candidate TEXT DEFAULT '{}', idem_key TEXT);
         CREATE TABLE request_events (id INTEGER PRIMARY KEY, request_id TEXT, ts REAL, from_state TEXT,
            to_state TEXT, reason TEXT DEFAULT '', data TEXT DEFAULT '{}');
         CREATE TABLE peer_stats (user TEXT PRIMARY KEY, ok INTEGER, failed INTEGER, updated REAL);
         CREATE TABLE devices (id TEXT);
         INSERT INTO requests (id, kind, origin, state, title, created, updated)
            VALUES ('p1', 'pasta', 'auxio', 'sem_celular', 'Artista - Álbum', 1.5, 2.5);
         INSERT INTO request_events (request_id, ts, from_state, to_state) VALUES ('p1', 1.5, NULL, 'novo');
         INSERT INTO request_events (request_id, ts, from_state, to_state) VALUES ('p1', 2.5, 'novo', 'sem_celular');
         INSERT INTO peer_stats VALUES ('bia', 3, 1, 9.0);
         INSERT INTO devices VALUES ('celular');",
    )
    .unwrap();
    std::fs::write(
        d.join("config.json"),
        r#"{"bitrate": "192k", "flacs_dir": "D:\\flacs", "api_port": 1, "enabled": true}"#,
    )
    .unwrap();
    let casa = raiz.join("casa");
    std::fs::create_dir_all(&casa).unwrap();
    std::fs::write(
        casa.join(".audio_converter_gui_settings.json"),
        format!(r#"{{"acoustid_api_key": "{CHAVE}", "workers": 8, "coisa_nova": 1}}"#),
    )
    .unwrap();
}

/// O perfil novo: uma faixa na coleção, nota 2 e uma tocada já feitas aqui.
fn perfil(raiz: &Path) -> (Locais, String) {
    let dados = raiz.join("perfil");
    std::fs::create_dir_all(&dados).unwrap();
    let locais = Locais::em(&dados);
    let faixa = "D:\\m\\a.flac".to_string();
    let mut b = Banco::abrir(&locais.banco()).unwrap();
    let p = b.adicionar_pasta("D:\\m").unwrap();
    b.gravar_faixas(
        p,
        &[Faixa {
            caminho: faixa.clone(),
            nome_arquivo: "a.flac".into(),
            titulo: "A".into(),
            ..Default::default()
        }],
    )
    .unwrap();
    b.definir_nota(std::slice::from_ref(&faixa), 2).unwrap();
    b.contar_reproducao(&faixa, 10).unwrap();
    drop(b);
    let mut cfg = Config::default();
    cfg.audio.volume = 40; // escolha feita no app novo: tem que ficar
    cfg.biblioteca.pastas = vec![PathBuf::from("D:\\m")];
    cfg.gravar(&locais.config).unwrap();
    (locais, faixa)
}

fn uso(locais: &Locais, faixa: &str) -> (u32, i64, u32, u32, i64, i64) {
    let c = rusqlite::Connection::open(locais.banco()).unwrap();
    c.query_row(
        "SELECT nota, amada, tocada_vezes, pulada_vezes, tocada_em, adicionada_em FROM faixas WHERE caminho = ?1",
        [faixa],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )
    .unwrap()
}

#[test]
#[cfg(windows)] // a instalação antiga de exemplo é a do Windows (caminhos com barra invertida)
fn simular_aplicar_e_desfazer() {
    let raiz = raiz_teste("tudo");
    let (locais, faixa) = perfil(&raiz);
    dopamine(&raiz, &faixa);
    nicotine(&raiz);
    hub(&raiz);
    let o = Origens::em(&raiz);
    assert!(o.dopamine.is_some() && o.dopamine_musica.is_some() && o.nicotine.is_some());
    assert!(o.hub.is_some() && o.conversor.is_some());
    let antes_cfg = std::fs::read(&locais.config).unwrap();
    let antes = uso(&locais, &faixa);

    // simular: o relatório completo, nada muda
    let s = simular(&locais, &o).unwrap();
    assert!(s.simulacao);
    assert_eq!(s.falhas(), 0, "{}", s.texto());
    // cada coisa aparece uma vez só no relatório (o "enabled" do hub saía como "já tinha" e "descartado")
    let mut vistos = std::collections::HashSet::new();
    for i in &s.itens {
        assert!(
            vistos.insert((i.origem.clone(), i.area.clone(), i.nome.clone())),
            "repetido: {} {}",
            i.area,
            i.nome
        );
    }
    assert_eq!(std::fs::read(&locais.config).unwrap(), antes_cfg);
    assert_eq!(uso(&locais, &faixa), antes);
    assert!(!locais.credenciais().exists());
    assert!(pontos(&locais).is_empty());

    // aplicar
    let r = aplicar(&locais, &o).unwrap();
    assert_eq!(r.falhas(), 0, "{}", r.texto());
    let texto = r.texto();
    for segredo in [SENHA, TOKEN, CHAVE, "sessao"] {
        assert!(!texto.contains(segredo), "segredo no relatório: {segredo}");
    }
    let (nota, amada, tocadas, puladas, tocada_em, entrou) = uso(&locais, &faixa);
    assert_eq!(
        (nota, amada, tocadas, puladas),
        (4, 1, 6, 2),
        "nota maior, amei, tocadas e puladas somadas"
    );
    assert_eq!(tocada_em, 1_577_836_800);
    assert_eq!(entrou, 1_577_836_800, "a data de entrada fica com a mais antiga");
    assert!(
        texto.contains("Z:\\sumiu.flac"),
        "a faixa fora da coleção aparece no relatório"
    );
    assert!(
        texto.contains("chaveInventada"),
        "configuração desconhecida aparece no relatório"
    );

    let cfg = Config::ler(&locais.config).unwrap();
    assert_eq!(cfg.audio.volume, 40, "a escolha do app novo fica");
    assert_eq!(cfg.audio.replaygain, "album");
    assert_eq!(cfg.interface.idioma, "pt-BR");
    assert_eq!(cfg.biblioteca.separadores_artista, ["feat.", "ft.", "&"]);
    assert!(cfg.biblioteca.pastas.contains(&PathBuf::from("Z:\\outra")));
    assert!(cfg.listenbrainz.ligado);
    let s = &cfg.soulseek;
    assert_eq!(s.usuario, "fulano");
    assert_eq!(s.transferencias.vagas, 5);
    assert_eq!(s.amigos.len(), 1);
    assert_eq!(s.amigos[0].pais, "BR");
    assert!(s.amigos[0].confiavel && s.amigos[0].avisar && !s.amigos[0].prioridade);
    assert_eq!(s.banidos, ["chato"]);
    assert_eq!(s.busca.desejos[0].termo, "radiohead kid a");
    assert_eq!(s.transferencias.compartilhadas[0].caminho, PathBuf::from("D:\\m"));
    assert_eq!(
        s.transferencias.pasta_incompletos,
        raiz.join("nicotine").join("incomplete"),
        "${{NICOTINE_DATA_HOME}} expandido"
    );
    assert_eq!(s.estatisticas.downloads_concluidos, 7);
    assert_eq!(cfg.esteira.taxa_opus, "192k");
    assert_eq!(cfg.esteira.colecao, PathBuf::from("D:\\flacs"));

    let cred = Credenciais::ler(&locais.credenciais());
    assert_eq!(cred.soulseek.senha, SENHA);
    assert_eq!(cred.listenbrainz.token, TOKEN);
    assert_eq!(cred.acoustid.chave, CHAVE);
    assert!(
        cred.lastfm.sessao.is_empty(),
        "a sessão do Last.fm do Dopamine não serve aqui"
    );

    let b = Banco::abrir(&locais.banco()).unwrap();
    let p = b.pedido("p1").unwrap().unwrap();
    assert_eq!(p.estado, "pronto");
    assert_eq!(p.criado, 1_500);
    assert_eq!(b.linha_do_tempo("p1").unwrap().len(), 2);
    assert_eq!(b.reputacao("bia").unwrap().entregas, 3);
    let pls = b.playlists().unwrap();
    assert_eq!(pls.len(), 1);
    assert_eq!(pls[0].nome, "Sexta");
    assert_eq!(b.faixas_da_playlist(pls[0].id).unwrap(), std::slice::from_ref(&faixa));
    assert_eq!(b.pastas_playlist().unwrap()[0].nome, "Festa");
    drop(b);
    let fila = slsk_client::download::ler_lista(&locais.dados.join("soulseek").join("transferencias.json"));
    assert_eq!(
        fila.downloads.len(),
        1,
        "só o download que não terminou volta para a fila"
    );

    // de novo: nada soma duas vezes
    let r2 = aplicar(&locais, &o).unwrap();
    assert_eq!(r2.falhas(), 0);
    assert_eq!(uso(&locais, &faixa).2, 6);
    let b = Banco::abrir(&locais.banco()).unwrap();
    assert_eq!(b.reputacao("bia").unwrap().entregas, 3);
    assert_eq!(b.playlists().unwrap().len(), 1);
    drop(b);
    assert_eq!(
        Config::ler(&locais.config)
            .unwrap()
            .soulseek
            .estatisticas
            .downloads_concluidos,
        7
    );
    assert_eq!(
        slsk_client::download::ler_lista(&locais.dados.join("soulseek").join("transferencias.json"))
            .downloads
            .len(),
        1
    );
    assert_eq!(pontos(&locais).len(), 2);

    // desfazer as duas: o perfil volta ao que era
    desfazer(&locais, None).unwrap();
    desfazer(&locais, None).unwrap();
    assert_eq!(std::fs::read(&locais.config).unwrap(), antes_cfg);
    assert_eq!(uso(&locais, &faixa), antes);
    assert!(!locais.credenciais().exists(), "não existia antes: desfazer apaga");
    assert!(desfazer(&locais, None).is_err(), "sem ponto que não foi desfeito");
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn sem_origens() {
    let raiz = raiz_teste("vazio");
    let locais = Locais::em(&raiz.join("perfil"));
    let o = Origens::em(&raiz);
    assert!(!o.alguma());
    assert!(matches!(simular(&locais, &o), Err(ErroMigracao::SemOrigens)));
    assert!(descrever(&o).is_empty());
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn ticks() {
    assert_eq!(dopamine::ticks_para_unix(TICKS_2020), 1_577_836_800);
    assert_eq!(dopamine::ticks_para_unix(0), 0);
}
