//! O lado do aparelho na sincronização (R5.3): pede o manifesto, baixa o que falta e monta os álbuns.
//!
//! As regras do Syncthing que o sistema antigo usava, e as que ele não tinha:
//! - **nunca arquivo pela metade:** cada arquivo chega em `.audiophile/parcial/<hash>.part`, é conferido
//!   pelo BLAKE3 e só então vai para o lugar;
//! - **álbum só completo:** os arquivos de um álbum só vão para a pasta dele quando todos chegaram;
//! - **retomada:** uma parte já baixada continua do byte onde parou (o PC manda a partir dali);
//! - **reconhece o que já está lá** (o que chegou pelo Syncthing, por exemplo): mesmo caminho e mesmo
//!   tamanho são conferidos pelo hash e adotados, sem baixar de novo;
//! - **versões:** um arquivo substituído (álbum em versão melhor) vai para `.audiophile/versoes/<dia>/`
//!   por 30 dias;
//! - **remoção:** o que saiu do manifesto e foi posto aqui por nós sai do aparelho; mais de 200 arquivos
//!   de uma vez esperam confirmação (a trava da remoção propagada). Músicas que já estavam no aparelho e
//!   que o PC não mandou nunca são tocadas.
//!
//! No fim (e a cada álbum) o aparelho conta ao PC o que tem, e o pedido passa a "No celular".

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use core_model::trava::Trava as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;

use crate::aparelho::Cliente;
use crate::manifesto::{ArquivoNoManifesto, Manifesto, hash_arquivo};
use crate::protocolo::{ErroRemoto, Operacao, RecebidoArquivo, codigos};

/// Pasta de trabalho dentro da raiz da música do aparelho.
pub const TRABALHO: &str = ".audiophile";
/// Arquivos removidos de uma vez sem confirmação.
pub const MAX_REMOVER: usize = 200;
/// Dias que uma versão substituída fica guardada.
pub const DIAS_VERSOES: i64 = 30;
/// Arquivos baixando ao mesmo tempo numa rodada.
pub const ARQUIVOS_JUNTOS: usize = 4;

/// O que nós pusemos no aparelho: caminho → (tamanho, hash).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Indice {
    pub arquivos: BTreeMap<String, (u64, String)>,
}

impl Indice {
    fn arquivo(raiz: &Path) -> PathBuf {
        raiz.join(TRABALHO).join("indice.json")
    }

    pub fn ler(raiz: &Path) -> Self {
        std::fs::read(Self::arquivo(raiz))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn gravar(&self, raiz: &Path) -> std::io::Result<()> {
        let a = Self::arquivo(raiz);
        std::fs::create_dir_all(a.parent().unwrap_or(raiz))?;
        let tmp = a.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(self).unwrap_or_default())?;
        std::fs::rename(&tmp, &a)
    }
}

/// Uma rodada por pasta de destino ao mesmo tempo (aparelhos diferentes no mesmo processo não se esperam).
static RODADAS: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<Vez>)>> = std::sync::Mutex::new(Vec::new());

#[derive(Default)]
struct Vez {
    trava: tokio::sync::Mutex<()>,
    /// Pediram para a rodada de agora parar (a escolha mudou).
    parar: AtomicBool,
}

/// A escolha mudou: a rodada em andamento nesta pasta para em até 250 ms e volta com
/// [`Relatorio::interrompida`], para outra começar com a lista nova. O que já chegou fica (no lugar, ou nas
/// partes), e o que ainda for da escolha não vem de novo. Sem rodada, não faz nada.
pub fn interromper(raiz: &Path) {
    trava_da_pasta(raiz).parar.store(true, Ordering::Relaxed);
}

/// O que fazer com a remoção grande (mais de [`MAX_REMOVER`] arquivos).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Remocao {
    /// Espera a pessoa confirmar.
    #[default]
    Trava,
    /// Confirmada, seja o que for.
    Confirmada,
    /// Confirmada na prévia desta escolha, até este tanto de arquivos.
    DaEscolha { escolha: String, arquivos: usize },
}

impl From<bool> for Remocao {
    fn from(confirmada: bool) -> Self {
        if confirmada {
            Remocao::Confirmada
        } else {
            Remocao::Trava
        }
    }
}

impl Remocao {
    fn deixa(&self, n: usize, escolha: &str) -> bool {
        n <= MAX_REMOVER
            || match self {
                Remocao::Trava => false,
                Remocao::Confirmada => true,
                Remocao::DaEscolha { escolha: e, arquivos } => !e.is_empty() && e == escolha && n <= *arquivos,
            }
    }
}

fn trava_da_pasta(raiz: &Path) -> std::sync::Arc<Vez> {
    let mut v = RODADAS.trava();
    if let Some((_, t)) = v.iter().find(|(p, _)| p == raiz) {
        return t.clone();
    }
    let t = std::sync::Arc::new(Vez::default());
    v.push((raiz.to_path_buf(), t.clone()));
    t
}

/// Andamento da rodada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progresso {
    pub arquivos_feitos: u64,
    pub arquivos: u64,
    pub bytes_feitos: u64,
    pub bytes: u64,
    /// Álbuns que faltam nesta rodada (e quantos já foram postos no lugar).
    pub albuns: u64,
    pub albuns_feitos: u64,
    /// O arquivo sendo baixado.
    pub atual: String,
}

/// Como a rodada terminou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relatorio {
    /// Arquivos baixados.
    pub baixados: usize,
    /// Já estavam aqui (do índice ou adotados pelo hash).
    pub iguais: usize,
    pub adotados: usize,
    /// O que veio de fato pela rede (sem o que já estava nas partes).
    pub bytes: u64,
    pub albuns_novos: usize,
    pub versionados: usize,
    pub removidos: usize,
    /// Os bytes que saíram do aparelho.
    pub bytes_removidos: u64,
    /// Saíram da escolha, mas ficaram: o PC não confirmou que tem o mesmo arquivo, ou ele foi mudado aqui.
    pub mantidos: usize,
    /// Remoção grande esperando confirmação.
    pub retidos: usize,
    /// Álbuns que o aparelho já tinha por outro caminho (mesmo artista e álbum): não vieram.
    pub ja_no_aparelho: usize,
    /// Cópias que nós tínhamos posto de um álbum que o aparelho já tinha: foram para as versões.
    pub duplicatas_tiradas: usize,
    /// Parou no meio porque a escolha mudou ([`interromper`]): falta outra rodada. Nada saiu do aparelho.
    pub interrompida: bool,
    /// A impressão da escolha de onde veio a lista (vazia: PC antigo).
    pub escolha: String,
    pub erros: Vec<String>,
}

fn agora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Caminho seguro dentro da raiz (o PC nunca manda `..`, mas o aparelho confere).
pub fn destino(raiz: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = raiz.to_path_buf();
    for parte in rel.split('/') {
        if parte.is_empty() || parte == "." || parte == ".." || parte.contains(['\\', ':']) {
            return None;
        }
        p.push(parte);
    }
    Some(p)
}

fn e_audio(caminho: &str) -> bool {
    caminho
        .rsplit_once('.')
        .is_some_and(|(_, e)| crate::manifesto::AUDIO.contains(&e.to_lowercase().as_str()))
}

fn io(e: impl std::fmt::Display) -> ErroRemoto {
    ErroRemoto::novo(codigos::INTERNO, format!("disco do aparelho: {e}"))
}

/// Já temos este arquivo no lugar? (índice com o mesmo hash, ou arquivo igual adotado.)
fn ja_tem(raiz: &Path, indice: &mut Indice, a: &ArquivoNoManifesto, r: &mut Relatorio) -> bool {
    let Some(p) = destino(raiz, &a.caminho) else {
        return false;
    };
    let Ok(md) = std::fs::metadata(&p) else { return false };
    if md.len() != a.tamanho {
        return false;
    }
    if indice
        .arquivos
        .get(&a.caminho)
        .is_some_and(|(t, h)| *t == a.tamanho && h == &a.hash)
    {
        r.iguais += 1;
        return true;
    }
    // mesmo caminho e tamanho: confere pelo hash (o que chegou pelo Syncthing não vem de novo)
    if hash_arquivo(&p).is_ok_and(|h| h == a.hash) {
        indice.arquivos.insert(a.caminho.clone(), (a.tamanho, a.hash.clone()));
        r.adotados += 1;
        return true;
    }
    false
}

/// Baixa um arquivo para a parte (retomando) e confere. Devolve o caminho da parte pronta.
/// A parte de um arquivo: hash do conteúdo + do caminho. Com vários baixando juntos, dois caminhos com o
/// mesmo conteúdo (a mesma capa em dois álbuns) gravariam na mesma parte.
fn nome_da_parte(a: &ArquivoNoManifesto) -> String {
    let c = blake3::hash(a.caminho.as_bytes()).to_hex();
    format!("{}-{}.part", a.hash, &c.as_str()[..12])
}

async fn baixar(
    cliente: &Cliente,
    raiz: &Path,
    a: &ArquivoNoManifesto,
    feito: &AtomicU64,
) -> Result<(PathBuf, u64), ErroRemoto> {
    let dir = raiz.join(TRABALHO).join("parcial");
    let mut veio = 0u64;
    tokio::fs::create_dir_all(&dir).await.map_err(io)?;
    let parte = dir.join(nome_da_parte(a));
    // a parte de antes da 1.0.7 (só o hash) continua valendo: quem chegar primeiro fica com ela
    let antiga = dir.join(format!("{}.part", a.hash));
    if tokio::fs::metadata(&parte).await.is_err() {
        let _ = tokio::fs::rename(&antiga, &parte).await;
    }
    for tentativa in 0..2 {
        let mut desde = tokio::fs::metadata(&parte).await.map(|m| m.len()).unwrap_or(0);
        if desde > a.tamanho {
            let _ = tokio::fs::remove_file(&parte).await;
            desde = 0;
        }
        // o hash vai sendo feito enquanto os bytes chegam (antes o arquivo inteiro era lido de novo no
        // fim); o que já estava na parte entra primeiro
        let mut h = blake3::Hasher::new();
        if desde > 0 {
            let p2 = parte.clone();
            h = tokio::task::spawn_blocking(move || -> std::io::Result<blake3::Hasher> {
                let mut h = blake3::Hasher::new();
                h.update_reader(std::fs::File::open(&p2)?)?;
                Ok(h)
            })
            .await
            .map_err(io)?
            .map_err(io)?;
        }
        feito.store(desde, Ordering::Relaxed);
        if desde < a.tamanho {
            let (tamanho, mut fluxo) = cliente.abrir_arquivo(&a.hash, desde).await?;
            if tamanho != a.tamanho {
                return Err(ErroRemoto::novo(codigos::CONFLITO, "o arquivo mudou no PC"));
            }
            let mut f = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&parte)
                .await
                .map_err(io)?;
            let mut buf = vec![0u8; 256 * 1024];
            let mut tenho = desde;
            loop {
                // o PC vivo mas parado não derruba a conexão (ela segue respondendo): sem o prazo a rodada
                // ficava presa para sempre, segurando a trava, e nenhuma outra começava
                let lido = match tokio::time::timeout(cliente.espera_bytes(), fluxo.read(&mut buf)).await {
                    Ok(l) => l,
                    Err(_) => {
                        f.flush().await.map_err(io)?;
                        let _ = fluxo.stop(0u32.into());
                        return Err(ErroRemoto::novo(
                            codigos::INDISPONIVEL,
                            format!("o PC parou de mandar por {} s", cliente.espera_bytes().as_secs()),
                        )
                        .repetivel(None));
                    }
                };
                match lido {
                    Ok(Some(n)) => {
                        f.write_all(&buf[..n]).await.map_err(io)?;
                        h.update(&buf[..n]);
                        tenho += n as u64;
                        veio += n as u64;
                        feito.store(tenho, Ordering::Relaxed);
                    }
                    Ok(None) => break,
                    Err(e) => {
                        f.flush().await.map_err(io)?;
                        return Err(
                            ErroRemoto::novo(codigos::INDISPONIVEL, format!("transferência caiu: {e}")).repetivel(None),
                        );
                    }
                }
            }
            f.flush().await.map_err(io)?;
            f.sync_all().await.map_err(io)?;
            if tenho < a.tamanho {
                return Err(ErroRemoto::novo(codigos::INDISPONIVEL, "transferência incompleta").repetivel(None));
            }
        }
        if h.finalize().to_hex().as_str() == a.hash {
            return Ok((parte, veio));
        }
        // estragou no caminho: joga fora e baixa de novo, uma vez
        let _ = tokio::fs::remove_file(&parte).await;
        if tentativa == 1 {
            break;
        }
    }
    Err(ErroRemoto::novo(
        codigos::CONFLITO,
        format!("{}: o hash não confere", a.caminho),
    ))
}

/// Põe a parte no lugar; o que já estava lá (outra versão) vai para as versões.
fn colocar(raiz: &Path, parte: &Path, a: &ArquivoNoManifesto, dia: &str, r: &mut Relatorio) -> std::io::Result<()> {
    let alvo = destino(raiz, &a.caminho).ok_or_else(|| std::io::Error::other("caminho inválido"))?;
    if let Some(d) = alvo.parent() {
        std::fs::create_dir_all(d)?;
    }
    if alvo.exists() {
        let v = raiz
            .join(TRABALHO)
            .join("versoes")
            .join(dia)
            .join(a.caminho.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(d) = v.parent() {
            std::fs::create_dir_all(d)?;
        }
        let _ = std::fs::remove_file(&v);
        std::fs::rename(&alvo, &v)?;
        r.versionados += 1;
    }
    std::fs::rename(parte, &alvo)
}

/// Apaga as versões com mais de 30 dias (pastas com nome `AAAA-MM-DD`).
fn limpar_versoes(raiz: &Path, hoje: i64) {
    let Ok(rd) = std::fs::read_dir(raiz.join(TRABALHO).join("versoes")) else {
        return;
    };
    for e in rd.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        let velho = dia_em_segundos(&nome).is_some_and(|d| hoje - d > DIAS_VERSOES * 86_400);
        if velho {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// "AAAA-MM-DD" → segundos Unix da meia-noite UTC (dias desde 1970 pelo calendário civil).
fn dia_em_segundos(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let (y, m, d): (i64, i64, i64) = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400)
}

/// Tira pastas vazias subindo até a raiz.
fn podar_vazias(raiz: &Path, mut d: PathBuf) {
    while d != raiz && d.starts_with(raiz) {
        if std::fs::remove_dir(&d).is_err() {
            break;
        }
        if !d.pop() {
            break;
        }
    }
}

fn dia_de_hoje() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%d").to_string()
}

/// Uma rodada de sincronização com o PC. `remocao`: `true` tira a trava de remoção grande ([`Remocao`]).
pub async fn sincronizar(
    cliente: &Cliente,
    raiz: &Path,
    remocao: impl Into<Remocao>,
    progresso: &mut (impl FnMut(&Progresso) + ?Sized),
) -> Result<Relatorio, ErroRemoto> {
    sincronizar_reconhecendo(cliente, raiz, remocao, &HashMap::new(), None, progresso).await
}

/// Como [`sincronizar`], reconhecendo os álbuns que o aparelho já tem e que não fomos nós que pusemos:
/// `alheios` é chave aproximada ([`crate::manifesto::chave_aproximada`]) → quantas faixas dela existem
/// no aparelho fora do nosso índice. Um álbum do manifesto com a mesma chave e pelo menos tantas faixas
/// de áudio não é baixado; se nós já tínhamos posto uma cópia dele, ela vai para as versões (30 dias).
/// Álbum incompleto no aparelho continua vindo inteiro. Do álbum parcial (só as músicas escolhidas), só
/// dispensa quem tem o disco todo. `livre`: os bytes livres no aparelho.
pub async fn sincronizar_reconhecendo(
    cliente: &Cliente,
    raiz: &Path,
    remocao: impl Into<Remocao>,
    alheios: &HashMap<String, usize>,
    livre: Option<u64>,
    progresso: &mut (impl FnMut(&Progresso) + ?Sized),
) -> Result<Relatorio, ErroRemoto> {
    // uma rodada por vez: duas juntas gravavam na mesma parte (`<hash>.part`), o hash não conferia e nada
    // chegava (1.0.4 no celular: botão, periódica, "agora" e aviso do PC abriam rodadas ao mesmo tempo)
    let remocao = remocao.into();
    let vez = trava_da_pasta(raiz);
    let _uma = vez.trava.lock().await;
    // a partir daqui a lista é a de agora: um pedido de parar de antes já está atendido
    vez.parar.store(false, Ordering::Relaxed);
    std::fs::create_dir_all(raiz.join(TRABALHO)).map_err(io)?;
    limpar_versoes(raiz, agora());
    let v: Value = cliente.chamar(Operacao::Manifesto { livre }).await?;
    let mut m: Manifesto = serde_json::from_value(v).map_err(|e| ErroRemoto::novo(codigos::INTERNO, e.to_string()))?;
    let mut indice = Indice::ler(raiz);
    let mut r = Relatorio {
        escolha: m.escolha.clone(),
        ..Default::default()
    };
    let dia = dia_de_hoje();

    // o que o aparelho já tem por outro caminho: não vem, e a nossa cópia repetida sai
    if !alheios.is_empty() {
        let mut ficam = Vec::with_capacity(m.albuns.len());
        for al in std::mem::take(&mut m.albuns) {
            let faixas = al
                .musicas_no_pc
                .unwrap_or_else(|| al.arquivos.iter().filter(|a| e_audio(&a.caminho)).count());
            let chave = if al.chave.is_empty() {
                &al.chave_parcial
            } else {
                &al.chave
            };
            let ja_tem = !chave.is_empty() && faixas > 0 && alheios.get(chave).is_some_and(|n| *n >= faixas);
            if !ja_tem {
                ficam.push(al);
                continue;
            }
            r.ja_no_aparelho += 1;
            for a in &al.arquivos {
                if indice.arquivos.remove(&a.caminho).is_none() {
                    continue;
                }
                let Some(p) = destino(raiz, &a.caminho) else { continue };
                let v = raiz
                    .join(TRABALHO)
                    .join("versoes")
                    .join(&dia)
                    .join(a.caminho.replace('/', std::path::MAIN_SEPARATOR_STR));
                if let Some(d) = v.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::remove_file(&v);
                if std::fs::rename(&p, &v).is_ok() {
                    r.duplicatas_tiradas += 1;
                    if let Some(d) = p.parent() {
                        podar_vazias(raiz, d.to_path_buf());
                    }
                }
            }
            // o pedido não espera por ele
            m.adiados.retain(|x| x != &al.pasta);
        }
        m.albuns = ficam;
    }

    // o que falta
    let mut prog = Progresso::default();
    let mut faltam_por_album: Vec<(usize, Vec<&ArquivoNoManifesto>)> = Vec::new();
    for (i, al) in m.albuns.iter().enumerate() {
        let faltam: Vec<&ArquivoNoManifesto> = al
            .arquivos
            .iter()
            .filter(|a| !ja_tem(raiz, &mut indice, a, &mut r))
            .collect();
        if !faltam.is_empty() {
            prog.arquivos += faltam.len() as u64;
            prog.bytes += faltam.iter().map(|a| a.tamanho).sum::<u64>();
            faltam_por_album.push((i, faltam));
        }
    }
    prog.albuns = faltam_por_album.len() as u64;
    let extras_faltam: Vec<&ArquivoNoManifesto> = m
        .extras
        .iter()
        .filter(|a| !ja_tem(raiz, &mut indice, a, &mut r))
        .collect();
    prog.arquivos += extras_faltam.len() as u64;
    prog.bytes += extras_faltam.iter().map(|a| a.tamanho).sum::<u64>();
    indice.gravar(raiz).map_err(io)?;
    progresso(&prog);

    // vários arquivos ao mesmo tempo (ARQUIVOS_JUNTOS), na ordem do manifesto: enquanto um álbum é
    // conferido e posto no lugar, o próximo já está vindo. Um álbum só vai para o lugar inteiro e conferido.
    // Antes era um arquivo por vez: cada um esperava a ida e volta do pedido, o disco e o hash, e a rede
    // ficava parada entre eles (medido com 20 ms de ida e volta: 4,8 MB/s em arquivos de 200 KB).
    let trabalhos: Vec<(Option<usize>, &ArquivoNoManifesto)> = faltam_por_album
        .iter()
        .flat_map(|(k, faltam)| faltam.iter().map(move |a| (Some(*k), *a)))
        .chain(extras_faltam.iter().map(|a| (None, *a)))
        .collect();
    let feitos: Vec<AtomicU64> = trabalhos.iter().map(|_| AtomicU64::new(0)).collect();
    let atual: std::sync::Mutex<String> = Default::default();
    let mut falta_no_album: HashMap<usize, usize> = faltam_por_album.iter().map(|(k, f)| (*k, f.len())).collect();
    let mut partes_do_album: HashMap<usize, Vec<(PathBuf, &ArquivoNoManifesto)>> = HashMap::new();
    let mut album_falhou: std::collections::HashSet<usize> = Default::default();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let produtor = {
        let (feitos, atual, trabalhos) = (&feitos, &atual, &trabalhos);
        let tx = tx;
        async move {
            // por índice: com referências no argumento do fecho o futuro não prova ser `Send`
            let mut s = futures_util::stream::iter(0..trabalhos.len())
                .map(move |n| {
                    let (k, a) = trabalhos[n];
                    async move {
                        *atual.trava() = a.caminho.clone();
                        (n, k, a, baixar(cliente, raiz, a, &feitos[n]).await)
                    }
                })
                .buffered(ARQUIVOS_JUNTOS);
            while let Some(x) = s.next().await {
                if tx.send(x).is_err() {
                    break;
                }
            }
        }
    };
    let consumidor = async {
        let mut tique = tokio::time::interval(std::time::Duration::from_millis(250));
        let somar = |prog: &mut Progresso| {
            prog.bytes_feitos = trabalhos
                .iter()
                .zip(&feitos)
                .map(|((_, a), f)| f.load(Ordering::Relaxed).min(a.tamanho))
                .sum();
            prog.atual = atual.trava().clone();
        };
        loop {
            let (n, k, a, res) = tokio::select! {
                x = rx.recv() => match x {
                    Some(x) => x,
                    None => break,
                },
                _ = tique.tick() => {
                    if vez.parar.load(Ordering::Relaxed) {
                        return Ok(true);
                    }
                    somar(&mut prog);
                    progresso(&prog);
                    continue;
                }
            };
            let k = match k {
                // extras: trocados no lugar (são do PC, sem versão)
                None => {
                    match res {
                        Ok((parte, veio)) => {
                            let alvo = destino(raiz, &a.caminho).ok_or_else(|| io("caminho inválido"))?;
                            if let Some(d) = alvo.parent() {
                                std::fs::create_dir_all(d).map_err(io)?;
                            }
                            std::fs::rename(&parte, &alvo).map_err(io)?;
                            indice.arquivos.insert(a.caminho.clone(), (a.tamanho, a.hash.clone()));
                            r.baixados += 1;
                            r.bytes += veio;
                        }
                        Err(e) if e.codigo == codigos::INDISPONIVEL => return Err(e),
                        Err(e) => r.erros.push(format!("{}: {}", a.caminho, e.mensagem)),
                    }
                    feitos[n].store(a.tamanho, Ordering::Relaxed);
                    prog.arquivos_feitos += 1;
                    somar(&mut prog);
                    progresso(&prog);
                    continue;
                }
                Some(k) => k,
            };
            match res {
                Ok((parte, veio)) => {
                    r.bytes += veio;
                    partes_do_album.entry(k).or_default().push((parte, a));
                }
                // a rede caiu: o que veio fica nas partes, para retomar
                Err(e) if e.codigo == codigos::INDISPONIVEL => return Err(e),
                Err(e) => {
                    // o álbum fica para a próxima rodada; o andamento conta como passado (senão nunca
                    // chega ao fim)
                    if album_falhou.insert(k) {
                        r.erros.push(format!("{}: {}", a.caminho, e.mensagem));
                    }
                }
            }
            feitos[n].store(a.tamanho, Ordering::Relaxed);
            prog.arquivos_feitos += 1;
            somar(&mut prog);
            progresso(&prog);
            let resta = falta_no_album.get_mut(&k).expect("álbum da lista");
            *resta -= 1;
            if *resta > 0 {
                continue;
            }
            let partes = partes_do_album.remove(&k).unwrap_or_default();
            if album_falhou.contains(&k) {
                continue;
            }
            for (parte, a) in &partes {
                match colocar(raiz, parte, a, &dia, &mut r) {
                    Ok(()) => {
                        indice.arquivos.insert(a.caminho.clone(), (a.tamanho, a.hash.clone()));
                        r.baixados += 1;
                    }
                    Err(e) => r.erros.push(format!("{}: {e}", a.caminho)),
                }
            }
            indice.gravar(raiz).map_err(io)?;
            r.albuns_novos += 1;
            prog.albuns_feitos += 1;
            progresso(&prog);
            // conta ao PC já (o pedido passa a "No celular" sem esperar o resto)
            let al = &m.albuns[k];
            let recebidos: Vec<RecebidoArquivo> = al
                .arquivos
                .iter()
                .filter(|a| indice.arquivos.get(&a.caminho).is_some_and(|(_, h)| h == &a.hash))
                .map(|a| RecebidoArquivo {
                    caminho: a.caminho.clone(),
                    hash: a.hash.clone(),
                })
                .collect();
            let _ = cliente
                .chamar(Operacao::Recebidos {
                    arquivos: recebidos,
                    tudo: false,
                })
                .await;
        }
        Ok::<bool, ErroRemoto>(false)
    };
    // o consumidor manda: quando ele termina (ou falha), os downloads em andamento são largados
    let fim = {
        tokio::pin!(produtor);
        tokio::pin!(consumidor);
        let mut produtor_fim = false;
        loop {
            tokio::select! {
                biased;
                x = &mut consumidor => break x,
                _ = &mut produtor, if !produtor_fim => produtor_fim = true,
            }
        }
    };
    match fim {
        Ok(false) if !vez.parar.load(Ordering::Relaxed) => {}
        Ok(_) => {
            indice.gravar(raiz).map_err(io)?;
            r.interrompida = true;
            return Ok(r);
        }
        Err(e) => {
            indice.gravar(raiz).map_err(io)?;
            return Err(e);
        }
    }

    // o que saiu do manifesto (e fomos nós que pusemos) sai do aparelho; álbum adiado (sendo
    // regravado no PC) fica como está até a próxima rodada
    let no_manifesto: std::collections::HashSet<&str> = m.arquivos().map(|a| a.caminho.as_str()).collect();
    let adiado = |k: &str| {
        m.adiados
            .iter()
            .any(|p| k.rsplit_once('/').is_some_and(|(pasta, _)| pasta == p))
    };
    let sair: Vec<String> = indice
        .arquivos
        .keys()
        .filter(|k| !no_manifesto.contains(k.as_str()) && !adiado(k))
        .cloned()
        .collect();
    if !remocao.deixa(sair.len(), &m.escolha) {
        r.retidos = sair.len();
    } else {
        tirar(cliente, raiz, sair, &remocao, &mut indice, &dia, &mut r).await?;
    }
    indice.gravar(raiz).map_err(io)?;
    // as partes que sobraram de arquivos que saíram do manifesto
    if let Ok(rd) = std::fs::read_dir(raiz.join(TRABALHO).join("parcial")) {
        let hashes: std::collections::HashSet<String> = m.arquivos().map(nome_da_parte).collect();
        for e in rd.flatten() {
            if !hashes.contains(&e.file_name().to_string_lossy().into_owned()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // tudo o que temos do manifesto, para o PC trocar a lista inteira
    let tudo: Vec<RecebidoArquivo> = m
        .arquivos()
        .filter(|a| indice.arquivos.get(&a.caminho).is_some_and(|(_, h)| h == &a.hash))
        .map(|a| RecebidoArquivo {
            caminho: a.caminho.clone(),
            hash: a.hash.clone(),
        })
        .collect();
    cliente
        .chamar(Operacao::Recebidos {
            arquivos: tudo,
            tudo: true,
        })
        .await?;
    prog.atual.clear();
    progresso(&prog);
    Ok(r)
}

/// Tira do aparelho o que saiu da escolha. **Nada some sem o PC ter o mesmo arquivo:** o PC lê o dele do disco, na hora,
/// e o daqui também é lido (vale o hash do que está no disco, não o do índice). O que não confere:
///
/// - mudou aqui (outra etiqueta, outro som): fica, e passa a ser do dono do aparelho;
/// - o PC não tem mais: se são poucos, é um álbum apagado ou trocado lá, e vai para as versões (30 dias); se são muitos,
///   fica tudo no lugar até a pessoa mandar tirar mesmo assim ([`Remocao::Confirmada`]), e aí também vai para as versões.
///
/// Vai por lotes, cada um gravado no índice: cair no meio deixa o resto para a próxima rodada.
async fn tirar(
    cliente: &Cliente,
    raiz: &Path,
    sair: Vec<String>,
    remocao: &Remocao,
    indice: &mut Indice,
    dia: &str,
    r: &mut Relatorio,
) -> Result<(), ErroRemoto> {
    const LOTE: usize = 40;
    let para_versoes = sair.len() <= MAX_REMOVER || *remocao == Remocao::Confirmada;
    // um PC antigo não sabe conferir: vale o de antes (a trava e a confirmação da pessoa)
    let mut pc_confere = true;
    for lote in sair.chunks(LOTE) {
        let mut arquivos: Vec<(RecebidoArquivo, PathBuf)> = Vec::new();
        for k in lote {
            let Some((_, hash)) = indice.arquivos.get(k).cloned() else {
                continue;
            };
            match destino(raiz, k).filter(|p| p.is_file()) {
                Some(p) => arquivos.push((
                    RecebidoArquivo {
                        caminho: k.clone(),
                        hash,
                    },
                    p,
                )),
                None => {
                    indice.arquivos.remove(k);
                }
            }
        }
        if arquivos.is_empty() {
            continue;
        }
        let mut tem = vec![true; arquivos.len()];
        if pc_confere {
            let pergunta = arquivos.iter().map(|x| x.0.clone()).collect();
            match cliente.chamar(Operacao::Conferir { arquivos: pergunta }).await {
                Ok(v) => {
                    let t = v["tem"].as_array().cloned().unwrap_or_default();
                    for (i, x) in tem.iter_mut().enumerate() {
                        *x = t.get(i).and_then(Value::as_bool).unwrap_or(false);
                    }
                }
                Err(e) if e.codigo == codigos::PEDIDO_INVALIDO => pc_confere = false,
                // sem resposta, sem apagar: fica para a próxima
                Err(e) => {
                    indice.gravar(raiz).map_err(io)?;
                    return Err(e);
                }
            }
        }
        for ((a, p), tem) in arquivos.into_iter().zip(tem) {
            let k = a.caminho;
            if !tem && !para_versoes {
                r.mantidos += 1;
                continue;
            }
            let q = p.clone();
            match tokio::task::spawn_blocking(move || hash_arquivo(&q))
                .await
                .map_err(io)?
            {
                Ok(h) if h == a.hash => {}
                Ok(_) => {
                    indice.arquivos.remove(&k);
                    r.mantidos += 1;
                    continue;
                }
                Err(e) => {
                    r.erros.push(format!("{k}: {e}"));
                    continue;
                }
            }
            let bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let feito = if tem {
                std::fs::remove_file(&p)
            } else {
                para_as_versoes(raiz, dia, &k, &p)
            };
            if let Err(e) = feito {
                r.erros.push(format!("{k}: {e}"));
                continue;
            }
            r.removidos += 1;
            r.bytes_removidos += if tem { bytes } else { 0 };
            indice.arquivos.remove(&k);
            if let Some(d) = p.parent() {
                podar_vazias(raiz, d.to_path_buf());
            }
        }
        indice.gravar(raiz).map_err(io)?;
    }
    Ok(())
}

fn para_as_versoes(raiz: &Path, dia: &str, rel: &str, p: &Path) -> std::io::Result<()> {
    let v = raiz
        .join(TRABALHO)
        .join("versoes")
        .join(dia)
        .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(d) = v.parent() {
        std::fs::create_dir_all(d)?;
    }
    let _ = std::fs::remove_file(&v);
    std::fs::rename(p, &v)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn dias_das_versoes() {
        assert_eq!(dia_em_segundos("1970-01-01"), Some(0));
        assert_eq!(dia_em_segundos("2026-12-06"), Some(1_796_515_200));
        assert_eq!(dia_em_segundos("2026-13-01"), None);
        assert_eq!(dia_em_segundos("lixo"), None);
    }

    #[test]
    fn remocao_grande_so_com_a_confirmacao_daquela_escolha() {
        let da = |n| Remocao::DaEscolha {
            escolha: "abc".into(),
            arquivos: n,
        };
        assert!(Remocao::Trava.deixa(MAX_REMOVER, "abc") && !Remocao::Trava.deixa(MAX_REMOVER + 1, "abc"));
        assert!(Remocao::Confirmada.deixa(9_999, ""));
        assert!(da(500).deixa(500, "abc"));
        assert!(!da(500).deixa(501, "abc"), "mais do que a pessoa viu");
        assert!(!da(500).deixa(400, "outra"), "a escolha já é outra");
        let vazia = Remocao::DaEscolha {
            escolha: String::new(),
            arquivos: 500,
        };
        assert!(!vazia.deixa(400, ""), "PC antigo não diz a escolha");
    }

    #[test]
    fn destino_nunca_sai_da_raiz() {
        let raiz = Path::new("/musica");
        assert_eq!(
            destino(raiz, "A/B/1.opus"),
            Some(raiz.join("A").join("B").join("1.opus"))
        );
        assert_eq!(destino(raiz, "../x"), None);
        assert_eq!(destino(raiz, "A//x"), None);
        assert_eq!(destino(raiz, "C:/x"), None);
        assert_eq!(destino(raiz, "A\\..\\x"), None);
    }
}
