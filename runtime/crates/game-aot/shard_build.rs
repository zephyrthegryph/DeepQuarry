//! Build script of every `game-aot-s<k>` crate: the shard index is the package name's suffix; with `game-aot/src/gen/s<k>.rs`
//! present (written by `aot-gen`) the shard compiles it (`cfg(aot_gen)`, `AOT_SHARD_FILE`), without it the shard is empty.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(aot_gen)");
    let name = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let k = name.rsplit("-s").next().unwrap_or("0");
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("..").join("game-aot").join("src").join("gen");
    let file = dir.join(format!("s{k}.rs"));
    println!("cargo:rerun-if-changed={}", file.display());
    if file.exists() {
        println!("cargo:rustc-cfg=aot_gen");
        println!("cargo:rustc-env=AOT_SHARD_FILE={}", file.display());
    }
}
