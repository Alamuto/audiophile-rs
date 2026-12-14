//! Scrobbling (Last.fm, ListenBrainz) e Discord numa linha de execução própria: a interface só manda
//! sinais ("começou esta faixa", "pausou", "contou como ouvida") e nunca espera a rede.
//!
//! Regras de scrobble (as do Last.fm, que o ListenBrainz também segue): faixa com 30 s ou mais, contada
//! depois da metade ou de 4 minutos. As escutas ficam no histórico do banco com o estado de cada
//! serviço; sem internet, esperam e vão depois, em lotes. O Last.fm recusa escutas com mais de 14 dias.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use core_meta::Escuta;
use core_meta::discord::{Atividade, Discord};
use core_model::Event;
use core_store::servicos::{ENVIADO, NAO_SE_APLICA, Pendente, Servico};
use tracing::{info, warn};

use crate::Motor;

/// A faixa que está tocando, com o que os serviços pedem.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FaixaTocando {
    pub caminho: String,
    pub titulo: String,
    /// Delimitado (`;a;;b;`) ou simples.
    pub artistas: String,
    pub artistas_album: String,
    pub album: String,
    pub duracao_s: f64,
    pub mb_gravacao: String,
    pub mb_lancamento: String,
}

impl FaixaTocando {
    fn escuta(&self, quando: i64) -> Escuta {
        Escuta {
            artista: core_meta::http::primeiro_artista(&self.artistas),
            titulo: self.titulo.clone(),
            album: self.album.clone(),
            artista_album: core_meta::http::primeiro_artista(&self.artistas_album),
            duracao_s: self.duracao_s.max(0.0) as u32,
            quando,
            mbid: self.mb_gravacao.clone(),
        }
    }
}

/// O que a interface conta.
#[derive(Debug, Clone)]
pub enum Sinal {
    /// Começou (ou voltou a tocar) esta faixa, nesta posição.
    Tocando {
        faixa: FaixaTocando,
        posicao_s: f64,
    },
    Pausado {
        posicao_s: f64,
    },
    Parou,
    /// Uma escuta entrou no histórico: hora de enviar.
    Ouvida,
    Amei {
        faixa: FaixaTocando,
        amada: bool,
    },
    /// Configuração ou credenciais mudaram.
    Reconfigurar,
}

/// Estado de um serviço, para a interface mostrar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EstadoServico {
    pub ligado: bool,
    pub ok: bool,
    pub mensagem: String,
    pub pendentes: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PainelServicos {
    pub lastfm: EstadoServico,
    pub listenbrainz: EstadoServico,
    pub discord: EstadoServico,
}

pub(crate) fn iniciar(motor: Motor, rx: Receiver<Sinal>) {
    std::thread::Builder::new()
        .name("servicos".into())
        .spawn(move || Trabalhador::novo(motor).rodar(rx))
        .expect("linha de execução dos serviços");
}

struct Espera {
    ate: Option<Instant>,
    passo: Duration,
}

impl Espera {
    fn nova() -> Self {
        Self {
            ate: None,
            passo: Duration::from_secs(60),
        }
    }
    fn pode(&self) -> bool {
        self.ate.is_none_or(|t| Instant::now() >= t)
    }
    fn falhou(&mut self) {
        self.ate = Some(Instant::now() + self.passo);
        self.passo = (self.passo * 2).min(Duration::from_secs(30 * 60));
    }
    fn deu_certo(&mut self) {
        self.ate = None;
        self.passo = Duration::from_secs(60);
    }
}

struct Trabalhador {
    motor: Motor,
    atual: Option<(FaixaTocando, f64, Instant, bool)>,
    discord: Option<Discord>,
    discord_tentativa: Option<Instant>,
    espera_lfm: Espera,
    espera_lb: Espera,
}

fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn escuta_de(p: &Pendente) -> Escuta {
    Escuta {
        artista: core_meta::http::primeiro_artista(&p.artistas),
        titulo: p.titulo.clone(),
        album: p.album.clone(),
        artista_album: core_meta::http::primeiro_artista(&p.artistas_album),
        duracao_s: (p.duracao_ms / 1000) as u32,
        quando: p.quando,
        mbid: p.mb_gravacao.clone(),
    }
}

impl Trabalhador {
    fn novo(motor: Motor) -> Self {
        Self {
            motor,
            atual: None,
            discord: None,
            discord_tentativa: None,
            espera_lfm: Espera::nova(),
            espera_lb: Espera::nova(),
        }
    }

    fn rodar(mut self, rx: Receiver<Sinal>) {
        self.reconfigurar();
        self.enviar_pendentes();
        loop {
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(s) => self.tratar(s),
                Err(RecvTimeoutError::Timeout) => {
                    self.enviar_pendentes();
                    self.manter_discord();
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(d) = self.discord.as_mut() {
            let _ = d.limpar();
        }
    }

    fn estado(&self, f: impl FnOnce(&mut PainelServicos)) {
        self.motor.mudar_painel(f);
    }

    fn avisar(&self, servico: &str, ok: bool, mensagem: impl Into<String>) {
        self.motor.avisar(Event::ServiceStatus {
            service: servico.into(),
            ok,
            message: mensagem.into(),
        });
    }

    fn tratar(&mut self, s: Sinal) {
        match s {
            Sinal::Tocando { faixa, posicao_s } => {
                let mesma = self.atual.as_ref().is_some_and(|(f, ..)| f.caminho == faixa.caminho);
                if !mesma {
                    self.tocando_agora(&faixa);
                }
                self.atual = Some((faixa, posicao_s, Instant::now(), false));
                self.mostrar_discord();
            }
            Sinal::Pausado { posicao_s } => {
                if let Some(a) = self.atual.as_mut() {
                    a.1 = posicao_s;
                    a.2 = Instant::now();
                    a.3 = true;
                }
                self.mostrar_discord();
            }
            Sinal::Parou => {
                self.atual = None;
                if let Some(d) = self.discord.as_mut() {
                    let _ = d.limpar();
                }
            }
            Sinal::Ouvida => {
                // a escuta acabou de entrar: tenta já, mesmo se a rede falhou há pouco
                self.espera_lfm.ate = None;
                self.espera_lb.ate = None;
                self.enviar_pendentes();
            }
            Sinal::Amei { faixa, amada } => self.amar(&faixa, amada),
            Sinal::Reconfigurar => {
                self.reconfigurar();
                self.espera_lfm.deu_certo();
                self.espera_lb.deu_certo();
                self.enviar_pendentes();
                self.mostrar_discord();
            }
        }
    }

    fn reconfigurar(&mut self) {
        let c = self.motor.config();
        let cred = self.motor.credenciais();
        let lfm_ok = c.lastfm.ligado && cred.chaves_lastfm().completas() && !cred.lastfm.sessao.is_empty();
        let lb_ok = c.listenbrainz.ligado && !cred.listenbrainz.token.is_empty();
        let pend_lfm = self
            .motor
            .com_banco(|b| b.contar_pendentes(Servico::Lastfm))
            .unwrap_or(0);
        let pend_lb = self
            .motor
            .com_banco(|b| b.contar_pendentes(Servico::ListenBrainz))
            .unwrap_or(0);
        self.estado(|p| {
            p.lastfm.ligado = lfm_ok;
            p.lastfm.pendentes = pend_lfm;
            if !lfm_ok {
                p.lastfm.ok = false;
                p.lastfm.mensagem = if c.lastfm.ligado {
                    "falta entrar".into()
                } else {
                    String::new()
                };
            }
            p.listenbrainz.ligado = lb_ok;
            p.listenbrainz.pendentes = pend_lb;
            if !lb_ok {
                p.listenbrainz.ok = false;
                p.listenbrainz.mensagem.clear();
            }
        });
        let id = c.discord.id_aplicativo.trim().to_owned();
        let quer = c.discord.ligado && !id.is_empty();
        match (&mut self.discord, quer) {
            (Some(d), true) if d.id() == id => {}
            (atual, true) => {
                if let Some(d) = atual.as_mut() {
                    let _ = d.limpar();
                }
                *atual = Some(Discord::novo(&id));
                self.discord_tentativa = None;
            }
            (atual, false) => {
                if let Some(d) = atual.as_mut() {
                    let _ = d.limpar();
                }
                *atual = None;
                self.estado(|p| p.discord = EstadoServico::default());
            }
        }
    }

    fn tocando_agora(&mut self, f: &FaixaTocando) {
        if f.duracao_s < 30.0 || f.titulo.is_empty() || f.artistas.is_empty() {
            return;
        }
        let e = f.escuta(agora_s());
        let c = self.motor.config();
        let cred = self.motor.credenciais();
        if c.lastfm.ligado && !cred.lastfm.sessao.is_empty() && self.espera_lfm.pode() {
            match core_meta::lastfm::tocando_agora(&cred.chaves_lastfm(), &cred.lastfm.sessao, &e) {
                Ok(()) => self.lfm_ok(),
                Err(err) => self.lfm_erro(&err),
            }
        }
        if c.listenbrainz.ligado
            && !cred.listenbrainz.token.is_empty()
            && self.espera_lb.pode()
            && let Err(err) = core_meta::listenbrainz::enviar(&cred.listenbrainz.token, "playing_now", &[e])
        {
            self.lb_erro(&err);
        }
    }

    fn lfm_ok(&mut self) {
        self.espera_lfm.deu_certo();
        let pend = self
            .motor
            .com_banco(|b| b.contar_pendentes(Servico::Lastfm))
            .unwrap_or(0);
        let mudou = !self.motor.painel().lastfm.ok;
        self.estado(|p| {
            p.lastfm.ok = true;
            p.lastfm.mensagem = "conectado".into();
            p.lastfm.pendentes = pend;
        });
        if mudou {
            self.avisar("lastfm", true, "conectado");
        }
    }

    fn lfm_erro(&mut self, e: &core_meta::lastfm::ErroLastfm) {
        let msg = if e.sessao_invalida() {
            i18n::tr_chave!("o acesso foi revogado no Last.fm: entre de novo").to_owned()
        } else if e.chave_invalida() {
            i18n::tr_chave!("a chave da API não vale: confira em last.fm/api/accounts").to_owned()
        } else {
            e.to_string()
        };
        warn!(erro = %msg, "Last.fm");
        if e.passageiro() {
            self.espera_lfm.falhou();
        } else if e.sessao_invalida() || e.chave_invalida() {
            // sem sessão válida não adianta insistir
            let _ = self.motor.mudar_credenciais(|c| c.lastfm.sessao.clear());
        }
        self.estado(|p| {
            p.lastfm.ok = false;
            p.lastfm.mensagem = msg.clone();
        });
        self.avisar("lastfm", false, msg);
    }

    fn lb_erro(&mut self, e: &core_meta::http::ErroRede) {
        warn!(erro = %e, "ListenBrainz");
        // 401 com o token válido: a conta MetaBrainz sem o e-mail confirmado (o ListenBrainz recusa as
        // escutas, mas aceita o token). As escutas ficam guardadas e vão quando o e-mail for confirmado.
        let email = matches!(e, core_meta::http::ErroRede::Status(401, t) if t.contains("email"));
        let msg = match e {
            core_meta::http::ErroRede::Status(401, _) if email => {
                i18n::tr_chave!("confirme o e-mail da sua conta MetaBrainz; até lá as escutas ficam guardadas aqui")
                    .to_owned()
            }
            core_meta::http::ErroRede::Status(401, _) => {
                i18n::tr_chave!("o token não vale mais: cole um novo").to_owned()
            }
            outro => outro.to_string(),
        };
        let repetida = self.motor.painel().listenbrainz.mensagem == msg;
        if e.passageiro() || email {
            self.espera_lb.falhou();
        }
        self.estado(|p| {
            p.listenbrainz.ok = false;
            p.listenbrainz.mensagem = msg.clone();
        });
        // o mesmo aviso uma vez só (o painel continua mostrando)
        if !repetida {
            self.avisar("listenbrainz", false, msg);
        }
    }

    fn enviar_pendentes(&mut self) {
        let c = self.motor.config();
        let cred = self.motor.credenciais();
        // Last.fm: lotes de 50, só dos últimos 14 dias
        if c.lastfm.ligado && !cred.lastfm.sessao.is_empty() && self.espera_lfm.pode() {
            let limite = agora_s() - 14 * 24 * 3600 + 3600;
            let _ = self.motor.com_banco(|b| b.vencer_pendentes(Servico::Lastfm, limite));
            loop {
                let lote = self
                    .motor
                    .com_banco(|b| b.pendentes(Servico::Lastfm, limite, 50))
                    .unwrap_or_default();
                if lote.is_empty() {
                    break;
                }
                let escutas: Vec<Escuta> = lote.iter().map(escuta_de).collect();
                let ids: Vec<i64> = lote.iter().map(|p| p.id).collect();
                match core_meta::lastfm::scrobble(&cred.chaves_lastfm(), &cred.lastfm.sessao, &escutas) {
                    Ok(aceitas) => {
                        info!(enviadas = ids.len(), aceitas, "scrobbles no Last.fm");
                        let _ = self
                            .motor
                            .com_banco(|b| b.marcar_enviadas(Servico::Lastfm, &ids, ENVIADO));
                        self.lfm_ok();
                    }
                    Err(e) if e.passageiro() || e.sessao_invalida() || e.chave_invalida() => {
                        self.lfm_erro(&e);
                        break;
                    }
                    Err(e) => {
                        // recusa por conteúdo (parâmetro inválido): não volta para a fila
                        warn!(erro = %e, "Last.fm recusou o lote");
                        let _ = self
                            .motor
                            .com_banco(|b| b.marcar_enviadas(Servico::Lastfm, &ids, NAO_SE_APLICA));
                    }
                }
            }
        }
        // ListenBrainz: até 100 por vez (o limite da API é 1000)
        if c.listenbrainz.ligado && !cred.listenbrainz.token.is_empty() && self.espera_lb.pode() {
            loop {
                let lote = self
                    .motor
                    .com_banco(|b| b.pendentes(Servico::ListenBrainz, 0, 100))
                    .unwrap_or_default();
                if lote.is_empty() {
                    break;
                }
                let escutas: Vec<Escuta> = lote.iter().map(escuta_de).collect();
                let ids: Vec<i64> = lote.iter().map(|p| p.id).collect();
                let tipo = if escutas.len() == 1 { "single" } else { "import" };
                match core_meta::listenbrainz::enviar(&cred.listenbrainz.token, tipo, &escutas) {
                    Ok(()) => {
                        info!(enviadas = ids.len(), "escutas no ListenBrainz");
                        let _ = self
                            .motor
                            .com_banco(|b| b.marcar_enviadas(Servico::ListenBrainz, &ids, ENVIADO));
                        self.espera_lb.deu_certo();
                        let pend = self
                            .motor
                            .com_banco(|b| b.contar_pendentes(Servico::ListenBrainz))
                            .unwrap_or(0);
                        self.estado(|p| {
                            p.listenbrainz.ok = true;
                            p.listenbrainz.mensagem = "conectado".into();
                            p.listenbrainz.pendentes = pend;
                        });
                    }
                    Err(e) if e.passageiro() => {
                        self.lb_erro(&e);
                        break;
                    }
                    Err(core_meta::http::ErroRede::Status(401, t)) => {
                        self.lb_erro(&core_meta::http::ErroRede::Status(401, t));
                        break;
                    }
                    Err(e) => {
                        warn!(erro = %e, "ListenBrainz recusou o lote");
                        let _ = self
                            .motor
                            .com_banco(|b| b.marcar_enviadas(Servico::ListenBrainz, &ids, NAO_SE_APLICA));
                    }
                }
            }
        }
    }

    fn amar(&mut self, f: &FaixaTocando, amada: bool) {
        let c = self.motor.config();
        let cred = self.motor.credenciais();
        let artista = core_meta::http::primeiro_artista(&f.artistas);
        if c.lastfm.ligado && !cred.lastfm.sessao.is_empty() && !artista.is_empty() {
            // desde 01/12/2026 o Last.fm só deixa as chaves sem Pro fazerem scrobble e "tocando agora";
            // "amei" (track.love) pode ser recusado: fica no log, sem derrubar o scrobble
            match core_meta::lastfm::amar(&cred.chaves_lastfm(), &cred.lastfm.sessao, &artista, &f.titulo, amada) {
                Ok(()) => self.lfm_ok(),
                Err(e) if e.passageiro() || e.sessao_invalida() => self.lfm_erro(&e),
                Err(e) => warn!(erro = %e, "Last.fm recusou o \"amei\" (a chave precisa de Pro)"),
            }
        }
        if c.listenbrainz.ligado
            && !cred.listenbrainz.token.is_empty()
            && !f.mb_gravacao.is_empty()
            && let Err(e) = core_meta::listenbrainz::amar(&cred.listenbrainz.token, &f.mb_gravacao, amada)
        {
            self.lb_erro(&e);
        }
    }

    fn atividade(&self) -> Option<Atividade> {
        let (f, pos, desde, pausado) = self.atual.as_ref()?;
        let agora_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let andou = if *pausado { 0.0 } else { desde.elapsed().as_secs_f64() };
        let inicio = agora_ms - ((pos + andou) * 1000.0) as i64;
        Some(Atividade {
            titulo: f.titulo.clone(),
            artista: core_meta::http::primeiro_artista(&f.artistas),
            album: f.album.clone(),
            inicio_ms: (f.duracao_s > 0.0).then_some(inicio),
            fim_ms: (f.duracao_s > 0.0).then_some(inicio + (f.duracao_s * 1000.0) as i64),
            capa_url: core_meta::musicbrainz::e_mbid(&f.mb_lancamento)
                .then(|| format!("https://coverartarchive.org/release/{}/front-250", f.mb_lancamento)),
            pausado: *pausado,
        })
    }

    fn mostrar_discord(&mut self) {
        let Some(a) = self.atividade() else { return };
        let Some(d) = self.discord.as_mut() else { return };
        let antes = d.conectado();
        self.discord_tentativa = Some(Instant::now());
        match d.mostrar(&a) {
            Ok(()) => {
                if !antes {
                    info!("Discord conectado");
                    self.avisar("discord", true, "mostrando o que está tocando");
                }
                self.estado(|p| {
                    p.discord = EstadoServico {
                        ligado: true,
                        ok: true,
                        mensagem: "mostrando o que está tocando".into(),
                        pendentes: 0,
                    }
                });
            }
            Err(e) => {
                let msg = e.to_string();
                self.estado(|p| {
                    p.discord = EstadoServico {
                        ligado: true,
                        ok: false,
                        mensagem: msg,
                        pendentes: 0,
                    }
                });
            }
        }
    }

    /// O Discord pode abrir depois do programa: tenta de novo a cada meio minuto enquanto toca.
    fn manter_discord(&mut self) {
        let falta = self.discord.as_ref().is_some_and(|d| !d.conectado());
        let hora = self
            .discord_tentativa
            .is_none_or(|t| t.elapsed() > Duration::from_secs(30));
        if falta && hora && self.atual.is_some() {
            self.mostrar_discord();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn espera_cresce_e_volta() {
        let mut e = Espera::nova();
        assert!(e.pode());
        e.falhou();
        assert!(!e.pode());
        assert_eq!(e.passo, Duration::from_secs(120));
        for _ in 0..10 {
            e.falhou();
        }
        assert_eq!(e.passo, Duration::from_secs(1800));
        e.deu_certo();
        assert!(e.pode());
    }

    #[test]
    fn escuta_usa_o_primeiro_artista() {
        let f = FaixaTocando {
            titulo: "T".into(),
            artistas: ";A;;B;".into(),
            artistas_album: ";A;".into(),
            duracao_s: 201.7,
            ..Default::default()
        };
        let e = f.escuta(5);
        assert_eq!(e.artista, "A");
        assert_eq!(e.duracao_s, 201);
    }
}
