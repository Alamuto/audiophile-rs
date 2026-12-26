//! Descobrir (R7.5): um feed vertical de prévias da sua coleção, uma faixa por vez, começando no trecho
//! mais forte (o "clímax" de `core_audio::onda`). As prévias usam o player de verdade: a fila de antes
//! fica guardada e volta (pausada, no mesmo ponto) quando você sai, a menos que escolha "Tocar inteira".
//! "Salvar" põe a faixa na playlist "Salvos" (criada na primeira vez, sincroniza com o celular).

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use core_audio::fila::Item;
use core_audio::onda::Onda;
use core_audio::player::Estado;
use gpui_kit::{Context, Window};

use crate::app::{Acao, Casca, Tela};

/// Quanto dura uma prévia antes de passar para a próxima.
pub const PREVIA: Duration = Duration::from_secs(30);
/// Nome da playlist das faixas salvas no Descobrir.
pub const SALVOS: &str = tr_chave!("Salvos");

/// Lê a onda (do cache, ou analisando o arquivo inteiro): fora da linha da interface.
pub fn ler_onda(cache: &Path, caminho: &Path) -> Option<Onda> {
    core_audio::onda::obter(cache, caminho, &AtomicBool::new(false)).ok()
}

/// Onde a prévia começa: no clímax, ou a 30% da música sem a onda.
pub fn inicio_da_previa(onda: Option<&Onda>, duracao_s: f64) -> f64 {
    onda.map_or(duracao_s * 0.3, |o| o.climax)
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoDescobrir {
    Proxima,
    Anterior,
    /// "Para você" (None) ou um gênero.
    Genero(Option<String>),
    Salvar,
    /// Toca a faixa inteira (o álbum a partir dela) e sai do modo prévia.
    TocarInteira,
    AbrirAlbum,
    /// Pausa ou volta a prévia.
    Alternar,
}

#[derive(Default)]
pub struct Descobrir {
    pub feed: Vec<usize>,
    /// As faixas já salvas (caminhos).
    pub salvas: HashSet<String>,
    pub i: usize,
    pub genero: Option<String>,
    pub generos: Vec<String>,
    /// as prévias estão no player
    pub ativo: bool,
    pub inicio: Option<Instant>,
    /// a fila de antes: itens, posição e segundos
    guardada: Option<(Vec<Item>, Option<usize>, f64)>,
    pub ondas: HashMap<String, Option<Arc<Onda>>>,
    semente: u64,
    vistas: HashSet<i64>,
    /// para a mola da troca de cartão (+1 desceu, -1 subiu)
    pub direcao: f32,
    /// última troca pela roda do mouse (uma por gesto)
    pub giro: Option<Instant>,
}

impl Casca {
    /// Chamada a cada quadro: entra e sai do modo prévia conforme a tela, e avança a prévia vencida.
    pub fn seguir_descobrir(&mut self, cx: &mut Context<Self>) {
        let na_tela = self.tela == Tela::Descobrir;
        if na_tela && !self.descobrir.ativo && self.colecao.is_some() {
            self.entrar_descobrir(cx);
        } else if !na_tela && self.descobrir.ativo {
            self.sair_descobrir(true);
        } else if na_tela
            && self.descobrir.ativo
            && self.inst.estado == Estado::Tocando
            && self.descobrir.inicio.is_some_and(|t| t.elapsed() >= PREVIA)
        {
            self.passo_descobrir(1, cx);
        }
    }

    fn entrar_descobrir(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.colecao.clone() else { return };
        let ocultas = self.ids_ocultos(&c);
        let d = &mut self.descobrir;
        if d.generos.is_empty() {
            d.generos = core_library::descobrir::generos_do_feed(&c, 6)
                .into_iter()
                .take(12)
                .collect();
        }
        if d.feed.is_empty() {
            d.semente = crate::telas::playlists::agora_s() as u64;
            let pular: HashSet<i64> = d.vistas.union(&ocultas).copied().collect();
            d.feed = core_library::descobrir::feed(&c, d.genero.as_deref(), d.semente, 60, &pular);
            d.i = 0;
        }
        if self.descobrir.feed.is_empty() {
            return;
        }
        self.ler_salvas();
        let (itens, pos) = self.player.fila();
        self.descobrir.guardada = Some((itens, pos, self.inst.posicao));
        self.descobrir.ativo = true;
        self.tocar_previa(cx);
    }

    /// Sai do modo prévia; com `devolver`, a fila de antes volta pausada onde estava.
    pub fn sair_descobrir(&mut self, devolver: bool) {
        self.descobrir.ativo = false;
        self.descobrir.inicio = None;
        let g = self.descobrir.guardada.take();
        if devolver {
            self.player.pausar();
            if let Some((itens, pos, s)) = g
                && !itens.is_empty()
            {
                self.player.preparar(itens, pos.unwrap_or(0), s);
                self.pos_ref = (s, Instant::now());
            }
        }
    }

    pub fn faixa_descobrir(&self) -> Option<usize> {
        self.descobrir.feed.get(self.descobrir.i).copied()
    }

    /// Toca a prévia do cartão atual a partir do clímax (analisa antes, se precisar) e prepara as próximas.
    fn tocar_previa(&mut self, cx: &mut Context<Self>) {
        let Some(fi) = self.faixa_descobrir() else { return };
        let Some(c) = self.colecao.clone() else { return };
        let f = &c.faixas[fi];
        self.descobrir.vistas.insert(f.id);
        let itens = self.itens_de_ids(&[f.id]);
        let caminho = f.caminho.clone();
        let id = f.id;
        // as duas próximas já vão sendo analisadas
        let seguintes: Vec<String> = self
            .descobrir
            .feed
            .iter()
            .skip(self.descobrir.i + 1)
            .take(2)
            .map(|&i| c.faixas[i].caminho.clone())
            .collect();
        for s in seguintes {
            self.pedir_onda_descobrir(s, None, cx);
        }
        match self.descobrir.ondas.get(&caminho).cloned().flatten() {
            Some(o) => self.comecar_previa(itens, o.climax),
            None => {
                let reserva = inicio_da_previa(None, f.duracao_ms as f64 / 1000.0);
                self.pedir_onda_descobrir(caminho, Some((id, itens, reserva)), cx);
            }
        }
    }

    fn comecar_previa(&mut self, itens: Vec<Item>, s: f64) {
        if itens.is_empty() {
            return;
        }
        self.player.preparar(itens, 0, s);
        self.player.tocar();
        self.pos_ref = (s, Instant::now());
        self.descobrir.inicio = Some(Instant::now());
    }

    /// Analisa a onda de `caminho` fora da linha da interface; com `tocar`, começa a prévia quando chegar
    /// (ou no ponto de reserva, se a análise falhar), se o cartão ainda for o mesmo.
    fn pedir_onda_descobrir(&mut self, caminho: String, tocar: Option<(i64, Vec<Item>, f64)>, cx: &mut Context<Self>) {
        if self.descobrir.ondas.contains_key(&caminho) && tocar.is_none() {
            return;
        }
        self.descobrir.ondas.entry(caminho.clone()).or_insert(None);
        let cache = self.motor.locais().dados.join("ondas");
        cx.tarefa(async move |this, cx| {
            let c2 = caminho.clone();
            let o = cx
                .background_executor()
                .rodar(async move { ler_onda(&cache, Path::new(&c2)) })
                .await
                .map(Arc::new);
            let _ = this.update(cx, |me, cx| {
                me.descobrir.ondas.insert(caminho, o.clone());
                if let Some((id, itens, reserva)) = tocar
                    && me.descobrir.ativo
                    && me
                        .faixa_descobrir()
                        .and_then(|fi| me.colecao.as_ref().map(|c| c.faixas[fi].id))
                        == Some(id)
                {
                    me.comecar_previa(itens, o.map_or(reserva, |o| o.climax));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn passo_descobrir(&mut self, passo: i32, cx: &mut Context<Self>) {
        let n = self.descobrir.feed.len();
        if n == 0 {
            return;
        }
        let novo = (self.descobrir.i as i64 + i64::from(passo)).clamp(0, n as i64 - 1) as usize;
        if novo == self.descobrir.i {
            if passo > 0 {
                self.avisar(tr!("Fim do feed: escolha outro gênero para continuar"), false);
                self.descobrir.inicio = None;
            }
            return;
        }
        self.descobrir.i = novo;
        self.descobrir.direcao = passo.signum() as f32;
        if let Some(m) = self.molas.get_mut("desc_troca") {
            m.pos = 0.0;
            m.vel = 0.0;
        }
        self.alvo("desc_troca", "snappy", 1.0);
        self.tocar_previa(cx);
    }

    pub fn executar_descobrir(&mut self, a: &AcaoDescobrir, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoDescobrir::Proxima => self.passo_descobrir(1, cx),
            AcaoDescobrir::Anterior => self.passo_descobrir(-1, cx),
            AcaoDescobrir::Genero(g) => {
                let Some(c) = self.colecao.clone() else { return };
                let ocultas = self.ids_ocultos(&c);
                let d = &mut self.descobrir;
                d.genero = g.clone();
                d.feed = core_library::descobrir::feed(&c, g.as_deref(), d.semente, 60, &ocultas);
                d.i = 0;
                if d.ativo {
                    self.tocar_previa(cx);
                }
            }
            AcaoDescobrir::Alternar => self.executar(&Acao::TocarPausar, window, cx),
            AcaoDescobrir::Salvar => self.salvar_descobrir(),
            AcaoDescobrir::TocarInteira => {
                let (Some(fi), Some(c)) = (self.faixa_descobrir(), self.colecao.clone()) else {
                    return;
                };
                let f = &c.faixas[fi];
                let a = &c.albuns[f.album_idx];
                let ids: Vec<i64> = a.faixas.iter().map(|&i| c.faixas[i].id).collect();
                let inicio = ids.iter().position(|&x| x == f.id).unwrap_or(0);
                let bloco = self.novo_bloco(a.titulo.clone(), "disc-3");
                let itens = Self::no_bloco(self.itens_de_ids(&ids), bloco);
                self.descobrir.guardada = None;
                self.descobrir.ativo = false;
                self.descobrir.inicio = None;
                self.integracao.icone_playlist = None;
                self.listas.tocando = None;
                self.player.tocar_fila(itens, inicio);
                self.ir(Tela::Tocando);
            }
            AcaoDescobrir::AbrirAlbum => {
                if let Some(fi) = self.faixa_descobrir()
                    && let Some(id) = self.colecao.as_ref().map(|c| c.faixas[fi].id)
                {
                    self.executar(&Acao::AbrirAlbumDaFaixa(id), window, cx);
                }
            }
        }
        cx.notify();
    }

    pub fn id_salvos(&self) -> Option<i64> {
        self.listas
            .playlists
            .iter()
            .find(|p| p.nome == SALVOS && p.regras.trim().is_empty())
            .map(|p| p.id)
    }

    /// A faixa do cartão está nos Salvos?
    pub fn salva_descobrir(&self) -> bool {
        let (Some(fi), Some(c)) = (self.faixa_descobrir(), self.colecao.as_ref()) else {
            return false;
        };
        self.descobrir.salvas.contains(&c.faixas[fi].caminho)
    }

    fn salvar_descobrir(&mut self) {
        let (Some(fi), Some(c)) = (self.faixa_descobrir(), self.colecao.clone()) else {
            return;
        };
        let caminho = c.faixas[fi].caminho.clone();
        let id = match self.id_salvos() {
            Some(id) => id,
            None => match self.motor.com_banco(|b| b.criar_playlist(SALVOS, None, "")) {
                Ok(id) => id,
                Err(e) => {
                    self.avisar(trf!("Não deu para criar a lista Salvos: {e}", e = e), true);
                    return;
                }
            },
        };
        if self.descobrir.salvas.contains(&caminho) {
            if let Err(e) = self.motor.com_banco(|b| b.tirar_da_playlist(id, &caminho)) {
                self.avisar(trf!("Não deu: {e}", e = e), true);
                return;
            }
            self.descobrir.salvas.remove(&caminho);
            self.avisar(tr!("Tirada dos Salvos"), false);
        } else {
            let r = self
                .motor
                .com_banco(|b| b.adicionar_a_playlist(id, std::slice::from_ref(&caminho), true));
            if let Err(e) = r {
                self.avisar(trf!("Não deu: {e}", e = e), true);
                return;
            }
            self.descobrir.salvas.insert(caminho);
            self.avisar(tr!("Salva em Salvos"), false);
        }
        self.recarregar_listas();
    }

    /// Põe faixas nos Salvos (criando a lista na primeira vez); devolve quantas entraram de novo.
    pub fn salvar_caminhos(&mut self, caminhos: &[String]) -> usize {
        let id = match self.id_salvos() {
            Some(id) => id,
            None => match self.motor.com_banco(|b| b.criar_playlist(SALVOS, None, "")) {
                Ok(id) => id,
                Err(e) => {
                    self.avisar(trf!("Não deu para criar a lista Salvos: {e}", e = e), true);
                    return 0;
                }
            },
        };
        let n = match self.motor.com_banco(|b| b.adicionar_a_playlist(id, caminhos, true)) {
            Ok(n) => n,
            Err(e) => {
                self.avisar(trf!("Não deu: {e}", e = e), true);
                return 0;
            }
        };
        if n > 0 {
            self.descobrir.salvas.extend(caminhos.iter().cloned());
            self.recarregar_listas();
        }
        n
    }

    /// Lê quais faixas já estão nos Salvos (uma vez, ao abrir o Descobrir).
    pub fn ler_salvas(&mut self) {
        if let Some(id) = self.id_salvos() {
            // sem conseguir ler, fica o que já se sabia
            if let Ok(v) = self.motor.com_banco(|b| b.faixas_da_playlist(id)) {
                self.descobrir.salvas = v.into_iter().collect();
            }
        }
    }
}
