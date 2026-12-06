use std::{fs, path::Path};

fn main() {
    let inputs = [
        "src/main.rs",
        "crates/ir/src/analysis.rs",
        "crates/ir/src/mir.rs",
        "crates/jit/src/lib.rs",
        "crates/ecs/src/lib.rs",
        "crates/ecs/src/runtime.rs",
    ];
    // Deterministic FNV-1a is sufficient here: this is an invalidation
    // identity, while the on-disk artifact itself is protected by SHA-256.
    let mut hash = 0xcbf29ce484222325u64;
    for input in inputs {
        println!("cargo:rerun-if-changed={input}");
        hash ^= input.len() as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        for byte in fs::read(Path::new(input)).expect("cache-identity input must exist") {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    println!("cargo:rustc-env=RUSTYDREAM_BUILD_IDENTITY={hash:016x}");
}
