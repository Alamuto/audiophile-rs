//! O mundo falso da bancada: um perfil `--portatil` montado do zero, com configuração e biblioteca geradas.
//!
//! A biblioteca é sintética (só linhas no banco, nenhum arquivo de áudio): de 0 a 500 mil faixas, com tags
//! quebradas, campos vazios, nomes enormes, Unicode de todo tipo (combinantes, emoji, escrita da direita,
//! CJK, controle), anos e durações absurdos e capas estranhas (1×1, 4000×8, PNG corrompido). Mesma semente,
//! mesma biblioteca.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Uma configuração de computador e de app (uma dimensão por campo).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Cenario {
    /// Nome curto, usado nas pastas e no relatório.
    pub nome: String,
    pub largura: f32,
    pub altura: f32,
    /// Escala da tela (1.0 = 100%).
    pub escala: f32,
    /// escuro, claro, preto.
    pub tema: String,
    /// Código do idioma, ou `longo` (o pseudo-idioma 40% maior).
    pub idioma: String,
    /// Faixas na biblioteca gerada.
    pub faixas: usize,
    /// Núcleos que o processo pode usar (0 = todos).
    pub nucleos: usize,
    /// Limite de memória do processo em MB (0 = sem limite).
    pub memoria_mb: usize,
    /// normal, lento (cada consulta ao banco demora mais) ou cheio (o banco não cresce mais).
    pub disco: String,
    /// Tamanho do texto (1.0 = normal).
    pub texto: f32,
    /// Movimento reduzido.
    pub reduzido: bool,
    /// Semente das bibliotecas e das sequências aleatórias.
    pub semente: u64,
    /// Buscas na internet ligadas (letras, MusicBrainz, capas, fotos). Sem elas, o padrão: nenhuma sai do PC
    /// de qualquer jeito (o proxy é falso), mas as tentativas com espera de verdade não seguram a bancada.
    pub online: bool,
    /// O modo toque: auto, sempre ou nunca.
    pub toque: String,
    /// Alto contraste.
    pub contraste: bool,
}

impl Default for Cenario {
    fn default() -> Self {
        Cenario {
            nome: "padrao".into(),
            largura: 1360.0,
            altura: 860.0,
            escala: 1.0,
            tema: "escuro".into(),
            idioma: "pt-BR".into(),
            faixas: 2_000,
            nucleos: 0,
            memoria_mb: 0,
            disco: "normal".into(),
            texto: 1.0,
            reduzido: true,
            semente: 1,
            online: false,
            toque: "auto".into(),
            contraste: false,
        }
    }
}

/// Um gerador pequeno e reprodutível (xorshift64*).
pub struct Sorteio(u64);

impl Sorteio {
    pub fn new(semente: u64) -> Self {
        Sorteio(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn n(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Um número em `0..ate` (`ate` > 0).
    pub fn ate(&mut self, ate: usize) -> usize {
        (self.n() % ate.max(1) as u64) as usize
    }
    pub fn chance(&mut self, por_mil: u64) -> bool {
        self.n() % 1000 < por_mil
    }
    pub fn de<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.ate(v.len())]
    }
}

const PALAVRAS: &[&str] = &[
    "Noite",
    "Azul",
    "Love",
    "Sombra",
    "Rio",
    "Fogo",
    "Eterno",
    "Dream",
    "Luz",
    "Silêncio",
    "Cidade",
    "Mar",
    "Tempo",
    "Ghost",
    "Coração",
    "Estrada",
    "Saudade",
    "Neon",
    "Ouro",
    "Vento",
];
const ESTRANHOS: &[&str] = &[
    "Ǹ̷̡̛o̵̢͝ ̶̛͜ẑ̸a̷̢l̴g̶o̴",
    "東京事変 — 群青日和",
    "Ελληνικά τραγούδια",
    "Бесконечная песня",
    "שיר אהבה",
    "أغنية الحب",
    "😀🎸🔥 Emoji Band 🔥🎸😀",
    "ＦＵＬＬＷＩＤＴＨ",
    "Tab\tE\u{200B}spaço\u{FEFF}",
    "AC/DC: Back \\ In / Black",
    "...",
    "  espaços  nas  pontas  ",
    "Ünïcödé Ñoño Çà Øre",
    "한국어 노래 제목",
    "x",
    "Sigur Rós — ( )",
    "Björk feat. Thom & Jonny; Others / Mais",
];

fn longo(s: &mut Sorteio) -> String {
    let n = 12 + s.ate(40);
    (0..n).map(|_| *s.de(PALAVRAS)).collect::<Vec<_>>().join(" ")
}

fn nome(s: &mut Sorteio) -> String {
    match s.ate(100) {
        0..=6 => s.de(ESTRANHOS).to_string(),
        7..=9 => longo(s),
        10 => String::new(),
        _ => {
            let n = 1 + s.ate(3);
            (0..n).map(|_| *s.de(PALAVRAS)).collect::<Vec<_>>().join(" ")
        }
    }
}

fn delimitado(v: &[String]) -> String {
    core_library::delimitado::para_delimitado(v)
}

/// Capas estranhas, guardadas como o app guarda (o hash vira o nome do arquivo).
fn capas(dir: &Path) -> Vec<core_store::Capa> {
    use image::{ImageBuffer, Rgb};
    let mut v = Vec::new();
    let mut guardar = |bytes: Vec<u8>| {
        if let Ok(c) = core_library::capas::guardar(dir, &bytes) {
            v.push(c);
        }
    };
    for (w, h) in [(1u32, 1u32), (600, 600), (4000, 8), (8, 3000), (300, 200)] {
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
            ImageBuffer::from_fn(w, h, |x, y| Rgb([(x * 7 % 256) as u8, (y * 13 % 256) as u8, 128]));
        let mut b = std::io::Cursor::new(Vec::new());
        if img.write_to(&mut b, image::ImageFormat::Png).is_ok() {
            guardar(b.into_inner());
        }
    }
    // PNG com o começo certo e o resto lixo
    let mut lixo = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    lixo.extend((0..4096u32).map(|i| (i * 31 % 251) as u8));
    guardar(lixo);
    v
}

/// Grava `n` faixas sintéticas no banco do perfil.
pub fn gerar_biblioteca(banco: &Path, dir_capas: &Path, n: usize, semente: u64) -> Result<(), String> {
    let mut b = core_store::Banco::abrir(banco).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(());
    }
    let raiz = RAIZ_FALSA;
    let pasta = b.adicionar_pasta(raiz).map_err(|e| e.to_string())?;
    let capas = capas(dir_capas);
    let mut s = Sorteio::new(semente);
    // ~12 faixas por álbum, ~4 álbuns por artista
    let artistas: Vec<String> = (0..(n / 48).max(1)).map(|_| nome(&mut s)).collect();
    let mut lote = Vec::with_capacity(5_000);
    let mut i = 0;
    while i < n {
        let artista = s.de(&artistas).clone();
        let album = nome(&mut s);
        let faixas_album = 1 + s.ate(24);
        let ano = match s.ate(50) {
            0 => 0,
            1 => 9999,
            2 => 1,
            _ => 1950 + s.ate(76) as u32,
        };
        let genero = s
            .de(&["Rock", "MPB", "Jazz", "", "Électronique", "Hip-Hop/Rap", "クラシック"])
            .to_string();
        let capa = (!capas.is_empty() && !s.chance(150)).then(|| s.de(&capas).clone());
        let dir_album = format!("{raiz}\\{}\\{}", artista.replace('\\', "_"), album.replace('\\', "_"));
        for k in 0..faixas_album {
            if i >= n {
                break;
            }
            let titulo = nome(&mut s);
            let formato = s.de(&["flac", "mp3", "opus", "m4a", "wav", "ogg"]).to_string();
            let arquivo = format!("{:02} {}.{formato}", k + 1, titulo.replace(['\\', '/'], "_"));
            let artistas_faixa = if s.chance(80) {
                vec![artista.clone(), s.de(&artistas).clone()]
            } else {
                vec![artista.clone()]
            };
            let caminho = format!("{dir_album}\\{arquivo}#{i}");
            let quebrada = s.chance(15);
            let artistas_album = vec![artista.clone()];
            lote.push(core_store::Faixa {
                caminho: caminho.clone(),
                nome_arquivo: arquivo,
                tamanho: 1_000_000 + s.n() % 90_000_000,
                modificado_ns: 1_600_000_000_000_000_000 + (s.n() % 1_000_000_000_000_000) as i64,
                criado_ns: 1_600_000_000_000_000_000,
                titulo: if quebrada { String::new() } else { titulo },
                artistas: delimitado(&artistas_faixa),
                artistas_album: delimitado(&artistas_album),
                album: album.clone(),
                generos: delimitado(std::slice::from_ref(&genero)),
                faixa_numero: if s.chance(30) { 0 } else { k as u32 + 1 },
                faixa_total: faixas_album as u32,
                disco_numero: 1,
                disco_total: 1,
                ano,
                nota: (s.ate(6) as u32) * 20,
                formato: formato.clone(),
                duracao_ms: match s.ate(60) {
                    0 => 0,
                    1 => 86_400_000 * 2,
                    _ => 60_000 + (s.n() % 540_000),
                },
                kbps: if formato == "flac" {
                    900 + s.ate(600) as u32
                } else {
                    320
                },
                taxa: *s.de(&[44_100, 48_000, 96_000, 192_000]),
                bits: *s.de(&[16, 24, 0]),
                canais: *s.de(&[2, 2, 2, 1, 6]),
                chave_album: core_library::agrupar::chave_album(&album, &artistas_album),
                chave_album2: core_library::agrupar::chave_album2(&album),
                chave_album3: core_library::agrupar::chave_album3(&dir_album),
                chave_artistas: core_library::agrupar::chave_artistas(&delimitado(&artistas_faixa), &[";"], &[]),
                capa: capa.clone(),
                capa_origem: if capa.is_some() {
                    "embutida".into()
                } else {
                    String::new()
                },
                leitura_ok: !quebrada,
                leitura_erro: if quebrada {
                    "tag ilegível (gerada pela bancada)".into()
                } else {
                    String::new()
                },
                ..Default::default()
            });
            i += 1;
        }
        if lote.len() >= 5_000 {
            b.gravar_faixas(pasta, &lote).map_err(|e| e.to_string())?;
            lote.clear();
        }
    }
    b.gravar_faixas(pasta, &lote).map_err(|e| e.to_string())?;
    semear_playlist_faltando(&mut b, pasta, raiz).map_err(|e| e.to_string())?;
    Ok(())
}

/// A playlist "Faltando (bancada)": faixas que sumiram da coleção e as cópias que podem entrar no lugar.
/// - "Canção da bancada" sumiu depois de entrar na playlist (o banco guardou título, artista e duração) e
///   há três cópias dela: MP3, FLAC 16 bits e FLAC 24 bits (a procura troca sozinha pela de 24 bits);
/// - "Duas Gravações" só tem o nome do arquivo, e há duas gravações (estúdio e ao vivo): a pessoa escolhe;
/// - "Nada Igual" não tem cópia nenhuma.
pub const PLAYLIST_FALTANDO: &str = "Faltando (bancada)";

fn semear_playlist_faltando(b: &mut core_store::Banco, pasta: i64, raiz: &str) -> core_store::Res<()> {
    let artista = "Artista da Bancada";
    let faixa =
        |caminho: String, titulo: &str, album: &str, dur: u64, formato: &str, bits: u32, taxa: u32| core_store::Faixa {
            nome_arquivo: caminho.rsplit('\\').next().unwrap_or_default().to_owned(),
            titulo: titulo.into(),
            artistas: delimitado(&[artista.to_owned()]),
            artistas_album: delimitado(&[artista.to_owned()]),
            album: album.into(),
            duracao_ms: dur,
            formato: formato.into(),
            bits,
            taxa,
            kbps: if formato == "mp3" { 320 } else { 900 + bits * 40 },
            canais: 2,
            chave_album: core_library::agrupar::chave_album(album, &[artista.to_owned()]),
            chave_album2: core_library::agrupar::chave_album2(album),
            chave_album3: core_library::agrupar::chave_album3(
                caminho.rsplit_once('\\').map(|(d, _)| d).unwrap_or_default(),
            ),
            generos: "Rock".into(),
            chave_artistas: core_library::agrupar::chave_artistas(&delimitado(&[artista.to_owned()]), &[";"], &[]),
            leitura_ok: true,
            caminho,
            ..Default::default()
        };
    let dir = format!("{raiz}\\{artista}");
    let copias = vec![
        faixa(
            format!("{dir}\\Disco (MP3)\\01 Canção da bancada.mp3"),
            "Canção da bancada",
            "Disco da Bancada",
            200_000,
            "mp3",
            0,
            44_100,
        ),
        faixa(
            format!("{dir}\\Disco (16)\\01 Canção da bancada.flac"),
            "Canção da bancada",
            "Disco da Bancada",
            200_400,
            "flac",
            16,
            44_100,
        ),
        faixa(
            format!("{dir}\\Disco (24)\\01 Canção da bancada.flac"),
            "Canção da bancada",
            "Disco da Bancada",
            200_200,
            "flac",
            24,
            96_000,
        ),
        faixa(
            format!("{dir}\\Estúdio\\03 Duas Gravações.flac"),
            "Duas Gravações",
            "Estúdio",
            180_000,
            "flac",
            16,
            44_100,
        ),
        faixa(
            format!("{dir}\\Ao Vivo\\05 Duas Gravações.flac"),
            "Duas Gravações",
            "Ao Vivo",
            262_000,
            "flac",
            24,
            48_000,
        ),
    ];
    let sumida = format!("C:\\bancada\\sumiu\\{artista}\\01 Canção da bancada.flac");
    let mut todas = copias.clone();
    todas.push(faixa(
        sumida.clone(),
        "Canção da bancada",
        "Disco da Bancada",
        200_000,
        "flac",
        16,
        44_100,
    ));
    b.gravar_faixas(pasta, &todas)?;
    let id = b.criar_playlist(PLAYLIST_FALTANDO, None, "")?;
    let mut entradas = vec![
        copias[0].caminho.clone(),
        sumida.clone(),
        format!("C:\\bancada\\velho\\{artista}\\03 - Duas Gravações.flac"),
        "C:\\bancada\\velho\\x\\07 - Nada Igual.flac".to_owned(),
    ];
    entradas.push(copias[3].caminho.clone());
    b.definir_faixas_da_playlist(id, &entradas)?;
    // sai da coleção já na playlist: o banco guarda os dados dela (`faixas_saidas`)
    b.apagar_faixas(&[sumida])?;
    // a popularidade do artista, como se o ListenBrainz tivesse respondido agora (a bancada não sai do PC):
    // duas estão na coleção, três faltam ("Mais tocadas" da página do artista)
    let p = |titulo: &str, escutas| core_store::populares::Popular {
        mbid: String::new(),
        titulo: titulo.into(),
        album: "Disco da Bancada".into(),
        duracao_ms: 200_000,
        escutas,
    };
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    b.gravar_populares(
        &engine::fundo::chave_do_artista(artista),
        // bem no futuro: a bancada pode reusar a biblioteca guardada por dias sem a lista vencer
        agora + 10 * 365 * 24 * 3600,
        &[
            p("Canção da bancada (Remastered)", 5_000),
            p("Sucesso que Falta", 4_000),
            p("Duas Gravações", 2_500),
            p("Outra que Falta", 1_200),
            p("Mais uma Ausente", 600),
        ],
    )?;
    Ok(())
}

/// A pasta de música do banco semeado (não existe no disco).
const RAIZ_FALSA: &str = "C:\\bancada\\musica";

/// A raiz dos testes (`AUDIOPHILE_TESTES` ou `projeto audiofilo\testes`).
pub fn raiz_testes() -> PathBuf {
    if let Ok(r) = std::env::var("AUDIOPHILE_TESTES") {
        return r.into();
    }
    // tools/dev/perfil.ps1 usa a mesma: ao lado do repositório
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    repo.join("..").join("testes")
}

/// Monta o perfil do cenário em `dir` (apagando o que havia). As bibliotecas grandes ficam num cache por
/// tamanho e semente (`testes\tmp\bancada\bibliotecas`), copiadas para cada perfil.
pub fn preparar(dir: &Path, c: &Cenario) -> Result<engine::Locais, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let locais = engine::Locais::em(dir);
    let mut cfg = engine::config::Config::default();
    cfg.interface.idioma = if c.idioma == "longo" {
        "pt-BR".into()
    } else {
        c.idioma.clone()
    };
    cfg.interface.tema = c.tema.clone();
    cfg.interface.boas_vindas = true;
    cfg.interface.sons = false;
    cfg.interface.tamanho_texto = c.texto;
    cfg.acessibilidade.toque = c.toque.clone();
    // o do Windows mudaria o resultado de um PC para outro
    cfg.acessibilidade.alto_contraste = if c.contraste { "sim".into() } else { "nao".into() };
    // a escala vem do cenário, não do tamanho da tela
    cfg.interface.tamanho = "100".into();
    cfg.interface.reduzir_movimento = if c.reduzido { "sim".into() } else { "nao".into() };
    // nada sai do PC: sem rede entre aparelhos, sem procurar versão, sem enviar dados, sem Soulseek
    cfg.rede.ligada = false;
    cfg.atualizacoes.verificar = false;
    cfg.atualizacoes.endereco = "http://127.0.0.1:9/".into();
    cfg.feedback.dados_anonimos = false;
    cfg.feedback.endereco = "http://127.0.0.1:9/".into();
    cfg.soulseek.ligado = false;
    cfg.servicos.baixar_letras = c.online;
    cfg.servicos.metadados_musicbrainz = c.online;
    cfg.servicos.baixar_capas = c.online;
    cfg.servicos.imagens_de_artistas = c.online;
    cfg.servicos.mais_tocadas = c.online;
    cfg.soulseek.servidor = "127.0.0.1".into();
    cfg.soulseek.porta_servidor = 9;
    // um clique em "conectar": a porta de escuta só no loopback, sem mapear no roteador (docs/TESTES.md)
    cfg.soulseek.interface = "127.0.0.1".into();
    cfg.soulseek.mapear_porta = false;
    cfg.biblioteca.colecao = dir.join("colecao");
    // a mesma do banco: fora da configuração, a primeira varredura a tiraria da coleção com as faixas
    cfg.biblioteca.pastas = vec![RAIZ_FALSA.into()];
    if let Some(p) = locais.config.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    cfg.gravar(&locais.config).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&locais.dados).map_err(|e| e.to_string())?;
    let cache = raiz_testes()
        .join("tmp")
        .join("bancada")
        .join("bibliotecas")
        // "-v3": com a playlist de faixas faltando e a popularidade do artista da bancada
        .join(format!("{}-{}-v3", c.faixas, c.semente));
    let banco_cache = cache.join("banco.sqlite");
    if !banco_cache.exists() {
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        let tmp = cache.join(format!("gerando-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        gerar_biblioteca(&tmp.join("banco.sqlite"), &tmp.join("capas"), c.faixas, c.semente)?;
        let _ = std::fs::rename(tmp.join("capas"), cache.join("capas"));
        // outro processo pode ter terminado antes: o dele vale
        if std::fs::rename(tmp.join("banco.sqlite"), &banco_cache).is_err() && !banco_cache.exists() {
            return Err("não consegui guardar a biblioteca gerada".into());
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
    std::fs::copy(&banco_cache, locais.banco()).map_err(|e| e.to_string())?;
    copiar_pasta(&cache.join("capas"), &locais.capas());
    Ok(locais)
}

fn copiar_pasta(de: &Path, para: &Path) {
    let Ok(itens) = std::fs::read_dir(de) else { return };
    let _ = std::fs::create_dir_all(para);
    for a in itens.flatten() {
        if a.file_type().is_ok_and(|t| t.is_dir()) {
            copiar_pasta(&a.path(), &para.join(a.file_name()));
        } else {
            let _ = std::fs::copy(a.path(), para.join(a.file_name()));
        }
    }
}
