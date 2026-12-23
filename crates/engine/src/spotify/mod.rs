//! "Trazer do Spotify" (AFAZERES §3): ler o arquivo, mostrar a prévia, aplicar de uma vez e pedir o que falta
//! aos poucos.
//!
//! - [`Motor::spotify_previa`] lê e associa sem mudar nada na coleção;
//! - [`Motor::spotify_aplicar`] cria as playlists, ama as curtidas e põe o resto na fila;
//! - [`Motor::spotify_completar`] roda depois de cada varredura: o que chegou entra nas listas;
//! - [`Motor::spotify_lote`] é chamado pela linha da esteira e faz os pedidos, com limite por dia.

pub(crate) mod casar;
pub(crate) mod ler;
pub mod youtube;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use core_library::colecao::Colecao;
use core_model::Event;
use core_model::trava::Trava as _;
use core_pipeline::busca::Tipo;
use core_pipeline::estados::Estado;
use core_store::Reproducao;
use core_store::spotify::{Item, ListaNova, Situacao};
use tracing::{info, warn};

pub use core_store::spotify::{Andamento, Decidido, Item as ItemSpotify, Situacao as SituacaoSpotify};
pub use ler::{ErroLeitura, Fonte, Pacote, reconhecer};

use crate::esteira::Busca;
use crate::{Erro, Motor, Res};
use casar::{Folga, Indice, Veredito};
use ler::{FaixaSpotify, ler};

/// O site que exporta a conta (código aberto, MIT) e a página do arquivo oficial.
pub const EXPORTIFY: &str = "https://exportify.app";
pub const DADOS_DA_CONTA: &str = "https://www.spotify.com/account/privacy/";

/// Chaves das linhas da prévia que não são playlists.
pub const CURTIDAS: &str = "\0curtidas";
pub const ALBUNS: &str = "\0albuns";
pub const HISTORICO: &str = "\0historico";

/// A pasta de playlists onde entram as trazidas.
pub const PASTA: &str = "Spotify";
/// E as do YouTube.
pub const PASTA_YOUTUBE: &str = "YouTube";

/// Pedidos do Spotify ainda buscando ao mesmo tempo: sobra busca para o que a pessoa pedir. Quem já está
/// baixando não ocupa vaga de busca (até a 1.1.0 ocupava, e seis downloads lentos paravam a fila).
const BUSCANDO_MAX: usize = 6;
/// Pedidos do Spotify andando ao todo (buscando, baixando, conferindo).
const ANDANDO_MAX: usize = 40;
/// O que não foi achado volta sozinho para a fila depois disto, até [`TENTATIVAS_MAX`] vezes; antes disso,
/// só com "Tentar de novo".
const DE_NOVO_DEPOIS_S: i64 = 7 * 86_400;
const TENTATIVAS_MAX: u32 = 3;
/// Com menos que isto livre no disco da coleção, a fila espera.
const ESPACO_MINIMO: u64 = 5 << 30;
/// Um FLAC de CD, em média (bytes por segundo), e a duração de quem não traz uma.
const BYTES_POR_S: u64 = 112_500;
const BYTES_POR_S_COPIA: u64 = 20_000;
const FAIXA_MS: u64 = 240_000;
const FAIXAS_POR_ALBUM: u32 = 10;

const META_FILA: &str = "spotify_fila";
pub const LIMITES: [usize; 4] = [50, 100, 200, 500];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Baixar {
    #[default]
    Tudo,
    SoCurtidas,
    Nada,
}

/// Uma linha da prévia: as curtidas, os álbuns salvos ou uma playlist.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Linha {
    pub chave: String,
    /// vazio nas curtidas e nos álbuns
    pub nome: String,
    /// índices em [`Previa::itens`]
    pub itens: Vec<usize>,
    pub tem: usize,
    pub conferir: usize,
    pub falta: usize,
    /// já trazida antes, e a pessoa apagou a playlist no app
    pub apagada: bool,
}

/// O que o arquivo traz, já comparado com a coleção. Nada foi gravado.
#[derive(Debug, Clone)]
pub struct Previa {
    pub fonte: Fonte,
    pub itens: Vec<Item>,
    pub linhas: Vec<Linha>,
    ouvidas: Vec<Reproducao>,
    /// bytes por segundo de música, com a cópia para o celular se houver
    bytes_s: u64,
    pub livre: Option<u64>,
}

/// A conta do que está marcado.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Conta {
    /// faixas e álbuns diferentes
    pub itens: usize,
    pub tem: usize,
    pub conferir: usize,
    pub falta: usize,
    /// faixas que vão para a fila
    pub baixar: usize,
    pub bytes: u64,
}

impl Previa {
    pub fn ouvidas(&self) -> usize {
        self.ouvidas.len()
    }

    /// O que vem marcado: tudo, menos o que a pessoa já apagou.
    pub fn marcadas(&self) -> HashSet<String> {
        let mut m: HashSet<String> = self
            .linhas
            .iter()
            .filter(|l| !l.apagada)
            .map(|l| l.chave.clone())
            .collect();
        if !self.ouvidas.is_empty() {
            m.insert(HISTORICO.into());
        }
        m
    }

    /// Para cada item, se vem e se é para baixar.
    fn escolhidos(&self, trazer: &HashSet<String>, baixar: Baixar) -> Vec<(bool, bool)> {
        let mut v = vec![(false, false); self.itens.len()];
        for l in self.linhas.iter().filter(|l| trazer.contains(&l.chave)) {
            let b = match baixar {
                Baixar::Tudo => true,
                Baixar::SoCurtidas => l.chave == CURTIDAS,
                Baixar::Nada => false,
            };
            for &i in &l.itens {
                v[i].0 = true;
                v[i].1 |= b;
            }
        }
        v
    }

    pub fn conta(&self, trazer: &HashSet<String>, baixar: Baixar) -> Conta {
        let mut c = Conta::default();
        for (i, (vem, b)) in self.itens.iter().zip(self.escolhidos(trazer, baixar)) {
            if !vem {
                continue;
            }
            c.itens += 1;
            match i.situacao {
                Situacao::Tem => c.tem += 1,
                Situacao::Conferir => c.conferir += 1,
                Situacao::Fora => {}
                Situacao::Falta => {
                    c.falta += 1;
                    if b {
                        c.baixar += peso(i);
                        let ms = if i.album_todo || i.duracao_ms == 0 {
                            FAIXA_MS * peso(i) as u64
                        } else {
                            i.duracao_ms
                        };
                        c.bytes += ms / 1000 * self.bytes_s;
                    }
                }
            }
        }
        c
    }
}

/// Quantas faixas o item vale no limite do dia.
fn peso(i: &Item) -> usize {
    match (i.album_todo, i.faixas) {
        (false, _) => 1,
        (true, 0) => FAIXAS_POR_ALBUM as usize,
        (true, n) => n as usize,
    }
}

/// O que foi feito ao aplicar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resumo {
    /// faixas da coleção que entraram em playlists ou viraram "Amei"
    pub entraram: usize,
    pub ouvidas: usize,
}

/// Os ajustes da fila, guardados no banco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Fila {
    pub pausada: bool,
    pub limite: usize,
}

impl Default for Fila {
    fn default() -> Self {
        Fila {
            pausada: false,
            limite: LIMITES[1],
        }
    }
}

/// Por que a fila anda ou não, para a tela dizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ritmo {
    Vazia,
    Pausada,
    SemEsteira,
    SemConexao,
    SemEspaco,
    /// O limite de hoje acabou; continua amanhã.
    Amanha,
    Andando,
}

fn agora_s() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// O começo do dia local.
fn hoje(agora: i64) -> i64 {
    jiff::Timestamp::from_second(agora)
        .ok()
        .and_then(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).start_of_day().ok())
        .map_or(agora - agora.rem_euclid(86_400), |z| z.timestamp().as_second())
}

fn alvo(i: &Item) -> FaixaSpotify {
    FaixaSpotify {
        uri: String::new(),
        titulo: i.titulo.clone(),
        artistas: i.artistas.clone(),
        album: i.album.clone(),
        duracao_ms: i.duracao_ms,
        isrc: i.isrc.clone(),
    }
}

/// Compara um item com a coleção e anota o resultado nele.
fn associar(i: &mut Item, idx: &Indice, col: &Colecao) {
    let caminho = |n: usize| col.faixas[n].caminho.clone();
    let v = if i.album_todo {
        idx.album(&ler::AlbumSpotify {
            uri: String::new(),
            titulo: i.titulo.clone(),
            artistas: i.artistas.clone(),
            faixas: i.faixas,
        })
        .map_or(Veredito::Falta, Veredito::Tem)
    } else {
        let a = alvo(i);
        match youtube::confianca(&i.chave) {
            None | Some(youtube::Confianca::Faixa) => idx.faixa(&a),
            Some(youtube::Confianca::Video) => idx.faixa_com(&a, Folga::VIDEO),
            // o artista é só o canal: nada é certo, e o título sozinho ainda pode achar
            Some(youtube::Confianca::Incerta) => match idx.faixa_com(&a, Folga::VIDEO) {
                Veredito::Tem(n) => Veredito::Duvida(vec![n]),
                Veredito::Falta => {
                    let v = idx.so_pelo_titulo(&a, Folga::VIDEO);
                    if v.is_empty() {
                        Veredito::Falta
                    } else {
                        Veredito::Duvida(v)
                    }
                }
                d => d,
            },
        }
    };
    i.caminho.clear();
    i.candidatos.clear();
    i.situacao = match v {
        Veredito::Tem(n) => {
            i.caminho = caminho(n);
            Situacao::Tem
        }
        Veredito::Duvida(v) => {
            i.candidatos = v.into_iter().map(caminho).collect();
            Situacao::Conferir
        }
        Veredito::Falta => Situacao::Falta,
    };
}

/// Junta as faixas e os álbuns do pacote sem repetir: a mesma música em dez playlists é um item só.
#[derive(Default)]
struct Juntador {
    itens: Vec<Item>,
    por_chave: HashMap<String, usize>,
}

impl Juntador {
    fn por(&mut self, novo: Item) -> usize {
        match self.por_chave.get(&novo.chave) {
            Some(&i) => {
                let i = &mut self.itens[i];
                i.ordem = i.ordem.min(novo.ordem);
                self.por_chave[&novo.chave]
            }
            None => {
                let i = self.itens.len();
                self.por_chave.insert(novo.chave.clone(), i);
                self.itens.push(novo);
                i
            }
        }
    }

    fn faixas(&mut self, v: &[FaixaSpotify], ordem: u32) -> Vec<usize> {
        let mut vistas = HashSet::new();
        v.iter()
            .map(|f| {
                self.por(Item {
                    chave: if f.uri.is_empty() {
                        core_store::dobrar(&format!("{}\n{}", f.artistas.join(", "), f.titulo))
                    } else {
                        f.uri.clone()
                    },
                    isrc: f.isrc.clone(),
                    titulo: f.titulo.clone(),
                    artistas: f.artistas.clone(),
                    album: f.album.clone(),
                    duracao_ms: f.duracao_ms,
                    ordem,
                    ..Default::default()
                })
            })
            .filter(|i| vistas.insert(*i))
            .collect()
    }
}

impl Motor {
    /// Lê o arquivo e compara com a coleção. Só guarda os ISRC que leu das etiquetas (para não ler de novo).
    /// `andar(feitos, total)` conta essa leitura, que é a parte demorada na primeira vez.
    pub fn spotify_previa(&self, arquivo: &Path, andar: impl Fn(usize, usize)) -> Res<Previa> {
        let pacote = ler(arquivo).map_err(|e| Erro::Arquivo(e.to_string()))?;
        info!(
            fonte = ?pacote.fonte,
            curtidas = pacote.curtidas.len(),
            playlists = pacote.playlists.len(),
            albuns = pacote.albuns.len(),
            ouvidas = pacote.ouvidas.len(),
            "Spotify: arquivo lido"
        );
        if pacote.vazio() {
            return Err(Erro::Arquivo(ErroLeitura::Desconhecido.to_string()));
        }
        self.previa_do_pacote(pacote, andar)
    }

    /// Compara o que veio (de um arquivo ou de um link) com a coleção, sem mudar nada.
    fn previa_do_pacote(&self, pacote: Pacote, andar: impl Fn(usize, usize)) -> Res<Previa> {
        let col = self.colecao()?;
        let conhecidos: HashMap<String, Item> = self
            .com_banco(|b| b.spotify_itens())?
            .into_iter()
            .map(|i| (i.chave.clone(), i))
            .collect();
        let antes: HashMap<String, Option<i64>> = self
            .com_banco(|b| b.spotify_listas())?
            .into_iter()
            .map(|l| (l.chave, l.playlist))
            .collect();

        let mut j = Juntador::default();
        let mut linhas = Vec::new();
        if !pacote.curtidas.is_empty() {
            linhas.push(Linha {
                chave: CURTIDAS.into(),
                itens: j.faixas(&pacote.curtidas, 0),
                ..Default::default()
            });
        }
        for p in &pacote.playlists {
            linhas.push(Linha {
                chave: p.chave.clone(),
                nome: p.nome.clone(),
                itens: j.faixas(&p.faixas, 1),
                apagada: antes.get(&p.chave) == Some(&None),
                ..Default::default()
            });
        }
        if !pacote.albuns.is_empty() {
            let mut vistos = HashSet::new();
            let itens = pacote
                .albuns
                .iter()
                .map(|a| {
                    j.por(Item {
                        chave: if a.uri.is_empty() {
                            core_store::dobrar(&format!("album\n{}\n{}", a.artistas.join(", "), a.titulo))
                        } else {
                            a.uri.clone()
                        },
                        album_todo: true,
                        titulo: a.titulo.clone(),
                        artistas: a.artistas.clone(),
                        faixas: a.faixas,
                        ordem: 2,
                        ..Default::default()
                    })
                })
                .filter(|i| vistos.insert(*i))
                .collect();
            linhas.push(Linha {
                chave: ALBUNS.into(),
                itens,
                ..Default::default()
            });
        }

        let mut itens = j.itens;
        let mut idx = Indice::novo(&col);
        self.ler_isrcs(&mut idx, &col, &itens, &andar)?;
        for i in &mut itens {
            associar(i, &idx, &col);
            // o que a pessoa já respondeu, ou que já veio, continua como está
            if let Some(c) = conhecidos.get(&i.chave)
                && (matches!(c.situacao, Situacao::Tem | Situacao::Fora)
                    || (c.decidido && i.situacao == Situacao::Conferir))
            {
                i.situacao = c.situacao;
                i.caminho.clone_from(&c.caminho);
            }
        }
        for l in &mut linhas {
            for &i in &l.itens {
                match itens[i].situacao {
                    Situacao::Tem => l.tem += 1,
                    Situacao::Conferir => l.conferir += 1,
                    Situacao::Falta => l.falta += 1,
                    Situacao::Fora => {}
                }
            }
        }

        let mut achadas: HashMap<(&str, &str), String> = HashMap::new();
        let ouvidas = pacote
            .ouvidas
            .iter()
            .map(|o| {
                let caminho = achadas
                    .entry((&o.titulo, &o.artista))
                    .or_insert_with(|| {
                        idx.mesma_musica(&o.titulo, &o.artista, &o.album)
                            .map(|n| col.faixas[n].caminho.clone())
                            .unwrap_or_default()
                    })
                    .clone();
                Reproducao {
                    faixa_id: None,
                    caminho,
                    titulo: o.titulo.clone(),
                    artistas: o.artista.clone(),
                    album: o.album.clone(),
                    duracao_ms: 0,
                    quando: o.fim - (o.ms / 1000) as i64,
                    tocado_ms: o.ms,
                    aparelho: String::new(),
                }
            })
            .collect();
        let c = self.config();
        Ok(Previa {
            fonte: pacote.fonte,
            itens,
            linhas,
            ouvidas,
            bytes_s: BYTES_POR_S
                + if c.esteira.prontos.as_os_str().is_empty() {
                    0
                } else {
                    BYTES_POR_S_COPIA
                },
            livre: self.spotify_livre(),
        })
    }

    fn spotify_livre(&self) -> Option<u64> {
        let cfg = self.config();
        let c = Some(cfg.esteira.colecao.clone())
            .filter(|c| !c.as_os_str().is_empty())
            .or_else(|| cfg.biblioteca.pastas.clone().into_iter().next())?;
        core_pipeline::conversao::plano::espaco_livre(&c)
    }

    /// Lê das etiquetas o ISRC das faixas que podem casar com estes itens, e guarda para a próxima.
    fn ler_isrcs(&self, idx: &mut Indice, col: &Colecao, itens: &[Item], andar: &dyn Fn(usize, usize)) -> Res<()> {
        let alvos: Vec<FaixaSpotify> = itens
            .iter()
            .filter(|i| !i.album_todo && !i.isrc.is_empty())
            .map(alvo)
            .collect();
        let vizinhas: Vec<usize> = idx.vizinhas(alvos.iter()).into_iter().collect();
        if vizinhas.is_empty() {
            return Ok(());
        }
        let sabidos = self.com_banco(|b| b.isrcs())?;
        let data = |p: &str| -> Option<i64> {
            let m = std::fs::metadata(p).ok()?.modified().ok()?;
            m.duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_nanos() as i64)
        };
        let total = vizinhas.len();
        let mut achados = Vec::new();
        let mut feitos = 0;
        // de pouco em pouco, em quatro linhas: num disco mecânico, mais que isso só atrapalha
        for lote in vizinhas.chunks(64) {
            let lidos: Vec<(usize, i64, String, bool)> = std::thread::scope(|s| {
                let hs: Vec<_> = lote
                    .chunks(16)
                    .map(|v| {
                        let sabidos = &sabidos;
                        s.spawn(move || {
                            v.iter()
                                .filter_map(|&n| {
                                    let c = &col.faixas[n].caminho;
                                    let m = data(c)?;
                                    Some(match sabidos.get(c) {
                                        Some((mm, i)) if *mm == m => (n, m, i.clone(), false),
                                        _ => (n, m, core_library::tags::isrc(Path::new(c)), true),
                                    })
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
            });
            let novos: Vec<(String, i64, String)> = lidos
                .iter()
                .filter(|l| l.3)
                .map(|(n, m, i, _)| (col.faixas[*n].caminho.clone(), *m, i.clone()))
                .collect();
            if !novos.is_empty() {
                self.com_banco(|b| b.gravar_isrcs(&novos))?;
            }
            achados.extend(lidos.into_iter().filter(|l| !l.2.is_empty()).map(|(n, _, i, _)| (n, i)));
            feitos += lote.len();
            andar(feitos, total);
        }
        idx.usar_isrcs(achados);
        Ok(())
    }

    /// Faz tudo o que a prévia prometeu, do que estiver marcado em `trazer`.
    pub fn spotify_aplicar(&self, p: &Previa, trazer: &HashSet<String>, baixar: Baixar) -> Res<Resumo> {
        let escolhidos = p.escolhidos(trazer, baixar);
        let mut lugar = HashMap::new();
        let mut itens = Vec::new();
        for (n, (i, (vem, b))) in p.itens.iter().zip(escolhidos).enumerate() {
            if vem {
                lugar.insert(n, itens.len());
                itens.push(Item { baixar: b, ..i.clone() });
            }
        }
        let listas: Vec<ListaNova> = p
            .linhas
            .iter()
            .filter(|l| l.chave != ALBUNS && trazer.contains(&l.chave))
            .map(|l| ListaNova {
                chave: l.chave.clone(),
                nome: l.nome.clone(),
                curtidas: l.chave == CURTIDAS,
                itens: l.itens.iter().map(|i| lugar[i]).collect(),
                recriar: l.apagada,
            })
            .collect();
        let pasta = if p.fonte == Fonte::YouTube {
            PASTA_YOUTUBE
        } else {
            PASTA
        };
        let mut r = Resumo {
            entraram: self.com_banco(|b| b.spotify_aplicar(&itens, &listas, pasta))?,
            ouvidas: 0,
        };
        if trazer.contains(HISTORICO) && !p.ouvidas.is_empty() {
            r.ouvidas = self.com_banco(|b| b.spotify_historico(&p.ouvidas))?;
        }
        info!(
            itens = itens.len(),
            listas = listas.len(),
            entraram = r.entraram,
            ouvidas = r.ouvidas,
            "Spotify: trazido"
        );
        self.avisar(Event::SpotifyChanged { library: true });
        Ok(r)
    }

    /// [`Motor::spotify_completar`] numa linha à parte: a varredura não espera o banco das telas.
    pub fn spotify_completar_atras(&self) {
        let m = self.clone();
        let r = std::thread::Builder::new()
            .name("spotify-completar".into())
            .spawn(move || {
                if let Err(e) = m.spotify_completar() {
                    warn!(erro = %e, "Spotify: completar as listas");
                }
            });
        if let Err(e) = r {
            warn!(erro = %e, "Spotify: completar as listas");
        }
    }

    /// Procura de novo na coleção o que ainda falta e completa as listas. Barato quando não falta nada.
    pub fn spotify_completar(&self) -> Res<usize> {
        // uma de cada vez: duas pastas revistas juntas não completam a mesma lista duas vezes
        static UMA: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _uma = UMA.trava();
        if !self.com_banco(|b| b.spotify_tem_abertos())? {
            return Ok(0);
        }
        let abertos = self.com_banco(|b| b.spotify_abertos())?;
        let col = self.colecao()?;
        let mut idx = Indice::novo(&col);
        self.ler_isrcs(&mut idx, &col, &abertos, &|_, _| {})?;
        let mut mudou = Vec::new();
        for a in abertos {
            let mut i = a.clone();
            associar(&mut i, &idx, &col);
            if i.situacao == Situacao::Falta && !i.decidido && !i.pedido.is_empty() {
                self.conferir_chegada(&mut i, &col)?;
            }
            if i.situacao != a.situacao || i.candidatos != a.candidatos {
                mudou.push(i);
            }
        }
        if mudou.is_empty() {
            return Ok(0);
        }
        let n = self.com_banco(|b| b.spotify_resolver(&mudou))?;
        info!(mudaram = mudou.len(), entraram = n, "Spotify: listas completadas");
        self.avisar(Event::SpotifyChanged { library: true });
        Ok(n)
    }

    /// O pedido terminou, mas a faixa que veio não casa sozinha (outra duração, outro título): mostra o que
    /// chegou para a pessoa conferir, em vez de pedir de novo.
    fn conferir_chegada(&self, i: &mut Item, col: &Colecao) -> Res<()> {
        let Some(p) = self.pedido(&i.pedido)? else {
            return Ok(());
        };
        if i.album_todo
            || !matches!(
                p.estado,
                Estado::Pronto | Estado::Concluido | Estado::Sincronizando | Estado::NoCelular
            )
        {
            return Ok(());
        }
        let lugares: Vec<&PathBuf> = p.destino.iter().chain(&p.pasta_album).chain(&p.arquivos).collect();
        i.candidatos = col
            .faixas
            .iter()
            .filter(|f| lugares.iter().any(|l| Path::new(&f.caminho).starts_with(l)))
            .take(4)
            .map(|f| f.caminho.clone())
            .collect();
        if !i.candidatos.is_empty() {
            i.situacao = Situacao::Conferir;
        }
        Ok(())
    }

    /// Há algo trazido do Spotify (a tela abre no andamento)?
    pub fn spotify_andamento(&self) -> Res<Andamento> {
        self.com_banco(|b| b.spotify_andamento(hoje(agora_s())))
    }

    pub fn spotify_a_conferir(&self, limite: usize) -> Res<Vec<Item>> {
        self.com_banco(|b| b.spotify_a_conferir(limite))
    }

    pub fn spotify_faltam(&self, playlist: i64) -> Res<Vec<Item>> {
        self.com_banco(|b| b.spotify_faltam(playlist))
    }

    /// A resposta da pessoa: é esta faixa, ou nenhuma (e aí, baixar ou deixar de fora).
    pub fn spotify_decidir(&self, id: i64, caminho: Option<&str>, baixar: bool) -> Res<Decidido> {
        let d = self.com_banco(|b| b.spotify_decidir(id, caminho, baixar))?;
        self.avisar(Event::SpotifyChanged {
            library: caminho.is_some(),
        });
        Ok(d)
    }

    /// Todas as dúvidas de uma vez: com `sugeridas`, cada uma fica com a primeira parecida; sem, nenhuma
    /// serve e todas entram na fila de baixar.
    pub fn spotify_decidir_todas(&self, sugeridas: bool) -> Res<Decidido> {
        let v: Vec<_> = self
            .spotify_a_conferir(i64::MAX as usize)?
            .into_iter()
            .filter(|i| !sugeridas || !i.candidatos.is_empty())
            .map(|i| (i.id, i.candidatos.into_iter().next().filter(|_| sugeridas), !sugeridas))
            .collect();
        let d = self.com_banco(|b| b.spotify_decidir_varias(&v))?;
        self.avisar(Event::SpotifyChanged { library: sugeridas });
        Ok(d)
    }

    pub fn spotify_desdecidir(&self, d: &Decidido) -> Res<()> {
        self.com_banco(|b| b.spotify_desdecidir(d))?;
        self.avisar(Event::SpotifyChanged { library: true });
        Ok(())
    }

    pub fn spotify_fila(&self) -> Fila {
        self.com_banco(|b| b.esteira_meta(META_FILA))
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn spotify_mudar_fila(&self, f: Fila) -> Res<()> {
        let s = serde_json::to_string(&f).unwrap_or_default();
        self.com_banco(|b| b.definir_esteira_meta(META_FILA, &s))?;
        self.avisar(Event::SpotifyChanged { library: false });
        Ok(())
    }

    pub fn spotify_tentar_de_novo(&self) -> Res<usize> {
        let n = self.com_banco(|b| b.spotify_tentar_de_novo())?;
        self.avisar(Event::SpotifyChanged { library: false });
        Ok(n)
    }

    pub fn spotify_ritmo(&self, a: &Andamento) -> Ritmo {
        let f = self.spotify_fila();
        if a.na_fila == 0 {
            Ritmo::Vazia
        } else if f.pausada {
            Ritmo::Pausada
        } else if !self.esteira_ligada() {
            Ritmo::SemEsteira
        } else if !self.soulseek_conectado() {
            Ritmo::SemConexao
        } else if self.spotify_livre().is_some_and(|l| l < ESPACO_MINIMO) {
            Ritmo::SemEspaco
        } else if a.hoje >= f.limite {
            Ritmo::Amanha
        } else {
            Ritmo::Andando
        }
    }

    /// Faz os próximos pedidos, se for hora (a linha da esteira chama de tempos em tempos).
    pub(crate) fn spotify_alimentar(&self, pedir: impl FnMut(&Busca) -> Result<String, String>) {
        let r = self.spotify_andamento().and_then(|a| {
            if self.spotify_ritmo(&a) == Ritmo::Andando {
                self.spotify_lote(agora_s(), pedir)
            } else {
                Ok(0)
            }
        });
        match r {
            Ok(0) => {}
            Ok(n) => {
                info!(n, "Spotify: pedidos feitos");
                self.avisar(Event::SpotifyChanged { library: false });
            }
            Err(e) => warn!("Spotify: fila: {e}"),
        }
    }

    /// Um lote: até [`BUSCANDO_MAX`] buscando e [`ANDANDO_MAX`] andando, sem passar do limite do dia. Faixas
    /// do mesmo álbum vão numa busca só. O pedido fica anotado no banco, então fechar o app no meio não perde
    /// nem repete nada; o que não foi achado só volta sozinho depois de [`DE_NOVO_DEPOIS_S`].
    fn spotify_lote(&self, agora: i64, mut pedir: impl FnMut(&Busca) -> Result<String, String>) -> Res<usize> {
        let f = self.spotify_fila();
        if f.pausada {
            return Ok(0);
        }
        self.com_banco(|b| b.spotify_devolver_vencidos(agora - DE_NOVO_DEPOIS_S, TENTATIVAS_MAX))?;
        let a = self.com_banco(|b| b.spotify_andamento(hoje(agora)))?;
        let vagas = BUSCANDO_MAX
            .saturating_sub(a.buscando)
            .min(ANDANDO_MAX.saturating_sub(a.andando));
        if vagas == 0 {
            return Ok(0);
        }
        let fila = self.com_banco(|b| b.spotify_proximos(FILA_OLHADA))?;
        let mut hoje_ = a.hoje;
        let mut n = 0;
        for mut g in agrupar(fila, vagas) {
            let resta = f.limite.saturating_sub(hoje_);
            // um álbum maior que o limite inteiro vai sozinho, no começo do dia
            if hoje_ > 0 && peso(&g[0]) > resta {
                break;
            }
            if g.len() > 1 {
                g.truncate(resta.max(1));
            }
            let b = busca_do_grupo(&g);
            match pedir(&b) {
                Ok(id) => {
                    for i in &g {
                        self.com_banco(|b| b.spotify_pedido(i.id, &id, agora))?;
                        hoje_ += peso(i);
                    }
                    n += g.len();
                }
                Err(e) => {
                    warn!("Spotify: pedido recusado: {e}");
                    break;
                }
            }
        }
        Ok(n)
    }
}

/// Quantos itens da fila o lote olha para juntar os do mesmo álbum.
const FILA_OLHADA: usize = 5_000;

/// A chave de álbum de uma faixa (vazia: não junta).
fn chave_album(i: &Item) -> String {
    if i.album_todo || i.album.trim().is_empty() {
        return String::new();
    }
    let quem = i.artistas.first().map(|a| a.to_lowercase()).unwrap_or_default();
    format!("{quem}\0{}", casar::para_busca(&i.album).to_lowercase())
}

/// Até `vagas` grupos, na ordem da fila: as faixas do mesmo álbum juntas (no máximo
/// 40 por grupo, como ao completar um álbum), o resto sozinho.
fn agrupar(fila: Vec<Item>, vagas: usize) -> Vec<Vec<Item>> {
    const POR_GRUPO: usize = 40;
    let mut por_chave: HashMap<String, Vec<usize>> = HashMap::new();
    for (n, i) in fila.iter().enumerate() {
        let k = chave_album(i);
        if !k.is_empty() {
            por_chave.entry(k).or_default().push(n);
        }
    }
    let mut usado = vec![false; fila.len()];
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    for n in 0..fila.len() {
        if grupos.len() >= vagas {
            break;
        }
        if usado[n] {
            continue;
        }
        let k = chave_album(&fila[n]);
        let g: Vec<usize> = match por_chave.get(&k) {
            Some(v) if !k.is_empty() => v.iter().copied().filter(|&x| !usado[x]).take(POR_GRUPO).collect(),
            _ => vec![n],
        };
        for &x in &g {
            usado[x] = true;
        }
        grupos.push(g);
    }
    let mut fila: Vec<Option<Item>> = fila.into_iter().map(Some).collect();
    grupos
        .into_iter()
        .map(|g| g.into_iter().filter_map(|x| fila[x].take()).collect())
        .collect()
}

/// A busca de um grupo: a faixa sozinha, o álbum inteiro salvo, ou o álbum querendo só algumas faixas.
fn busca_do_grupo(g: &[Item]) -> Busca {
    let i = &g[0];
    let quem = i.artistas.first().cloned().unwrap_or_default();
    let sozinho = g.len() == 1;
    let (consulta, tipo) = if i.album_todo {
        (casar::para_busca(&i.titulo), Tipo::Album)
    } else if sozinho {
        (casar::para_busca(&i.titulo), Tipo::Faixa)
    } else {
        (casar::para_busca(&i.album), Tipo::Album)
    };
    Busca {
        consulta: format!("{quem} {consulta}").trim().to_owned(),
        tipo,
        auto: true,
        // só os álbuns salvos ficam na lista de desejos: milhares de faixas tomariam todas as buscas
        wishlist: i.album_todo,
        com_perdas: false,
        origem: if youtube::confianca(&i.chave).is_some() {
            "youtube"
        } else {
            "spotify"
        }
        .into(),
        chave_idem: Some(if sozinho {
            format!("spotify:{}:{}", i.id, i.tentativas)
        } else {
            format!("spotify-album:{}:{}:{}", i.id, g.len(), i.tentativas)
        }),
        faltam: if sozinho {
            Vec::new()
        } else {
            g.iter().map(|x| x.titulo.clone()).collect()
        },
    }
}

/// A pasta Downloads da pessoa.
pub fn pasta_downloads() -> Option<PathBuf> {
    dirs::download_dir()
}

/// O arquivo do Spotify (.zip, ou o .csv de uma playlist só) mais novo entre os da pasta, dos que mudaram depois de `desde` e não estão em `vistos`
/// (que recebe os olhados). Só abre o que parou de crescer: o navegador ainda pode estar gravando.
pub fn procurar_em(
    pasta: &Path,
    desde: std::time::SystemTime,
    vistos: &mut HashMap<PathBuf, (u64, bool)>,
) -> Option<PathBuf> {
    let mut novos: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for e in std::fs::read_dir(pasta).ok()?.flatten() {
        let p = e.path();
        let Ok(m) = e.metadata() else { continue };
        let serve = |x: &std::ffi::OsStr| x.eq_ignore_ascii_case("zip") || x.eq_ignore_ascii_case("csv");
        if !m.is_file() || !p.extension().is_some_and(serve) {
            continue;
        }
        let Ok(quando) = m.modified() else { continue };
        if quando < desde {
            continue;
        }
        match vistos.insert(p.clone(), (m.len(), false)) {
            Some((tam, true)) if tam == m.len() => {
                vistos.insert(p, (tam, true));
            }
            Some((tam, _)) if tam == m.len() => {
                vistos.insert(p.clone(), (tam, true));
                novos.push((quando, p));
            }
            _ => {}
        }
    }
    novos.sort();
    novos
        .into_iter()
        .rev()
        .map(|(_, p)| p)
        .find(|p| reconhecer(p).is_some())
}

#[cfg(test)]
mod testes;
