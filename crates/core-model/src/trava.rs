//! O jeito único de pegar uma trava (`Mutex`, `RwLock`, `Condvar`) no app.
//!
//! Um pânico com a trava na mão a deixa envenenada, e com `lock().unwrap()` cada um que viesse depois cairia
//! também: uma falha isolada virava o app inteiro morto. Aqui quem vem depois segue com o dado como ele ficou, e o
//! registro conta uma vez onde isso aconteceu.
//!
//! O dado pode ter ficado pela metade. Onde seguir assim seria pior que parar, use [`Trava::trava_refeita`], que o
//! conserta antes de entregar. `tools/dev/travas.py` recusa o `lock()` direto fora dos testes.

use std::panic::Location;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

fn contar(onde: &Location<'_>) {
    tracing::warn!("trava recuperada em {onde}: uma falha anterior aconteceu com ela na mão");
}

pub trait Trava<T> {
    /// Pega a trava; se um pânico a envenenou, recupera e registra.
    fn trava(&self) -> MutexGuard<'_, T>;

    /// Como [`Trava::trava`], mas depois de um pânico conserta o dado com `refaz` antes de qualquer um o ver.
    fn trava_refeita(&self, refaz: impl FnMut(&mut T)) -> MutexGuard<'_, T>;

    /// O dado, quando ninguém mais usa a trava.
    fn destravado(self) -> T;
}

impl<T> Trava<T> for Mutex<T> {
    #[track_caller]
    fn trava(&self) -> MutexGuard<'_, T> {
        self.trava_refeita(|_| {})
    }

    #[track_caller]
    fn trava_refeita(&self, mut refaz: impl FnMut(&mut T)) -> MutexGuard<'_, T> {
        loop {
            match self.lock() {
                Ok(g) => return g,
                Err(e) => {
                    let mut g = e.into_inner();
                    refaz(&mut g);
                    self.clear_poison();
                    // solta antes de registrar: quem recebe o registro pode precisar desta mesma trava
                    drop(g);
                    contar(Location::caller());
                }
            }
        }
    }

    #[track_caller]
    fn destravado(self) -> T {
        let onde = Location::caller();
        self.into_inner().unwrap_or_else(|e| {
            contar(onde);
            e.into_inner()
        })
    }
}

pub trait TravaDeLeitura<T> {
    /// Pega para ler, junto com outros leitores.
    fn ler(&self) -> RwLockReadGuard<'_, T>;

    /// Pega para mudar, sozinho.
    fn mudar(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T> TravaDeLeitura<T> for RwLock<T> {
    #[track_caller]
    fn ler(&self) -> RwLockReadGuard<'_, T> {
        loop {
            match self.read() {
                Ok(g) => return g,
                Err(e) => {
                    self.clear_poison();
                    drop(e);
                    contar(Location::caller());
                }
            }
        }
    }

    #[track_caller]
    fn mudar(&self) -> RwLockWriteGuard<'_, T> {
        loop {
            match self.write() {
                Ok(g) => return g,
                Err(e) => {
                    self.clear_poison();
                    drop(e);
                    contar(Location::caller());
                }
            }
        }
    }
}

pub trait Espera {
    /// Solta a trava e espera um aviso, no máximo `prazo`. Se ela voltar envenenada, segue; o próximo
    /// [`Trava::trava`] registra.
    fn esperar_ate<'a, T>(&self, g: MutexGuard<'a, T>, prazo: Duration) -> MutexGuard<'a, T>;
}

impl Espera for Condvar {
    fn esperar_ate<'a, T>(&self, g: MutexGuard<'a, T>, prazo: Duration) -> MutexGuard<'a, T> {
        self.wait_timeout(g, prazo).unwrap_or_else(PoisonError::into_inner).0
    }
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Um pânico noutra linha com a trava na mão, depois de mexer no dado.
    fn envenenar<T: Send + 'static>(m: &Arc<Mutex<T>>, f: impl FnOnce(&mut T) + Send + 'static) {
        let m2 = m.clone();
        let r = std::thread::spawn(move || {
            let mut g = m2.lock().unwrap();
            f(&mut g);
            panic!("com a trava na mão");
        })
        .join();
        assert!(r.is_err() && m.is_poisoned());
    }

    #[test]
    fn panico_nao_derruba_quem_vem_depois() {
        let m = Arc::new(Mutex::new(1));
        envenenar(&m, |v| *v = 2);
        assert_eq!(*m.trava(), 2);
        assert!(!m.is_poisoned(), "só o primeiro registra");
        *m.trava() += 1;
        envenenar(&m, |v| *v += 1);
        assert_eq!(Arc::try_unwrap(m).unwrap().destravado(), 4);
    }

    #[test]
    fn refaz_so_depois_de_um_panico_e_uma_vez() {
        let m = Arc::new(Mutex::new(vec![1]));
        m.trava_refeita(Vec::clear).push(2);
        assert_eq!(*m.trava(), [1, 2]);
        envenenar(&m, |v| v.push(3));
        m.trava_refeita(Vec::clear).push(4);
        m.trava_refeita(Vec::clear).push(5);
        assert_eq!(*m.trava(), [4, 5]);
    }

    #[test]
    fn leitura_e_escrita() {
        let m = Arc::new(RwLock::new(1));
        for volta in 0..2 {
            let m2 = m.clone();
            let r = std::thread::spawn(move || {
                let mut g = m2.write().unwrap();
                *g += 1;
                panic!("com a trava na mão");
            })
            .join();
            assert!(r.is_err() && m.is_poisoned());
            if volta == 0 {
                assert_eq!(*m.ler(), 2);
            } else {
                *m.mudar() += 1;
            }
            assert!(!m.is_poisoned());
        }
        assert_eq!(*m.ler(), 4);
    }

    #[test]
    fn espera_com_a_trava_envenenada() {
        let par = Arc::new((Mutex::new(false), Condvar::new()));
        let p2 = par.clone();
        let g = par.0.trava();
        let outra = std::thread::spawn(move || {
            let mut g = p2.0.lock().unwrap();
            *g = true;
            p2.1.notify_all();
            panic!("com a trava na mão");
        });
        let mut g = g;
        while !*g {
            g = par.1.esperar_ate(g, Duration::from_millis(50));
        }
        drop(g);
        assert!(outra.join().is_err());
        assert!(*par.0.trava());
    }

    /// Quem recebe o registro usa a mesma trava (é o caso da trilha dos relatos): não pode travar.
    #[test]
    fn registrar_nao_segura_a_trava() {
        static AVISOS: AtomicUsize = AtomicUsize::new(0);
        struct Ouvinte(Arc<Mutex<i32>>);
        impl tracing::Subscriber for Ouvinte {
            fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
                true
            }
            fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
                tracing::span::Id::from_u64(1)
            }
            fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
            fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
            fn event(&self, _: &tracing::Event<'_>) {
                assert!(self.0.try_lock().is_ok(), "a trava ainda estava presa");
                AVISOS.fetch_add(1, Ordering::Relaxed);
            }
            fn enter(&self, _: &tracing::span::Id) {}
            fn exit(&self, _: &tracing::span::Id) {}
        }
        let m = Arc::new(Mutex::new(0));
        envenenar(&m, |_| {});
        tracing::subscriber::with_default(Ouvinte(m.clone()), || {
            drop(m.trava());
            drop(m.trava());
        });
        assert_eq!(AVISOS.load(Ordering::Relaxed), 1);
    }
}
