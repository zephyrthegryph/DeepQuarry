//! `src/gen/mod.rs` is written by `aot-gen` (build output, not committed): with it the crate exports its bodies, without it the
//! set is empty and every proc is interpreted.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(aot_gen)");
    println!("cargo:rerun-if-changed=src/gen");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("gen");
    if dir.join("mod.rs").exists() {
        println!("cargo:rustc-cfg=aot_gen");
    }
}
