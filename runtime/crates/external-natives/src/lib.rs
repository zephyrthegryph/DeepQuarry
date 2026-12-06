//! Audited, in-process replacements for a startup-oriented subset of rust_g.
//!
//! No dynamic libraries are loaded. No caller-controlled command strings are
//! executed. The only child process is `git`, invoked with a fixed argument
//! structure and a validated revision as one argument.

use base64::Engine;
use chrono::{DateTime, FixedOffset, Local, Utc};
use md5::Md5;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_ARGUMENT_BYTES: usize = 64 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExternalSymbol {
    pub name: &'static str,
    pub minimum_arguments: usize,
    pub maximum_arguments: usize,
    pub description: &'static str,
}

pub const CALLABLE_SYMBOLS: &[ExternalSymbol] = &[
    ExternalSymbol {
        name: "get_version",
        minimum_arguments: 0,
        maximum_arguments: 0,
        description: "RustyDream adapter version",
    },
    ExternalSymbol {
        name: "rg_git_revparse",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "resolve a validated git revision",
    },
    ExternalSymbol {
        name: "rg_git_commit_date",
        minimum_arguments: 1,
        maximum_arguments: 2,
        description: "format a commit timestamp",
    },
    ExternalSymbol {
        name: "rg_git_commit_date_head",
        minimum_arguments: 0,
        maximum_arguments: 1,
        description: "format HEAD timestamp",
    },
    ExternalSymbol {
        name: "git_version",
        minimum_arguments: 0,
        maximum_arguments: 0,
        description: "installed git version",
    },
    ExternalSymbol {
        name: "unix_timestamp",
        minimum_arguments: 0,
        maximum_arguments: 0,
        description: "current Unix timestamp",
    },
    ExternalSymbol {
        name: "formatted_timestamp",
        minimum_arguments: 1,
        maximum_arguments: 2,
        description: "strftime-compatible current timestamp",
    },
    ExternalSymbol {
        name: "log_write",
        minimum_arguments: 2,
        maximum_arguments: 3,
        description: "sandboxed append-only project log",
    },
    ExternalSymbol {
        name: "log_close_all",
        minimum_arguments: 0,
        maximum_arguments: 0,
        description: "compatibility no-op (logs are not retained open)",
    },
    ExternalSymbol {
        name: "file_write",
        minimum_arguments: 2,
        maximum_arguments: 2,
        description: "sandboxed bounded file replacement",
    },
    ExternalSymbol {
        name: "file_append",
        minimum_arguments: 2,
        maximum_arguments: 2,
        description: "sandboxed bounded file append",
    },
    ExternalSymbol {
        name: "time_reset",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "reset a named monotonic timer",
    },
    ExternalSymbol {
        name: "time_microseconds",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "elapsed microseconds for a named monotonic timer",
    },
    ExternalSymbol {
        name: "time_milliseconds",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "elapsed milliseconds for a named monotonic timer",
    },
    ExternalSymbol {
        name: "toml_file_to_json",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "sandboxed TOML read returning rust_g result JSON",
    },
    ExternalSymbol {
        name: "toml_encode",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "JSON to TOML returning rust_g result JSON",
    },
    ExternalSymbol {
        name: "hash_string",
        minimum_arguments: 2,
        maximum_arguments: 2,
        description: "md5/sha1/sha256/sha512/xxh64/base64 string helper",
    },
    ExternalSymbol {
        name: "hash_file",
        minimum_arguments: 2,
        maximum_arguments: 2,
        description: "sandboxed file hash",
    },
    ExternalSymbol {
        name: "json_is_valid",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "JSON syntax validation",
    },
    ExternalSymbol {
        name: "json_compact",
        minimum_arguments: 1,
        maximum_arguments: 1,
        description: "canonical compact JSON",
    },
];

#[derive(Debug, Error)]
pub enum ExternalNativeError {
    #[error("unsupported external native symbol {0:?}")]
    UnsupportedSymbol(String),
    #[error("{symbol} expected {minimum}..={maximum} arguments, received {actual}")]
    Arity {
        symbol: String,
        minimum: usize,
        maximum: usize,
        actual: usize,
    },
    #[error("argument exceeds bounded external-native input")]
    ArgumentTooLarge,
    #[error("path is outside the configured project root: {0:?}")]
    SandboxViolation(String),
    #[error("file exceeds bounded external-native input: {0} bytes")]
    FileTooLarge(u64),
    #[error("invalid git revision {0:?}")]
    InvalidRevision(String),
    #[error("git failed: {0}")]
    Git(String),
    #[error("invalid hash algorithm {0:?}")]
    InvalidHashAlgorithm(String),
    #[error("invalid UTF-8 output from child process")]
    InvalidGitUtf8,
    #[error("file is not UTF-8")]
    InvalidFileUtf8,
    #[error("external-native I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML decoding failed: {0}")]
    TomlDecode(#[from] toml::de::Error),
    #[error("TOML encoding failed: {0}")]
    TomlEncode(#[from] toml::ser::Error),
    #[error("timestamp is outside supported range")]
    TimestampRange,
    #[error("invalid timestamp UTC offset {0:?}")]
    InvalidTimestampOffset(String),
}

pub struct ExternalNativeHost {
    project_root: PathBuf,
    fixed_timestamp: Option<i64>,
    timers: HashMap<String, Instant>,
}

impl ExternalNativeHost {
    pub fn new(project_root: impl AsRef<Path>) -> Result<Self, ExternalNativeError> {
        Ok(Self {
            project_root: project_root.as_ref().canonicalize()?,
            fixed_timestamp: None,
            timers: HashMap::new(),
        })
    }

    /// Deterministic clock injection for replay and tests.
    pub fn with_fixed_timestamp(
        project_root: impl AsRef<Path>,
        timestamp: i64,
    ) -> Result<Self, ExternalNativeError> {
        Ok(Self {
            project_root: project_root.as_ref().canonicalize()?,
            fixed_timestamp: Some(timestamp),
            timers: HashMap::new(),
        })
    }

    pub fn project_root(&self) -> &Path {
        &self.project_root
    }
    pub fn symbols(&self) -> &'static [ExternalSymbol] {
        CALLABLE_SYMBOLS
    }

    pub fn call(
        &mut self,
        symbol: &str,
        arguments: &[String],
    ) -> Result<String, ExternalNativeError> {
        let specification = CALLABLE_SYMBOLS
            .iter()
            .find(|entry| entry.name == symbol)
            .ok_or_else(|| ExternalNativeError::UnsupportedSymbol(symbol.to_owned()))?;
        if !(specification.minimum_arguments..=specification.maximum_arguments)
            .contains(&arguments.len())
        {
            return Err(ExternalNativeError::Arity {
                symbol: symbol.to_owned(),
                minimum: specification.minimum_arguments,
                maximum: specification.maximum_arguments,
                actual: arguments.len(),
            });
        }
        if arguments
            .iter()
            .any(|argument| argument.len() > MAX_ARGUMENT_BYTES)
        {
            return Err(ExternalNativeError::ArgumentTooLarge);
        }
        match symbol {
            "get_version" => Ok(ADAPTER_VERSION.to_owned()),
            "git_version" => self.git(&["--version"]),
            "rg_git_revparse" => self.git_revparse(&arguments[0]),
            "rg_git_commit_date" => {
                self.git_commit_date(&arguments[0], arguments.get(1).map_or("%F", String::as_str))
            }
            "rg_git_commit_date_head" => {
                self.git_commit_date("HEAD", arguments.first().map_or("%F", String::as_str))
            }
            "unix_timestamp" => Ok(self.unix_timestamp()?.to_string()),
            "formatted_timestamp" => {
                self.formatted_timestamp(&arguments[0], arguments.get(1).map(String::as_str))
            }
            "log_write" => {
                self.log_write(
                    &arguments[0],
                    &arguments[1],
                    arguments
                        .get(2)
                        .is_some_and(|value| value.eq_ignore_ascii_case("true")),
                )?;
                Ok(String::new())
            }
            "log_close_all" => Ok(String::new()),
            "file_write" => {
                self.file_write(&arguments[1], &arguments[0])?;
                Ok(String::new())
            }
            "file_append" => {
                self.file_append(&arguments[1], &arguments[0])?;
                Ok(String::new())
            }
            "time_reset" => {
                self.timers.insert(arguments[0].clone(), Instant::now());
                Ok(String::new())
            }
            "time_microseconds" => Ok(self.timer_elapsed(&arguments[0]).as_micros().to_string()),
            "time_milliseconds" => Ok(self.timer_elapsed(&arguments[0]).as_millis().to_string()),
            "toml_file_to_json" => Ok(toml_result(self.toml_file_to_json(&arguments[0]))),
            "toml_encode" => Ok(toml_result(self.toml_encode(&arguments[0]))),
            "hash_string" => hash_bytes(&arguments[0], arguments[1].as_bytes()),
            "hash_file" => {
                let bytes = self.read_file(&arguments[1])?;
                hash_bytes(&arguments[0], &bytes)
            }
            "json_is_valid" => Ok(serde_json::from_str::<Value>(&arguments[0])
                .is_ok()
                .to_string()),
            "json_compact" => Ok(serde_json::to_string(&serde_json::from_str::<Value>(
                &arguments[0],
            )?)?),
            _ => Err(ExternalNativeError::UnsupportedSymbol(symbol.to_owned())),
        }
    }

    fn timer_elapsed(&self, id: &str) -> Duration {
        self.timers
            .get(id)
            .map(Instant::elapsed)
            .unwrap_or(Duration::ZERO)
    }

    fn unix_timestamp(&self) -> Result<i64, ExternalNativeError> {
        if let Some(timestamp) = self.fixed_timestamp {
            return Ok(timestamp);
        }
        i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| ExternalNativeError::TimestampRange)?
                .as_secs(),
        )
        .map_err(|_| ExternalNativeError::TimestampRange)
    }

    fn formatted_timestamp(
        &self,
        format: &str,
        offset_hours: Option<&str>,
    ) -> Result<String, ExternalNativeError> {
        let timestamp = self.unix_timestamp()?;
        let utc = DateTime::<Utc>::from_timestamp(timestamp, 0)
            .ok_or(ExternalNativeError::TimestampRange)?;
        if let Some(offset_hours) = offset_hours {
            let hours = offset_hours
                .parse::<f64>()
                .map_err(|_| ExternalNativeError::InvalidTimestampOffset(offset_hours.into()))?;
            let seconds = (hours * 3600.0).round();
            if !seconds.is_finite() || !(-86_400.0..=86_400.0).contains(&seconds) {
                return Err(ExternalNativeError::InvalidTimestampOffset(
                    offset_hours.into(),
                ));
            }
            let offset = FixedOffset::east_opt(seconds as i32)
                .ok_or_else(|| ExternalNativeError::InvalidTimestampOffset(offset_hours.into()))?;
            return Ok(utc.with_timezone(&offset).format(format).to_string());
        }
        Ok(utc.with_timezone(&Local).format(format).to_string())
    }

    fn git_revparse(&self, revision: &str) -> Result<String, ExternalNativeError> {
        validate_revision(revision)?;
        self.git(&["rev-parse", "--verify", "--end-of-options", revision])
    }

    fn git_commit_date(&self, revision: &str, format: &str) -> Result<String, ExternalNativeError> {
        validate_revision(revision)?;
        if format.len() > 4096 || format.as_bytes().contains(&0) {
            return Err(ExternalNativeError::ArgumentTooLarge);
        }
        let timestamp = self
            .git(&["show", "-s", "--format=%ct", revision])?
            .parse::<i64>()
            .map_err(|_| ExternalNativeError::Git("commit timestamp was not numeric".to_owned()))?;
        let date = DateTime::<Utc>::from_timestamp(timestamp, 0)
            .ok_or(ExternalNativeError::TimestampRange)?;
        Ok(date.format(format).to_string())
    }

    fn git(&self, arguments: &[&str]) -> Result<String, ExternalNativeError> {
        let output = Command::new("git")
            .current_dir(&self.project_root)
            .args(arguments)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(2048)
                .collect();
            return Err(ExternalNativeError::Git(stderr));
        }
        Ok(String::from_utf8(output.stdout)
            .map_err(|_| ExternalNativeError::InvalidGitUtf8)?
            .trim()
            .to_owned())
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, ExternalNativeError> {
        let path = self.resolve_existing(path)?;
        let length = fs::metadata(&path)?.len();
        if length > MAX_FILE_BYTES {
            return Err(ExternalNativeError::FileTooLarge(length));
        }
        Ok(fs::read(path)?)
    }

    fn toml_file_to_json(&self, path: &str) -> Result<String, ExternalNativeError> {
        let source = String::from_utf8(self.read_file(path)?)
            .map_err(|_| ExternalNativeError::InvalidFileUtf8)?;
        let value: toml::Value = toml::from_str(&source)?;
        Ok(serde_json::to_string(&value)?)
    }

    fn toml_encode(&self, json_source: &str) -> Result<String, ExternalNativeError> {
        let value: Value = serde_json::from_str(json_source)?;
        Ok(toml::to_string(&value)?)
    }

    fn log_write(
        &self,
        path: &str,
        text: &str,
        formatted: bool,
    ) -> Result<(), ExternalNativeError> {
        let path = self.resolve_for_write(path)?;
        let existing = fs::metadata(&path).map_or(0, |metadata| metadata.len());
        let prefix = if formatted {
            Some(format!("[{}] ", self.unix_timestamp()?))
        } else {
            None
        };
        let added = text.len() as u64
            + prefix.as_ref().map_or(0, |prefix| prefix.len() as u64)
            + u64::from(!text.ends_with('\n'));
        if existing.saturating_add(added) > MAX_FILE_BYTES {
            return Err(ExternalNativeError::FileTooLarge(
                existing.saturating_add(added),
            ));
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        if let Some(prefix) = prefix {
            file.write_all(prefix.as_bytes())?;
        }
        file.write_all(text.as_bytes())?;
        if !text.ends_with('\n') {
            file.write_all(b"\n")?;
        }
        Ok(())
    }

    fn file_write(&self, path: &str, text: &str) -> Result<(), ExternalNativeError> {
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(ExternalNativeError::FileTooLarge(text.len() as u64));
        }
        let path = self.resolve_for_write(path)?;
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(path)?;
        file.write_all(text.as_bytes())?;
        Ok(())
    }

    fn file_append(&self, path: &str, text: &str) -> Result<(), ExternalNativeError> {
        let path = self.resolve_for_write(path)?;
        let existing = fs::metadata(&path).map_or(0, |metadata| metadata.len());
        let total = existing.saturating_add(text.len() as u64);
        if total > MAX_FILE_BYTES {
            return Err(ExternalNativeError::FileTooLarge(total));
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(text.as_bytes())?;
        Ok(())
    }

    fn resolve_existing(&self, path: &str) -> Result<PathBuf, ExternalNativeError> {
        let joined = self.join_relative(path)?;
        let canonical = joined.canonicalize()?;
        if !canonical.starts_with(&self.project_root) {
            return Err(ExternalNativeError::SandboxViolation(path.to_owned()));
        }
        Ok(canonical)
    }

    fn resolve_for_write(&self, path: &str) -> Result<PathBuf, ExternalNativeError> {
        let joined = self.join_relative(path)?;
        let relative = joined
            .strip_prefix(&self.project_root)
            .map_err(|_| ExternalNativeError::SandboxViolation(path.to_owned()))?;
        let mut current = self.project_root.clone();
        let mut components = relative.components().peekable();
        while let Some(component) = components.next() {
            let Component::Normal(name) = component else {
                return Err(ExternalNativeError::SandboxViolation(path.to_owned()));
            };
            if components.peek().is_none() {
                let target = current.join(name);
                if target.exists() {
                    let canonical = target.canonicalize()?;
                    if !canonical.starts_with(&self.project_root) {
                        return Err(ExternalNativeError::SandboxViolation(path.to_owned()));
                    }
                    return Ok(canonical);
                }
                return Ok(target);
            }
            let next = current.join(name);
            if !next.exists() {
                fs::create_dir(&next)?;
            }
            current = next.canonicalize()?;
            if !current.starts_with(&self.project_root) {
                return Err(ExternalNativeError::SandboxViolation(path.to_owned()));
            }
        }
        Err(ExternalNativeError::SandboxViolation(path.to_owned()))
    }

    fn join_relative(&self, path: &str) -> Result<PathBuf, ExternalNativeError> {
        if path.is_empty() || path.as_bytes().contains(&0) {
            return Err(ExternalNativeError::SandboxViolation(path.to_owned()));
        }
        let relative = Path::new(path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
        {
            return Err(ExternalNativeError::SandboxViolation(path.to_owned()));
        }
        Ok(self.project_root.join(relative))
    }
}

fn validate_revision(revision: &str) -> Result<(), ExternalNativeError> {
    if revision.is_empty()
        || revision.len() > 1024
        || revision.starts_with('-')
        || revision.as_bytes().contains(&0)
        || !revision
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_-.~^{}".contains(&byte))
    {
        return Err(ExternalNativeError::InvalidRevision(revision.to_owned()));
    }
    Ok(())
}

fn toml_result(result: Result<String, ExternalNativeError>) -> String {
    match result {
        Ok(content) => json!({ "success": true, "content": content }).to_string(),
        Err(error) => json!({ "success": false, "content": error.to_string() }).to_string(),
    }
}

fn hash_bytes(algorithm: &str, bytes: &[u8]) -> Result<String, ExternalNativeError> {
    match algorithm.to_ascii_lowercase().as_str() {
        "md5" => Ok(format!("{:x}", Md5::digest(bytes))),
        "sha1" => Ok(format!("{:x}", Sha1::digest(bytes))),
        "sha256" => Ok(format!("{:x}", Sha256::digest(bytes))),
        "sha512" => Ok(format!("{:x}", Sha512::digest(bytes))),
        "xxh64" => Ok(format!("{:016x}", xxhash_rust::xxh64::xxh64(bytes, 0))),
        "base64" => Ok(base64::engine::general_purpose::STANDARD.encode(bytes)),
        other => Err(ExternalNativeError::InvalidHashAlgorithm(other.to_owned())),
    }
}
