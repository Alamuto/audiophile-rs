//! Downloads em segundo plano (só no computador, R-D14): letras que faltam (LRCLIB), dados dos
//! lançamentos pelo ID do MusicBrainz e capas que faltam (Cover Art Archive), foto e resumo dos
//! artistas (MusicBrainz → Wikidata → Commons e Wikipédia).
//!
//! Devagar e com educação: um item por vez, no ritmo de cada serviço; o que a pessoa está vendo
//! (a faixa tocando, o artista aberto) passa na frente. Sem internet, espera alguns minutos. Nada vai
//! para os arquivos: tudo fica no banco e na pasta de dados.

use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use core_meta::http::ErroRede;
use core_model::Event;
use core_store::servicos::{ArtistaInfo, FaixaSemLetra, LancamentoMb, LetraGuardada};
use tracing::{debug, info, warn};

use crate::Motor;
use crate::imagens::Disco;

/// Pedido com prioridade (o que está na tela).
#[derive(Debug, Clone)]
pub enum Pedido {
    Letra(FaixaSemLetra),
    /// Procura mesmo que já haja uma guardada. A de antes só sai se vier outra.
    LetraDeNovo(FaixaSemLetra),
    /// O tempo das palavras para a letra por linha que a faixa já tem.
    Palavras(FaixaSemLetra),
    Artista(String),
    /// Entraram ou mudaram músicas: há o que procurar.
    ColecaoMudou,
    /// Configuração mudou: recomeça a fila.
    Acordar,
}

use crate::letras::DE_NOVO_S as DE_NOVO;

/// O tempo das palavras de quem já tem letra é o menos urgente: uma faixa por vez, com esta folga.
const FOLGA_PALAVRAS: Duration = Duration::from_secs(20);

/// "pt" e "pt-BR" são o mesmo idioma para o resumo da Wikipédia.
fn mesmo_idioma(a: &str, b: &str) -> bool {
    let base = |s: &str| s.split(['-', '_']).next().unwrap_or(s).to_ascii_lowercase();
    base(a) == base(b)
}

/// Nomes que não são de um artista.
const NAO_ARTISTAS: &[&str] = &[
    "variousartists",
    "variosartistas",
    "va",
    "unknown",
    "unknownartist",
    "desconhecido",
    "artistadesconhecido",
    "soundtrack",
    "trilhasonora",
];

pub(crate) fn iniciar(motor: Motor, rx: Receiver<Pedido>) {
    std::thread::Builder::new()
        .name("fundo".into())
        .spawn(move || Fundo::novo(motor).rodar(rx))
        .expect("linha de execução dos downloads");
}

use crate::letras::agora_s;

/// Nome de arquivo estável para a foto de um artista.
pub fn arquivo_do_artista(chave: &str) -> String {
    // FNV-1a: curto, estável entre versões, sem dependência
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in chave.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let curto: String = chave.chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect();
    format!("{curto}-{h:016x}.jpg")
}

pub use core_model::chaves::artista as chave_do_artista;

struct Fundo {
    motor: Motor,
    letras: VecDeque<FaixaSemLetra>,
    /// letras por linha que podem ganhar o tempo das palavras
    palavras: VecDeque<FaixaSemLetra>,
    lancamentos: VecDeque<String>,
    artistas: VecDeque<String>,
    /// álbuns cuja capa as faixas não decidem
    discos: VecDeque<Disco>,
    /// montar essa fila custa uma leitura da coleção: não de novo antes disto
    capas_ate: Option<Instant>,
    /// já tentados nesta sessão (para a fila do banco não devolver o mesmo)
    vistos: HashSet<String>,
    /// sem internet: tudo para
    pausa_ate: Option<Instant>,
    /// um serviço recusando (503, 429): só o que depende dele para; [LRCLIB, MusicBrainz]
    pausa_servico: [Option<(Instant, Duration)>; 2],
    vez: u8,
    /// fila acabou nesta rodada: não consulta o banco de novo tão cedo
    vazio_ate: Option<Instant>,
}

enum Resultado {
    Feito,
    /// Feito, e o próximo pode esperar.
    SemPressa,
    Nada,
    SemRede(ErroRede),
}

const LRCLIB: usize = 0;
const MB: usize = 1;

impl Fundo {
    fn novo(motor: Motor) -> Self {
        Self {
            motor,
            letras: VecDeque::new(),
            palavras: VecDeque::new(),
            lancamentos: VecDeque::new(),
            artistas: VecDeque::new(),
            discos: VecDeque::new(),
            capas_ate: None,
            vistos: HashSet::new(),
            pausa_ate: None,
            pausa_servico: [None, None],
            vez: 0,
            vazio_ate: None,
        }
    }

    fn rodar(mut self, rx: Receiver<Pedido>) {
        // deixa a interface abrir primeiro
        std::thread::sleep(Duration::from_secs(8));
        self.completar_miniaturas();
        loop {
            // pedidos da tela passam na frente
            while let Ok(p) = rx.try_recv() {
                self.atender(p);
            }
            let pausado = self.pausa_ate.is_some_and(|t| Instant::now() < t);
            let vazio = self.vazio_ate.is_some_and(|t| Instant::now() < t);
            let espera = if pausado || vazio {
                Duration::from_secs(60)
            } else {
                match self.um_passo() {
                    Resultado::Feito => Duration::ZERO,
                    Resultado::SemPressa => FOLGA_PALAVRAS,
                    Resultado::Nada => {
                        self.vazio_ate = Some(Instant::now() + Duration::from_secs(15 * 60));
                        Duration::from_secs(60)
                    }
                    Resultado::SemRede(e) => {
                        if let ErroRede::Status(..) = e {
                            // o serviço está recusando: o outro continua
                            Duration::from_secs(2)
                        } else {
                            warn!(erro = %e, "downloads em segundo plano: sem conexão, tento daqui a 5 min");
                            self.pausa_ate = Some(Instant::now() + Duration::from_secs(5 * 60));
                            Duration::from_secs(60)
                        }
                    }
                }
            };
            if espera.is_zero() {
                continue;
            }
            match rx.recv_timeout(espera) {
                Ok(p) => self.atender(p),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// Fotos baixadas antes das miniaturas existirem (ou cujas miniaturas sumiram).
    fn completar_miniaturas(&self) {
        let dir = self.motor.locais().artistas();
        let minis = self.motor.com_banco(|b| b.minis_dos_artistas()).unwrap_or_default();
        for a in self.motor.com_banco(|b| b.artistas_info()).unwrap_or_default() {
            if a.imagem.is_empty() {
                continue;
            }
            let f = dir.join(&a.imagem);
            if f.exists()
                && !core_library::capas::miniatura_foto(&f).exists()
                && core_library::capas::derivar_foto(&f).is_ok()
            {
                // a tela pode ter guardado "não existe": relê
                self.motor.avisar(Event::ArtistInfoFound { key: a.chave.clone() });
            }
            self.motor.acertar_mini_de(&a.chave, &a.imagem, minis.get(&a.chave));
        }
    }

    fn atender(&mut self, p: Pedido) {
        let c = self.motor.config().servicos.clone();
        match p {
            Pedido::Letra(f) if c.baixar_letras => {
                // o pedido da tela tenta mesmo depois de uma falha de rede
                if let Resultado::SemRede(e) = self.letra(&f) {
                    debug!(erro = %e, "letra da faixa tocando");
                }
            }
            Pedido::LetraDeNovo(f) => {
                if let Resultado::SemRede(e) = self.procurar_letra(&f, true) {
                    self.motor.avisar(Event::Problem {
                        message: i18n::trf!("Não deu para procurar a letra: {e}", e = e),
                    });
                    self.motor.avisar(Event::LyricsFound { path: f.caminho });
                }
            }
            Pedido::Palavras(f) if c.baixar_letras => {
                if let Err(e) = self.motor.procurar_palavras(&f, false) {
                    debug!(erro = %e, "o tempo das palavras da faixa tocando");
                }
            }
            Pedido::Artista(nome) if c.imagens_de_artistas => {
                let _ = self.artista(&nome);
            }
            Pedido::ColecaoMudou => {
                self.vazio_ate = None;
                self.capas_ate = None;
            }
            Pedido::Acordar => {
                self.capas_ate = None;
                self.pausa_ate = None;
                self.pausa_servico = [None, None];
                self.vazio_ate = None;
            }
            _ => {}
        }
    }

    /// Um item do trabalho de fundo, revezando entre letras, lançamentos, artistas e capas.
    fn um_passo(&mut self) -> Resultado {
        let c = self.motor.config().servicos.clone();
        let mut algum_pausado = false;
        for _ in 0..4 {
            self.vez = (self.vez + 1) % 4;
            let servico = if self.vez == 0 { LRCLIB } else { MB };
            if self.pausa_servico[servico].is_some_and(|(t, _)| Instant::now() < t) {
                algum_pausado = true;
                continue;
            }
            let r = match self.vez {
                0 if c.baixar_letras => self.proxima_letra(),
                // o mesmo serviço, um pedido por segundo: um álbum sem capa é mais urgente que a data de um lançamento
                1 if (c.metadados_musicbrainz || c.baixar_capas) && self.discos.is_empty() => self.proximo_lancamento(),
                2 if c.imagens_de_artistas => self.proximo_artista(),
                3 => self.proxima_capa(c.baixar_capas),
                _ => None,
            };
            match r {
                Some(Resultado::SemRede(ErroRede::Status(cod, t))) => {
                    self.recusou(servico, cod);
                    return Resultado::SemRede(ErroRede::Status(cod, t));
                }
                Some(r) => {
                    if !matches!(r, Resultado::SemRede(_)) {
                        // voltou a responder: a próxima recusa começa a contar do zero
                        if let Some((t, _)) = self.pausa_servico[servico]
                            && Instant::now() >= t
                        {
                            self.pausa_servico[servico] = None;
                        }
                    }
                    return r;
                }
                None => {}
            }
        }
        if algum_pausado {
            // a fila não acabou: só está esperando um serviço
            return Resultado::SemRede(ErroRede::Status(0, String::new()));
        }
        if c.baixar_letras {
            return self.proximas_palavras();
        }
        Resultado::Nada
    }

    /// O serviço recusou: descansa dele, cada vez mais.
    fn recusou(&mut self, servico: usize, cod: u16) {
        let passo = self.pausa_servico[servico]
            .map_or(Duration::from_secs(60), |(_, p)| (p * 2).min(Duration::from_secs(3600)));
        warn!(
            servico = if servico == LRCLIB { "LRCLIB" } else { "MusicBrainz" },
            status = cod,
            espera_s = passo.as_secs(),
            "serviço recusando; os outros continuam"
        );
        self.pausa_servico[servico] = Some((Instant::now() + passo, passo));
    }

    /// Com o resto em dia: o tempo das palavras das letras por linha, das mais tocadas para as menos.
    fn proximas_palavras(&mut self) -> Resultado {
        if self.palavras.is_empty() {
            let v = self
                .motor
                .com_banco(|b| b.faixas_sem_palavras(agora_s() - DE_NOVO, 200))
                .unwrap_or_default();
            self.palavras = v.into();
        }
        let Some(f) = self.palavras.pop_front() else {
            return Resultado::Nada;
        };
        use crate::letras::Resultado as R;
        match self.motor.procurar_palavras(&f, false) {
            // sem letra por linha, ou já com as palavras: nada saiu do computador
            Ok(R::JaTinha) => Resultado::Feito,
            Ok(R::Nada)
                if !self
                    .motor
                    .letra_da_faixa(&f.caminho)
                    .is_some_and(|l| l.0.sincronizada()) =>
            {
                Resultado::Feito
            }
            Ok(_) => Resultado::SemPressa,
            Err(ErroRede::Status(cod, t)) => {
                self.recusou(LRCLIB, cod);
                Resultado::SemRede(ErroRede::Status(cod, t))
            }
            Err(e) => Resultado::SemRede(e),
        }
    }

    fn proxima_letra(&mut self) -> Option<Resultado> {
        if self.letras.is_empty() {
            let antes = agora_s() - DE_NOVO;
            let v = self.motor.com_banco(|b| b.faixas_sem_letra(antes, 200)).ok()?;
            self.letras = v.into_iter().filter(|f| !self.vistos.contains(&f.caminho)).collect();
        }
        let f = self.letras.pop_front()?;
        self.vistos.insert(f.caminho.clone());
        Some(self.letra(&f))
    }

    fn letra(&mut self, f: &FaixaSemLetra) -> Resultado {
        // o `.lrc` ao lado vence sempre; não baixa se já existe
        if core_meta::letras::arquivo_lrc(Path::new(&f.caminho)).exists() {
            return Resultado::Feito;
        }
        if let Ok(Some(g)) = self.motor.com_banco(|b| b.letra_online(&f.caminho))
            && (g.achou || g.quando > agora_s() - DE_NOVO)
        {
            return Resultado::Feito;
        }
        self.procurar_letra(f, false)
    }

    fn procurar_letra(&mut self, f: &FaixaSemLetra, de_novo: bool) -> Resultado {
        let dur = (f.duracao_ms / 1000) as u32;
        match core_meta::lrclib::buscar(&f.artistas, &f.titulo, &f.album, dur) {
            Ok(achada) => {
                let mut l = achada.unwrap_or_default();
                let (palavras, depois) = (l.palavras.take(), l.palavras_depois);
                // o LRCLIB não tem: os plugins de letra da pessoa tentam
                if l.vazia()
                    && !l.instrumental
                    && let Some(t) = self
                        .motor
                        .plugins()
                        .letra(Path::new(&f.caminho), &AtomicBool::new(false))
                {
                    match core_meta::letras::interpretar(&t) {
                        Some(x) if x.sincronizada() => l.sincronizada = Some(t),
                        _ => l.simples = Some(t),
                    }
                }
                let achou = !l.vazia();
                let g = LetraGuardada {
                    sincronizada: l.sincronizada,
                    simples: l.simples,
                    instrumental: l.instrumental,
                    achou,
                    quando: agora_s(),
                };
                let guardar = achou
                    || !de_novo
                    || !matches!(self.motor.com_banco(|b| b.letra_online(&f.caminho)), Ok(Some(v)) if v.achou);
                if guardar {
                    let _ = self.motor.com_banco(|b| b.gravar_letra_online(&f.caminho, &g));
                    if g.sincronizada.is_some() {
                        self.motor.guardar_palavras(&f.caminho, palavras, depois);
                    }
                }
                if achou {
                    debug!(faixa = %f.caminho, "letra baixada");
                }
                // avisa mesmo sem letra: a tela sai do "procurando"
                self.motor.avisar(Event::LyricsFound {
                    path: f.caminho.clone(),
                });
                Resultado::Feito
            }
            Err(e) if e.passageiro() => Resultado::SemRede(e),
            Err(e) => {
                debug!(erro = %e, faixa = %f.caminho, "LRCLIB");
                Resultado::Feito
            }
        }
    }

    /// A capa oficial do próximo álbum que precisa dela. A comparação das imagens é feita mesmo sem baixar nada.
    fn proxima_capa(&mut self, baixar: bool) -> Option<Resultado> {
        if self.discos.is_empty() {
            if self.capas_ate.is_some_and(|t| Instant::now() < t) {
                return None;
            }
            self.capas_ate = Some(Instant::now() + Duration::from_secs(15 * 60));
            if self.motor.ler_assinaturas().unwrap_or(0) > 0 {
                self.motor.avisar(Event::CoversChanged { tracks: 1 });
            }
            if !baixar {
                return None;
            }
            let v = self.motor.discos_sem_capa_certa(agora_s() - DE_NOVO).ok()?;
            let novo = |d: &Disco| !self.vistos.contains(&format!("capa:{}", d.chave));
            self.discos = v.into_iter().filter(novo).collect();
        }
        if !baixar {
            self.discos.clear();
            return None;
        }
        let d = self.discos.pop_front()?;
        match self.motor.buscar_capa_oficial(&d) {
            Ok(achou) => {
                self.vistos.insert(format!("capa:{}", d.chave));
                debug!(album = %d.titulo, achou, "capa oficial");
                if achou {
                    self.motor.avisar(Event::CoversChanged {
                        tracks: d.ids.len() as u64,
                    });
                }
                Some(Resultado::Feito)
            }
            Err(e) if e.passageiro() => {
                self.discos.push_front(d);
                Some(Resultado::SemRede(e))
            }
            Err(e) => {
                debug!(erro = %e, album = %d.titulo, "capa oficial");
                self.vistos.insert(format!("capa:{}", d.chave));
                Some(Resultado::Feito)
            }
        }
    }

    fn proximo_lancamento(&mut self) -> Option<Resultado> {
        if self.lancamentos.is_empty() {
            let antes = agora_s() - DE_NOVO;
            let v = self.motor.com_banco(|b| b.lancamentos_pendentes(antes, 100)).ok()?;
            self.lancamentos = v.into_iter().filter(|m| !self.vistos.contains(m)).collect();
        }
        let m = self.lancamentos.pop_front()?;
        self.vistos.insert(m.clone());
        Some(self.lancamento(&m))
    }

    fn lancamento(&mut self, mbid: &str) -> Resultado {
        let l = match core_meta::musicbrainz::lancamento(mbid) {
            Ok(l) => l,
            Err(e) if e.passageiro() => return Resultado::SemRede(e),
            Err(e) => {
                debug!(erro = %e, mbid, "MusicBrainz");
                None
            }
        };
        let g = match &l {
            Some(l) => LancamentoMb {
                mbid: mbid.to_owned(),
                titulo: l.titulo.clone(),
                data: l.data.clone(),
                tipo: l.tipo.clone(),
                tipos_secundarios: l.tipos_secundarios.join(", "),
                gravadora: l.gravadora.clone(),
                pais: l.pais.clone(),
                generos: if l.generos.is_empty() {
                    String::new()
                } else {
                    format!(";{};", l.generos.join(";;"))
                },
                grupo: l.grupo.clone(),
                tem_capa: l.tem_capa,
                achou: true,
                quando: agora_s(),
            },
            None => LancamentoMb {
                mbid: mbid.to_owned(),
                achou: false,
                quando: agora_s(),
                ..Default::default()
            },
        };
        let _ = self.motor.com_banco(|b| b.gravar_lancamento_mb(&g));
        if g.tem_capa && self.motor.config().servicos.baixar_capas {
            let faltam = self.motor.com_banco(|b| b.sem_capa_do_lancamento(mbid)).unwrap_or(0);
            if faltam > 0 {
                match core_meta::musicbrainz::capa_frente(mbid) {
                    Ok(Some(bytes)) => match core_library::capas::guardar(&self.motor.locais().capas(), &bytes) {
                        Ok(capa) => {
                            let n = self
                                .motor
                                .com_banco(|b| b.definir_capa_online(mbid, &capa))
                                .unwrap_or(0);
                            info!(mbid, faixas = n, "capa baixada do Cover Art Archive");
                            self.motor.avisar(Event::CoversChanged { tracks: n as u64 });
                        }
                        Err(e) => warn!(erro = %e, mbid, "capa baixada não abriu"),
                    },
                    Ok(None) => {}
                    Err(e) if e.passageiro() => return Resultado::SemRede(e),
                    Err(e) => debug!(erro = %e, mbid, "Cover Art Archive"),
                }
            }
        }
        Resultado::Feito
    }

    fn proximo_artista(&mut self) -> Option<Resultado> {
        if self.artistas.is_empty() {
            let conhecidos: HashSet<String> = self
                .motor
                .com_banco(|b| b.artistas_info())
                .ok()?
                .into_iter()
                .filter(|a| a.achou || a.quando > agora_s() - DE_NOVO)
                .map(|a| a.chave)
                .collect();
            let nomes = self.motor.com_banco(|b| b.nomes_de_artistas()).ok()?;
            self.artistas = nomes
                .into_iter()
                .map(|(n, _)| n)
                .filter(|n| {
                    let k = chave_do_artista(n);
                    !k.is_empty()
                        && !NAO_ARTISTAS.contains(&k.as_str())
                        && !conhecidos.contains(&k)
                        && !self.vistos.contains(&format!("artista:{k}"))
                })
                .take(100)
                .collect();
        }
        let n = self.artistas.pop_front()?;
        Some(self.artista(&n))
    }

    fn artista(&mut self, nome: &str) -> Resultado {
        let chave = chave_do_artista(nome);
        if chave.is_empty() || NAO_ARTISTAS.contains(&chave.as_str()) {
            return Resultado::Nada;
        }
        self.vistos.insert(format!("artista:{chave}"));
        let idioma = self.motor.config().interface.idioma.clone();
        if let Ok(Some(a)) = self.motor.com_banco(|b| b.artista_info(&chave))
            && if a.achou {
                // o resumo noutro idioma (a interface mudou) é buscado de novo, no máximo uma vez por dia
                a.bio.is_empty() || mesmo_idioma(&a.bio_idioma, &idioma) || a.quando > agora_s() - 24 * 3600
            } else {
                a.quando > agora_s() - DE_NOVO
            }
        {
            return Resultado::Feito;
        }
        let mut info = ArtistaInfo {
            chave: chave.clone(),
            nome: nome.to_owned(),
            achou: false,
            quando: agora_s(),
            ..Default::default()
        };
        let r = (|| -> Result<(), ErroRede> {
            let Some(achado) = core_meta::musicbrainz::buscar_artista(nome)? else {
                return Ok(());
            };
            let det = core_meta::musicbrainz::artista(&achado.mbid)?.unwrap_or(achado);
            info.mbid = det.mbid.clone();
            info.tipo = det.tipo.clone();
            info.pais = det.pais.clone();
            info.achou = true;
            let Some(q) = det.wikidata.clone() else { return Ok(()) };
            info.wikidata = q.clone();
            let Some(ent) = core_meta::wikidata::entidade(&q)? else {
                return Ok(());
            };
            if let Some(arq) = &ent.imagem
                && let Some(bytes) = core_meta::wikidata::baixar_imagem(arq, 600)?
            {
                let nome_arq = arquivo_do_artista(&chave);
                let dir = self.motor.locais().artistas();
                if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(dir.join(&nome_arq), &bytes).is_ok() {
                    if let Err(e) = core_library::capas::derivar_foto(&dir.join(&nome_arq)) {
                        debug!(erro = %e, artista = nome, "miniatura da foto");
                    }
                    info.imagem = nome_arq;
                    info.imagem_credito = arq.clone();
                }
            }
            // retorno R9, item 13: o idioma da interface primeiro (antes era sempre o português)
            for (idioma, t) in ent.ordem_resumo(&self.motor.config().interface.idioma) {
                if let Some(r) = core_meta::wikidata::resumo(&idioma, &t)? {
                    info.bio = r.texto;
                    info.bio_url = r.url;
                    info.bio_idioma = r.idioma;
                    break;
                }
            }
            Ok(())
        })();
        match r {
            Err(e) if e.passageiro() => Resultado::SemRede(e),
            outro => {
                if let Err(e) = outro {
                    debug!(erro = %e, artista = nome, "dados do artista");
                }
                let _ = self.motor.com_banco(|b| b.gravar_artista_info(&info));
                if info.achou {
                    debug!(artista = nome, foto = !info.imagem.is_empty(), "artista");
                    self.motor.acertar_mini(&chave);
                    self.motor.avisar(Event::ArtistInfoFound { key: chave });
                }
                Resultado::Feito
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chaves_e_arquivos() {
        assert_eq!(chave_do_artista("Sigur Rós"), "sigurros");
        assert_eq!(chave_do_artista("Various Artists"), "variousartists");
        let a = arquivo_do_artista("sigurros");
        assert!(a.starts_with("sigurros-") && a.ends_with(".jpg"));
        assert_eq!(a, arquivo_do_artista("sigurros"), "estável");
        assert_ne!(a, arquivo_do_artista("sigurrós"));
    }
}
