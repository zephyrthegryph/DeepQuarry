mod fingerprints;
use std::{fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let inputs = fingerprints::inputs(&root);
    let lock_path = root.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock_path.display());
    let lock = fs::read_to_string(lock_path).expect("read Cargo lockfile");
    let parse_lock = fingerprints::lock_closure(
        &lock,
        &["dm-syntax", "dm-store", "serde", "serde_json", "sha2"],
    );
    let lowering_lock = fingerprints::lock_closure(
        &lock,
        &[
            "dm-codegen-byond",
            "dm-syntax",
            "dm-ir",
            "dm-semantics",
            "dm-store",
            "dm-work",
            "salsa",
            "sha2",
            "serde_json",
            "lz4_flex",
        ],
    );
    for (name, stage, files, lock, policy, storage) in [
        ("DM_SEMANTIC_SOURCE_FINGERPRINT", "authored-semantic-source", &inputs.semantic_source, lock.as_bytes(),fingerprints::SEMANTIC_POLICY_CONTRACT,fingerprints::SEMANTIC_STORAGE_CONTRACT),
        (
            "DM_PROC_PARSE_FINGERPRINT",
            "procedure-syntax",
            &inputs.parse,
            parse_lock.as_slice(),
            fingerprints::PARSE_POLICY_CONTRACT,
            fingerprints::EMISSION_STORE_OPERATIONS_CONTRACT,
        ),
        (
            "DM_LOWERING_FINGERPRINT",
            "symbolic-lowering",
            &inputs.lowering,
            lowering_lock.as_slice(),
            fingerprints::LOWERING_POLICY_CONTRACT,
            fingerprints::EMISSION_STORE_OPERATIONS_CONTRACT,
        ),
        (
            "DM_EMISSION_FINGERPRINT",
            "project-emission",
            &inputs.emission,
            lock.as_bytes(),
            fingerprints::EMISSION_POLICY_CONTRACT,
            fingerprints::EMISSION_STORE_OPERATIONS_CONTRACT,
        ),
    ] {
        // Independent policy and ABI parts retain unambiguous length framing.
        let mut contract=Vec::with_capacity(policy.len()+storage.len()+16);
        contract.extend_from_slice(&(policy.len()as u64).to_le_bytes());
        contract.extend_from_slice(policy);
        contract.extend_from_slice(&(storage.len()as u64).to_le_bytes());
        contract.extend_from_slice(storage);
        println!(
            "cargo:rustc-env={name}={}",
            fingerprints::fingerprint_with_contract(&root, stage, files, lock,
                &contract)
        );
    }
}
