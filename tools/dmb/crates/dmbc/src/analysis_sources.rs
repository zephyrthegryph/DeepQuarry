//! One-shot transfer from hosted generation to the native compiler. No path
//! alone is a proof. Require the same open-file identity, size and timestamp
//! as the compiler's snapshot, then include it in the usual final validation.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
struct Handoff {
    files: HashMap<PathBuf, (Stamp, Vec<u8>)>,
    used: usize,
}
static SOURCES: std::sync::LazyLock<Mutex<Handoff>> = std::sync::LazyLock::new(Default::default);

impl Handoff {
    fn take(&mut self, path: &Path) -> Option<(Stamp, Vec<u8>)> {
        let entry = self.files.remove(path)?;
        self.used -= entry.1.len();
        Some(entry)
    }
    fn offer(&mut self, path: &Path, stamp: Stamp, bytes: &[u8]) {
        self.take(path);
        if self.used + bytes.len() <= 96 * 1024 * 1024 && self.files.len() < 32768 {
            self.files.insert(path.to_owned(), (stamp, bytes.to_vec()));
            self.used += bytes.len();
        }
    }
}

pub(crate) fn read(path: &Path) -> Option<Vec<u8>> {
    if path.extension()? != "dm" || !path.is_absolute() || inputs_verify() {
        return None;
    }
    let (stamp, bytes) = FileSystemInputs::read_handle(path).ok()?;
    if stamp.file_id.is_some() && stamp.size == bytes.len() as u64 {
        SOURCES.lock().ok()?.offer(path, stamp, &bytes);
    }
    Some(bytes)
}

pub(super) fn consume(path: &Path, stamp: &Stamp) -> Option<CapturedInputRead> {
    if inputs_verify() || stamp.file_id.is_none() {
        return None;
    }
    let (saved, bytes) = SOURCES.lock().ok()?.take(path)?;
    (saved == *stamp).then(|| CapturedInputRead::new(saved, bytes))
}

#[test]
fn changed_generation_input_and_double_consume_miss() {
    let path = std::env::temp_dir().join("fluff-analysis-source-test.dm");
    let stamp = Stamp { file_id: Some(34), modified_ns: 1, size: 1 };
    let put = || SOURCES.lock().unwrap().offer(&path, stamp.clone(), b"a");
    put();
    assert!(consume(&path, &Stamp { modified_ns: 2, ..stamp.clone() }).is_none());
    if !inputs_verify() {
        put();
        assert_eq!(consume(&path, &stamp).unwrap().bytes(), b"a");
        assert!(consume(&path, &stamp).is_none());
    }
}
