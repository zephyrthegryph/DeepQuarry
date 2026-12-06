//! Manifest-driven runner for the GUI-free BYOND bootstrap probe.
//!
//! This program deliberately starts only `rd-headless-bootstrap`. It does not
//! start DreamDaemon or DreamSeeker and has no keyboard, mouse, or window APIs.

use std::{
    fs,
    path::{Component, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use clap::Parser;
use serde::{Deserialize, Serialize};

#[derive(Debug, Parser)]
#[command(about = "Run a batch of GUI-free protocol probes against an existing server")]
struct Args {
    /// JSON batch manifest.
    manifest: PathBuf,
    /// Validate and print the cases without making network connections.
    #[arg(long)]
    dry_run: bool,
    /// Replace existing per-case transcript files.
    #[arg(long)]
    overwrite: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchManifest {
    /// Existing loopback DreamDaemon/proxy address passed to every probe.
    address: String,
    /// Directory receiving `.stdout.txt`, `.stderr.txt`, and `summary.json`.
    output_dir: PathBuf,
    #[serde(default = "default_timeout_ms")]
    timeout_ms: u64,
    cases: Vec<ProbeCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeCase {
    /// Filesystem-safe, unique case name.
    name: String,
    /// Arguments passed verbatim to the fixed `rd-headless-bootstrap` binary.
    #[serde(default)]
    args: Vec<String>,
}

#[derive(Debug, Serialize)]
struct CaseResult {
    name: String,
    success: bool,
    exit_code: Option<i32>,
    elapsed_ms: u128,
    stdout: String,
    stderr: String,
}

fn default_timeout_ms() -> u64 {
    30_000
}

fn main() -> Result<()> {
    let args = Args::parse();
    let bytes =
        fs::read(&args.manifest).with_context(|| format!("read {}", args.manifest.display()))?;
    let manifest: BatchManifest = serde_json::from_slice(&bytes)
        .with_context(|| format!("parse {}", args.manifest.display()))?;
    validate_manifest(&manifest)?;

    println!(
        "validated {} GUI-free cases for {}",
        manifest.cases.len(),
        manifest.address
    );
    for case in &manifest.cases {
        println!("case={} args={:?}", case.name, case.args);
    }
    if args.dry_run {
        return Ok(());
    }

    fs::create_dir_all(&manifest.output_dir)
        .with_context(|| format!("create {}", manifest.output_dir.display()))?;
    let executable = bootstrap_executable()?;
    let mut results = Vec::with_capacity(manifest.cases.len());
    for case in &manifest.cases {
        let stdout_path = manifest
            .output_dir
            .join(format!("{}.stdout.txt", case.name));
        let stderr_path = manifest
            .output_dir
            .join(format!("{}.stderr.txt", case.name));
        if !args.overwrite && (stdout_path.exists() || stderr_path.exists()) {
            bail!(
                "case {} would overwrite an existing transcript (use --overwrite)",
                case.name
            );
        }

        let stdout_file = fs::File::create(&stdout_path)?;
        let stderr_file = fs::File::create(&stderr_path)?;
        let started = Instant::now();
        let mut child = Command::new(&executable)
            .arg(&manifest.address)
            .args(&case.args)
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout_file))
            .stderr(Stdio::from(stderr_file))
            .spawn()
            .with_context(|| format!("start headless case {}", case.name))?;
        let timeout = Duration::from_millis(manifest.timeout_ms);
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if started.elapsed() >= timeout {
                // This is the exact synthetic child created above, never a
                // DreamDaemon, DreamSeeker, or pre-existing user process.
                child.kill()?;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        let status = child.wait()?;
        results.push(CaseResult {
            name: case.name.clone(),
            success: status.success(),
            exit_code: status.code(),
            elapsed_ms: started.elapsed().as_millis(),
            stdout: stdout_path.display().to_string(),
            stderr: stderr_path.display().to_string(),
        });
    }

    let summary_path = manifest.output_dir.join("summary.json");
    fs::write(&summary_path, serde_json::to_vec_pretty(&results)?)?;
    if results.iter().any(|result| !result.success) {
        bail!("one or more probes failed; see {}", summary_path.display());
    }
    println!("all probes passed; wrote {}", summary_path.display());
    Ok(())
}

fn validate_manifest(manifest: &BatchManifest) -> Result<()> {
    if manifest.cases.is_empty() {
        bail!("batch must contain at least one case");
    }
    if manifest.timeout_ms == 0 {
        bail!("timeout_ms must be nonzero");
    }
    if manifest.output_dir.is_absolute()
        || manifest
            .output_dir
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        bail!("output_dir must be a relative path without '..'");
    }
    let address: std::net::SocketAddr = manifest
        .address
        .parse()
        .context("address must be an IP socket address")?;
    if !address.ip().is_loopback() {
        bail!("address must be loopback; remote capture targets are forbidden");
    }
    let mut names = std::collections::HashSet::new();
    for case in &manifest.cases {
        if case.name.is_empty()
            || !case
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            bail!("case names may contain only ASCII letters, digits, '-' and '_'");
        }
        if !names.insert(&case.name) {
            bail!("duplicate case name {}", case.name);
        }
    }
    Ok(())
}

fn bootstrap_executable() -> Result<PathBuf> {
    let current = std::env::current_exe()?;
    let suffix = std::env::consts::EXE_SUFFIX;
    let sibling = current.with_file_name(format!("rd-headless-bootstrap{suffix}"));
    if !sibling.is_file() {
        bail!(
            "{} is missing; build both conformance binaries first",
            sibling.display()
        );
    }
    Ok(sibling)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_loopback_unique_safe_cases() {
        let manifest = BatchManifest {
            address: "127.0.0.1:17779".into(),
            output_dir: "captures/batch".into(),
            timeout_ms: 1000,
            cases: vec![ProbeCase {
                name: "movement-north".into(),
                args: vec!["--linger-ms".into(), "100".into()],
            }],
        };
        validate_manifest(&manifest).unwrap();
    }

    #[test]
    fn rejects_remote_and_unsafe_names() {
        let mut manifest = BatchManifest {
            address: "192.0.2.1:17779".into(),
            output_dir: "captures/batch".into(),
            timeout_ms: 1000,
            cases: vec![ProbeCase {
                name: "../escape".into(),
                args: Vec::new(),
            }],
        };
        assert!(validate_manifest(&manifest).is_err());
        manifest.address = "[::1]:17779".into();
        assert!(validate_manifest(&manifest).is_err());
    }
}
