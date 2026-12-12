//! Embute o ícone do app (recursos/app.rc) no executável do Windows.
fn main() {
    println!("cargo:rerun-if-changed=recursos/app.rc");
    println!("cargo:rerun-if-changed=recursos/audiophile.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("recursos/app.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("ícone do app");
    }
}
