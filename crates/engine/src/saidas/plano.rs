//! O que falta numa saída extra: compara a coleção com a pasta de saída, sem gravar nada nela. "Já existe" é,
//! nesta ordem: a saída que o registro de conversões aponta, o arquivo no caminho espelhado, e a mesma música
//! (artista, título e duração das etiquetas) em qualquer lugar da pasta. O parecido vai para a pessoa decidir.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use core_library::colecao::Colecao;
use core_model::trava::Trava as _;
use core_pipeline::conversao::discos::e_hd;
use core_pipeline::conversao::manifesto::{Assinatura, Manifesto, assinatura};
use core_pipeline::conversao::{formatos, plano};
use core_pipeline::saidas::{self as motor_saidas, chave};
use core_store::LinhaColecao;
use serde::{Deserialize, Serialize};

use super::Guardado;
use super::NaoConferiu;
use crate::Motor;
use crate::config::SaidaExtraCfg;
use crate::spotify::casar::{Folga, Indice, Veredito};
use crate::spotify::ler::FaixaSpotify;

/// Uma faixa da coleção que a saída não tem (ou que não se sabe se tem).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// relativo à coleção, com `/`: a chave das decisões da pessoa
    pub rel: String,
    pub origem: PathBuf,
    pub destino: PathBuf,
    pub titulo: String,
    pub artista: String,
    /// tamanho da origem
    pub tamanho: u64,
    /// quanto deve ocupar na saída
    pub bytes: u64,
    /// arquivos da pasta que podem ser esta música, relativos à saída; vazio: falta mesmo
    pub parecidas: Vec<String>,
    /// `Some(true)`: converter; `Some(false)`: já tenho; `None`: a pessoa não disse
    pub escolha: Option<bool>,
    /// o registro diz que já foi convertida, e a saída foi apagada depois
    pub apagada: bool,
}

impl Item {
    /// Entra na conversão?
    pub fn vai(&self) -> bool {
        self.escolha.unwrap_or(self.parecidas.is_empty())
    }

    /// Espera a pessoa dizer se já tem.
    pub fn em_duvida(&self) -> bool {
        self.escolha.is_none() && !self.parecidas.is_empty()
    }
}

/// O resultado de uma conferência.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plano {
    pub total: usize,
    /// já na saída (convertidas, no caminho espelhado ou reconhecidas pelas etiquetas)
    pub tem: usize,
    /// das que já tem, as reconhecidas pelas etiquetas
    pub reconhecidas: usize,
    /// faltam, em dúvida, e as que a pessoa disse que já tem
    pub itens: Vec<Item>,
    /// geradas pelo app com outro formato, qualidade ou capa
    pub refazer: Vec<Item>,
    /// iguais às de `refazer`, mas mexidas fora do app: ficam como estão
    pub mexidas: usize,
    pub livre: Option<u64>,
}

/// O resumo que a linha da saída mostra.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Contagem {
    pub total: usize,
    pub tem: usize,
    pub faltam: usize,
    pub duvidas: usize,
    pub refazer: usize,
}

impl Plano {
    pub fn contagem(&self) -> Contagem {
        let faltam = self.itens.iter().filter(|i| i.vai()).count();
        let duvidas = self.itens.iter().filter(|i| i.em_duvida()).count();
        Contagem {
            total: self.total,
            tem: self.total - faltam - duvidas,
            faltam,
            duvidas,
            refazer: self.refazer.len(),
        }
    }

    /// Espaço estimado do que vai ser convertido.
    pub fn bytes(&self) -> u64 {
        self.itens.iter().filter(|i| i.vai()).map(|i| i.bytes).sum()
    }
}

/// O que se lê das etiquetas de um arquivo, guardado entre as conferências.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Etiqueta {
    /// data (ns) e tamanho de quando foi lida
    a: (i64, u64),
    titulo: String,
    /// `;a;b;`, como a biblioteca guarda
    artistas: String,
    artistas_album: String,
    album: String,
    ms: u64,
    kbps: u32,
}

fn curta(a: Assinatura) -> (i64, u64) {
    (i64::try_from(a.0).unwrap_or(i64::MAX), a.1)
}

/// O que já foi lido das etiquetas de uma pasta de saída (a leitura de milhares de arquivos num HD demora; só
/// a primeira conferência paga por ela).
struct Etiquetas {
    arquivo: PathBuf,
    lidas: HashMap<String, Etiqueta>,
    usadas: HashSet<String>,
    mudou: bool,
}

impl Etiquetas {
    fn abrir(arquivo: PathBuf) -> Self {
        let lidas = std::fs::read(&arquivo)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Etiquetas {
            arquivo,
            lidas,
            usadas: HashSet::new(),
            mudou: false,
        }
    }

    /// Garante que as de `arquivos` estão lidas.
    fn ler(&mut self, arquivos: &[PathBuf], parar: &AtomicBool, avisar: &(dyn Fn(usize, usize) + Sync)) {
        let velhas: Vec<(&PathBuf, String, (i64, u64))> = arquivos
            .iter()
            .filter_map(|p| {
                let k = chave(p);
                let a = curta(assinatura(p)?);
                self.usadas.insert(k.clone());
                (self.lidas.get(&k).map(|e| e.a) != Some(a)).then_some((p, k, a))
            })
            .collect();
        if velhas.is_empty() {
            return;
        }
        let hd = arquivos.first().and_then(|p| e_hd(p)) == Some(true);
        let (proximo, feitos) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let novas = Mutex::new(Vec::with_capacity(velhas.len()));
        std::thread::scope(|s| {
            for _ in 0..if hd { 1 } else { 4 } {
                s.spawn(|| {
                    while !parar.load(Ordering::Relaxed) {
                        let Some((p, k, a)) = velhas.get(proximo.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        let e = etiqueta(p, *a);
                        novas.trava().push((k.clone(), e));
                        avisar(feitos.fetch_add(1, Ordering::Relaxed) + 1, velhas.len());
                    }
                });
            }
        });
        self.lidas.extend(novas.destravado());
        self.mudou = true;
    }

    fn de(&self, p: &Path) -> Option<&Etiqueta> {
        self.lidas.get(&chave(p))
    }

    fn gravar(mut self) {
        let antes = self.lidas.len();
        self.lidas.retain(|k, _| self.usadas.contains(k));
        if !self.mudou && self.lidas.len() == antes {
            return;
        }
        let tmp = self.arquivo.with_extension("json.tmp");
        let r = self
            .arquivo
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, serde_json::to_vec(&self.lidas).unwrap_or_default()))
            .and_then(|()| std::fs::rename(&tmp, &self.arquivo));
        if let Err(e) = r {
            tracing::warn!(erro = %e, "saídas extras: etiquetas não guardadas");
        }
    }
}

/// "03 - Faixa" e "03. Faixa" → "Faixa".
fn sem_numero(s: &str) -> &str {
    let n = s.chars().take_while(char::is_ascii_digit).count();
    if n == 0 || n > 3 {
        return s;
    }
    let resto = s[n..].trim_start();
    match resto.strip_prefix(['-', '.', ')']) {
        Some(r) if !r.trim().is_empty() => r.trim_start(),
        _ => s,
    }
}

fn etiqueta(p: &Path, a: (i64, u64)) -> Etiqueta {
    let f = core_library::tags::ler_sem_capa(p);
    let mut e = Etiqueta {
        a,
        titulo: f.titulo,
        artistas: f.artistas,
        artistas_album: f.artistas_album,
        album: f.album,
        ms: f.duracao_ms,
        kbps: f.kbps,
    };
    let nome = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let nome = sem_numero(&nome);
    let sem_artista = e.artistas.trim_matches([';', ' ']).is_empty();
    if e.titulo.trim().is_empty() {
        // "Artista - Título.mp3", o nome mais comum dos arquivos soltos
        match nome.split_once(" - ") {
            Some((quem, t)) if sem_artista => {
                e.artistas = format!(";{};", quem.trim());
                e.titulo = sem_numero(t.trim()).to_owned();
            }
            _ => e.titulo = nome.to_owned(),
        }
    }
    e
}

fn linha(id: usize, p: &Path, e: &Etiqueta) -> LinhaColecao {
    LinhaColecao {
        id: id as i64 + 1,
        caminho: p.to_string_lossy().into_owned(),
        titulo: e.titulo.clone(),
        artistas: e.artistas.clone(),
        artistas_album: e.artistas_album.clone(),
        album: e.album.clone(),
        // cada arquivo no seu álbum: aqui não interessa qual é cópia de qual
        chave_album: format!("{id}"),
        duracao_ms: e.ms,
        kbps: e.kbps,
        ..Default::default()
    }
}

/// O alvo da comparação: a faixa da coleção.
fn alvo(e: &Etiqueta) -> FaixaSpotify {
    let nomes = |s: &str| -> Vec<String> {
        s.split(';')
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut artistas = nomes(&e.artistas);
    artistas.extend(nomes(&e.artistas_album));
    FaixaSpotify {
        titulo: e.titulo.clone(),
        artistas,
        album: e.album.clone(),
        duracao_ms: e.ms,
        ..Default::default()
    }
}

pub(super) fn relativo(p: &Path, raiz: &Path) -> String {
    p.strip_prefix(raiz).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// Compara a coleção com a saída. `avisar(lidos, de)`: a leitura das etiquetas, que é a parte demorada.
pub(super) fn conferir(
    motor: &Motor,
    s: &SaidaExtraCfg,
    g: &Guardado,
    parar: &AtomicBool,
    avisar: &(dyn Fn(usize, usize) + Sync),
) -> Result<Plano, NaoConferiu> {
    let c = motor.config().esteira.clone();
    let colecao = &c.colecao;
    if !colecao.is_dir() {
        return Err(i18n::tr!("a pasta da coleção não está no lugar").to_owned().into());
    }
    // o disco de fora desligado: criar a pasta de novo converteria tudo outra vez
    if !s.pasta.is_dir() && (g.ultima.is_some() || !s.pasta.ancestors().last().is_some_and(Path::is_dir)) {
        return Err(i18n::tr!("a pasta da saída não está no lugar").to_owned().into());
    }
    let op = motor_saidas::opcoes(&super::da_config(s), c.recomprimir_com_perdas)?;
    let fontes = motor_saidas::fontes(colecao);
    let (pares, _) = plano::pares(colecao, &s.pasta, &fontes, op.formato.ext);
    let m = Manifesto::abrir(&s.pasta);
    // uma leitura da pasta só, em vez de perguntar ao disco por cada faixa
    let na_saida = plano::arquivos(&s.pasta, formatos::EXTENSOES_ORIGEM, true, None);
    let existe: HashSet<String> = na_saida.iter().map(|p| chave(p)).collect();
    let das_fontes: HashSet<String> = fontes.iter().map(|p| chave(p)).collect();
    let mut registradas: HashSet<String> = HashSet::new();
    for (o, d) in m.entradas() {
        // a origem que mudou de nome deixa a saída antiga: ela ainda serve para reconhecer a música
        if das_fontes.contains(&chave(&o)) {
            registradas.insert(chave(&d));
        }
    }

    let espelhos: HashSet<String> = na_saida
        .iter()
        .filter(|a| !registradas.contains(&chave(a)))
        .map(|a| chave(&a.with_extension("")))
        .collect();

    let mut p = Plano {
        total: pares.len(),
        livre: plano::espaco_livre(&s.pasta),
        ..Default::default()
    };
    let mut geradas = Vec::new();
    let mut procurar = Vec::new();
    for (o, d) in &pares {
        let registrada = m.saida(o);
        if let Some(r) = registrada.as_ref().filter(|r| existe.contains(&chave(r))) {
            p.tem += 1;
            geradas.push((o, r.clone()));
            continue;
        }
        // no caminho espelhado, em qualquer formato
        if existe.contains(&chave(d)) || espelhos.contains(&chave(&d.with_extension(""))) {
            p.tem += 1;
            continue;
        }
        procurar.push((o, d, registrada.is_some()));
    }

    let mut et = Etiquetas::abrir(
        motor
            .saidas_pasta()
            .join(format!("{}.json", super::resumo(&chave(&s.pasta)))),
    );
    // as saídas de antes das receitas: a taxa do arquivo diz com que qualidade foram feitas
    let antigas: Vec<PathBuf> = geradas
        .iter()
        .filter(|(o, _)| m.receita(o).is_none())
        .map(|(_, r)| r.clone())
        .collect();
    let alheias: Vec<PathBuf> = na_saida
        .into_iter()
        .filter(|a| !registradas.contains(&chave(a)))
        .collect();
    let mut ler = antigas;
    if !procurar.is_empty() {
        ler.extend(alheias.iter().cloned());
    }
    et.ler(&ler, parar, avisar);
    if parar.load(Ordering::Relaxed) {
        return Err(NaoConferiu::Parado);
    }

    // as etiquetas das faixas da coleção: a biblioteca já as tem
    let biblioteca = da_biblioteca(motor, colecao);
    let da_fonte = |o: &Path| -> Etiqueta {
        biblioteca
            .get(&chave(o))
            .cloned()
            .unwrap_or_else(|| etiqueta(o, (0, 0)))
    };
    let item = |o: &Path, d: &Path, e: &Etiqueta| -> Item {
        let tamanho = std::fs::metadata(o).map_or(0, |m| m.len());
        let quem = alvo(e).artistas.into_iter().next().unwrap_or_default();
        Item {
            rel: relativo(o, colecao),
            origem: o.to_path_buf(),
            destino: d.to_path_buf(),
            titulo: e.titulo.clone(),
            artista: quem,
            tamanho,
            bytes: motor_saidas::estimar(&op, o, tamanho, e.ms),
            parecidas: Vec::new(),
            escolha: None,
            apagada: false,
        }
    };

    for (o, r) in &geradas {
        let mudou = match m.receita(o) {
            Some(x) => x != motor_saidas::receita_de_hoje(&op, o),
            None => motor_saidas::receita_antiga_mudou(&op, o, r, et.de(r).map_or(0, |e| e.kbps)),
        };
        if mudou && m.saida_intacta(o) {
            p.refazer.push(item(o, r, &da_fonte(o)));
        } else if mudou {
            p.mexidas += 1;
        }
    }

    let linhas = alheias
        .iter()
        .enumerate()
        .filter_map(|(i, a)| Some(linha(i, a, et.de(a)?)))
        .collect();
    let col = Colecao::montar(linhas, &[], &[], &[]);
    let indice = Indice::novo(&col);
    for (o, d, apagada) in procurar {
        if parar.load(Ordering::Relaxed) {
            return Err(NaoConferiu::Parado);
        }
        let e = da_fonte(o);
        let a = alvo(&e);
        let mut parecidas = match indice.faixa(&a) {
            Veredito::Tem(_) => {
                p.tem += 1;
                p.reconhecidas += 1;
                continue;
            }
            // ao vivo, remix e demo não são a mesma música
            Veredito::Duvida(v) => v.into_iter().filter(|&i| indice.mesma_versao(i, &a.titulo)).collect(),
            Veredito::Falta => Vec::new(),
        };
        if parecidas.is_empty() {
            // o arquivo sem artista, com o mesmo título e a mesma duração
            let folga = Folga {
                parecida_ms: 3_000,
                ..Folga::FAIXA
            };
            parecidas = indice.so_pelo_titulo(&a, folga);
            parecidas.retain(|&i| {
                let f = &col.faixas[i];
                f.artistas.is_empty() && f.artistas_album.is_empty() && f.duracao_ms > 0 && a.duracao_ms > 0
            });
        }
        let mut it = item(o, d, &e);
        it.apagada = apagada;
        it.parecidas = parecidas
            .into_iter()
            .map(|i| relativo(Path::new(&col.faixas[i].caminho), &s.pasta))
            .collect();
        it.escolha = if g.ja_tenho.contains(&it.rel) {
            Some(false)
        } else if g.converter.contains(&it.rel) {
            Some(true)
        } else {
            None
        };
        p.itens.push(it);
    }
    et.gravar();
    Ok(p)
}

/// As faixas da coleção como a biblioteca do player as conhece (sem abrir os arquivos).
fn da_biblioteca(motor: &Motor, colecao: &Path) -> HashMap<String, Etiqueta> {
    let por = motor.config().biblioteca.albuns_por.clone();
    let linhas = match motor.com_banco(|b| b.linhas_colecao_por(&por)) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!(erro = %e, "saídas extras: sem a biblioteca, lendo os arquivos");
            return HashMap::new();
        }
    };
    let raiz = format!("{}/", chave(colecao));
    linhas
        .into_iter()
        .filter_map(|l| {
            let k = chave(Path::new(&l.caminho));
            if !k.starts_with(&raiz) || l.titulo.trim().is_empty() {
                return None;
            }
            let e = Etiqueta {
                a: (0, 0),
                titulo: l.titulo,
                artistas: l.artistas,
                artistas_album: l.artistas_album,
                album: l.album,
                ms: l.duracao_ms,
                kbps: l.kbps,
            };
            Some((k, e))
        })
        .collect()
}
