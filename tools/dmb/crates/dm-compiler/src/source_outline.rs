//! Immutable authored procedure source outlines for current compilation.
use std::collections::BTreeMap;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug)]
pub struct ProcedureSource {
    pub source: std::sync::Arc<str>,
    pub digest: String,
    pub patchable: bool,
}
#[derive(Clone, Debug)]
pub struct SourceOutline {
    pub abi_digest: String,
    pub procedures: BTreeMap<String, ProcedureSource>,
}

pub fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
