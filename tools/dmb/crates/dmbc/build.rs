//! Stage compatibility is narrower than the identity of a running daemon.
//! Always hash dependency versions, target, flags and the stage source tree.
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};

fn feed(h: &mut Sha256, bytes: &[u8]) {
    h.update((bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}
fn sources(h: &mut Sha256, p: &Path) {
    if p.is_dir() {
        let mut children: Vec<_> = fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        children.sort();
        for file in children {
            sources(h, &file);
        }
    } else {
        feed(h, p.to_str().unwrap().as_bytes());
        feed(h, &fs::read(p).unwrap());
    }
}
fn add(h: &mut Sha256, path: &str) {
    println!("cargo:rerun-if-changed={path}");
    sources(h, Path::new(path));
}
fn package(h: &mut Sha256, path: &str) {
    add(h, &format!("{path}/Cargo.toml"));
    add(h, &format!("{path}/src"));
    let build = format!("{path}/build.rs");
    if Path::new(&build).exists() {
        add(h, &build);
    }
}
fn main() {
    let mut h = Sha256::new();
    for k in [
        "TARGET",
        "PROFILE",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_CFG_TARGET_FEATURE",
    ] {
        feed(&mut h, env::var(k).unwrap_or_default().as_bytes());
    }
    let mut features: Vec<_> = env::vars()
        .filter(|(k, _)| k.starts_with("CARGO_FEATURE_"))
        .collect();
    features.sort();
    feed(&mut h, format!("{features:?}").as_bytes());
    for p in [
        "build.rs",
        "../../Cargo.lock",
        "../../Cargo.toml",
        "Cargo.toml",
    ] {
        add(&mut h, p);
    }
    for dep in [
        "dm-tree",
        "dm-preprocess",
        "dm-syntax",
        "dm-ir",
        "dm-session",
        "dm-profile",
        "dm-exec",
        "dm-wire",
        "dm-query",
    ] {
        package(&mut h, &format!("../{dep}"));
    }
    println!(
        "cargo:rustc-env=DM_FRONTEND_POLICY={:x}",
        h.clone().finalize()
    );
    // Directive, expansion and declaration records are built by the
    // frontend and its disk codec. Backend/CLI changes do not affect them.
    let mut fragments = h.clone();
    add(&mut fragments, "src/expansion_memo.rs");
    package(&mut fragments, "../dm-cache");
    println!("cargo:rustc-env=DM_FRAGMENT_POLICY={:x}", fragments.finalize());
    let mut analyzer = h.clone();
    for p in [
        "../../../analyze/hostio",
        "../../../analyze/vendor/dreammaker",
        "../../../analyze/vendor/dreamchecker",
    ] {
        package(&mut analyzer, p);
    }
    for p in [
        "src/analysis_bridge.rs",
        "src/daemon/analysis.rs",
        "src/daemon/analysis_db.rs",
        "src/daemon/service.rs",
    ] {
        add(&mut analyzer, p);
    }
    println!(
        "cargo:rustc-env=DM_ANALYSIS_POLICY={:x}",
        analyzer.finalize()
    );
    for dep in ["dm-codegen-byond", "dm-link", "dm-cache", "dm-resources"] {
        package(&mut h, &format!("../{dep}"));
    }
    add(&mut h, "../../src");
    // Exclude only the daemon transport. The request driver, startup, ABI,
    // lowering, linking and composition policies all participate.
    println!("cargo:rerun-if-changed=src");
    let mut files: Vec<_> = fs::read_dir("src")
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for path in files {
        if !matches!(
            path.file_name().and_then(|s| s.to_str()),
            Some("daemon" | "daemon.rs")
        ) {
            sources(&mut h, &path);
        }
    }
    println!("cargo:rustc-env=DM_LOWERING_POLICY={:x}", h.finalize());
}
