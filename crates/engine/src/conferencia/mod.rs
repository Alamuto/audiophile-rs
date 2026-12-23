//! O Verificador: se cada arquivo é sem perdas de verdade, e se está inteiro. Um resultado por arquivo
//! ([`guarda`]), para a coleção (ao fundo, retomável) e para os arquivos soltos. Só lê as músicas.

mod guarda;
#[cfg(test)]
mod testes;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_model::Event;
use core_pipeline::conversao::{arquivo, discos};
use core_pipeline::espectro::{self, Laudo};
use i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use tracing::info;

pub use guarda::{Espectro, Integridade, Registro};
use guarda::{Guarda, assinatura, chave, som_do_flac};

use crate::Motor;

/// A coleção tem de ficar quieta este tempo para as novas serem conferidas sozinhas.
const CALMA: Duration = Duration::from_secs(90);

/// O que fica entre uma abertura e outra do app (`dados/conferencia.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Estado {
    /// a conferência da coleção não acabou nem foi parada: retoma ao abrir
    andando: bool,
    /// "conferir as novas" vale para o que entrou na coleção depois disto (segundos)
    novas_desde: Option<i64>,
}

/// A conferência que está andando.
#[derive(Debug)]
pub struct Andamento {
    pub feitas: AtomicUsize,
    pub total: usize,
    comeco: Instant,
    parar: AtomicBool,
    /// começou sozinha, para as novas
    pub sozinha: bool,
}

impl Andamento {
    /// Quanto falta, depois que dá para estimar.
    pub fn falta(&self) -> Option<Duration> {
        let (t, f) = (self.comeco.elapsed().as_secs_f64(), self.feitas.load(Ordering::Relaxed));
        (t > 3.0 && f > 0).then(|| Duration::from_secs_f64(t / f as f64 * self.total.saturating_sub(f) as f64))
    }
}

/// A coleção contada: quantas já têm resultado, e quais não passaram.
#[derive(Debug, Clone, Default)]
pub struct Conta {
    /// sem perdas na coleção
    pub total: usize,
    pub conferidas: usize,
    /// as que não passaram, com as que a pessoa disse que estão boas
    pub ruins: Vec<Registro>,
}

impl Conta {
    pub fn com_problema(&self) -> usize {
        self.ruins.iter().filter(|r| r.com_problema()).count()
    }

    fn por(&mut self, r: Registro, nova: bool) {
        self.conferidas += usize::from(nova);
        self.ruins.retain(|x| x.caminho != r.caminho);
        if r.ruim() {
            self.ruins.push(r);
        }
    }
}

#[derive(Default)]
pub(crate) struct Painel {
    guarda: Mutex<Option<Guarda>>,
    andamento: Mutex<Option<Arc<Andamento>>>,
    /// `None`: ainda não contou
    conta: Mutex<Option<Conta>>,
    /// a pessoa mandou conferir e ainda não acabou (contar o que falta já conta)
    pedida: AtomicBool,
    vigia: AtomicBool,
}

/// Os FLAC falsos conhecidos.
pub(crate) struct Falsos(HashMap<String, u32>);

impl Falsos {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Os kbps prováveis de onde o arquivo veio; 0: não é falso.
    pub fn de(&self, caminho: &str) -> u32 {
        if self.0.is_empty() {
            return 0;
        }
        self.0.get(&chave(Path::new(caminho))).copied().unwrap_or(0)
    }
}

fn pegar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn agora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Motor {
    fn na_guarda<T>(&self, f: impl FnOnce(&mut Guarda) -> T) -> T {
        let mut g = pegar(&self.0.conferencia.guarda);
        f(g.get_or_insert_with(|| Guarda::abrir(self.locais().dados.join("conferencia.jsonl"))))
    }

    fn conferencia_estado(&self) -> Estado {
        std::fs::read(self.locais().dados.join("conferencia.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn conferencia_mudar(&self, f: impl FnOnce(&mut Estado)) {
        let mut e = self.conferencia_estado();
        let antes = e.clone();
        f(&mut e);
        if e == antes {
            return;
        }
        let alvo = self.locais().dados.join("conferencia.json");
        let tmp = alvo.with_extension("json.tmp");
        if let Err(e) =
            std::fs::write(&tmp, serde_json::to_vec(&e).unwrap_or_default()).and_then(|()| std::fs::rename(&tmp, &alvo))
        {
            tracing::warn!(erro = %e, "verificador: estado não gravado");
        }
    }

    /// O resultado guardado deste arquivo, se ele não mudou desde então.
    pub fn conferido(&self, p: &Path) -> Option<Registro> {
        let a = assinatura(p)?;
        self.na_guarda(|g| g.ver(&chave(p), a))
    }

    /// O resultado deste arquivo, do guardado ou lendo agora. `inteiro`: também decodifica tudo, para saber se
    /// está danificado. `None`: parado no meio, ou o arquivo não existe mais.
    pub fn conferir_arquivo(&self, p: &Path, inteiro: bool, parar: &AtomicBool) -> Option<Registro> {
        let a = assinatura(p)?;
        let mut r = match self.na_guarda(|g| g.ver(&chave(p), a)) {
            Some(r) => r,
            None => {
                let mut r = Registro {
                    caminho: p.to_path_buf(),
                    a,
                    som: som_do_flac(p),
                    ..Registro::default()
                };
                if let Some(s) = &r.som {
                    self.na_guarda(|g| {
                        if let Some(o) = g.do_som(s) {
                            r.espectro.clone_from(&o.espectro);
                            r.bom = o.bom;
                        }
                    });
                }
                r
            }
        };
        if r.espectro.is_none() {
            let l = espectro::analisar_arquivo(p, parar);
            if parar.load(Ordering::Relaxed) {
                return None;
            }
            r.espectro = Some(Espectro::de(&l));
        }
        if inteiro && r.integridade.is_none() {
            let c = core_pipeline::verificar::conferir(p, parar);
            if parar.load(Ordering::Relaxed) {
                return None;
            }
            r.integridade = Some(Integridade {
                ok: c.ok,
                problema: c.problema,
                sem_verificar: c.sem_verificar,
            });
        }
        // mudou enquanto lia: mostra, mas não guarda
        if assinatura(p) == Some(a) {
            self.na_guarda(|g| g.guardar(r.clone()));
            self.conferencia_atualizar(&r);
        }
        Some(r)
    }

    /// O detector da esteira, guardando o que ele achou: o arquivo organizado (outra pasta, outras etiquetas)
    /// tem o mesmo som e não é analisado de novo.
    pub(crate) fn conferencia_da_esteira(&self, arquivos: &[PathBuf], tarefas: usize, parar: &AtomicBool) -> Laudo {
        let l = espectro::analisar(arquivos, tarefas, parar);
        if !parar.load(Ordering::Relaxed) {
            for x in &l.arquivos {
                let (Some(a), som @ Some(_)) = (assinatura(&x.caminho), som_do_flac(&x.caminho)) else {
                    continue;
                };
                self.na_guarda(|g| {
                    let mut r = g.ver(&chave(&x.caminho), a).unwrap_or_default();
                    (r.caminho, r.a, r.som) = (x.caminho.clone(), a, som);
                    r.espectro = Some(Espectro::de(x));
                    g.guardar(r);
                });
            }
        }
        l
    }

    /// Os arquivos sem perdas da coleção (as cópias também: é entre elas que se escolhe), com a data de entrada.
    fn conferencia_lista(&self) -> Vec<(PathBuf, i64)> {
        let por = self.config().biblioteca.albuns_por.clone();
        self.com_banco(|b| b.linhas_colecao_por(&por))
            .unwrap_or_default()
            .into_iter()
            .map(|l| (PathBuf::from(l.caminho), l.adicionada_em))
            .filter(|(p, _)| espectro::sem_perdas(p))
            .collect()
    }

    /// Conta a coleção de novo (olha a data de cada arquivo: fora da linha da tela). Devolve as que faltam.
    pub fn conferencia_contar(&self) -> Vec<PathBuf> {
        self.conferencia_contar_de(self.conferencia_lista())
            .into_iter()
            .map(|(p, _)| p)
            .collect()
    }

    fn conferencia_contar_de(&self, lista: Vec<(PathBuf, i64)>) -> Vec<(PathBuf, i64)> {
        let mut c = Conta::default();
        let mut faltam = Vec::new();
        for (p, d) in lista {
            // o disco dela está desligado, ou o arquivo saiu: não há o que conferir
            let Some(a) = assinatura(&p) else { continue };
            c.total += 1;
            let k = chave(&p);
            let r = self.na_guarda(|g| g.ver(&k, a));
            match r.filter(|r| r.espectro.is_some()) {
                Some(r) => c.por(r, true),
                None => faltam.push((p, d)),
            }
        }
        *pegar(&self.0.conferencia.conta) = Some(c);
        faltam
    }

    fn conferencia_atualizar(&self, r: &Registro) {
        if let Some(c) = pegar(&self.0.conferencia.conta).as_mut()
            && c.ruins.iter().any(|x| x.caminho == r.caminho)
        {
            c.por(r.clone(), false);
        }
    }

    pub fn conferencia_conta(&self) -> Option<Conta> {
        pegar(&self.0.conferencia.conta).clone()
    }

    pub fn conferencia_andamento(&self) -> Option<Arc<Andamento>> {
        pegar(&self.0.conferencia.andamento).clone()
    }

    /// Confere o que falta da coleção, ao fundo; de onde parou, se já tinha começado.
    pub fn conferencia_comecar(&self) {
        self.conferencia_mudar(|e| e.andando = true);
        if self.0.conferencia.pedida.swap(true, Ordering::Relaxed) {
            return;
        }
        let motor = self.clone();
        let r = std::thread::Builder::new().name("conferencia".into()).spawn(move || {
            let faltam = motor.conferencia_contar();
            // parou enquanto contava
            if motor.conferencia_estado().andando && motor.conferencia_rodar(faltam, false) {
                motor.conferencia_mudar(|e| e.andando = false);
            }
            motor.0.conferencia.pedida.store(false, Ordering::Relaxed);
        });
        if r.is_err() {
            self.0.conferencia.pedida.store(false, Ordering::Relaxed);
        }
    }

    /// A conferência que a pessoa pediu ainda não acabou.
    pub fn conferencia_esperando(&self) -> bool {
        self.0.conferencia.pedida.load(Ordering::Relaxed)
    }

    pub fn conferencia_parar(&self) {
        self.conferencia_mudar(|e| e.andando = false);
        if let Some(a) = self.conferencia_andamento() {
            a.parar.store(true, Ordering::Relaxed);
        }
    }

    /// Confere estes. `sozinha`: uma tarefa só, com o que sobrar do PC, e cede à esteira. Devolve se foi até o fim.
    fn conferencia_rodar(&self, arquivos: Vec<PathBuf>, sozinha: bool) -> bool {
        let a = Arc::new(Andamento {
            feitas: AtomicUsize::new(0),
            total: arquivos.len(),
            comeco: Instant::now(),
            parar: AtomicBool::new(false),
            sozinha,
        });
        {
            let mut g = pegar(&self.0.conferencia.andamento);
            if let Some(outra) = g.as_ref() {
                // a pessoa mandou conferir tudo com as novas andando sozinhas: elas dão lugar
                if outra.sozinha && !sozinha {
                    outra.parar.store(true, Ordering::Relaxed);
                } else {
                    return false;
                }
            }
            *g = Some(a.clone());
        }
        let nucleos = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
        let tarefas = if sozinha || arquivos.first().and_then(|p| discos::e_hd(p)) == Some(true) {
            1
        } else {
            (nucleos / 2).clamp(1, 8)
        };
        let proximo = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..tarefas {
                s.spawn(|| {
                    if sozinha {
                        arquivo::ficar_leve();
                    } else {
                        arquivo::ficar_atras();
                    }
                    while !a.parar.load(Ordering::Relaxed) {
                        let Some(p) = arquivos.get(proximo.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        if sozinha && self.esteira_ocupada() {
                            a.parar.store(true, Ordering::Relaxed);
                            break;
                        }
                        if let Some(r) = self.conferir_arquivo(p, false, &a.parar)
                            && let Some(c) = pegar(&self.0.conferencia.conta).as_mut()
                        {
                            c.por(r, true);
                        }
                        a.feitas.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        let mut g = pegar(&self.0.conferencia.andamento);
        if g.as_ref().is_some_and(|x| Arc::ptr_eq(x, &a)) {
            *g = None;
        }
        !a.parar.load(Ordering::Relaxed)
    }

    /// A pessoa disse que estes estão bons (ou voltou atrás).
    pub fn conferencia_bom(&self, arquivos: &[PathBuf], bom: bool) {
        for p in arquivos {
            if let Some(mut r) = self.conferido(p) {
                r.bom = bom;
                self.na_guarda(|g| g.guardar(r.clone()));
                self.conferencia_atualizar(&r);
            }
        }
    }

    /// Os FLAC falsos conhecidos (chave do caminho → kbps prováveis de onde vieram), para quem escolhe entre
    /// duas versões.
    pub(crate) fn conferencia_falsos(&self) -> Falsos {
        let v: Vec<Registro> = self.na_guarda(|g| g.falsos().cloned().collect());
        Falsos(
            v.into_iter()
                .filter(|r| assinatura(&r.caminho) == Some(r.a))
                .map(|r| (chave(&r.caminho), r.kbps_da_fonte()))
                .collect(),
        )
    }

    /// Liga ou desliga "conferir as novas sozinho". O que já está na coleção fica para o botão.
    pub fn conferencia_novas(&self, ligar: bool) -> crate::Res<()> {
        self.mudar_config(|c| c.biblioteca.conferir_novas = ligar)?;
        self.conferencia_mudar(|e| e.novas_desde = ligar.then(agora_s));
        Ok(())
    }

    /// Ao abrir o app (uma vez): retoma a conferência interrompida e cuida das novas.
    pub fn iniciar_conferencia(&self) {
        if self.0.conferencia.vigia.swap(true, Ordering::Relaxed) {
            return;
        }
        let motor = self.clone();
        let _ = std::thread::Builder::new()
            .name("conferencia-novas".into())
            .spawn(move || {
                // o app abre primeiro
                std::thread::sleep(Duration::from_secs(5));
                if motor.conferencia_estado().andando {
                    motor.conferencia_comecar();
                }
                motor.conferencia_vigiar();
            });
    }

    fn conferencia_vigiar(&self) {
        let mut ev = self.assinar();
        // o que entrou com o app fechado
        let mut mudou = Some(Instant::now());
        loop {
            std::thread::sleep(Duration::from_secs(5));
            loop {
                use tokio::sync::broadcast::error::TryRecvError;
                match ev.try_recv() {
                    Ok(Event::LibraryScanFinished { added, changed, .. }) if added + changed > 0 => {
                        mudou = Some(Instant::now());
                    }
                    Ok(_) => {}
                    Err(TryRecvError::Lagged(_)) => mudou = Some(Instant::now()),
                    Err(_) => break,
                }
            }
            if mudou.is_none_or(|t| t.elapsed() < CALMA) {
                continue;
            }
            if !self.config().biblioteca.conferir_novas {
                mudou = None;
                continue;
            }
            if self.conferencia_andamento().is_some() || self.esteira_ocupada() {
                continue;
            }
            mudou = (!self.conferencia_as_novas()).then(Instant::now);
        }
    }

    /// Confere o que entrou depois de ligar. Devolve se terminou.
    fn conferencia_as_novas(&self) -> bool {
        let desde = self.conferencia_estado().novas_desde.unwrap_or_else(agora_s);
        let novas: Vec<PathBuf> = self
            .conferencia_contar_de(self.conferencia_lista())
            .into_iter()
            .filter(|(p, d)| *d >= desde && p.exists())
            .map(|(p, _)| p)
            .collect();
        if novas.is_empty() {
            return true;
        }
        let fim = self.conferencia_rodar(novas.clone(), true);
        let falsos = novas
            .iter()
            .filter(|p| self.conferido(p).is_some_and(|r| r.falso() && !r.bom))
            .count();
        info!("verificador: {} novas conferidas, {falsos} FLAC falsos", novas.len());
        if fim && falsos > 0 {
            self.avisar(Event::Notice {
                title: tr!("Verificador").to_owned(),
                message: trf!("FLAC falsos entre as músicas novas: {n}", n = falsos),
                warn: true,
                about: core_model::NoticeAbout::FakeLossless,
            });
        }
        fim
    }
}
