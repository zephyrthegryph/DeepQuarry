//! Typed host-independent request boundary. Paths are resolved by the runner.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub(crate) fn client_cache_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = dm_cache::Cache::default_root()?;
    Ok(if root.is_absolute() {
        root
    } else {
        std::env::current_dir()?.join(root)
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BuildCommand {
    Compile,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BuildRequest {
    pub command: BuildCommand,
    pub project: PathBuf,
    pub defines: BTreeMap<String, String>,
    pub workers: usize,
    pub engine_template: Option<PathBuf>,
    pub bootstrap_catalog: bool,
    pub progress_enabled: bool,
    pub output_store: Option<PathBuf>,
    pub exact_inputs: bool,
    pub no_cache: bool,
    /// Client-resolved disk namespace; never changes the server environment.
    #[serde(default)]
    pub cache_root: Option<PathBuf>,
    pub record_inputs: Option<PathBuf>,
    pub replay_inputs: Option<PathBuf>,
    /// Development host's acknowledged image, archive and single-use delivery id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_base: Option<String>,
    pub artifact_directory: Option<PathBuf>,
    /// Force the shared request pipeline to use a one-shot host.
    pub no_daemon: bool,
    /// Profiling lifecycle belongs to the host, not reusable build execution.
    pub trace_path: Option<PathBuf>,
    /// Reporting policy only; never part of build identity or reuse.
    #[serde(default)]
    pub warnings: crate::diagnostics::WarningPolicy,
    /// Also write the runtime's program image (`rustydream-image`) built from the pre-link units to this
    /// file (`cold/prepared/image.rs`). An output only: not part of build identity or reuse.
    #[serde(default)]
    pub emit_image: Option<PathBuf>,
    #[serde(default)]
    pub native_bundle: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Help,
    Gc { project: PathBuf },
    Stats { project: PathBuf },
    Explain { project: PathBuf, target: String },
    Verify(Vec<String>),
    Build(Box<BuildRequest>),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum BuildOutcome {
    LiveDelta,
    NativeBundle { directory: PathBuf },
    Published {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        publication_proof: Option<crate::publication_proof::NativePublicationProof>,
        pair: crate::publish::OutputPair,
        store: PathBuf,
        output_project: PathBuf,
        session_hit: bool,
        seconds: f64,
    },
}

#[derive(Debug)]
pub enum CommandOutcome {
    Completed,
    Build(BuildOutcome),
}
