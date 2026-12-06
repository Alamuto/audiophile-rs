//! Completar tags e capa que faltam num arquivo convertido (porte do `enrich_file` do Python).
//!
//! Regra de ouro: **nunca sobrescreve** um campo que o arquivo já tem. A ordem de tentativas:
//! 1. IDs do MusicBrainz gravados na origem (Picard): identificação certa, confiança 100%;
//! 2. o cache do álbum (outra faixa do mesmo álbum já achou): zero requisições;
//! 3. busca por texto no MusicBrainz (título, artista, álbum; sem eles, um palpite pelo nome do arquivo);
//! 4. sem título nem artista, a impressão digital do som no AcoustID (com a chave do usuário).
//!
//! Depois, numa consulta só por álbum, a lista de faixas (número da faixa de todas), o gênero e a data
//! **original** do álbum; a capa do Cover Art Archive (do lançamento ou de outra edição do mesmo álbum).
//! Com a revisão ligada, uma correspondência abaixo de 80% não é gravada: vira um [`Pendente`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use core_store::consultas::Consultas;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::fonte::{Fonte, impressao};
use super::semelhanca::{
    CONFIANCA_MINIMA, LIMIAR_REVISAO, ListaDeFaixas, achar_na_lista, escolher_lancamento, etiqueta_mais_votada,
    lista_do_lancamento, nota_do_candidato, numero_da_primeira_faixa, palpite_do_nome,
};
use super::tags::{self, rotulo};

/// De onde veio a correspondência.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Origem {
    #[default]
    MusicBrainz,
    AcoustId,
    Cache,
    /// IDs gravados no arquivo.
    Mbid,
}

impl Origem {
    pub fn nome(self) -> &'static str {
        match self {
            Origem::MusicBrainz => "musicbrainz",
            Origem::AcoustId => "acoustid",
            Origem::Cache => "cache",
            Origem::Mbid => "mbid",
        }
    }
}

/// Uma correspondência achada (o `MBMatch` do Python).
#[derive(Debug, Clone, Default)]
pub struct Correspondencia {
    pub titulo: Option<String>,
    pub artista: Option<String>,
    pub album: Option<String>,
    pub data: Option<String>,
    pub genero: Option<String>,
    pub faixa: Option<String>,
    pub lancamento: Option<String>,
    pub gravacao: Option<String>,
    pub grupo: Option<String>,
    pub confianca: f64,
    pub origem: Origem,
    pub capa: Option<(Vec<u8>, String)>,
    pub capa_url: Option<String>,
    /// Número da faixa conferido pelo título na lista do álbum.
    pub faixa_conferida: bool,
    /// Já procurou e não há capa: não tenta de novo a cada faixa.
    pub sem_capa: bool,
    /// Lista de faixas que veio junto (consulta pelos IDs).
    pub lista: Option<ListaDeFaixas>,
}

impl Correspondencia {
    fn campo(&self, c: &str) -> Option<&str> {
        match c {
            "title" => self.titulo.as_deref(),
            "artist" => self.artista.as_deref(),
            "album" => self.album.as_deref(),
            "date" => self.data.as_deref(),
            "genre" => self.genero.as_deref(),
            "tracknumber" => self.faixa.as_deref(),
            _ => None,
        }
        .filter(|s| !s.is_empty())
    }
}

fn texto(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

// Cache do álbum ------------------------------------------------------------------------------------

type Chave = (String, String);

/// O que já se sabe de cada álbum neste lote (e, com disco, das execuções anteriores): uma faixa busca,
/// as outras do mesmo álbum reaproveitam. Também a trava por álbum (só uma faixa consulta a internet por
/// vez; as outras esperam e reaproveitam).
#[derive(Default)]
pub struct CacheAlbum {
    dados: Mutex<HashMap<Chave, Correspondencia>>,
    faixas: Mutex<HashMap<Chave, ListaDeFaixas>>,
    travas: Mutex<HashMap<Chave, Arc<Mutex<()>>>>,
    disco: Option<Arc<Consultas>>,
    pub acertos: AtomicUsize,
    pub faltas: AtomicUsize,
}

#[derive(Serialize, Deserialize)]
struct NoDisco {
    artista: Option<String>,
    album: Option<String>,
    data: Option<String>,
    genero: Option<String>,
    lancamento: Option<String>,
    confianca: f64,
    grupo: Option<String>,
    sem_capa: bool,
    #[serde(default)]
    faixas: ListaDeFaixas,
}

impl CacheAlbum {
    pub fn novo(disco: Option<Arc<Consultas>>) -> Self {
        CacheAlbum {
            disco,
            ..Default::default()
        }
    }

    /// Sem artista e álbum não dá para guardar com segurança.
    fn chave(artista: Option<&str>, album: Option<&str>) -> Option<Chave> {
        let a = artista.unwrap_or("").trim().to_lowercase();
        let b = album.unwrap_or("").trim().to_lowercase();
        (!a.is_empty() && !b.is_empty()).then_some((a, b))
    }

    fn chave_disco(k: &Chave) -> String {
        serde_json::json!([k.0, k.1]).to_string()
    }

    pub fn get(&self, artista: Option<&str>, album: Option<&str>) -> Option<Correspondencia> {
        let k = Self::chave(artista, album)?;
        let mut m = self.dados.lock().ok()?.get(&k).cloned();
        if m.is_none() {
            m = self.do_disco(&k);
        }
        if m.is_some() {
            self.acertos.fetch_add(1, Ordering::Relaxed);
        } else {
            self.faltas.fetch_add(1, Ordering::Relaxed);
        }
        m
    }

    fn do_disco(&self, k: &Chave) -> Option<Correspondencia> {
        let t = self.disco.as_ref()?.get("album", &Self::chave_disco(k))?;
        let d: NoDisco = serde_json::from_str(&t).ok()?;
        let m = Correspondencia {
            artista: d.artista,
            album: d.album,
            data: d.data,
            genero: d.genero,
            lancamento: d.lancamento,
            confianca: d.confianca,
            grupo: d.grupo,
            sem_capa: d.sem_capa,
            origem: Origem::MusicBrainz,
            ..Default::default()
        };
        if !d.faixas.is_empty() {
            self.faixas.lock().ok()?.entry(k.clone()).or_insert(d.faixas);
        }
        Some(self.dados.lock().ok()?.entry(k.clone()).or_insert(m).clone())
    }

    /// Grava em disco o que já se sabe do álbum (só com o ID do lançamento).
    pub fn persistir(&self, artista: Option<&str>, album: Option<&str>) {
        let (Some(disco), Some(k)) = (&self.disco, Self::chave(artista, album)) else {
            return;
        };
        let Some(m) = self.dados.lock().ok().and_then(|d| d.get(&k).cloned()) else {
            return;
        };
        if m.lancamento.is_none() {
            return;
        }
        let faixas = self
            .faixas
            .lock()
            .ok()
            .and_then(|f| f.get(&k).cloned())
            .unwrap_or_default();
        let d = NoDisco {
            artista: m.artista,
            album: m.album,
            data: m.data,
            genero: m.genero,
            lancamento: m.lancamento,
            confianca: m.confianca,
            grupo: m.grupo,
            sem_capa: m.sem_capa,
            faixas,
        };
        if let Ok(t) = serde_json::to_string(&d) {
            disco.put("album", &Self::chave_disco(&k), &t);
        }
    }

    pub fn put(&self, artista: Option<&str>, album: Option<&str>, m: &Correspondencia) {
        if let (Some(k), Ok(mut d)) = (Self::chave(artista, album), self.dados.lock()) {
            let mut m = m.clone();
            m.lista = None;
            d.insert(k, m);
        }
    }

    /// Atualiza o que está guardado (gênero, data, capa achados depois).
    fn mexer(&self, artista: Option<&str>, album: Option<&str>, f: impl FnOnce(&mut Correspondencia)) {
        if let (Some(k), Ok(mut d)) = (Self::chave(artista, album), self.dados.lock())
            && let Some(m) = d.get_mut(&k)
        {
            f(m);
        }
    }

    fn trava(&self, artista: Option<&str>, album: Option<&str>) -> Option<Arc<Mutex<()>>> {
        let k = Self::chave(artista, album)?;
        Some(Arc::clone(self.travas.lock().ok()?.entry(k).or_default()))
    }

    pub fn tem_faixas(&self, artista: Option<&str>, album: Option<&str>) -> bool {
        Self::chave(artista, album).is_some_and(|k| self.faixas.lock().is_ok_and(|f| f.contains_key(&k)))
    }

    pub fn put_faixas(&self, artista: Option<&str>, album: Option<&str>, lista: ListaDeFaixas) {
        if let (Some(k), Ok(mut f)) = (Self::chave(artista, album), self.faixas.lock()) {
            f.insert(k, lista);
        }
    }

    pub fn achar_faixa(
        &self,
        artista: Option<&str>,
        album: Option<&str>,
        titulo: Option<&str>,
    ) -> Option<(String, Option<String>)> {
        let k = Self::chave(artista, album)?;
        let f = self.faixas.lock().ok()?;
        achar_na_lista(f.get(&k)?, titulo)
    }
}

// Consultas -----------------------------------------------------------------------------------------

/// O que a busca precisa saber (o lote compartilha um só).
pub struct Completar {
    pub fonte: Box<dyn Fonte>,
    pub cache: CacheAlbum,
    /// Chave de aplicação do AcoustID (vazia: sem impressão digital).
    pub chave_acoustid: String,
    /// Correspondências abaixo de [`LIMIAR_REVISAO`] ficam para revisão em vez de gravadas.
    pub revisar: bool,
    /// Lado máximo da capa embutida (escolhe a miniatura do Cover Art Archive; 0 = sem limite).
    pub capa_max: u32,
}

impl std::fmt::Debug for Completar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Completar")
            .field("acoustid", &!self.chave_acoustid.is_empty())
            .field("revisar", &self.revisar)
            .field("capa_max", &self.capa_max)
            .finish_non_exhaustive()
    }
}

impl Completar {
    pub fn novo(fonte: Box<dyn Fonte>, disco: Option<Arc<Consultas>>) -> Self {
        Completar {
            fonte,
            cache: CacheAlbum::novo(disco),
            chave_acoustid: String::new(),
            revisar: false,
            capa_max: 0,
        }
    }
}

/// Correspondência direto pelos IDs gravados: uma consulta ao lançamento traz a lista de faixas, o título
/// certo desta, artista, data original e gênero. Confiança 100%.
pub fn pelos_ids(
    fonte: &dyn Fonte,
    ids: &tags::Ids,
    dica_titulo: Option<&str>,
) -> Result<Option<Correspondencia>, String> {
    if let Some(rel) = &ids.lancamento {
        let Some(r) = fonte.lancamento(rel, "recordings+tags+release-groups+artist-credits")? else {
            return Ok(None);
        };
        let grupo = r.get("release-group").cloned().unwrap_or(Value::Null);
        let (lista, genero) = lista_do_lancamento(&r);
        let mut titulo = None;
        let mut faixa = None;
        for t in super::semelhanca::faixas_das_midias(&r) {
            let rec = t.get("recording").cloned().unwrap_or(Value::Null);
            if ids.gravacao.is_some() && texto(&rec, "id") == ids.gravacao {
                titulo = texto(t, "title").or_else(|| texto(&rec, "title"));
                faixa = texto(t, "number").or_else(|| t.get("position").and_then(Value::as_i64).map(|p| p.to_string()));
            }
        }
        if faixa.is_none()
            && let Some((n, _)) = achar_na_lista(&lista, dica_titulo)
        {
            faixa = Some(n);
        }
        let artista = Some(core_meta::musicbrainz::creditos(&r)).filter(|s| !s.is_empty());
        return Ok(Some(Correspondencia {
            titulo,
            artista,
            album: texto(&r, "title"),
            data: texto(&grupo, "first-release-date").or_else(|| texto(&r, "date")),
            genero: genero.or_else(|| etiqueta_mais_votada(grupo.get("tags"))),
            faixa_conferida: faixa.is_some(),
            faixa,
            lancamento: Some(rel.clone()),
            gravacao: ids.gravacao.clone(),
            grupo: texto(&grupo, "id").or_else(|| ids.grupo.clone()),
            confianca: 1.0,
            origem: Origem::Mbid,
            lista: Some(lista),
            ..Default::default()
        }));
    }
    let Some(g) = ids.gravacao.as_deref() else {
        return Ok(None);
    };
    let Some(rec) = fonte.gravacao(g, "releases+release-groups+artist-credits+tags")? else {
        return Ok(None);
    };
    let rel = escolher_lancamento(rec.get("releases"), None)
        .cloned()
        .unwrap_or(Value::Null);
    Ok(Some(Correspondencia {
        titulo: texto(&rec, "title"),
        artista: Some(core_meta::musicbrainz::creditos(&rec)).filter(|s| !s.is_empty()),
        album: texto(&rel, "title"),
        data: texto(&rel, "date"),
        genero: etiqueta_mais_votada(rec.get("tags")),
        lancamento: texto(&rel, "id"),
        gravacao: Some(g.to_owned()),
        confianca: 1.0,
        origem: Origem::Mbid,
        ..Default::default()
    }))
}

/// Busca por texto: o melhor candidato entre até 5, se passar da confiança mínima.
pub fn buscar_no_musicbrainz(
    fonte: &dyn Fonte,
    titulo: Option<&str>,
    artista: Option<&str>,
    album: Option<&str>,
) -> Result<Option<Correspondencia>, String> {
    let titulo = titulo.filter(|s| !s.is_empty());
    let artista = artista.filter(|s| !s.is_empty());
    let album = album.filter(|s| !s.is_empty());
    if titulo.is_none() && artista.is_none() {
        return Ok(None);
    }
    let v = fonte.buscar_gravacoes(titulo, artista, album)?;
    let mut melhor: Option<Correspondencia> = None;
    let mut nota_melhor = -1.0;
    for rec in v.get("recordings").and_then(Value::as_array).into_iter().flatten() {
        let rel = escolher_lancamento(rec.get("releases"), album)
            .cloned()
            .unwrap_or(Value::Null);
        let c_titulo = texto(rec, "title");
        let c_artista = Some(core_meta::musicbrainz::creditos(rec)).filter(|s| !s.is_empty());
        let c_album = texto(&rel, "title");
        let nota = nota_do_candidato(
            titulo,
            artista,
            album,
            c_titulo.as_deref(),
            c_artista.as_deref(),
            c_album.as_deref(),
        );
        if nota > nota_melhor {
            nota_melhor = nota;
            melhor = Some(Correspondencia {
                titulo: c_titulo.or_else(|| titulo.map(str::to_owned)),
                artista: c_artista.or_else(|| artista.map(str::to_owned)),
                album: c_album.or_else(|| album.map(str::to_owned)),
                data: texto(&rel, "date"),
                // a própria busca costuma trazer gênero e número da faixa: evita a 2ª consulta
                genero: etiqueta_mais_votada(rec.get("tags")),
                faixa: numero_da_primeira_faixa(&rel),
                lancamento: texto(&rel, "id"),
                grupo: rel.get("release-group").and_then(|g| texto(g, "id")),
                gravacao: texto(rec, "id"),
                confianca: nota,
                origem: Origem::MusicBrainz,
                ..Default::default()
            });
        }
    }
    if nota_melhor < CONFIANCA_MINIMA {
        tracing::debug!("musicbrainz: sem correspondência confiável (melhor nota {nota_melhor:.2})");
        return Ok(None);
    }
    Ok(melhor)
}

/// Gênero (etiqueta mais votada) e número da faixa de uma gravação já identificada: a 2ª consulta, só
/// quando ainda faltam. Erro vira (None, None).
pub fn detalhes_da_gravacao(fonte: &dyn Fonte, gravacao: &str) -> (Option<String>, Option<String>) {
    if gravacao.is_empty() {
        return (None, None);
    }
    let rec = match fonte.gravacao(gravacao, "tags+releases+media") {
        Ok(Some(r)) => r,
        Ok(None) => return (None, None),
        Err(e) => {
            tracing::warn!("musicbrainz: erro ao buscar detalhes: {e}");
            return (None, None);
        }
    };
    let genero = etiqueta_mais_votada(rec.get("tags"));
    let faixa = rec
        .get("releases")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find_map(numero_da_primeira_faixa);
    (genero, faixa)
}

/// Lista de faixas, gênero e data original (de qualquer edição) do lançamento, numa consulta.
pub struct InfoLancamento {
    pub lista: ListaDeFaixas,
    pub genero: Option<String>,
    pub data_original: Option<String>,
}

pub fn info_do_lancamento(fonte: &dyn Fonte, mbid: &str) -> InfoLancamento {
    let vazio = InfoLancamento {
        lista: ListaDeFaixas::new(),
        genero: None,
        data_original: None,
    };
    match fonte.lancamento(mbid, "recordings+tags+release-groups") {
        Ok(Some(r)) => {
            let (lista, genero) = lista_do_lancamento(&r);
            let grupo = r.get("release-group").cloned().unwrap_or(Value::Null);
            InfoLancamento {
                lista,
                genero: genero.or_else(|| etiqueta_mais_votada(grupo.get("tags"))),
                data_original: texto(&grupo, "first-release-date"),
            }
        }
        Ok(None) => vazio,
        Err(e) => {
            tracing::warn!("musicbrainz: erro ao buscar a lista de faixas: {e}");
            vazio
        }
    }
}

/// Identificação pelo som. `Ok(None)`: nada confiável.
pub fn pela_impressao(fonte: &dyn Fonte, caminho: &Path, chave: &str) -> Result<Option<Correspondencia>, String> {
    if chave.is_empty() {
        return Ok(None);
    }
    let (fp, dur) = impressao(caminho)?;
    let v = fonte.acoustid(chave, &fp, dur)?;
    let Some(a) = core_meta::acoustid::achados(&v).into_iter().next() else {
        return Ok(None);
    };
    if a.pontuacao < CONFIANCA_MINIMA {
        return Ok(None);
    }
    let mut m = Correspondencia {
        titulo: a.titulo,
        artista: a.artista,
        confianca: a.pontuacao,
        origem: Origem::AcoustId,
        gravacao: Some(a.gravacao.clone()),
        ..Default::default()
    };
    // álbum, data e lançamento a partir da gravação; sem lançamento não é erro
    if let Ok(Some(rec)) = fonte.gravacao(&a.gravacao, "releases")
        && let Some(rel) = rec.get("releases").and_then(Value::as_array).and_then(|l| l.first())
    {
        m.album = texto(rel, "title");
        m.data = texto(rel, "date");
        m.lancamento = texto(rel, "id");
    }
    Ok(Some(m))
}

/// Tamanhos que o Cover Art Archive oferece.
const TAMANHOS_CAA: [u32; 3] = [250, 500, 1200];

/// Menor miniatura que ainda cobre o limite pedido (0 = 1200).
pub fn tamanho_da_capa(capa_max: u32) -> u32 {
    if capa_max == 0 {
        return 1200;
    }
    TAMANHOS_CAA.into_iter().find(|s| *s >= capa_max).unwrap_or(1200)
}

/// Capa do lançamento; sem ela, a do grupo (outra edição do mesmo álbum). A miniatura primeiro (o
/// original pode ter vários MB e vai embutido em cada faixa), o original de reserva.
pub fn buscar_capa(
    fonte: &dyn Fonte,
    lancamento: Option<&str>,
    grupo: Option<&str>,
    tamanho: u32,
) -> Option<(Vec<u8>, String, String)> {
    let mut urls = Vec::new();
    if let Some(r) = lancamento {
        urls.push(format!("https://coverartarchive.org/release/{r}/front-{tamanho}"));
        urls.push(format!("https://coverartarchive.org/release/{r}/front"));
    }
    if let Some(g) = grupo {
        urls.push(format!("https://coverartarchive.org/release-group/{g}/front-{tamanho}"));
        urls.push(format!("https://coverartarchive.org/release-group/{g}/front"));
    }
    for u in urls {
        match fonte.capa(&u) {
            Ok(Some((d, m))) => return Some((d, m, u)),
            Ok(None) => {}
            Err(e) => tracing::debug!("capa: {u}: {e}"),
        }
    }
    None
}

// O ponto de entrada -------------------------------------------------------------------------------

/// O que seria gravado num arquivo, guardado para o usuário aprovar ou recusar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Pendente {
    pub caminho: PathBuf,
    /// (campo, valor novo), na ordem dos campos.
    pub campos: Vec<(String, String)>,
    /// (campo, valor de hoje).
    pub atuais: Vec<(String, Option<String>)>,
    pub confianca: f64,
    pub origem: Origem,
    /// De onde baixar de novo a capa (ela própria fica no cache de capas).
    #[serde(default)]
    pub capa_url: Option<String>,
    #[serde(skip)]
    pub capa: Option<(Vec<u8>, String)>,
}

impl Pendente {
    /// "álbum: (vazio) -> Outro Álbum", uma linha por campo.
    pub fn descrever(&self) -> Vec<String> {
        let mut l: Vec<String> = self
            .campos
            .iter()
            .map(|(k, v)| {
                let atual = self
                    .atuais
                    .iter()
                    .find(|(c, _)| c == k)
                    .and_then(|(_, a)| a.as_deref())
                    .filter(|a| !a.is_empty())
                    .unwrap_or("(vazio)");
                format!("{}: {atual} -> {v}", rotulo(k))
            })
            .collect();
        if self.capa.is_some() || self.capa_url.is_some() {
            l.push("capa: (sem capa) -> capa do álbum".into());
        }
        l
    }
}

/// Grava o que foi aprovado; como sempre, só no que **ainda** está vazio. Devolve os campos gravados.
pub fn aplicar(item: &Pendente, fonte: Option<&dyn Fonte>) -> Result<Vec<String>, String> {
    let mut feitos = tags::gravar_faltantes(&item.caminho, &item.campos)?;
    let capa = item.capa.clone().or_else(|| {
        let (f, u) = (fonte?, item.capa_url.as_deref()?);
        f.capa(u).ok().flatten()
    });
    if let Some((d, m)) = capa
        && tags::embutir_capa_se_falta(&item.caminho, &d, &m)?
    {
        feitos.push("art".into());
    }
    Ok(feitos)
}

#[derive(Debug, Clone, Default)]
pub struct Resultado {
    pub tentou: bool,
    pub preenchidos: Vec<String>,
    pub nota: String,
    pub confianca: f64,
    pub origem: Option<Origem>,
    pub pendente: Option<Pendente>,
}

impl Resultado {
    fn nota(tentou: bool, nota: impl Into<String>) -> Self {
        Resultado {
            tentou,
            nota: nota.into(),
            ..Default::default()
        }
    }
}

/// Como chamar [`enriquecer`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Pedido<'a> {
    /// O formato aceita capa embutida.
    pub aceita_capa: bool,
    /// Nome "de verdade" do arquivo (a conversão grava em `nome.part.ext`).
    pub dica_nome: Option<&'a str>,
    /// A origem (onde o Picard gravou os IDs).
    pub origem: Option<&'a Path>,
    /// Só dizer o que faria.
    pub simular: bool,
}

/// Completa os campos vazios de `caminho`. Nunca falha: tudo vira nota.
pub fn enriquecer(caminho: &Path, p: Pedido<'_>, c: &Completar) -> Resultado {
    let fonte = c.fonte.as_ref();
    let tg = tags::ler(caminho);
    let mut falta = tg.faltando();
    if !p.aceita_capa {
        falta.retain(|f| *f != "art");
    }
    if falta.is_empty() {
        return Resultado::nota(false, "nada faltando");
    }
    let tem = |f: &str| falta.contains(&f);

    let (mut titulo, mut artista) = (tg.title.clone(), tg.artist.clone());
    let mut palpite = false;
    if titulo.is_none() && artista.is_none() {
        let nome = p.dica_nome.map(str::to_owned).unwrap_or_else(|| {
            caminho
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
        (artista, titulo) = palpite_do_nome(&nome);
        palpite = titulo.is_some() || artista.is_some();
    }
    // as mesmas chaves para ler e gravar no cache: o artista do ÁLBUM primeiro (num álbum com
    // participações cada faixa tem um artista), depois o do arquivo
    let c_artista = tg
        .albumartist
        .clone()
        .or_else(|| artista.clone())
        .or_else(|| tg.artist.clone());
    let c_album = tg.album.clone();
    let (ca, cb) = (c_artista.as_deref(), c_album.as_deref());
    let usar_album = ca.is_some() && cb.is_some();
    let trava = if usar_album { c.cache.trava(ca, cb) } else { None };
    // tudo que consulta a internet roda sob a trava do álbum
    let _vez = trava.as_ref().map(|t| t.lock().unwrap_or_else(|e| e.into_inner()));

    let mut m: Option<Correspondencia> = None;
    // 1) IDs gravados
    let ids = tags::ler_ids(p.origem.unwrap_or(caminho));
    if ids.algum() {
        match pelos_ids(fonte, &ids, tg.title.as_deref()) {
            Ok(Some(x)) => {
                if usar_album
                    && let Some(l) = &x.lista
                    && !l.is_empty()
                    && !c.cache.tem_faixas(ca, cb)
                {
                    c.cache.put_faixas(ca, cb, l.clone());
                }
                m = Some(x);
            }
            Ok(None) => {}
            Err(e) => tracing::warn!("musicbrainz: erro ao consultar pelos IDs gravados no arquivo: {e}"),
        }
    }
    // 2) cache do álbum: só campos de álbum; título nunca, número só se achado na lista
    if m.is_none()
        && usar_album
        && let Some(guardada) = c.cache.get(ca, cb)
    {
        let mut x = Correspondencia {
            origem: Origem::Cache,
            faixa: None,
            gravacao: None,
            faixa_conferida: false,
            ..guardada
        };
        if let Some((n, g)) = c.cache.achar_faixa(ca, cb, tg.title.as_deref()) {
            x.faixa = Some(n);
            x.gravacao = g;
            x.faixa_conferida = true;
        }
        m = Some(x);
    }
    // 3) texto
    if m.is_none() && (titulo.is_some() || artista.is_some()) {
        match buscar_no_musicbrainz(fonte, titulo.as_deref(), artista.as_deref(), tg.album.as_deref()) {
            Ok(x) => m = x,
            Err(e) => tracing::warn!("musicbrainz: erro na busca: {e}"),
        }
    }
    // 4) som (só quando não havia nem título nem artista)
    if m.is_none() && titulo.is_none() && artista.is_none() && !c.chave_acoustid.is_empty() {
        match pela_impressao(fonte, caminho, &c.chave_acoustid) {
            Ok(x) => m = x,
            Err(e) => tracing::warn!("acoustid: erro na impressão digital: {e}"),
        }
    }
    let Some(mut m) = m else {
        let mut nota = "nenhuma correspondência confiável encontrada".to_owned();
        if palpite {
            nota.push_str(" (tentativa incluiu palpite pelo nome do arquivo)");
        }
        return Resultado::nota(true, nota);
    };
    if usar_album && m.origem != Origem::Cache {
        c.cache.put(ca, cb, &m);
        c.cache.persistir(ca, cb);
    }

    if p.simular {
        let mut faria = Vec::new();
        let mut ordem = falta.clone();
        ordem.sort_unstable();
        for f in ordem {
            if f == "art" {
                if m.lancamento.is_some() {
                    faria.push("art".to_owned());
                }
            } else if f == "tracknumber" && m.origem == Origem::Cache {
                if m.faixa_conferida {
                    faria.push(f.to_owned());
                }
            } else if matches!(f, "genre" | "tracknumber") && m.campo(f).is_none() {
                if m.gravacao.is_some() {
                    faria.push(format!("{f}?")); // depende de uma 2ª consulta
                }
            } else if m.campo(f).is_some() && !(f == "title" && m.origem == Origem::Cache) {
                faria.push(f.to_owned());
            }
        }
        return Resultado {
            tentou: true,
            nota: format!(
                "[simulação] tentaria preencher {} via {}",
                faria.join(", "),
                m.origem.nome()
            ),
            confianca: m.confianca,
            origem: Some(m.origem),
            ..Default::default()
        };
    }

    // lista de faixas do álbum: uma consulta para TODAS as faixas (número, gênero, data original)
    if usar_album
        && let Some(rel) = m.lancamento.clone()
        && !c.cache.tem_faixas(ca, cb)
        && (tem("genre") || tem("tracknumber") || tem("date"))
    {
        let info = info_do_lancamento(fonte, &rel);
        c.cache.put_faixas(ca, cb, info.lista.clone());
        let ajustar = |x: &mut Correspondencia| {
            if x.genero.is_none() {
                x.genero.clone_from(&info.genero);
            }
            if let Some(d) = &info.data_original {
                x.data = Some(d.clone()); // a do álbum original, não a da edição achada
            }
        };
        ajustar(&mut m);
        c.cache.mexer(ca, cb, ajustar);
        let procurar = if m.origem == Origem::Cache {
            tg.title.clone()
        } else {
            tg.title.clone().or_else(|| m.titulo.clone())
        };
        if m.faixa.is_none()
            && let Some((n, g)) = achar_na_lista(&info.lista, procurar.as_deref())
        {
            m.faixa = Some(n);
            m.faixa_conferida = true;
            if m.origem == Origem::Cache {
                m.gravacao = g;
            }
        }
        c.cache.persistir(ca, cb);
    }

    // gênero e número: 2ª consulta só se ainda faltam
    if matches!(m.origem, Origem::MusicBrainz | Origem::AcoustId)
        && let Some(g) = m.gravacao.clone()
        && ((tem("genre") && m.genero.is_none()) || (tem("tracknumber") && m.faixa.is_none()))
    {
        let (genero, fx) = detalhes_da_gravacao(fonte, &g);
        if m.genero.is_none() {
            m.genero = genero;
        }
        if m.faixa.is_none() {
            m.faixa = fx;
        }
    }

    // capa: baixada uma vez por álbum (o cache guarda os bytes)
    if tem("art") && m.lancamento.is_some() && m.capa.is_none() && !m.sem_capa {
        match buscar_capa(
            fonte,
            m.lancamento.as_deref(),
            m.grupo.as_deref(),
            tamanho_da_capa(c.capa_max),
        ) {
            Some((d, mime, url)) => {
                m.capa = Some((d, mime));
                m.capa_url = Some(url);
            }
            None => m.sem_capa = true,
        }
        if usar_album && m.origem == Origem::Cache {
            let (capa, url, sem) = (m.capa.clone(), m.capa_url.clone(), m.sem_capa);
            c.cache.mexer(ca, cb, |g| {
                if g.capa.is_none() {
                    g.capa = capa;
                    g.capa_url = url;
                    g.sem_capa = sem;
                }
            });
            if m.sem_capa {
                c.cache.persistir(ca, cb);
            }
        }
    }
    if usar_album && m.origem != Origem::Cache {
        // inclui o gênero e a capa achados agora
        let (genero, capa, url, sem) = (m.genero.clone(), m.capa.clone(), m.capa_url.clone(), m.sem_capa);
        c.cache.mexer(ca, cb, |g| {
            if g.genero.is_none() {
                g.genero = genero;
            }
            if g.capa.is_none() {
                g.capa = capa;
                g.capa_url = url;
            }
            g.sem_capa |= sem;
        });
        c.cache.persistir(ca, cb);
    }

    // título e número são da MÚSICA: nunca de um resultado reaproveitado de OUTRA faixa
    let mut campos: Vec<(String, String)> = Vec::new();
    for f in tags::CAMPOS {
        if !tem(f) {
            continue;
        }
        let Some(v) = m.campo(f) else { continue };
        let pode = match f {
            "title" => m.origem != Origem::Cache,
            "tracknumber" => m.origem != Origem::Cache || m.faixa_conferida,
            _ => true,
        };
        if pode {
            campos.push((f.to_owned(), v.to_owned()));
        }
    }
    let capa = if tem("art") { m.capa.clone() } else { None };
    if c.revisar && m.confianca < LIMIAR_REVISAO && m.origem != Origem::Mbid {
        if campos.is_empty() && capa.is_none() {
            return Resultado {
                tentou: true,
                nota: "correspondência encontrada, mas sem dados novos para gravar".into(),
                confianca: m.confianca,
                origem: Some(m.origem),
                ..Default::default()
            };
        }
        let atuais = campos
            .iter()
            .map(|(k, _)| (k.clone(), tg.campo(k).map(str::to_owned)))
            .collect();
        return Resultado {
            tentou: true,
            nota: format!("aguardando revisão (confiança {:.0}%)", m.confianca * 100.0),
            confianca: m.confianca,
            origem: Some(m.origem),
            pendente: Some(Pendente {
                caminho: caminho.to_path_buf(),
                campos,
                atuais,
                confianca: m.confianca,
                origem: m.origem,
                capa_url: capa.as_ref().and(m.capa_url.clone()),
                capa,
            }),
            ..Default::default()
        };
    }

    let mut erros = Vec::new();
    let mut feitos = match tags::gravar_faltantes(caminho, &campos) {
        Ok(f) => f,
        Err(e) => {
            erros.push(format!("tags não gravadas ({e})"));
            Vec::new()
        }
    };
    if let Some((d, mime)) = &capa {
        match tags::embutir_capa_se_falta(caminho, d, mime) {
            Ok(true) => feitos.push("art".into()),
            Ok(false) => {}
            Err(e) => erros.push(e),
        }
    }
    let base = Resultado {
        tentou: true,
        confianca: m.confianca,
        origem: Some(m.origem),
        ..Default::default()
    };
    if !erros.is_empty() {
        tracing::warn!("completar metadados: {}: {}", caminho.display(), erros.join("; "));
        if feitos.is_empty() {
            return Resultado {
                nota: format!("falha ao gravar o que foi achado: {}", erros[0]),
                ..base
            };
        }
    }
    if feitos.is_empty() {
        return Resultado {
            nota: "correspondência encontrada, mas sem dados novos para gravar".into(),
            ..base
        };
    }
    Resultado {
        preenchidos: feitos,
        nota: "ok".into(),
        ..base
    }
}

#[cfg(test)]
mod testes {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::testes_comuns::{Tmp, gravar_flac, jpeg};

    const REC: &str = "11111111-2222-3333-4444-555555555555";
    const REL: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

    /// A internet de mentira: respostas prontas e a lista do que foi pedido.
    #[derive(Default)]
    struct Falsa {
        busca: Value,
        lancamentos: HashMap<String, Value>,
        gravacoes: HashMap<String, Value>,
        acoustid: Value,
        capa: Option<Vec<u8>>,
        pedidos: Mutex<Vec<String>>,
    }

    impl Falsa {
        fn pedidos(&self, tipo: &str) -> usize {
            self.pedidos
                .lock()
                .unwrap()
                .iter()
                .filter(|p| p.starts_with(tipo))
                .count()
        }
        fn anotar(&self, p: String) {
            self.pedidos.lock().unwrap().push(p);
        }
    }

    impl Fonte for Arc<Falsa> {
        fn buscar_gravacoes(&self, t: Option<&str>, a: Option<&str>, al: Option<&str>) -> Result<Value, String> {
            self.anotar(format!("busca {t:?} {a:?} {al:?}"));
            Ok(self.busca.clone())
        }
        fn lancamento(&self, mbid: &str, _inc: &str) -> Result<Option<Value>, String> {
            self.anotar(format!("lancamento {mbid}"));
            Ok(self.lancamentos.get(mbid).cloned())
        }
        fn gravacao(&self, mbid: &str, _inc: &str) -> Result<Option<Value>, String> {
            self.anotar(format!("gravacao {mbid}"));
            match self.gravacoes.get(mbid) {
                Some(v) if v == &json!("erro") => Err("boom".into()),
                v => Ok(v.cloned()),
            }
        }
        fn acoustid(&self, _c: &str, fp: &str, d: u32) -> Result<Value, String> {
            self.anotar(format!("acoustid {} {d}", &fp[..2]));
            Ok(self.acoustid.clone())
        }
        fn capa(&self, url: &str) -> Result<Option<(Vec<u8>, String)>, String> {
            self.anotar(format!("capa {url}"));
            Ok(self.capa.clone().map(|c| (c, "image/jpeg".into())))
        }
    }

    fn completar(f: &Arc<Falsa>) -> Completar {
        Completar::novo(Box::new(Arc::clone(f)), None)
    }

    fn faixa(t: &Tmp, nome: &str, tags: &[(&str, &str)]) -> PathBuf {
        gravar_flac(&t.0.join(nome), &vec![0; 44_100], tags)
    }

    fn pedido() -> Pedido<'static> {
        Pedido::default()
    }

    fn gravacao(titulo: &str, artista: &str, rel: Value) -> Value {
        json!({"id": REC, "title": titulo, "artist-credit": [{"name": artista}], "releases": [rel]})
    }

    #[test]
    fn mesma_chave_para_ler_e_gravar_no_cache() {
        // o MusicBrainz "corrige" o artista: a 2ª faixa precisa achar o que a 1ª guardou
        let f = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Time", "Pink Floyd (corrigido)",
                json!({"id": REL, "title": "The Dark Side of the Moon", "date": "1973"}))]}),
            ..Default::default()
        });
        let c = completar(&f);
        let t = Tmp::new("enr-chave");
        let a = faixa(
            &t,
            "1.flac",
            &[
                ("TITLE", "Time"),
                ("ARTIST", "Pink Floyd"),
                ("ALBUM", "The Dark Side of the Moon"),
            ],
        );
        let b = faixa(
            &t,
            "2.flac",
            &[
                ("TITLE", "Breathe"),
                ("ARTIST", "Pink Floyd"),
                ("ALBUM", "The Dark Side of the Moon"),
            ],
        );
        enriquecer(&a, pedido(), &c);
        assert_eq!(f.pedidos("busca"), 1);
        let r = enriquecer(&b, pedido(), &c);
        assert_eq!(f.pedidos("busca"), 1, "a faixa 2 devia reaproveitar o cache");
        assert_eq!(c.cache.acertos.load(Ordering::Relaxed), 1);
        assert_eq!(r.origem, Some(Origem::Cache));
        // e a data veio para a 2ª sem consulta
        assert_eq!(tags::ler(&b).date.as_deref(), Some("1973"));
    }

    #[test]
    fn cache_nunca_grava_o_titulo_de_outra_faixa() {
        let f = Arc::new(Falsa::default());
        let c = completar(&f);
        c.cache.put(
            Some("Pink Floyd"),
            Some("DSOTM"),
            &Correspondencia {
                titulo: Some("Título de OUTRA faixa".into()),
                artista: Some("Pink Floyd".into()),
                album: Some("DSOTM".into()),
                genero: Some("Rock".into()),
                lancamento: Some(REL.into()),
                confianca: 0.9,
                ..Default::default()
            },
        );
        let t = Tmp::new("enr-titulo");
        let p = faixa(&t, "x.flac", &[("ARTIST", "Pink Floyd"), ("ALBUM", "DSOTM")]);
        let r = enriquecer(&p, pedido(), &c);
        assert!(r.preenchidos.contains(&"genre".to_owned()), "{r:?}");
        assert!(!r.preenchidos.contains(&"title".to_owned()));
        assert_eq!(tags::ler(&p).title, None);
        assert_eq!(f.pedidos("busca"), 0);
    }

    #[test]
    fn busca_escolhe_o_melhor_e_recusa_o_fraco() {
        let f = Falsa {
            busca: json!({"recordings": [
                gravacao("Completamente Errado", "Ninguem", json!({"id": "errado", "title": "Nada a ver"})),
                gravacao("Time", "Pink Floyd", json!({"id": "certo", "title": "The Dark Side of the Moon", "date": "1973",
                    "release-group": {"id": "rg"}, "media": [{"track": [{"number": "4"}]}]})),
            ]}),
            ..Default::default()
        };
        let m = buscar_no_musicbrainz(&Arc::new(f), Some("Time"), Some("Pink Floyd"), None)
            .unwrap()
            .unwrap();
        assert_eq!(m.lancamento.as_deref(), Some("certo"));
        assert_eq!(m.grupo.as_deref(), Some("rg"));
        assert_eq!(m.faixa.as_deref(), Some("4"));
        assert!(m.confianca > CONFIANCA_MINIMA);
        let fraca = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Totalmente diferente", "Banda X", json!({"id": "1", "title": "Album Y"}))]}),
            ..Default::default()
        });
        assert!(
            buscar_no_musicbrainz(&fraca, Some("Time"), Some("Pink Floyd"), None)
                .unwrap()
                .is_none()
        );
        let so_titulo = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Introspection Blues", "Alguem", json!({"id": "x", "title": "X"}))]}),
            ..Default::default()
        });
        assert!(
            buscar_no_musicbrainz(&so_titulo, Some("Intro"), None, None)
                .unwrap()
                .is_none()
        );
        assert!(buscar_no_musicbrainz(&fraca, None, None, Some("A")).unwrap().is_none());
        assert_eq!(fraca.pedidos("busca"), 1, "sem título nem artista não consulta");
    }

    #[test]
    fn detalhes_genero_e_faixa() {
        let mut g = HashMap::new();
        g.insert(
            "r1".to_owned(),
            json!({"tags": [{"name": "psychedelic rock", "count": 2},
            {"name": "progressive rock", "count": 9}], "releases": []}),
        );
        g.insert(
            "r2".to_owned(),
            json!({"tags": [], "releases": [{"media": [{"tracks": [{"number": "5"}]}]}]}),
        );
        g.insert("r3".to_owned(), json!("erro"));
        let f = Arc::new(Falsa {
            gravacoes: g,
            ..Default::default()
        });
        assert_eq!(detalhes_da_gravacao(&f, "r1"), (Some("progressive rock".into()), None));
        assert_eq!(detalhes_da_gravacao(&f, "r2"), (None, Some("5".into())));
        assert_eq!(detalhes_da_gravacao(&f, ""), (None, None));
        assert_eq!(detalhes_da_gravacao(&f, "r3"), (None, None));
    }

    fn lancamento_certo() -> Value {
        json!({"id": REL, "title": "Álbum Certo", "artist-credit": [{"name": "Artista Certo"}], "date": "2011-05-01",
        "release-group": {"id": "rg-1", "first-release-date": "1999"},
        "tags": [{"name": "rock", "count": 3}],
        "media": [{"tracks": [
            {"number": "1", "title": "Abertura", "recording": {"id": "outra", "title": "Abertura"}},
            {"number": "2", "title": "A Faixa", "recording": {"id": REC, "title": "A Faixa"}}
        ]}]})
    }

    #[test]
    fn ids_gravados_dispensam_a_busca() {
        let mut l = HashMap::new();
        l.insert(REL.to_owned(), lancamento_certo());
        let f = Arc::new(Falsa {
            lancamentos: l,
            ..Default::default()
        });
        let mut c = completar(&f);
        c.revisar = true;
        let t = Tmp::new("enr-ids");
        let origem = faixa(
            &t,
            "o.flac",
            &[("MUSICBRAINZ_TRACKID", REC), ("MUSICBRAINZ_ALBUMID", REL)],
        );
        let p = faixa(&t, "x.flac", &[("TITLE", "a faixa")]);
        let r = enriquecer(
            &p,
            Pedido {
                origem: Some(&origem),
                ..pedido()
            },
            &c,
        );
        assert_eq!(f.pedidos("busca"), 0);
        assert_eq!((r.origem, r.confianca), (Some(Origem::Mbid), 1.0));
        assert!(r.pendente.is_none(), "ID gravado nunca vai para revisão");
        let tg = tags::ler(&p);
        assert_eq!(tg.artist.as_deref(), Some("Artista Certo"));
        assert_eq!(tg.album.as_deref(), Some("Álbum Certo"));
        assert_eq!(tg.tracknumber.as_deref(), Some("2"));
        assert_eq!(tg.date.as_deref(), Some("1999"), "data do lançamento original");
        assert_eq!(tg.genre.as_deref(), Some("rock"));
        assert_eq!(tg.title.as_deref(), Some("a faixa"), "já tinha título");
    }

    /// Tags "Time / Pink Floyd"; o candidato tem o artista parecido mas não igual (confiança ~0,79).
    fn incerta() -> Arc<Falsa> {
        Arc::new(Falsa {
            busca: json!({"recordings": [{"title": "Time", "artist-credit": [{"name": "The Pink Floyd Experience"}],
                "releases": [{"id": REL, "title": "Outro Álbum"}]}]}),
            ..Default::default()
        })
    }

    #[test]
    fn incerta_fica_pendente_sem_gravar() {
        let f = incerta();
        let mut c = completar(&f);
        c.revisar = true;
        let t = Tmp::new("enr-revisar");
        let p = faixa(&t, "x.flac", &[("TITLE", "Time"), ("ARTIST", "Pink Floyd")]);
        let r = enriquecer(&p, pedido(), &c);
        assert!(
            r.confianca > CONFIANCA_MINIMA && r.confianca < LIMIAR_REVISAO,
            "{}",
            r.confianca
        );
        let pend = r.pendente.expect("pendente");
        assert_eq!(pend.campos, vec![("album".to_owned(), "Outro Álbum".to_owned())]);
        assert!(pend.descrever().contains(&"álbum: (vazio) -> Outro Álbum".to_owned()));
        assert!(r.nota.contains("revisão"));
        assert!(r.preenchidos.is_empty());
        assert_eq!(tags::ler(&p).album, None, "nada gravado");
        // e aprovada depois: grava o campo e a capa
        let mut pend = pend;
        pend.capa = Some((jpeg(8, 8), "image/jpeg".into()));
        assert_eq!(aplicar(&pend, None).unwrap(), ["album", "art"]);
        assert_eq!(tags::ler(&p).album.as_deref(), Some("Outro Álbum"));
        // de novo: nada mais (já preenchido)
        assert!(aplicar(&pend, None).unwrap().is_empty());
        // ida e volta em JSON (o laudo do pedido): a capa vai pela URL
        let j = serde_json::to_string(&pend).unwrap();
        let de_volta: Pendente = serde_json::from_str(&j).unwrap();
        assert_eq!(de_volta.campos, pend.campos);
        assert!(de_volta.capa.is_none());
    }

    #[test]
    fn confiante_ou_sem_revisao_grava_direto() {
        let t = Tmp::new("enr-direto");
        let f = incerta();
        let c = completar(&f); // revisão desligada
        let p = faixa(&t, "x.flac", &[("TITLE", "Time"), ("ARTIST", "Pink Floyd")]);
        let r = enriquecer(&p, pedido(), &c);
        assert!(r.pendente.is_none());
        assert_eq!(r.preenchidos, ["album"]);
        let f = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Time", "Pink Floyd", json!({"id": REL, "title": "DSOTM"}))]}),
            ..Default::default()
        });
        let mut c = completar(&f);
        c.revisar = true;
        let p = faixa(&t, "y.flac", &[("TITLE", "Time"), ("ARTIST", "Pink Floyd")]);
        let r = enriquecer(&p, pedido(), &c);
        assert!(r.pendente.is_none());
        assert_eq!(tags::ler(&p).album.as_deref(), Some("DSOTM"));
    }

    #[test]
    fn dica_do_nome_no_lugar_do_parcial() {
        let f = Arc::new(Falsa {
            busca: json!({"recordings": []}),
            ..Default::default()
        });
        let c = completar(&f);
        let t = Tmp::new("enr-dica");
        let p = faixa(&t, "x.part.flac", &[]);
        let r = enriquecer(
            &p,
            Pedido {
                dica_nome: Some("Pink Floyd - Time"),
                ..pedido()
            },
            &c,
        );
        assert_eq!(
            f.pedidos.lock().unwrap()[0],
            r#"busca Some("Time") Some("Pink Floyd") None"#
        );
        assert!(r.nota.contains("palpite pelo nome"));
    }

    #[test]
    fn simulacao_nao_grava() {
        let f = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Time", "Pink Floyd", json!({"id": REL, "title": "DSOTM"}))]}),
            ..Default::default()
        });
        let c = completar(&f);
        let t = Tmp::new("enr-simular");
        let p = faixa(&t, "x.flac", &[("TITLE", "Time"), ("ARTIST", "Pink Floyd")]);
        let r = enriquecer(
            &p,
            Pedido {
                simular: true,
                aceita_capa: true,
                ..pedido()
            },
            &c,
        );
        assert_eq!(
            r.nota,
            "[simulação] tentaria preencher album, art, genre?, tracknumber? via musicbrainz"
        );
        assert_eq!(tags::ler(&p), tags::ler(&p));
        assert_eq!(tags::ler(&p).album, None);
    }

    #[test]
    fn pelo_som_quando_nao_ha_texto() {
        let mut g = HashMap::new();
        g.insert(
            REC.to_owned(),
            json!({"releases": [{"id": REL, "title": "DSOTM", "date": "1973"}]}),
        );
        let f = Arc::new(Falsa {
            acoustid: json!({"status": "ok", "results": [{"score": 0.93, "recordings": [
                {"id": REC, "title": "Time", "artists": [{"name": "Pink Floyd"}]}]}]}),
            gravacoes: g,
            capa: Some(jpeg(8, 8)),
            ..Default::default()
        });
        let mut c = completar(&f);
        let t = Tmp::new("enr-som");
        let p = crate::testes_comuns::flac_ruido(&t.0.join("01 Intro.flac"), 3.0, None);
        // sem chave: nada
        let r = enriquecer(
            &p,
            Pedido {
                aceita_capa: true,
                ..pedido()
            },
            &c,
        );
        assert_eq!(f.pedidos("acoustid"), 0);
        assert!(r.preenchidos.is_empty());
        c.chave_acoustid = "chave".into();
        let r = enriquecer(
            &p,
            Pedido {
                aceita_capa: true,
                ..pedido()
            },
            &c,
        );
        assert_eq!(f.pedidos("acoustid"), 1);
        assert!(f.pedidos.lock().unwrap().iter().any(|x| x == "acoustid AQ 3"));
        assert_eq!(r.origem, Some(Origem::AcoustId));
        let tg = tags::ler(&p);
        assert_eq!(
            (tg.title.as_deref(), tg.artist.as_deref(), tg.album.as_deref()),
            (Some("Time"), Some("Pink Floyd"), Some("DSOTM"))
        );
        assert!(tg.tem_capa, "{r:?}");
    }

    #[test]
    fn cache_em_disco_vale_na_proxima_execucao() {
        let t = Tmp::new("enr-disco");
        let disco = Arc::new(Consultas::abrir(&t.0.join("c.db"), Duration::from_secs(3600)));
        let mut l = HashMap::new();
        l.insert(
            REL.to_owned(),
            json!({"id": REL, "media": [{"tracks": [
            {"number": "1", "title": "Time", "recording": {"id": REC}},
            {"number": "2", "title": "Breathe", "recording": {"id": "b"}}]}],
            "tags": [{"name": "rock", "count": 1}], "release-group": {"first-release-date": "1973-03-01"}}),
        );
        let f = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Time", "Pink Floyd", json!({"id": REL, "title": "DSOTM", "date": "2011"}))]}),
            lancamentos: l,
            ..Default::default()
        });
        let c = Completar::novo(Box::new(Arc::clone(&f)), Some(Arc::clone(&disco)));
        let a = faixa(
            &t,
            "a.flac",
            &[("TITLE", "Time"), ("ARTIST", "Pink Floyd"), ("ALBUM", "DSOTM")],
        );
        let r = enriquecer(&a, pedido(), &c);
        assert_eq!(r.preenchidos, ["date", "genre", "tracknumber"]);
        assert_eq!(tags::ler(&a).date.as_deref(), Some("1973-03-01"));
        drop(c);
        // outra execução: o álbum vem do disco, a faixa pela lista guardada, sem nenhuma consulta
        let c = Completar::novo(Box::new(Arc::clone(&f)), Some(disco));
        let antes = f.pedidos.lock().unwrap().len();
        let b = faixa(
            &t,
            "b.flac",
            &[("TITLE", "Breathe"), ("ARTIST", "Pink Floyd"), ("ALBUM", "DSOTM")],
        );
        let r = enriquecer(&b, pedido(), &c);
        assert_eq!(f.pedidos.lock().unwrap().len(), antes);
        assert_eq!(r.origem, Some(Origem::Cache));
        let tg = tags::ler(&b);
        assert_eq!(
            (tg.tracknumber.as_deref(), tg.genre.as_deref()),
            (Some("2"), Some("rock"))
        );
    }

    #[test]
    fn na_conversao_completa_antes_de_renomear() {
        use crate::conversao::arquivo::{Contexto, Opcoes, Status, converter};
        use crate::conversao::formatos;
        let t = Tmp::new("enr-conv");
        let f = Arc::new(Falsa {
            busca: json!({"recordings": [gravacao("Time", "Pink Floyd", json!({"id": REL, "title": "DSOTM"}))]}),
            capa: Some(jpeg(16, 16)),
            ..Default::default()
        });
        let mut op = Opcoes::new(formatos::resolver("opus").unwrap());
        op.copiar_capa = false;
        op.padrao_nomes = "{album}/{artist} - {title}".into();
        op.completar = Some(Arc::new(completar(&f)));
        // sem tags: a busca vai pelo nome do arquivo
        let o = faixa(&t, "Pink Floyd - Time.flac", &[]);
        let saida = t.0.join("saida");
        let nada = std::sync::atomic::AtomicBool::new(false);
        let ctx = Contexto {
            manifesto: None,
            raiz_saida: Some(&saida),
            cancelar: &nada,
            progresso: None,
        };
        let r = converter(&o, &saida.join("Pink Floyd - Time.opus"), &op, &ctx);
        assert_eq!(r.status, Status::Ok, "{}", r.mensagem);
        let c = r.completar.clone().unwrap();
        assert!(
            c.preenchidos.contains(&"album".to_owned()) && c.preenchidos.contains(&"art".to_owned()),
            "{c:?}"
        );
        // o nome final já usa o álbum que a busca achou
        assert_eq!(r.destino, saida.join("DSOTM").join("Pink Floyd - Time.opus"));
        let tg = tags::ler(&r.destino);
        assert_eq!(tg.title.as_deref(), Some("Time"));
        assert!(tg.tem_capa);
        // incerta com revisão: o pendente aponta para o arquivo final
        let mut c = completar(&incerta());
        c.revisar = true;
        op.completar = Some(Arc::new(c));
        let o = faixa(&t, "x.flac", &[("TITLE", "Time"), ("ARTIST", "Pink Floyd")]);
        let r = converter(&o, &saida.join("x.opus"), &op, &ctx);
        let p = r.completar.unwrap().pendente.unwrap();
        assert_eq!(p.caminho, r.destino);
        assert!(!p.caminho.to_string_lossy().contains(".part"));
    }

    #[test]
    fn capa_tamanho_e_edicao_do_grupo() {
        assert_eq!(tamanho_da_capa(0), 1200);
        assert_eq!(tamanho_da_capa(600), 1200);
        assert_eq!(tamanho_da_capa(500), 500);
        assert_eq!(tamanho_da_capa(100), 250);
        assert_eq!(tamanho_da_capa(5000), 1200);
        let f = Arc::new(Falsa::default());
        assert!(buscar_capa(&f, Some("r"), Some("g"), 500).is_none());
        let p = f.pedidos.lock().unwrap().clone();
        assert_eq!(
            p,
            [
                "capa https://coverartarchive.org/release/r/front-500",
                "capa https://coverartarchive.org/release/r/front",
                "capa https://coverartarchive.org/release-group/g/front-500",
                "capa https://coverartarchive.org/release-group/g/front"
            ]
        );
    }
}
