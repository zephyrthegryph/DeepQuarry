//! Sandboxed, bounded DM savefile state.
//!
//! The on-disk codec is `rustydream-savefile-v1`, not a claim of BYOND binary
//! compatibility. Runtime values and navigation are kept independent of that
//! codec so an evidenced BYOND codec can be introduced later.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use tempfile::NamedTempFile;
use thiserror::Error;

const FORMAT: &str = "rustydream-savefile-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavefileLimits {
    pub max_file_bytes: usize,
    pub max_entries: usize,
    pub max_depth: usize,
    pub max_collection_items: usize,
    pub max_string_bytes: usize,
    pub max_path_bytes: usize,
}

impl Default for SavefileLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 64 * 1024 * 1024,
            max_entries: 1_000_000,
            max_depth: 128,
            max_collection_items: 1_000_000,
            max_string_bytes: 16 * 1024 * 1024,
            max_path_bytes: 4 * 1024,
        }
    }
}

/// Durable identity token only. Loading it does not assert the referenced
/// object still exists; the world lifetime table must resolve generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SavedObjectReference {
    pub slot: u64,
    pub generation: u32,
}

/// DM values encoded without lossy JSON coercion. Number bits preserve NaN,
/// infinities, and signed zero exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SaveValue {
    Null,
    Bool(bool),
    NumberBits(u32),
    Text(String),
    List(Vec<SaveValue>),
    Assoc(Vec<(SaveValue, SaveValue)>),
    TypePath(String),
    ResourcePath(String),
    ObjectReference(SavedObjectReference),
}

impl SaveValue {
    pub fn number(value: f32) -> Self {
        Self::NumberBits(value.to_bits())
    }
    pub fn as_number(&self) -> Option<f32> {
        match self {
            Self::NumberBits(bits) => Some(f32::from_bits(*bits)),
            _ => None,
        }
    }
}

#[derive(Debug, Error)]
pub enum SavefileError {
    #[error("savefile path escapes the project root: {0:?}")]
    SandboxViolation(String),
    #[error("invalid savefile key or directory: {0:?}")]
    InvalidKey(String),
    #[error("savefile limit exceeded: {name} is {actual}, maximum {maximum}")]
    Limit {
        name: &'static str,
        actual: usize,
        maximum: usize,
    },
    #[error("unknown savefile format {0:?}")]
    UnknownFormat(String),
    #[error("duplicate savefile entry {0:?}")]
    DuplicateEntry(String),
    #[error("savefile I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("savefile JSON failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("atomic savefile replacement failed: {0}")]
    AtomicReplace(String),
    #[error("unsupported BYOND ExportText at line {line}: {message}")]
    ByondText { line: usize, message: String },
}

#[derive(Serialize, Deserialize)]
struct DiskSavefile {
    format: String,
    #[serde(default)]
    directories: Vec<String>,
    entries: Vec<DiskEntry>,
}

#[derive(Serialize, Deserialize)]
struct DiskEntry {
    path: String,
    value: SaveValue,
}

pub struct Savefile {
    project_root: PathBuf,
    file_path: PathBuf,
    current_dir: Vec<String>,
    directories: BTreeSet<String>,
    entries: BTreeMap<String, SaveValue>,
    limits: SavefileLimits,
    dirty: bool,
    eof: bool,
}

impl Savefile {
    /// Missing files open as empty savefiles, matching the DM null-on-read
    /// boundary rather than surfacing a host filesystem error.
    pub fn open(
        project_root: impl AsRef<Path>,
        relative_path: impl AsRef<Path>,
        limits: SavefileLimits,
    ) -> Result<Self, SavefileError> {
        let project_root = project_root.as_ref().canonicalize()?;
        let file_path = resolve_file_path(&project_root, relative_path.as_ref(), false)?;
        let (directories, entries) = if file_path.exists() {
            let metadata = fs::metadata(&file_path)?;
            check_limit("file bytes", metadata.len() as usize, limits.max_file_bytes)?;
            let bytes = fs::read(&file_path)?;
            // DM code commonly creates/truncates a savefile path before the
            // first value is written. An existing zero-byte file has the same
            // observable contents as a missing savefile and must not be fed to
            // the RustyDream JSON codec.
            if bytes.is_empty() {
                return Ok(Self {
                    project_root,
                    file_path,
                    current_dir: Vec::new(),
                    directories: BTreeSet::from(["/".to_owned()]),
                    entries: BTreeMap::new(),
                    limits,
                    dirty: false,
                    eof: false,
                });
            }
            let disk: DiskSavefile = serde_json::from_slice(&bytes)?;
            if disk.format != FORMAT {
                return Err(SavefileError::UnknownFormat(disk.format));
            }
            check_limit("entries", disk.entries.len(), limits.max_entries)?;
            let mut entries = BTreeMap::new();
            for entry in disk.entries {
                let path = if entry.path == "/" {
                    "/".to_owned()
                } else {
                    canonical_saved_path(&[], &entry.path, limits)?
                };
                validate_value(&entry.value, limits, 0)?;
                if entries.insert(path.clone(), entry.value).is_some() {
                    return Err(SavefileError::DuplicateEntry(path));
                }
            }
            let mut directories = BTreeSet::from(["/".to_owned()]);
            for directory in disk.directories {
                let segments = resolve_segments(&[], &directory, true, limits)?;
                directories.insert(directory_path(&segments));
            }
            for path in entries.keys() {
                insert_ancestor_directories(&mut directories, path);
            }
            (directories, entries)
        } else {
            (BTreeSet::from(["/".to_owned()]), BTreeMap::new())
        };
        Ok(Self {
            project_root,
            file_path,
            current_dir: Vec::new(),
            directories,
            entries,
            limits,
            dirty: false,
            eof: false,
        })
    }

    pub fn current_dir(&self) -> String {
        if self.current_dir.is_empty() {
            "/".to_owned()
        } else {
            format!("/{}/", self.current_dir.join("/"))
        }
    }

    /// Change `dir`; absolute paths start at root, relative paths start at the
    /// current directory, and `..` cannot navigate above root.
    pub fn set_current_dir(&mut self, directory: &str) -> Result<(), SavefileError> {
        self.current_dir = resolve_segments(&self.current_dir, directory, true, self.limits)?;
        self.directories.insert(directory_path(&self.current_dir));
        self.eof = false;
        Ok(())
    }

    pub fn eof(&self) -> bool {
        self.eof
    }

    pub fn set_eof(&mut self, value: i32) {
        if value == 0 {
            self.eof = false;
            return;
        }
        if value == -1 {
            self.dirty |= self
                .entries
                .remove(&directory_path(&self.current_dir))
                .is_some();
        }
        self.eof = true;
    }

    /// Implements the semantic boundary of `savefile[key] << value`.
    pub fn write(&mut self, key: &str, value: SaveValue) -> Result<(), SavefileError> {
        validate_value(&value, self.limits, 0)?;
        let path = canonical_saved_path(&self.current_dir, key, self.limits)?;
        if !self.entries.contains_key(&path) {
            check_limit("entries", self.entries.len() + 1, self.limits.max_entries)?;
        }
        insert_ancestor_directories(&mut self.directories, &path);
        self.entries.insert(path, value);
        self.dirty = true;
        Ok(())
    }

    /// Implements `savefile[key] >> value`. Missing keys return `None`, which
    /// the VM maps to DM null. Reads never consume or mutate the entry.
    pub fn read(&self, key: &str) -> Result<Option<SaveValue>, SavefileError> {
        let path = canonical_saved_path(&self.current_dir, key, self.limits)?;
        Ok(self.entries.get(&path).cloned())
    }

    /// OpenDream-compatible indexed read: seeking an absent path creates a
    /// directory node and yields DM null.
    pub fn read_dm_index(&mut self, key: &str) -> Result<Option<SaveValue>, SavefileError> {
        let path = canonical_saved_path(&self.current_dir, key, self.limits)?;
        if !self.entries.contains_key(&path) && self.directories.insert(path.clone()) {
            self.dirty = true;
        }
        Ok(self.entries.get(&path).cloned())
    }

    pub fn write_current(&mut self, value: SaveValue) -> Result<(), SavefileError> {
        validate_value(&value, self.limits, 0)?;
        let path = directory_path(&self.current_dir);
        if !self.entries.contains_key(&path) {
            check_limit("entries", self.entries.len() + 1, self.limits.max_entries)?;
        }
        self.entries.insert(path, value);
        self.dirty = true;
        Ok(())
    }

    pub fn input_current(&mut self) -> Option<SaveValue> {
        self.eof = true;
        self.entries
            .get(&directory_path(&self.current_dir))
            .cloned()
    }

    pub fn directory_entries(&self) -> Vec<String> {
        let current = directory_path(&self.current_dir);
        let prefix = if current == "/" {
            "/".to_owned()
        } else {
            format!("{current}/")
        };
        let mut names = BTreeSet::new();
        for path in self.entries.keys().chain(self.directories.iter()) {
            if let Some(rest) = path.strip_prefix(&prefix) {
                if !rest.is_empty() {
                    names.insert(rest.split('/').next().unwrap().to_owned());
                }
            }
        }
        names.into_iter().collect()
    }

    pub fn add_directory(&mut self, name: &str) -> Result<(), SavefileError> {
        let path = canonical_saved_path(&self.current_dir, name, self.limits)?;
        self.dirty |= self.directories.insert(path);
        Ok(())
    }

    pub fn remove(&mut self, key: &str) -> Result<Option<SaveValue>, SavefileError> {
        let path = canonical_saved_path(&self.current_dir, key, self.limits)?;
        let removed = self.entries.remove(&path);
        self.dirty |= removed.is_some();
        Ok(removed)
    }

    pub fn remove_tree(&mut self, key: &str) -> Result<bool, SavefileError> {
        let path = canonical_saved_path(&self.current_dir, key, self.limits)?;
        let prefix = format!("{path}/");
        let before = self.entries.len() + self.directories.len();
        self.entries
            .retain(|entry, _| entry != &path && !entry.starts_with(&prefix));
        self.directories
            .retain(|entry| entry != &path && !entry.starts_with(&prefix));
        let changed = before != self.entries.len() + self.directories.len();
        self.dirty |= changed;
        Ok(changed)
    }

    pub fn rename_tree(&mut self, key: &str, new_name: &str) -> Result<bool, SavefileError> {
        if new_name.contains('/') || matches!(new_name, "" | "." | "..") {
            return Err(SavefileError::InvalidKey(new_name.to_owned()));
        }
        let from = canonical_saved_path(&self.current_dir, key, self.limits)?;
        let to = canonical_saved_path(&self.current_dir, new_name, self.limits)?;
        let prefix = format!("{from}/");
        let values = self
            .entries
            .iter()
            .filter(|(path, _)| *path == &from || path.starts_with(&prefix))
            .map(|(path, value)| (path.clone(), value.clone()))
            .collect::<Vec<_>>();
        let directories = self
            .directories
            .iter()
            .filter(|path| *path == &from || path.starts_with(&prefix))
            .cloned()
            .collect::<Vec<_>>();
        if values.is_empty() && directories.is_empty() {
            return Ok(false);
        }
        self.remove_tree(new_name)?;
        self.remove_tree(key)?;
        for (path, value) in values {
            self.entries
                .insert(format!("{to}{}", &path[from.len()..]), value);
        }
        for path in directories {
            self.directories
                .insert(format!("{to}{}", &path[from.len()..]));
        }
        self.dirty = true;
        Ok(true)
    }

    pub fn export_text(&self, key: &str) -> Result<Option<String>, SavefileError> {
        self.read(key)?
            .map(|value| serde_json::to_string(&value).map_err(SavefileError::from))
            .transpose()
    }

    pub fn import_text(&mut self, key: &str, text: &str) -> Result<(), SavefileError> {
        check_limit("text bytes", text.len(), self.limits.max_file_bytes)?;
        let value: SaveValue = serde_json::from_str(text)?;
        self.write(key, value)
    }

    /// Import the conservative primitive subset emitted by BYOND's
    /// `savefile.ExportText()`. Unsupported constructs fail before the caller
    /// flushes, so migration never guesses at object, resource, or list data.
    pub fn import_byond_export_text(&mut self, text: &str) -> Result<(), SavefileError> {
        check_limit("text bytes", text.len(), self.limits.max_file_bytes)?;
        let mut parents: Vec<String> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            if raw.trim().is_empty() {
                continue;
            }
            let indent = raw.bytes().take_while(|byte| *byte == b'\t').count();
            if raw[..indent].bytes().any(|byte| byte != b'\t') || indent > parents.len() {
                return Err(SavefileError::ByondText {
                    line: line_number,
                    message: "invalid indentation".into(),
                });
            }
            parents.truncate(indent);
            self.current_dir = parents.clone();
            let body = raw[indent..].trim_end();
            if let Some((name, encoded)) = body.split_once(" = ") {
                let name = name.trim();
                if name.is_empty() || name == "." {
                    return Err(SavefileError::ByondText {
                        line: line_number,
                        message: "root/current-buffer assignments are not yet supported".into(),
                    });
                }
                let value = parse_byond_primitive(encoded.trim(), line_number)?;
                self.write(name, value)?;
            } else {
                if body.contains(['(', ')', '{', '}']) {
                    return Err(SavefileError::ByondText {
                        line: line_number,
                        message: format!("unsupported value or object syntax {body:?}"),
                    });
                }
                self.add_directory(body)?;
                parents.push(body.to_owned());
            }
        }
        self.current_dir.clear();
        self.eof = false;
        Ok(())
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Write, fsync, and atomically replace the prior container through a
    /// temporary file in the same directory. Drop never performs implicit I/O.
    pub fn flush(&mut self) -> Result<(), SavefileError> {
        if !self.dirty {
            return Ok(());
        }
        let file_path = resolve_file_path(
            &self.project_root,
            self.file_path
                .strip_prefix(&self.project_root)
                .map_err(|_| {
                    SavefileError::SandboxViolation(self.file_path.display().to_string())
                })?,
            true,
        )?;
        let disk = DiskSavefile {
            format: FORMAT.to_owned(),
            directories: self
                .directories
                .iter()
                .filter(|path| path.as_str() != "/")
                .cloned()
                .collect(),
            entries: self
                .entries
                .iter()
                .map(|(path, value)| DiskEntry {
                    path: path.clone(),
                    value: value.clone(),
                })
                .collect(),
        };
        let bytes = serde_json::to_vec(&disk)?;
        check_limit("file bytes", bytes.len(), self.limits.max_file_bytes)?;
        let parent = file_path
            .parent()
            .ok_or_else(|| SavefileError::SandboxViolation(file_path.display().to_string()))?;
        let mut temporary = NamedTempFile::new_in(parent)?;
        temporary.write_all(&bytes)?;
        temporary.as_file_mut().sync_all()?;
        temporary
            .persist(&file_path)
            .map_err(|error| SavefileError::AtomicReplace(error.error.to_string()))?;
        if let Ok(directory) = fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        self.file_path = file_path;
        self.dirty = false;
        Ok(())
    }
}

fn parse_byond_primitive(encoded: &str, line: usize) -> Result<SaveValue, SavefileError> {
    if encoded == "null" {
        return Ok(SaveValue::Null);
    }
    if encoded.starts_with('"') && encoded.ends_with('"') && encoded.len() >= 2 {
        let inner = &encoded[1..encoded.len() - 1];
        if inner.contains(['\\', '"', '\n', '\r']) {
            return Err(SavefileError::ByondText {
                line,
                message: "escaped or multiline strings require the full ExportText grammar".into(),
            });
        }
        return Ok(SaveValue::Text(inner.to_owned()));
    }
    if let Ok(number) = encoded.parse::<f32>() {
        return Ok(SaveValue::number(number));
    }
    Err(SavefileError::ByondText {
        line,
        message: format!("unsupported primitive {encoded:?}"),
    })
}

fn validate_value(
    value: &SaveValue,
    limits: SavefileLimits,
    depth: usize,
) -> Result<(), SavefileError> {
    check_limit("value depth", depth, limits.max_depth)?;
    match value {
        SaveValue::Text(text) | SaveValue::TypePath(text) | SaveValue::ResourcePath(text) => {
            check_limit("string bytes", text.len(), limits.max_string_bytes)?
        }
        SaveValue::List(values) => {
            check_limit(
                "collection items",
                values.len(),
                limits.max_collection_items,
            )?;
            for value in values {
                validate_value(value, limits, depth + 1)?;
            }
        }
        SaveValue::Assoc(values) => {
            check_limit(
                "collection items",
                values.len(),
                limits.max_collection_items,
            )?;
            for (key, value) in values {
                validate_value(key, limits, depth + 1)?;
                validate_value(value, limits, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn canonical_saved_path(
    base: &[String],
    key: &str,
    limits: SavefileLimits,
) -> Result<String, SavefileError> {
    let segments = resolve_segments(base, key, false, limits)?;
    if segments.is_empty() {
        return Err(SavefileError::InvalidKey(key.to_owned()));
    }
    Ok(format!("/{}", segments.join("/")))
}

fn directory_path(segments: &[String]) -> String {
    if segments.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", segments.join("/"))
    }
}

fn insert_ancestor_directories(directories: &mut BTreeSet<String>, path: &str) {
    directories.insert("/".to_owned());
    let mut current = String::new();
    let segments = path.trim_start_matches('/').split('/').collect::<Vec<_>>();
    for segment in segments.iter().take(segments.len().saturating_sub(1)) {
        current.push('/');
        current.push_str(segment);
        directories.insert(current.clone());
    }
}

fn resolve_segments(
    base: &[String],
    path: &str,
    directory: bool,
    limits: SavefileLimits,
) -> Result<Vec<String>, SavefileError> {
    check_limit("path bytes", path.len(), limits.max_path_bytes)?;
    if path.is_empty() || path.as_bytes().contains(&0) || path.contains('\\') {
        return Err(SavefileError::InvalidKey(path.to_owned()));
    }
    let mut segments = if path.starts_with('/') {
        Vec::new()
    } else {
        base.to_vec()
    };
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return Err(SavefileError::InvalidKey(path.to_owned()));
                }
            }
            value => {
                check_limit("path depth", segments.len() + 1, limits.max_depth)?;
                segments.push(value.to_owned());
            }
        }
    }
    if !directory && path.ends_with('/') {
        return Err(SavefileError::InvalidKey(path.to_owned()));
    }
    Ok(segments)
}

fn resolve_file_path(
    root: &Path,
    relative: &Path,
    create_parents: bool,
) -> Result<PathBuf, SavefileError> {
    if relative.is_absolute()
        || relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(SavefileError::SandboxViolation(
            relative.display().to_string(),
        ));
    }
    let mut current = root.to_owned();
    let components = relative.components().collect::<Vec<_>>();
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(name) = component else {
            unreachable!()
        };
        let next = current.join(name);
        if index + 1 == components.len() {
            if next.exists() {
                let canonical = next.canonicalize()?;
                if !canonical.starts_with(root) {
                    return Err(SavefileError::SandboxViolation(
                        relative.display().to_string(),
                    ));
                }
                return Ok(canonical);
            }
            return Ok(next);
        }
        if !next.exists() {
            if !create_parents {
                return Ok(root.join(relative));
            }
            fs::create_dir(&next)?;
        }
        current = next.canonicalize()?;
        if !current.starts_with(root) {
            return Err(SavefileError::SandboxViolation(
                relative.display().to_string(),
            ));
        }
    }
    Err(SavefileError::SandboxViolation(
        relative.display().to_string(),
    ))
}

fn check_limit(name: &'static str, actual: usize, maximum: usize) -> Result<(), SavefileError> {
    if actual > maximum {
        Err(SavefileError::Limit {
            name,
            actual,
            maximum,
        })
    } else {
        Ok(())
    }
}
