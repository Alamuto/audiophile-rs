//! Leitura do que a pessoa traz do Spotify: o .zip do Exportify (um CSV por playlist) ou o .zip oficial
//! "Dados da conta" (JSON). O arquivo é reconhecido pelo conteúdo e tratado como não confiável: nada é
//! extraído para o disco, e o tamanho e a quantidade têm teto.
//!
//! Os cabeçalhos do Exportify saem no idioma do site, então as colunas valem pela posição (a ordem é fixa no
//! código deles). As curtidas saem sempre como `liked.csv` e os álbuns como `saved_albums.csv`; o nome das
//! playlists só existe no nome do arquivo, já em minúsculas e com `_` no lugar dos espaços e da pontuação.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

use serde_json::Value;

/// Tetos: uma conta enorme cabe com folga; uma bomba de compressão não.
const MAX_ZIP: u64 = 1 << 30;
const MAX_ENTRADAS: usize = 20_000;
const MAX_ARQUIVO: u64 = 64 << 20;
const MAX_TOTAL: u64 = 2 << 30;
const MAX_ITENS: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fonte {
    Exportify,
    /// O arquivo de dados da conta, do próprio Spotify.
    Oficial,
    /// Uma playlist do YouTube ou do YouTube Music, pelo link.
    YouTube,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FaixaSpotify {
    pub uri: String,
    pub titulo: String,
    pub artistas: Vec<String>,
    pub album: String,
    pub duracao_ms: u64,
    pub isrc: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbumSpotify {
    pub uri: String,
    pub titulo: String,
    pub artistas: Vec<String>,
    /// 0: não sabe
    pub faixas: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistSpotify {
    /// a mesma no Exportify e no arquivo oficial
    pub chave: String,
    pub nome: String,
    pub faixas: Vec<FaixaSpotify>,
}

/// Uma vez que a música tocou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ouvida {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    /// quando terminou, em segundos Unix
    pub fim: i64,
    pub ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pacote {
    pub fonte: Fonte,
    pub curtidas: Vec<FaixaSpotify>,
    pub playlists: Vec<PlaylistSpotify>,
    pub albuns: Vec<AlbumSpotify>,
    pub ouvidas: Vec<Ouvida>,
}

#[derive(Debug, thiserror::Error)]
pub enum ErroLeitura {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// Um .zip estragado (ou outra coisa com esse nome): para a pessoa, dá no mesmo que o desconhecido.
    #[error("Não reconheci este arquivo. Serve o .zip ou um .csv do Exportify, ou o .zip que o Spotify manda.")]
    Zip(#[from] zip::result::ZipError),
    /// Não é um arquivo do Exportify nem do Spotify.
    #[error("Não reconheci este arquivo. Serve o .zip ou um .csv do Exportify, ou o .zip que o Spotify manda.")]
    Desconhecido,
    #[error("o arquivo é grande demais")]
    Grande,
}

type Res<T> = Result<T, ErroLeitura>;

// ------------------------------------------------------------------ CSV do Exportify

/// As colunas do Exportify são fixas: 17 da faixa, "adicionado por" e "adicionado em", e depois as opcionais.
const COLUNAS_FAIXA: usize = 19;
const COLUNAS_ALBUM: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TipoCsv {
    Faixas,
    Albuns,
}

fn tipo_csv(linhas: &[Vec<String>]) -> Option<TipoCsv> {
    let cab = linhas.first()?;
    let uri = linhas.get(1).and_then(|l| l.first()).map_or("", String::as_str);
    let so_cabecalho = linhas.len() == 1;
    // "ISRC" é o único cabeçalho igual em todos os idiomas do site
    if cab.len() >= COLUNAS_FAIXA
        && cab[16].trim() == "ISRC"
        && (so_cabecalho || (uri.starts_with("spotify:") && !uri.starts_with("spotify:album:")))
    {
        Some(TipoCsv::Faixas)
    } else if cab.len() == COLUNAS_ALBUM && (so_cabecalho || uri.starts_with("spotify:album:")) {
        Some(TipoCsv::Albuns)
    } else {
        None
    }
}

/// "A, B\, C" → ["A", "B, C"] (o Exportify protege com `\` a vírgula que é do nome).
fn artistas(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut atual = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' if it.peek() == Some(&',') => {
                it.next();
                atual.push(',');
            }
            ',' => v.push(std::mem::take(&mut atual)),
            c => atual.push(c),
        }
    }
    v.push(atual);
    v.iter()
        .map(|a| a.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect()
}

/// A faixa, e se ninguém a "adicionou" (o caso das curtidas).
fn faixa_csv(l: &[String]) -> Option<(FaixaSpotify, bool)> {
    let c = |i: usize| l.get(i).map_or("", |s| s.trim());
    // episódios de podcast não são música
    if c(1).is_empty() || c(0).starts_with("spotify:episode:") {
        return None;
    }
    let f = FaixaSpotify {
        uri: c(0).to_owned(),
        titulo: c(1).to_owned(),
        artistas: artistas(c(3)),
        album: c(5).to_owned(),
        duracao_ms: c(12).parse().unwrap_or(0),
        isrc: core_library::tags::isrc_limpo(c(16)),
    };
    Some((f, c(17).is_empty()))
}

/// O nome que o Exportify dá ao arquivo: é a chave da playlist.
fn chave_playlist(nome: &str) -> String {
    let mut s = String::new();
    let mut trocando = false;
    for c in nome.chars() {
        if c.is_ascii_control() || r#"/\<>:;"|=,.?*[] "#.contains(c) {
            if !trocando {
                s.push('_');
            }
            trocando = true;
        } else {
            trocando = false;
            s.extend(c.to_lowercase());
        }
    }
    s
}

/// "rock_dos_anos_80" → "Rock dos anos 80".
fn nome_de_chave(chave: &str) -> String {
    let s = chave.replace('_', " ");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => "Playlist".into(),
    }
}

/// "liked (1)" → "liked".
fn sem_numero(nome: &str) -> &str {
    nome.strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(nome, |(s, _)| s)
}

/// CSV com aspas e quebras de linha dentro dos campos. Só a vírgula separa (o leitor das playlists comuns
/// aceita também `;`).
fn csv_linhas(texto: &str) -> Vec<Vec<String>> {
    fn fechar(linhas: &mut Vec<Vec<String>>, campos: &mut Vec<String>, atual: &mut String) {
        campos.push(std::mem::take(atual));
        let l = std::mem::take(campos);
        if l.iter().any(|c| !c.is_empty()) {
            linhas.push(l);
        }
    }
    let mut linhas = Vec::new();
    let mut campos: Vec<String> = Vec::new();
    let mut atual = String::new();
    let mut aspas = false;
    let mut it = texto.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match (c, aspas) {
            ('"', true) if it.peek() == Some(&'"') => {
                atual.push('"');
                it.next();
            }
            ('"', _) => aspas = !aspas,
            (',', false) => campos.push(std::mem::take(&mut atual)),
            ('\r', false) => {}
            ('\n', false) => fechar(&mut linhas, &mut campos, &mut atual),
            (c, _) => atual.push(c),
        }
    }
    fechar(&mut linhas, &mut campos, &mut atual);
    linhas
}

fn instante(s: &str) -> i64 {
    s.parse::<jiff::Timestamp>().map_or(0, |t| t.as_second())
}

impl Pacote {
    fn novo(fonte: Fonte) -> Self {
        Pacote {
            fonte,
            curtidas: Vec::new(),
            playlists: Vec::new(),
            albuns: Vec::new(),
            ouvidas: Vec::new(),
        }
    }

    pub fn vazio(&self) -> bool {
        self.itens() == 0
    }

    fn itens(&self) -> usize {
        self.curtidas.len()
            + self.albuns.len()
            + self.ouvidas.len()
            + self.playlists.iter().map(|p| p.faixas.len()).sum::<usize>()
    }

    /// Junta um CSV do Exportify; `false` se não é um.
    fn csv(&mut self, nome: &str, texto: &str) -> bool {
        let linhas = csv_linhas(texto);
        match tipo_csv(&linhas) {
            None => false,
            Some(TipoCsv::Albuns) => {
                self.albuns.extend(linhas.iter().skip(1).filter_map(|l| {
                    let c = |i: usize| l.get(i).map_or("", |s| s.trim());
                    (!c(1).is_empty()).then(|| AlbumSpotify {
                        uri: c(0).to_owned(),
                        titulo: c(1).to_owned(),
                        artistas: artistas(c(3)),
                        faixas: c(6).parse().unwrap_or(0),
                    })
                }));
                true
            }
            Some(TipoCsv::Faixas) => {
                let lidas: Vec<_> = linhas.iter().skip(1).filter_map(|l| faixa_csv(l)).collect();
                // uma playlist da pessoa também pode se chamar "Liked": nas curtidas ninguém "adicionou"
                let curtidas =
                    sem_numero(nome) == "liked" && self.curtidas.is_empty() && lidas.iter().all(|(_, sem)| *sem);
                let faixas: Vec<FaixaSpotify> = lidas.into_iter().map(|(f, _)| f).collect();
                if curtidas {
                    self.curtidas = faixas;
                } else if !faixas.is_empty() {
                    self.playlists.push(PlaylistSpotify {
                        chave: nome.to_owned(),
                        nome: nome_de_chave(nome),
                        faixas,
                    });
                }
                true
            }
        }
    }

    // -------------------------------------------------------------- JSON oficial

    /// Junta um JSON do arquivo oficial; `false` se não é um dos que interessam.
    fn json(&mut self, v: &Value) -> bool {
        let t = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let um = |a: String| if a.is_empty() { Vec::new() } else { vec![a] };
        if let Some(pls) = v.get("playlists").and_then(Value::as_array) {
            for p in pls {
                let nome = t(p, "name");
                let faixas: Vec<FaixaSpotify> = p
                    .get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|i| i.get("track"))
                    .map(|f| FaixaSpotify {
                        uri: t(f, "trackUri"),
                        titulo: t(f, "trackName"),
                        artistas: um(t(f, "artistName")),
                        album: t(f, "albumName"),
                        ..Default::default()
                    })
                    .filter(|f| !f.titulo.is_empty())
                    .collect();
                if faixas.is_empty() || nome.is_empty() {
                    continue;
                }
                let base = chave_playlist(&nome);
                let mut chave = base.clone();
                let mut n = 1;
                while self.playlists.iter().any(|p| p.chave == chave) {
                    chave = format!("{base} ({n})");
                    n += 1;
                }
                self.playlists.push(PlaylistSpotify { chave, nome, faixas });
            }
            return true;
        }
        if let (Some(fs), Some(als)) = (
            v.get("tracks").and_then(Value::as_array),
            v.get("albums").and_then(Value::as_array),
        ) {
            let faixas = fs.iter().map(|f| FaixaSpotify {
                uri: t(f, "uri"),
                titulo: t(f, "track"),
                artistas: um(t(f, "artist")),
                album: t(f, "album"),
                ..Default::default()
            });
            self.curtidas.extend(faixas.filter(|f| !f.titulo.is_empty()));
            let albuns = als.iter().map(|a| AlbumSpotify {
                uri: t(a, "uri"),
                titulo: t(a, "album"),
                artistas: um(t(a, "artist")),
                faixas: 0,
            });
            self.albuns.extend(albuns.filter(|a| !a.titulo.is_empty()));
            return true;
        }
        let Some(linhas) = v.as_array() else { return false };
        let mut algum = false;
        for l in linhas {
            // o comum tem minutos (em UTC); o estendido, segundos
            let o = if l.get("endTime").is_some() {
                Ouvida {
                    titulo: t(l, "trackName"),
                    artista: t(l, "artistName"),
                    album: String::new(),
                    fim: instante(&format!("{}:00Z", t(l, "endTime").replace(' ', "T"))),
                    ms: l.get("msPlayed").and_then(Value::as_u64).unwrap_or(0),
                }
            } else if l.get("ms_played").is_some() {
                Ouvida {
                    titulo: t(l, "master_metadata_track_name"),
                    artista: t(l, "master_metadata_album_artist_name"),
                    album: t(l, "master_metadata_album_album_name"),
                    fim: instante(&t(l, "ts")),
                    ms: l.get("ms_played").and_then(Value::as_u64).unwrap_or(0),
                }
            } else {
                continue;
            };
            algum = true;
            // menos de 30 s o próprio Spotify não conta como ouvida
            if o.ms >= 30_000 && o.ms < 86_400_000 && o.fim > 0 && !o.titulo.is_empty() {
                self.ouvidas.push(o);
            }
        }
        algum
    }
}

// ------------------------------------------------------------------ o arquivo

/// O nome do arquivo dentro do zip, sem pasta nem extensão (só para saber o que é; nada é gravado).
fn nome_e_ext(entrada: &str) -> Option<(String, String)> {
    let n = entrada.rsplit(['/', '\\']).next()?;
    if n.starts_with("._") {
        return None;
    }
    let (nome, ext) = n.rsplit_once('.')?;
    Some((nome.to_owned(), ext.to_ascii_lowercase()))
}

fn ler_com_teto(f: impl Read) -> Res<String> {
    let mut b = Vec::new();
    // o tamanho anunciado não vale: quem manda é o que sai de verdade
    f.take(MAX_ARQUIVO + 1).read_to_end(&mut b)?;
    if b.len() as u64 > MAX_ARQUIVO {
        return Err(ErroLeitura::Grande);
    }
    Ok(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

fn abrir(caminho: &Path) -> Res<zip::ZipArchive<File>> {
    let f = File::open(caminho)?;
    if f.metadata()?.len() > MAX_ZIP {
        return Err(ErroLeitura::Grande);
    }
    let z = zip::ZipArchive::new(f)?;
    if z.len() > MAX_ENTRADAS {
        return Err(ErroLeitura::Grande);
    }
    Ok(z)
}

/// Os nomes das entradas, na ordem; vazio no que não dá para ler.
fn nomes_de<R: Read + Seek>(z: &zip::ZipArchive<R>) -> Vec<String> {
    (0..z.len())
        .map(|i| match z.name_for_index(i) {
            Some(Ok(n)) => n.into_owned(),
            _ => String::new(),
        })
        .collect()
}

/// Olha só o bastante para saber se o arquivo é do Exportify ou do Spotify (para vigiar a pasta Downloads sem
/// ler o que não interessa). Um .csv é uma playlist exportada sozinha.
pub fn reconhecer(caminho: &Path) -> Option<Fonte> {
    if caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
        let mut b = Vec::new();
        std::fs::File::open(caminho)
            .ok()?
            .take(16 << 10)
            .read_to_end(&mut b)
            .ok()?;
        let linhas = csv_linhas(&String::from_utf8_lossy(&b));
        // só o cabeçalho não basta: outro programa pode ter o mesmo número de colunas
        return (linhas.len() > 1 && tipo_csv(&linhas).is_some()).then_some(Fonte::Exportify);
    }
    let mut z = abrir(caminho).ok()?;
    let nomes = nomes_de(&z);
    let mut olhados = 0;
    for (i, n) in nomes.iter().enumerate() {
        let Some((nome, ext)) = nome_e_ext(n) else { continue };
        if ext == "csv" {
            olhados += 1;
            let mut b = Vec::new();
            z.by_index(i).ok()?.take(16 << 10).read_to_end(&mut b).ok()?;
            if tipo_csv(&csv_linhas(&String::from_utf8_lossy(&b))).is_some() {
                return Some(Fonte::Exportify);
            }
            if olhados >= 3 {
                return None;
            }
        } else if ext == "json"
            && ["YourLibrary", "Playlist", "StreamingHistory", "Streaming_History_Audio"]
                .iter()
                .any(|p| nome.starts_with(p))
        {
            return Some(Fonte::Oficial);
        }
    }
    None
}

/// Lê o .zip inteiro (ou um CSV solto do Exportify).
pub fn ler(caminho: &Path) -> Res<Pacote> {
    if !caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
        return ler_zip(abrir(caminho)?);
    }
    let nome = caminho.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut p = Pacote::novo(Fonte::Exportify);
    if p.csv(&nome, &ler_com_teto(File::open(caminho)?)?) {
        Ok(p)
    } else {
        Err(ErroLeitura::Desconhecido)
    }
}

fn ler_zip<R: Read + Seek>(mut z: zip::ZipArchive<R>) -> Res<Pacote> {
    let nomes = nomes_de(&z);
    let mut p = Pacote::novo(Fonte::Exportify);
    let (mut csvs, mut jsons) = (false, false);
    let mut total = 0;
    let mut vistos = HashSet::new();
    for (i, n) in nomes.iter().enumerate() {
        let Some((nome, ext)) = nome_e_ext(n) else { continue };
        if !matches!(ext.as_str(), "csv" | "json") || !vistos.insert(n) {
            continue;
        }
        let texto = ler_com_teto(z.by_index(i)?)?;
        total += texto.len() as u64;
        if ext == "csv" {
            csvs |= p.csv(&nome, &texto);
        } else if let Ok(v) = serde_json::from_str::<Value>(&texto) {
            jsons |= p.json(&v);
        }
        if total > MAX_TOTAL || p.itens() > MAX_ITENS {
            return Err(ErroLeitura::Grande);
        }
    }
    if !csvs && !jsons {
        return Err(ErroLeitura::Desconhecido);
    }
    if !csvs {
        p.fonte = Fonte::Oficial;
    }
    Ok(p)
}

#[cfg(test)]
pub(super) mod testes {
    use std::io::{Cursor, Write};

    use super::*;

    const CAB_PT: &str = "\"URI da faixa\",\"Nome da faixa\",\"URI(s) do artista\",\"Nome(s) do artista\",\
        \"URI do álbum\",\"Nome do álbum\",\"URI(s) do artista do álbum\",\"Nome(s) do artista do álbum\",\"Data\",\
        \"Imagem\",\"Disco\",\"Faixa\",\"Duração da faixa (ms)\",\"Prévia\",\"Explícita\",\"Popularidade\",\"ISRC\",\
        \"Adicionado por\",\"Adicionado em\"\n";
    const CAB_ALBUNS: &str = "\"アルバムURI\",\"a\",\"b\",\"c\",\"d\",\"e\",\"f\",\"g\",\"UPC\",\"h\",\"i\",\"j\"\n";

    /// Um CSV de faixas: (id, título, artistas, álbum, ms, isrc).
    pub fn csv(linhas: &[(&str, &str, &str, &str, u64, &str)], por: &str) -> String {
        let c = |s: &str| s.replace('"', "\"\"");
        let mut s = CAB_PT.to_owned();
        for (id, titulo, artistas, album, ms, isrc) in linhas {
            s.push_str(&format!(
                "\"spotify:track:{id}\",\"{}\",\"u\",\"{}\",\"spotify:album:x\",\"{}\",\"u\",\"z\",\"2001\",\"\",\
                 \"1\",\"1\",\"{ms}\",\"\",\"false\",\"10\",\"{isrc}\",\"{por}\",\"2024-01-01T00:00:00Z\"\n",
                c(titulo),
                c(artistas),
                c(album)
            ));
        }
        s
    }

    /// `saved_albums.csv`: (id, título, artista, faixas).
    pub fn csv_albuns(linhas: &[(&str, &str, &str, u32)]) -> String {
        let mut s = CAB_ALBUNS.to_owned();
        for (id, titulo, artista, faixas) in linhas {
            s.push_str(&format!(
                "\"spotify:album:{id}\",\"{titulo}\",\"u\",\"{artista}\",\"album\",\"2001\",\"{faixas}\",\"\",\"\",\
                 \"1\",\"\",\"2024\"\n"
            ));
        }
        s
    }

    pub fn zipar(arqs: &[(&str, String)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, t) in arqs {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn ler_bytes(b: Vec<u8>) -> Res<Pacote> {
        ler_zip(zip::ZipArchive::new(Cursor::new(b)).unwrap())
    }

    #[test]
    fn exportify_em_qualquer_idioma() {
        let eu = "spotify:user:eu";
        let p = ler_bytes(zipar(&[
            (
                "liked.csv",
                csv(
                    &[(
                        "1",
                        "Diz \"oi\", amor; vem",
                        "Tyler\\, The Creator, Elis",
                        "Álbum",
                        200_123,
                        "BRABC1234567",
                    )],
                    "",
                ),
            ),
            (
                "rock_dos_anos_80.csv",
                csv(&[("2", "Duas\nlinhas", "X", "Y", 1000, "")], eu),
            ),
            ("liked (1).csv", csv(&[("3", "Três", "X", "Y", 1000, "")], eu)),
            ("vazia.csv", csv(&[], "")),
            ("saved_albums.csv", csv_albuns(&[("9", "Disco", "Elis", 12)])),
        ]))
        .unwrap();
        assert_eq!(p.fonte, Fonte::Exportify);
        assert_eq!(p.curtidas.len(), 1);
        let f = &p.curtidas[0];
        assert_eq!(f.titulo, "Diz \"oi\", amor; vem");
        assert_eq!(f.artistas, ["Tyler, The Creator", "Elis"]);
        assert_eq!((f.duracao_ms, f.isrc.as_str()), (200_123, "BRABC1234567"));
        let nomes: Vec<_> = p.playlists.iter().map(|p| p.nome.as_str()).collect();
        assert_eq!(nomes, ["Rock dos anos 80", "Liked (1)"]);
        assert_eq!(p.playlists[0].faixas[0].titulo, "Duas\nlinhas");
        assert_eq!((p.albuns[0].titulo.as_str(), p.albuns[0].faixas), ("Disco", 12));
    }

    #[test]
    fn oficial_com_biblioteca_playlists_e_historico() {
        let p = ler_bytes(zipar(&[
            (
                "Spotify Account Data/YourLibrary.json",
                r#"{"tracks":[{"artist":"A","album":"B","track":"C","uri":"spotify:track:1"}],
                    "albums":[{"artist":"A","album":"B","uri":"spotify:album:1"}],"artists":[{"name":"A"}]}"#
                    .into(),
            ),
            (
                "Spotify Account Data/Playlist1.json",
                r#"{"playlists":[{"name":"Rock dos Anos 80","items":[
                    {"track":{"trackName":"C","artistName":"A","albumName":"B","trackUri":"spotify:track:1"}},
                    {"track":null,"episode":{}}]}]}"#
                    .into(),
            ),
            (
                "Spotify Account Data/StreamingHistory_music_0.json",
                r#"[{"endTime":"2024-01-02 03:04","artistName":"A","trackName":"C","msPlayed":200000},
                    {"endTime":"2024-01-02 03:05","artistName":"A","trackName":"C","msPlayed":900}]"#
                    .into(),
            ),
            (
                "x/Streaming_History_Audio_2024.json",
                r#"[{"ts":"2024-01-02T03:04:31Z","ms_played":200000,"master_metadata_track_name":"C",
                     "master_metadata_album_artist_name":"A","master_metadata_album_album_name":"B"},
                    {"ts":"2024-01-02T03:04:31Z","ms_played":200000,"master_metadata_track_name":null}]"#
                    .into(),
            ),
            ("Spotify Account Data/Userdata.json", r#"{"email":"x"}"#.into()),
        ]))
        .unwrap();
        assert_eq!(p.fonte, Fonte::Oficial);
        assert_eq!((p.curtidas.len(), p.albuns.len(), p.ouvidas.len()), (1, 1, 2));
        // a mesma chave que o Exportify dá
        assert_eq!(p.playlists[0].chave, "rock_dos_anos_80");
        assert_eq!(p.playlists[0].faixas.len(), 1);
        assert_eq!(p.ouvidas[1].fim - p.ouvidas[0].fim, 31);
    }

    #[test]
    fn recusa_o_que_nao_conhece() {
        assert!(matches!(
            ler_bytes(zipar(&[("planilha.csv", "a,b\n1,2\n".into()), ("x.json", "{}".into())])),
            Err(ErroLeitura::Desconhecido)
        ));
        // uma entrada que incha demais ao abrir
        let grande = "a".repeat(MAX_ARQUIVO as usize + 1);
        assert!(matches!(
            ler_bytes(zipar(&[("liked.csv", grande)])),
            Err(ErroLeitura::Grande)
        ));
    }

    #[test]
    fn reconhece_pelo_conteudo() {
        let d = std::env::temp_dir().join(format!("audiophile-spotify-rec-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let g = |n: &str, b: Vec<u8>| {
            let p = d.join(n);
            std::fs::write(&p, b).unwrap();
            p
        };
        let sim = g(
            "qualquer.zip",
            zipar(&[("a.csv", csv(&[("1", "T", "A", "B", 1, "")], ""))]),
        );
        let oficial = g("outro.zip", zipar(&[("S/YourLibrary.json", "{}".into())]));
        let nao = g("nao.zip", zipar(&[("a.csv", "x,y\n1,2\n".into())]));
        let lixo = g("lixo.zip", b"PK nada".to_vec());
        assert_eq!(reconhecer(&sim), Some(Fonte::Exportify));
        assert_eq!(reconhecer(&oficial), Some(Fonte::Oficial));
        assert_eq!(reconhecer(&nao), None);
        assert_eq!(reconhecer(&lixo), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
