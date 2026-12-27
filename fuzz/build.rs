fn main() {
    println!("cargo:rerun-if-changed=cobertura.c");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        cc::Build::new().file("cobertura.c").compile("cobertura");
    }
}
