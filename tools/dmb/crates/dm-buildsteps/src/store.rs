//! The per-file facts store: what each step learned from a file's text, kept by the file's size and mtime (nanoseconds), so a run
//! after a few edits reads only those files. A fact is a pure function of the file's text, so a hit gives what a read would (the
//! same rule as `tools/build/dm_filecache.py`). `data/dme-gen-cache/native-steps.json`; `DQ_DME_CACHE=0` or `CI` turns it off, a
//! missing or corrupt store is a miss (`DQ_FULL_CHECKS` turns it off too), and entries of files a run did not ask about are dropped on save.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Bump when a fact's computation changes.
const VERSION: &str = "native-steps-2";

/// One variant table's rows in file order: `(key, [(var, expression)])`.
pub type TableRows = (String, Vec<(String, Vec<(String, String)>)>);

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Facts {
    pub size: u64,
    pub mtime: i64,
    /// `gen_dme`'s raw `#include` targets (universal-newline text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inc: Option<Vec<String>>,
    /// validate-dme's active and commented `.dm` includes (raw text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vinc: Option<(Vec<String>, Vec<String>)>,
    /// The census's declared types whose parent is a variant family (only those decide a stub).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub census: Option<Vec<String>>,
    /// Whether the file names `dq_variants_`, and its variant tables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<(bool, Vec<TableRows>)>,
}

#[derive(Serialize, Deserialize, Default)]
struct Disk {
    version: String,
    #[serde(default)]
    registry: String,
    #[serde(default)]
    files: HashMap<String, Facts>,
    #[serde(default)]
    ignored: Option<(String, Vec<String>)>,
    #[serde(default)]
    dme_memo: Option<(String, String)>,
}

pub struct Store {
    path: PathBuf,
    root: PathBuf,
    enabled: bool,
    disk: Disk,
    used: HashSet<String>,
    dirty: bool,
    pub reads: usize,
}

/// The store is a local convenience: `DQ_DME_CACHE=0`, `DQ_FULL_CHECKS` or `CI` reads every file again (as the Python generators and
/// the build tool's checks did).
pub fn cache_enabled() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    std::env::var("DQ_DME_CACHE").map_or(true, |v| v != "0") && !set("CI") && !set("DQ_FULL_CHECKS")
}

impl Store {
    pub fn open(root: &Path) -> Store {
        Self::open_at(root, root.join("data").join("dme-gen-cache").join("native-steps.json"), cache_enabled())
    }

    pub fn open_at(root: &Path, path: PathBuf, enabled: bool) -> Store {
        let disk = if enabled {
            std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Disk>(&bytes).ok())
                .filter(|d| d.version == VERSION)
                .unwrap_or_default()
        } else {
            Disk::default()
        };
        Store { path, root: root.to_path_buf(), enabled, disk, used: HashSet::new(), dirty: false, reads: 0 }
    }

    /// The facts of `rel` at this stat (emptied when the stat moved).
    pub fn facts(&mut self, rel: &str, size: u64, mtime: i64) -> &mut Facts {
        self.used.insert(rel.to_string());
        let entry = self.disk.files.entry(rel.to_string()).or_insert_with(|| Facts { size: u64::MAX, ..Facts::default() });
        if entry.size != size || entry.mtime != mtime {
            *entry = Facts { size, mtime, ..Facts::default() };
        }
        entry
    }

    /// A fact was computed (the store needs writing).
    pub fn mark(&mut self) {
        if std::env::var_os("DQ_STEPS_TRACE").is_some() {
            eprintln!("steps trace: computed a fact (read #{})", self.reads + 1);
        }
        self.reads += 1;
        self.dirty |= self.enabled;
    }

    /// The census facts are filtered by the variant families: a different family set drops them.
    pub fn set_registry(&mut self, key: &str) {
        if self.disk.registry != key {
            for f in self.disk.files.values_mut() {
                f.census = None;
            }
            self.disk.registry = key.to_string();
            self.dirty |= self.enabled;
        }
    }

    pub fn ignored(&self, key: &str) -> Option<Vec<String>> {
        if !self.enabled {
            return None;
        }
        self.disk.ignored.as_ref().filter(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    pub fn put_ignored(&mut self, key: String, value: Vec<String>) {
        if self.enabled {
            self.disk.ignored = Some((key, value));
            self.dirty = true;
        }
    }

    pub fn memo(&self, key: &str) -> Option<String> {
        if !self.enabled {
            return None;
        }
        self.disk.dme_memo.as_ref().filter(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    pub fn put_memo(&mut self, key: String, text: String) {
        if self.enabled {
            self.disk.dme_memo = Some((key, text));
            self.dirty = true;
        }
    }

    /// Writes the store when something changed; `keep_unused` keeps the facts of files this run did not ask about (a run of one
    /// step must not drop another step's facts) unless the file is gone. `present` answers that from the run's own walk where it
    /// can (Some), so only files outside every walked directory are stat-ed.
    pub fn save(&mut self, keep_unused: bool) {
        self.save_with(keep_unused, |_| None)
    }

    pub fn save_with(&mut self, keep_unused: bool, present: impl Fn(&str) -> Option<bool>) {
        if !self.enabled {
            return;
        }
        let before = self.disk.files.len();
        let used = &self.used;
        if keep_unused {
            // A step that saw part of the tree keeps the other steps' facts, but not those of files that are gone.
            let root = self.root.clone();
            self.disk.files.retain(|k, _| used.contains(k) || present(k).unwrap_or_else(|| root.join(k).exists()));
        } else {
            self.disk.files.retain(|k, _| used.contains(k));
        }
        self.dirty |= self.disk.files.len() != before;
        if !self.dirty {
            return;
        }
        self.disk.version = VERSION.to_string();
        let Ok(bytes) = serde_json::to_vec(&self.disk) else { return };
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = self.path.with_extension(format!("json.{}.tmp", std::process::id()));
        if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &self.path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        self.dirty = false;
    }
}
