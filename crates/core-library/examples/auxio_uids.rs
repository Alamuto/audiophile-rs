//! Lista os UIDs do Auxio de cada música de uma pasta: `cargo run --example auxio_uids -- PASTA [SEPARADORES]`.
fn main() {
    let mut a = std::env::args().skip(1);
    let pasta = a.next().expect("pasta");
    let seps = a.next().unwrap_or_default();
    for e in walkdir::WalkDir::new(pasta).into_iter().flatten() {
        let p = e.path();
        if !e.file_type().is_file() || !core_library::tags::e_audio(p) {
            continue;
        }
        if let Some(t) = core_library::auxio::ler_tags(p) {
            println!("{}\t{}", core_library::auxio::uids(&t, p, &seps).join(","), p.display());
        }
    }
}
