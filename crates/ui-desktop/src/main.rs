//! Audiophile para computador. A interface GPUI entra depois da prova 1 (fase R0).

fn main() {
    println!(
        "Audiophile {} (fase R0, motor: {})",
        env!("CARGO_PKG_VERSION"),
        engine::MODULE
    );
}
