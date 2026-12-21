//! MusicBrainz (metadados por ID) e Cover Art Archive (capas).
//!
//! Consultas por ID, pelo nome exato do artista e (R4.5) a busca de gravações e as consultas cruas que o
//! completar metadados da esteira usa (`core_pipeline::metadados`). Aqui nada vai para os arquivos.

use std::time::Duration;

use serde_json::Value;

use crate::http::{self, Res, Ritmo, s};

const BASE: &str = "https://musicbrainz.org/ws/2";
/// O MusicBrainz pede no máximo uma requisição por segundo por programa.
static RITMO: Ritmo = Ritmo::novo(Duration::from_millis(1100));
static RITMO_CAA: Ritmo = Ritmo::novo(Duration::from_millis(500));

/// Contato opcional para a identificação junto ao MusicBrainz (a política deles pede um jeito de falar
/// com quem roda o programa). Só vai se o usuário escrever um (`--contact-info`, configuração).
static CONTATO: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn definir_contato(contato: &str) {
    if let Ok(mut c) = CONTATO.lock() {
        contato.trim().clone_into(&mut c);
    }
}

fn agente_usuario() -> String {
    let c = CONTATO.lock().map(|c| c.clone()).unwrap_or_default();
    if c.is_empty() {
        http::USER_AGENT.to_owned()
    } else {
        format!("{} ( {c} )", http::USER_AGENT)
    }
}

/// Tentativas extras em erro passageiro (rede, 5xx), com espera de 2 s, 4 s (como o Python).
const TENTATIVAS: u32 = 2;

fn consultar(caminho: &str, q: &[(&str, &str)]) -> Res<Option<Value>> {
    let mut q = q.to_vec();
    q.push(("fmt", "json"));
    let url = format!("{BASE}/{caminho}");
    let ua = agente_usuario();
    let mut tentativa = 0;
    loop {
        RITMO.esperar();
        let r = http::get(&url, &q, &[("User-Agent", ua.as_str())]);
        let erro = match r {
            Ok(r) => match r.status {
                404 | 400 => return Ok(None),
                _ if r.ok() => return r.json().map(Some),
                _ => r.erro(),
            },
            Err(e) => e,
        };
        // 503 é como o MusicBrainz diz "devagar"
        if tentativa >= TENTATIVAS || !erro.passageiro() {
            return Err(erro);
        }
        tentativa += 1;
        std::thread::sleep(Duration::from_secs(2 * u64::from(tentativa)));
    }
}

/// Escapa os caracteres especiais do Lucene, como o `musicbrainzngs`.
pub fn escapar_lucene(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        if r#"+-&|!(){}[]^"~*?:\/"#.contains(c) {
            s.push('\\');
        }
        s.push(c);
    }
    s
}

/// A consulta "não estrita" do `musicbrainzngs`: `campo:(valor)` em minúsculas (para "and"/"or" não
/// virarem operadores), separados por espaço.
pub fn consulta_lucene(campos: &[(&str, &str)]) -> String {
    campos
        .iter()
        .filter_map(|(k, v)| {
            let v = escapar_lucene(v.trim()).to_lowercase();
            (!v.is_empty()).then(|| format!("{k}:({v})"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Busca gravações por título, artista e álbum (até 5). A resposta crua (`{"recordings": [...]}`).
pub fn buscar_gravacoes(titulo: Option<&str>, artista: Option<&str>, album: Option<&str>) -> Res<Value> {
    let mut campos = Vec::new();
    if let Some(t) = titulo.filter(|t| !t.trim().is_empty()) {
        campos.push(("recording", t));
    }
    if let Some(a) = artista.filter(|a| !a.trim().is_empty()) {
        campos.push(("artist", a));
    }
    if let Some(a) = album.filter(|a| !a.trim().is_empty()) {
        campos.push(("release", a));
    }
    let q = consulta_lucene(&campos);
    if q.is_empty() {
        return Ok(serde_json::json!({"recordings": []}));
    }
    Ok(consultar("recording", &[("query", q.as_str()), ("limit", "5")])?
        .unwrap_or_else(|| serde_json::json!({"recordings": []})))
}

/// Busca lançamentos por artista e título (até `limite`). Crua: `{"releases": [...]}`.
pub fn buscar_lancamentos(artista: &str, album: &str, limite: u32) -> Res<Value> {
    let q = consulta_lucene(&[("artist", artista), ("release", album)]);
    if q.is_empty() {
        return Ok(serde_json::json!({"releases": []}));
    }
    let limite = limite.to_string();
    Ok(
        consultar("release", &[("query", q.as_str()), ("limit", limite.as_str())])?
            .unwrap_or_else(|| serde_json::json!({"releases": []})),
    )
}

/// Busca artistas pelo nome (até `limite`). Crua: `{"artists": [...]}`.
pub fn buscar_artistas_brutos(nome: &str, limite: u32) -> Res<Value> {
    let q = consulta_lucene(&[("artist", nome)]);
    if q.is_empty() {
        return Ok(serde_json::json!({"artists": []}));
    }
    let limite = limite.to_string();
    Ok(
        consultar("artist", &[("query", q.as_str()), ("limit", limite.as_str())])?
            .unwrap_or_else(|| serde_json::json!({"artists": []})),
    )
}

/// Os grupos de lançamento do tipo álbum de um artista (navegação, até `limite`). Crua:
/// `{"release-groups": [...]}`.
pub fn grupos_do_artista(mbid: &str, limite: u32) -> Res<Value> {
    if !e_mbid(mbid) {
        return Ok(serde_json::json!({"release-groups": []}));
    }
    let limite = limite.to_string();
    Ok(consultar(
        "release-group",
        &[("artist", mbid), ("type", "album"), ("limit", limite.as_str())],
    )?
    .unwrap_or_else(|| serde_json::json!({"release-groups": []})))
}

/// Um lançamento pelo ID com os `inc` pedidos, cru. `Ok(None)`: não existe.
pub fn lancamento_bruto(mbid: &str, inc: &str) -> Res<Option<Value>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    consultar(&format!("release/{mbid}"), &[("inc", inc)])
}

/// Uma gravação pelo ID com os `inc` pedidos, crua. `Ok(None)`: não existe.
pub fn gravacao_bruta(mbid: &str, inc: &str) -> Res<Option<Value>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    consultar(&format!("recording/{mbid}"), &[("inc", inc)])
}

/// Busca grupos de lançamento com uma consulta pronta. Crua: `{"release-groups": [...]}`.
pub fn buscar_grupos(consulta: &str, limite: u32) -> Res<Value> {
    let limite = limite.to_string();
    Ok(consultar("release-group", &[("query", consulta), ("limit", limite.as_str())])?.unwrap_or_default())
}

/// As edições de um grupo de lançamento. Crua: `{"releases": [...]}`.
pub fn lancamentos_do_grupo(grupo: &str) -> Res<Value> {
    Ok(consultar("release", &[("release-group", grupo), ("limit", "100")])?.unwrap_or_default())
}

/// Um grupo de lançamento pelo ID com os `inc` pedidos, cru. `Ok(None)`: não existe.
pub fn grupo_bruto(mbid: &str, inc: &str) -> Res<Option<Value>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    consultar(&format!("release-group/{mbid}"), &[("inc", inc)])
}

/// O que o MusicBrainz liga a um endereço. `Ok(None)`: não conhece.
pub fn pelo_link(link: &str) -> Res<Option<Value>> {
    consultar(
        "url",
        &[
            ("resource", link),
            ("inc", "recording-rels+release-rels+release-group-rels"),
        ],
    )
}

/// Busca solta (sem dizer o que é artista e o que é título) em `recording`, `release` ou `release-group`. Crua.
pub fn procurar(tipo: &str, palavras: &str, limite: u32) -> Res<Value> {
    let q = escapar_lucene(palavras.trim()).to_lowercase();
    if q.is_empty() {
        return Ok(Value::Null);
    }
    let limite = limite.to_string();
    Ok(consultar(
        tipo,
        &[("query", q.as_str()), ("limit", limite.as_str()), ("dismax", "true")],
    )?
    .unwrap_or_default())
}

/// O nome do artista como o MusicBrainz escreve o crédito ("A feat. B"): nome + frase de ligação.
pub fn creditos(v: &Value) -> String {
    v.get("artist-credit")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| {
                    let nome = s(c, "name");
                    let nome = if nome.is_empty() {
                        c.get("artist").map(|x| s(x, "name")).unwrap_or_default()
                    } else {
                        nome
                    };
                    nome + &s(c, "joinphrase")
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// Baixa uma imagem do Cover Art Archive pela URL. `Ok(None)`: não tem (404 ou não é imagem).
pub fn capa_url(url: &str) -> Res<Option<(Vec<u8>, String)>> {
    RITMO_CAA.esperar();
    let r = http::get(url, &[], &[])?;
    if r.status == 404 {
        return Ok(None);
    }
    if !r.ok() {
        return Err(r.erro());
    }
    let tipo = r.tipo.split(';').next().unwrap_or("").trim().to_owned();
    if !tipo.starts_with("image/") || r.corpo.len() < 512 {
        return Ok(None);
    }
    Ok(Some((r.corpo, tipo)))
}

/// O que interessa de um lançamento.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lancamento {
    pub mbid: String,
    pub titulo: String,
    /// `AAAA`, `AAAA-MM` ou `AAAA-MM-DD`.
    pub data: String,
    /// Album, Single, EP, Broadcast, Other.
    pub tipo: String,
    /// Compilation, Live, Soundtrack, Remix…
    pub tipos_secundarios: Vec<String>,
    pub gravadora: String,
    pub pais: String,
    /// Gêneros votados no MusicBrainz, do mais votado ao menos.
    pub generos: Vec<String>,
    pub grupo: String,
    /// O Cover Art Archive tem a capa da frente.
    pub tem_capa: bool,
}

/// Lê um lançamento pelo ID (`MUSICBRAINZ_ALBUMID` das tags).
pub fn lancamento(mbid: &str) -> Res<Option<Lancamento>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    let Some(v) = consultar(&format!("release/{mbid}"), &[("inc", "release-groups+labels+genres")])? else {
        return Ok(None);
    };
    Ok(Some(lancamento_de(&v)))
}

pub fn lancamento_de(v: &Value) -> Lancamento {
    let grupo = v.get("release-group").cloned().unwrap_or(Value::Null);
    let mut generos: Vec<(i64, String)> = v
        .get("genres")
        .and_then(Value::as_array)
        .into_iter()
        .chain(grupo.get("genres").and_then(Value::as_array))
        .flatten()
        .map(|g| (g.get("count").and_then(Value::as_i64).unwrap_or(0), s(g, "name")))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    generos.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut vistos = std::collections::HashSet::new();
    let generos = generos
        .into_iter()
        .map(|(_, n)| n)
        .filter(|n| vistos.insert(n.clone()))
        .collect();
    let gravadora = v
        .get("label-info")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find_map(|li| li.get("label").map(|l| s(l, "name"))))
        .unwrap_or_default();
    Lancamento {
        mbid: s(v, "id"),
        titulo: s(v, "title"),
        data: s(v, "date"),
        tipo: s(&grupo, "primary-type"),
        tipos_secundarios: grupo
            .get("secondary-types")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
        gravadora,
        pais: s(v, "country"),
        generos,
        grupo: s(&grupo, "id"),
        tem_capa: v
            .get("cover-art-archive")
            .and_then(|c| c.get("front"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

/// Um artista do MusicBrainz.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Artista {
    pub mbid: String,
    pub nome: String,
    /// Person, Group, Orchestra, Choir, Character, Other.
    pub tipo: String,
    pub pais: String,
    pub desambiguacao: String,
    /// Item do Wikidata (`Q…`), pela relação de URL.
    pub wikidata: Option<String>,
}

/// Procura o artista pelo nome exato. Só aceita quando o primeiro resultado tem o mesmo nome (sem
/// acento e caixa) e pontuação alta, e o segundo não é um homônimo igualmente forte.
pub fn buscar_artista(nome: &str) -> Res<Option<Artista>> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Ok(None);
    }
    let q = format!("artist:\"{}\"", nome.replace('"', ""));
    let Some(v) = consultar("artist", &[("query", q.as_str()), ("limit", "5")])? else {
        return Ok(None);
    };
    Ok(escolher_artista(&v, nome))
}

pub fn escolher_artista(v: &Value, nome: &str) -> Option<Artista> {
    let alvo = http::dobrar(nome);
    let lista = v.get("artists")?.as_array()?;
    let iguais: Vec<&Value> = lista
        .iter()
        .filter(|a| {
            a.get("score").and_then(Value::as_i64).unwrap_or(0) >= 90
                && (http::dobrar(&s(a, "name")) == alvo
                    || a.get("aliases")
                        .and_then(Value::as_array)
                        .is_some_and(|al| al.iter().any(|x| http::dobrar(&s(x, "name")) == alvo)))
        })
        .collect();
    // dois homônimos fortes ("Nirvana" de 1965 e o de 1987): sem como saber qual é
    if iguais.len() > 1 {
        let s0 = iguais[0].get("score").and_then(Value::as_i64).unwrap_or(0);
        let s1 = iguais[1].get("score").and_then(Value::as_i64).unwrap_or(0);
        if s0 == s1 && !s(iguais[0], "disambiguation").is_empty() && !s(iguais[1], "disambiguation").is_empty() {
            return None;
        }
    }
    let a = iguais.first()?;
    Some(Artista {
        mbid: s(a, "id"),
        nome: s(a, "name"),
        tipo: s(a, "type"),
        pais: s(a, "country"),
        desambiguacao: s(a, "disambiguation"),
        wikidata: None,
    })
}

/// Detalhes do artista pelo ID, com o link do Wikidata.
pub fn artista(mbid: &str) -> Res<Option<Artista>> {
    if !e_mbid(mbid) {
        return Ok(None);
    }
    let Some(v) = consultar(&format!("artist/{mbid}"), &[("inc", "url-rels")])? else {
        return Ok(None);
    };
    Ok(Some(artista_de(&v)))
}

pub fn artista_de(v: &Value) -> Artista {
    let wikidata = v
        .get("relations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| s(r, "type") == "wikidata")
        .find_map(|r| {
            let url = r.get("url").map(|u| s(u, "resource")).unwrap_or_default();
            url.rsplit('/').next().filter(|q| q.starts_with('Q')).map(str::to_owned)
        });
    Artista {
        mbid: s(v, "id"),
        nome: s(v, "name"),
        tipo: s(v, "type"),
        pais: s(v, "country"),
        desambiguacao: s(v, "disambiguation"),
        wikidata,
    }
}

/// Retorno R9, item 24: o Wikidata (QID) do grupo de lançamentos de um álbum, achado por artista e
/// título (só um grupo com o mesmo título, sem acento nem caixa, e nota ≥ 90). `Ok(None)`: não achou.
pub fn wikidata_do_album(artista: &str, album: &str) -> Res<Option<String>> {
    let q = consulta_lucene(&[("artist", artista), ("releasegroup", album)]);
    if q.is_empty() {
        return Ok(None);
    }
    let Some(v) = consultar("release-group", &[("query", q.as_str()), ("limit", "5")])? else {
        return Ok(None);
    };
    let alvo = http::dobrar(album);
    let grupo = v
        .get("release-groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|g| g.get("score").and_then(Value::as_u64).unwrap_or(0) >= 90 && http::dobrar(&s(g, "title")) == alvo)
        .map(|g| s(g, "id"));
    let Some(id) = grupo.filter(|i| e_mbid(i)) else {
        return Ok(None);
    };
    let Some(g) = consultar(&format!("release-group/{id}"), &[("inc", "url-rels")])? else {
        return Ok(None);
    };
    Ok(qid_das_relacoes(&g))
}

fn qid_das_relacoes(v: &Value) -> Option<String> {
    v.get("relations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| s(r, "type") == "wikidata")
        .find_map(|r| {
            let url = r.get("url").map(|u| s(u, "resource")).unwrap_or_default();
            url.rsplit('/').next().filter(|q| q.starts_with('Q')).map(str::to_owned)
        })
}

/// Capa da frente (500 px) do Cover Art Archive. `Ok(None)`: não tem.
pub fn capa_frente(mbid_lancamento: &str) -> Res<Option<Vec<u8>>> {
    if !e_mbid(mbid_lancamento) {
        return Ok(None);
    }
    RITMO_CAA.esperar();
    let r = http::get(
        &format!("https://coverartarchive.org/release/{mbid_lancamento}/front-500"),
        &[],
        &[],
    )?;
    if r.status == 404 {
        return Ok(None);
    }
    if !r.ok() {
        return Err(r.erro());
    }
    if !r.tipo.starts_with("image/") || r.corpo.len() < 512 {
        return Ok(None);
    }
    Ok(Some(r.corpo))
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`
pub fn e_mbid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn consulta_como_o_musicbrainzngs() {
        assert_eq!(
            consulta_lucene(&[("recording", "Time"), ("artist", "Pink Floyd"), ("release", "")]),
            "recording:(time) artist:(pink floyd)"
        );
        assert_eq!(
            consulta_lucene(&[("recording", "AC/DC: Live (1992) - Part 1?")]),
            r"recording:(ac\/dc\: live \(1992\) \- part 1\?)"
        );
    }

    #[test]
    fn credito_com_frase_de_ligacao() {
        let v = json!({"artist-credit": [
            {"name": "Jacob Collier", "joinphrase": " & "},
            {"artist": {"name": "VOCES8"}, "joinphrase": ""}
        ]});
        assert_eq!(creditos(&v), "Jacob Collier & VOCES8");
        assert_eq!(creditos(&json!({})), "");
    }

    #[test]
    fn mbid_valido() {
        assert!(e_mbid("b10bbbfc-cf9e-42e0-be17-e2c3e1d2600d"));
        assert!(!e_mbid("1234-abcd"));
        assert!(!e_mbid("b10bbbfc-cf9e-42e0-be17-e2c3e1d2600z"));
    }

    #[test]
    fn le_lancamento() {
        let v = json!({
            "id": "x", "title": "OK Computer", "date": "1997-05-21", "country": "GB",
            "label-info": [{"label": {"name": "Parlophone"}}],
            "genres": [{"name": "alternative rock", "count": 5}],
            "release-group": {"id": "g", "primary-type": "Album", "secondary-types": [],
                "genres": [{"name": "art rock", "count": 9}, {"name": "alternative rock", "count": 3}]},
            "cover-art-archive": {"front": true}
        });
        let l = lancamento_de(&v);
        assert_eq!(l.gravadora, "Parlophone");
        assert_eq!(l.generos, vec!["art rock", "alternative rock"]);
        assert_eq!(l.tipo, "Album");
        assert!(l.tem_capa);
    }

    #[test]
    fn escolhe_artista_pelo_nome_exato() {
        let v = json!({"artists": [
            {"id": "1", "name": "Bjork", "score": 100, "aliases": [{"name": "Björk"}]},
            {"id": "2", "name": "Björk Guðmundsdóttir & tríó", "score": 80}
        ]});
        assert_eq!(escolher_artista(&v, "Björk").unwrap().mbid, "1");
        let homonimos = json!({"artists": [
            {"id": "1", "name": "Nirvana", "score": 100, "disambiguation": "60s band from the UK"},
            {"id": "2", "name": "Nirvana", "score": 100, "disambiguation": "90s US grunge band"}
        ]});
        assert!(escolher_artista(&homonimos, "Nirvana").is_none());
        let outro = json!({"artists": [{"id": "1", "name": "Radiohead Tribute", "score": 95}]});
        assert!(escolher_artista(&outro, "Radiohead").is_none());
    }

    #[test]
    fn wikidata_da_relacao() {
        let v = json!({"id": "a", "name": "Radiohead", "type": "Group", "relations": [
            {"type": "official homepage", "url": {"resource": "https://radiohead.com"}},
            {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q44190"}}
        ]});
        assert_eq!(artista_de(&v).wikidata.as_deref(), Some("Q44190"));
    }
}
