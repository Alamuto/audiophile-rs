//! Sozinho no processo: o `tracing` guarda, para o processo inteiro, se alguém ouve cada aviso. Outro teste passando pelo
//! mesmo aviso no mesmo instante fazia este não ouvir nada (1 vez em 300).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use core_model::trava::Trava;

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
    let m2 = m.clone();
    let caiu = std::thread::spawn(move || {
        let _g = m2.lock().unwrap();
        panic!("com a trava na mão");
    })
    .join();
    assert!(caiu.is_err() && m.is_poisoned());
    tracing::subscriber::with_default(Ouvinte(m.clone()), || {
        drop(m.trava());
        drop(m.trava());
    });
    assert_eq!(AVISOS.load(Ordering::Relaxed), 1);
}
