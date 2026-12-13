//! O UID que o Auxio (e o Auxio Plus) dá a cada música, calculado igual, para casar o backup dele
//! (estatísticas e playlists guardam só o UID) com as faixas daqui.
//!
//! Porte de `musikr/tag/interpret/TagInterpreter.kt`, `tag/parse/TagFields.kt`, `tag/Date.kt` e
//! `util/LangUtil.kt` do Auxio. O Auxio tem três versões do UID (v3.6.3, a v4.0.0 com o erro e a
//! v4.0.1); qualquer uma das três serve. Com MBID da faixa o UID é o próprio MBID.
//!
//! As tags Vorbis (Opus, Ogg, FLAC) são lidas cruas, exatamente como o TagLib entrega ao Auxio; o
//! ID3v2 pelos quadros; o resto (MP4 e outros) pelo mapa genérico do lofty, que pode errar em casos raros.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType};
use lofty::prelude::*;
use sha2::{Digest, Sha256};

/// Os campos que entram no UID, já como o `TagParser` do Auxio os deixa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagsAuxio {
    pub mbid: Option<String>,
    pub nome: Option<String>,
    pub album: Option<String>,
    pub data: Option<Data>,
    pub faixa: Option<i32>,
    pub disco: Option<i32>,
    pub artistas: Vec<String>,
    pub artistas_album: Vec<String>,
}

/// `org.oxycblt.musikr.tag.Date`: até seis números, cortados no primeiro que não vale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data(Vec<i32>);

impl Data {
    fn de_numeros(src: &[i32]) -> Option<Data> {
        let faixas: [(i32, i32); 6] = [(1, i32::MAX), (1, 12), (1, 31), (0, 23), (0, 59), (0, 59)];
        let mut v = Vec::new();
        for (i, (de, ate)) in faixas.iter().enumerate() {
            match src.get(i) {
                Some(&n) if n >= *de && n <= *ate => v.push(n),
                _ => break,
            }
        }
        (!v.is_empty()).then_some(Data(v))
    }

    fn do_ano(ano: i32) -> Option<Data> {
        if (10_000_000..=100_000_000).contains(&ano) {
            let s = ano.to_string();
            let n = |a: usize, b: usize| s[a..b].parse::<i32>().unwrap_or(0);
            Data::de_numeros(&[n(0, 4), n(4, 6), n(6, 8)])
        } else {
            Data::de_numeros(&[ano])
        }
    }

    /// `Date.from(String)`: ISO-8601 (`-` ou `.` entre a data, `T` ou espaço antes da hora) ou um ano.
    pub fn ler(s: &str) -> Option<Data> {
        match iso(s) {
            Some(t) => Data::de_numeros(&t),
            None => kotlin_int(s).and_then(Data::do_ano),
        }
    }

    fn texto(&self) -> String {
        let fixo = |n: i32, l: usize| {
            let s = format!("{n:0>l$}");
            s.chars().take(l).collect::<String>()
        };
        let t = &self.0;
        let mut s = fixo(t[0], 4);
        let Some(m) = t.get(1) else { return s };
        s += &format!("-{}", fixo(*m, 2));
        let Some(d) = t.get(2) else { return s };
        s += &format!("-{}", fixo(*d, 2));
        let Some(h) = t.get(3) else { return s };
        s += &format!("T{}", fixo(*h, 2));
        let Some(mi) = t.get(4) else { return s + "Z" };
        s += &format!(":{}", fixo(*mi, 2));
        let Some(se) = t.get(5) else { return s + "Z" };
        s += &format!(":{}", fixo(*se, 2));
        s + "Z"
    }
}

/// `^(\d{4})([-.](\d{2})([-.](\d{2})([T ](\d{2})([:.](\d{2})([:.](\d{2})(Z)?)?)?)?)?)?$`
fn iso(s: &str) -> Option<Vec<i32>> {
    let b = s.as_bytes();
    let dig = |i: usize, n: usize| -> Option<i32> {
        let p = b.get(i..i + n)?;
        p.iter()
            .all(u8::is_ascii_digit)
            .then(|| std::str::from_utf8(p).ok()?.parse().ok())?
    };
    let mut v = vec![dig(0, 4)?];
    let mut i = 4;
    let seps: [&[u8]; 5] = [b"-.", b"-.", b"T ", b":.", b":."];
    for sep in seps {
        if i == b.len() {
            return Some(v);
        }
        if !sep.contains(&b[i]) {
            return None;
        }
        v.push(dig(i + 1, 2)?);
        i += 3;
    }
    if i < b.len() && b[i] == b'Z' {
        i += 1;
    }
    (i == b.len()).then_some(v)
}

/// `String.toIntOrNull()` do Kotlin: sinal opcional e só dígitos ASCII, sem espaços.
fn kotlin_int(s: &str) -> Option<i32> {
    let corpo = s.strip_prefix(['+', '-']).unwrap_or(s);
    if corpo.is_empty() || !corpo.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn posicao(pos: Option<i32>, total: Option<i32>) -> Option<i32> {
    pos.filter(|&p| p > 0 || total.is_some_and(|t| t > 0))
}

fn posicao_barra(s: &str) -> Option<i32> {
    let mut it = s.splitn(2, '/');
    let p = it.next().and_then(kotlin_int);
    let t = it.next().and_then(kotlin_int);
    posicao(p, t)
}

fn posicao_xiph(pos: Option<&str>, total: Option<&str>) -> Option<i32> {
    let p = pos?;
    match kotlin_int(p) {
        Some(n) => posicao(Some(n), total.and_then(kotlin_int)),
        None => posicao_barra(p),
    }
}

/// O primeiro grupo de chaves que existe (como o `?:` do Kotlin sobre listas).
fn primeiro<'a>(m: &'a HashMap<String, Vec<String>>, chaves: &[&str]) -> Option<&'a Vec<String>> {
    chaves.iter().find_map(|k| m.get(*k))
}

/// As tags Vorbis cruas (chave em maiúsculas → valores), como o TagLib entrega ao Auxio.
pub fn de_xiph(x: &HashMap<String, Vec<String>>) -> TagsAuxio {
    let um = |ks: &[&str]| primeiro(x, ks).and_then(|v| v.first().map(String::as_str));
    let compilacao = primeiro(x, &["COMPILATION", "ITUNESCOMPILATION"]).is_some_and(|v| v == &["1"]);
    let artistas = primeiro(x, &["ARTISTS", "ARTIST"])
        .or_else(|| primeiro(x, &["COMPOSERS", "COMPOSER"]))
        .cloned()
        .unwrap_or_default();
    let artistas_album = primeiro(
        x,
        &[
            "ALBUMARTISTS",
            "ALBUM_ARTISTS",
            "ALBUM ARTISTS",
            "ALBUMARTIST",
            "ALBUM ARTIST",
        ],
    )
    .cloned()
    .unwrap_or_else(|| {
        if compilacao {
            vec!["Various Artists".into()]
        } else {
            vec![]
        }
    });
    TagsAuxio {
        mbid: um(&["MUSICBRAINZ_RELEASETRACKID", "MUSICBRAINZ RELEASE TRACK ID"]).map(str::to_string),
        nome: x.get("TITLE").map(|v| v.concat()),
        album: x.get("ALBUM").map(|v| v.concat()),
        data: um(&["ORIGINALDATE", "DATE", "YEAR"]).and_then(Data::ler),
        faixa: posicao_xiph(
            x.get("TRACKNUMBER").and_then(|v| v.first().map(String::as_str)),
            um(&["TOTALTRACKS", "TRACKTOTAL", "TRACKC"]),
        ),
        disco: posicao_xiph(
            x.get("DISCNUMBER").and_then(|v| v.first().map(String::as_str)),
            um(&["TOTALDISCS", "DISCTOTAL", "DISCC"]),
        ),
        artistas,
        artistas_album,
    }
}

fn de_id3(t: &lofty::id3::v2::Id3v2Tag) -> TagsAuxio {
    use lofty::id3::v2::FrameId;
    use std::borrow::Cow;
    let textos = |id: &'static str| -> Option<Vec<String>> {
        t.get_texts(&FrameId::Valid(Cow::Borrowed(id)))
            .map(|i| i.map(str::to_string).collect())
    };
    let usuario = |d: &str| {
        t.get_user_text(d)
            .map(|s| s.split('\0').map(str::to_string).collect::<Vec<_>>())
    };
    let um = |v: Option<Vec<String>>| v.and_then(|v| v.into_iter().next());
    let compilacao = textos("TCMP")
        .or_else(|| usuario("COMPILATION"))
        .or_else(|| usuario("ITUNESCOMPILATION"))
        .is_some_and(|v| v == ["1"]);
    let artistas = usuario("ARTISTS")
        .or_else(|| textos("TPE1"))
        .or_else(|| usuario("ARTIST"))
        .or_else(|| {
            usuario("COMPOSERS")
                .or_else(|| textos("TCOM"))
                .or_else(|| usuario("COMPOSER"))
        })
        .unwrap_or_default();
    let artistas_album = ["ALBUMARTISTS", "ALBUM_ARTISTS", "ALBUM ARTISTS"]
        .iter()
        .find_map(|d| usuario(d))
        .or_else(|| textos("TPE2"))
        .or_else(|| usuario("ALBUMARTIST"))
        .or_else(|| usuario("ALBUM ARTIST"))
        .unwrap_or_else(|| {
            if compilacao {
                vec!["Various Artists".into()]
            } else {
                vec![]
            }
        });
    let data = um(textos("TDOR").or_else(|| textos("TDRC")).or_else(|| textos("TDRL")))
        .map(|s| Data::ler(&s))
        .unwrap_or_else(|| {
            let ano = um(textos("TORY"))
                .or_else(|| um(textos("TYER")))
                .and_then(|s| kotlin_int(&s))?;
            Data::do_ano(ano)
        });
    TagsAuxio {
        mbid: usuario("MUSICBRAINZ RELEASE TRACK ID")
            .or_else(|| usuario("MUSICBRAINZ_RELEASETRACKID"))
            .and_then(|v| v.into_iter().next()),
        nome: textos("TIT2").map(|v| v.concat()),
        album: textos("TALB").map(|v| v.concat()),
        data,
        faixa: um(textos("TRCK")).and_then(|s| posicao_barra(&s)),
        disco: um(textos("TPOS")).and_then(|s| posicao_barra(&s)),
        artistas,
        artistas_album,
    }
}

fn de_generico(t: &lofty::tag::Tag) -> TagsAuxio {
    use lofty::tag::ItemKey as K;
    let todos = |k: K| -> Option<Vec<String>> {
        let v: Vec<String> = t.get_strings(k).map(str::to_string).collect();
        (!v.is_empty()).then_some(v)
    };
    let um = |k: K| t.get_string(k).map(str::to_string);
    let compilacao = um(K::FlagCompilation).as_deref() == Some("1");
    TagsAuxio {
        mbid: um(K::MusicBrainzRecordingId),
        nome: um(K::TrackTitle),
        album: um(K::AlbumTitle),
        data: um(K::OriginalReleaseDate)
            .or_else(|| um(K::RecordingDate))
            .or_else(|| um(K::Year))
            .and_then(|s| Data::ler(&s)),
        faixa: posicao(t.track().map(|n| n as i32), t.track_total().map(|n| n as i32)),
        disco: posicao(t.disk().map(|n| n as i32), t.disk_total().map(|n| n as i32)),
        artistas: todos(K::TrackArtists)
            .or_else(|| todos(K::TrackArtist))
            .or_else(|| todos(K::Composer))
            .unwrap_or_default(),
        artistas_album: todos(K::AlbumArtist).unwrap_or_else(|| {
            if compilacao {
                vec!["Various Artists".into()]
            } else {
                vec![]
            }
        }),
    }
}

fn vorbis_em_mapa(v: &lofty::ogg::tag::VorbisComments) -> HashMap<String, Vec<String>> {
    let mut m: HashMap<String, Vec<String>> = HashMap::new();
    for (k, val) in v.items() {
        m.entry(k.to_uppercase()).or_default().push(val.to_string());
    }
    m
}

/// Lê as tags do arquivo como o Auxio as interpretaria. `None` se não der para ler.
pub fn ler_tags(caminho: &Path) -> Option<TagsAuxio> {
    let tipo = lofty::probe::Probe::open(caminho)
        .ok()?
        .guess_file_type()
        .ok()?
        .file_type()?;
    let opcoes = ParseOptions::new().read_properties(false).read_cover_art(false);
    let mut f = File::open(caminho).ok()?;
    match tipo {
        FileType::Opus => {
            let a = lofty::ogg::OpusFile::read_from(&mut f, opcoes).ok()?;
            Some(de_xiph(&vorbis_em_mapa(a.vorbis_comments())))
        }
        FileType::Vorbis => {
            let a = lofty::ogg::VorbisFile::read_from(&mut f, opcoes).ok()?;
            Some(de_xiph(&vorbis_em_mapa(a.vorbis_comments())))
        }
        FileType::Flac => {
            let a = lofty::flac::FlacFile::read_from(&mut f, opcoes).ok()?;
            match (a.vorbis_comments(), a.id3v2()) {
                (Some(v), _) => Some(de_xiph(&vorbis_em_mapa(v))),
                (None, Some(t)) => Some(de_id3(t)),
                _ => Some(TagsAuxio::default()),
            }
        }
        FileType::Mpeg => {
            let a = lofty::mpeg::MpegFile::read_from(&mut f, opcoes).ok()?;
            Some(a.id3v2().map(de_id3).unwrap_or_default())
        }
        _ => {
            let a = lofty::read_from_path(caminho).ok()?;
            Some(
                a.primary_tag()
                    .or_else(|| a.first_tag())
                    .map(de_generico)
                    .unwrap_or_default(),
            )
        }
    }
}

struct Hash(Sha256);

impl Hash {
    fn nulo(&mut self) {
        self.0.update([0u8]);
    }
    fn texto(&mut self, s: Option<&str>) {
        match s {
            Some(s) => self.0.update(s.to_lowercase().as_bytes()),
            None => self.nulo(),
        }
    }
    fn textos<S: AsRef<str>>(&mut self, v: &[Option<S>]) {
        for s in v {
            self.texto(s.as_ref().map(AsRef::as_ref));
        }
    }
    fn data(&mut self, d: Option<&Data>) {
        match d {
            Some(d) => self.0.update(d.texto().as_bytes()),
            None => self.nulo(),
        }
    }
    fn numero(&mut self, n: Option<i32>) {
        match n {
            Some(n) => self.0.update(n.to_le_bytes()),
            None => self.nulo(),
        }
    }
    fn uid(self) -> String {
        let d = self.0.finalize();
        let h: String = d[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!(
            "uas{}-{}-{}-{}-{}",
            &h[0..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..32]
        )
    }
}

/// `Separators.split`: só divide quando há um valor só; `\` escapa o separador.
fn dividir(v: &[String], seps: &str) -> Vec<String> {
    if seps.is_empty() || v.len() != 1 {
        return v.to_vec();
    }
    let s: Vec<char> = v[0].chars().collect();
    let mut partes = Vec::new();
    let mut atual = String::new();
    let mut i = 0;
    while i < s.len() {
        let a = s[i];
        if seps.contains(a) {
            partes.push(std::mem::take(&mut atual));
            i += 1;
            continue;
        }
        match s.get(i + 1) {
            Some(&b) if a == '\\' && seps.contains(b) => {
                atual.push(b);
                i += 2;
            }
            _ => {
                atual.push(a);
                i += 1;
            }
        }
    }
    if !atual.is_empty() {
        partes.push(atual);
    }
    partes
        .into_iter()
        .filter_map(|p| Some(p.trim().to_string()).filter(|p| !p.is_empty()))
        .collect()
}

/// Um UUID do Java (`UUID.fromString`, que aceita grupos curtos) no formato canônico.
fn uuid_java(s: &str) -> Option<String> {
    let g: Vec<&str> = s.split('-').collect();
    let tam = [8usize, 4, 4, 4, 12];
    if g.len() != 5
        || g.iter()
            .zip(tam)
            .any(|(p, t)| p.is_empty() || p.len() > t || !p.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return None;
    }
    let p: Vec<String> = g
        .iter()
        .zip(tam)
        .map(|(p, t)| format!("{:0>t$}", p.to_lowercase()))
        .collect();
    Some(p.join("-"))
}

/// Os UIDs que o Auxio pode ter dado a esta música (v3.6.3, v4.0.0 e v4.0.1, sem repetir).
/// `separadores` é a configuração `auxio_separators` do Auxio (só a v4.0.0 usa).
pub fn uids(t: &TagsAuxio, caminho: &Path, separadores: &str) -> Vec<String> {
    if let Some(m) = t.mbid.as_deref().and_then(uuid_java) {
        return vec![format!("ums{m}")];
    }
    let arquivo = caminho
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pasta = caminho
        .parent()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned());
    let sem_ext_certo = t.nome.clone().unwrap_or_else(|| match arquivo.rfind('.') {
        Some(i) => arquivo[..i].to_string(),
        None => arquivo.clone(),
    });
    let sem_ext = t
        .nome
        .clone()
        .unwrap_or_else(|| arquivo.split('.').next().unwrap_or("").to_string());
    let com_ext = t.nome.clone().unwrap_or_else(|| arquivo.clone());
    let album_ou_pasta = t.album.clone().or(pasta);
    let artistas: Vec<Option<&String>> = t.artistas.iter().map(Some).collect();
    let artistas_album: Vec<Option<&String>> = t.artistas_album.iter().map(Some).collect();

    let comum = |h: &mut Hash| {
        h.data(t.data.as_ref());
        h.numero(t.faixa);
        h.numero(t.disco);
    };
    let v363 = {
        let mut h = Hash(Sha256::new());
        h.texto(Some(&sem_ext_certo));
        h.texto(album_ou_pasta.as_deref());
        comum(&mut h);
        h.textos(&artistas);
        h.textos(&artistas_album);
        h.uid()
    };
    let v400 = {
        let mut h = Hash(Sha256::new());
        h.texto(Some(&com_ext));
        h.texto(t.album.as_deref());
        comum(&mut h);
        let a = dividir(&t.artistas, separadores);
        let aa = dividir(&t.artistas_album, separadores);
        let a_opt: Vec<Option<&String>> = if a.is_empty() {
            vec![None]
        } else {
            a.iter().map(Some).collect()
        };
        h.textos(&a_opt);
        let aa_opt: Vec<Option<&String>> = if !aa.is_empty() {
            aa.iter().map(Some).collect()
        } else {
            a_opt.clone()
        };
        h.textos(&aa_opt);
        h.uid()
    };
    let v401 = {
        let mut h = Hash(Sha256::new());
        h.texto(Some(&sem_ext));
        h.texto(album_ou_pasta.as_deref());
        comum(&mut h);
        h.textos(&artistas);
        h.textos(&artistas_album);
        h.uid()
    };
    let mut v = vec![v363];
    for u in [v400, v401] {
        if !v.contains(&u) {
            v.push(u);
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn datas() {
        assert_eq!(Data::ler("2020").unwrap().texto(), "2020");
        assert_eq!(Data::ler("2020-05-03").unwrap().texto(), "2020-05-03");
        assert_eq!(Data::ler("2020.05").unwrap().texto(), "2020-05");
        assert_eq!(Data::ler("2020-05-03 10").unwrap().texto(), "2020-05-03T10Z");
        assert_eq!(
            Data::ler("2020-05-03T10:11:12Z").unwrap().texto(),
            "2020-05-03T10:11:12Z"
        );
        assert_eq!(Data::ler("20200503").unwrap().texto(), "2020-05-03");
        assert_eq!(Data::ler("2020-13-03").unwrap().texto(), "2020");
        assert_eq!(Data::ler("0"), None);
        assert_eq!(Data::ler("1999 "), None);
        assert_eq!(Data::ler("99").unwrap().texto(), "0099");
    }

    #[test]
    fn posicoes() {
        assert_eq!(posicao_xiph(Some("3"), None), Some(3));
        assert_eq!(posicao_xiph(Some("3/12"), None), Some(3));
        assert_eq!(posicao_xiph(Some("0"), None), None);
        assert_eq!(posicao_xiph(Some("0"), Some("10")), Some(0));
        assert_eq!(posicao_xiph(Some("x"), None), None);
    }

    #[test]
    fn separadores() {
        assert_eq!(dividir(&["a; b;\\;c".into()], ";"), ["a", "b", ";c"]);
        assert_eq!(dividir(&["a".into(), "b;c".into()], ";"), ["a", "b;c"]);
        assert_eq!(dividir(&["a;b".into()], ""), ["a;b"]);
    }

    #[test]
    fn mbid() {
        let t = TagsAuxio {
            mbid: Some("ABCDEF01-2-3-4-5".into()),
            ..Default::default()
        };
        assert_eq!(
            uids(&t, Path::new("x.opus"), ""),
            ["umsabcdef01-0002-0003-0004-000000000005"]
        );
    }

    /// UIDs gerados pelo Auxio Plus no emulador (backup real) para arquivos de teste conhecidos
    /// ficam em `uids_reais` (teste ignorado por padrão: precisa dos arquivos).
    #[test]
    fn formato() {
        let t = TagsAuxio {
            nome: Some("Faixa".into()),
            album: Some("Álbum".into()),
            data: Data::ler("2001"),
            faixa: Some(1),
            artistas: vec!["Fulano".into()],
            ..Default::default()
        };
        let u = uids(&t, Path::new("/m/Álbum/01 Faixa.opus"), "");
        assert_eq!(u.len(), 2, "v363 e v401 coincidem com nome na tag; v400 não");
        for x in &u {
            assert!(x.starts_with("uas") && x.len() == 39, "{x}");
        }
    }
}
