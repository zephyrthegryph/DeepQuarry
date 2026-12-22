//! Portable page manifests stored through the compiler's mapped record store.
//! They only schedule source reads. They never establish the contents of a file.
use super::{Rows, BUCKETS};
use crate::stored_records::StoredRecords;
use dm_cache::RecordKey;
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};

fn key(data: u128, version: u32) -> RecordKey {
    RecordKey {
        stage: 32,
        version,
        content: data,
    }
}
fn slot(manifest: u128, defines: &BTreeMap<String, String>) -> RecordKey {
    // Manifest contents and the macro view are portable between checkouts.
    // The resulting key grants no authority to reuse file contents.
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    hash.update(&manifest.to_le_bytes());
    for (name, value) in defines {
        for input in [name, value] {
            hash.update(&(input.len() as u64).to_le_bytes());
            hash.update(input.as_bytes());
        }
    }
    key(hash.digest128(), 3)
}
const MAX_PATH: usize = 32768;
const MAX_FILES: usize = 131072;
fn source(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PATH
        && !name.contains([':', '\0'])
        && Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dm"))
}
fn decode(data: &[u8], id: u128, root: &Path, limit: usize) -> Option<Vec<PathBuf>> {
    if dm_query::hash_bytes(data) != id {
        return None;
    }
    let mut cursor = data;
    let mut paths = Vec::new();
    while !cursor.is_empty() {
        if paths.len() >= limit {
            return None;
        }
        let size = u32::from_le_bytes(cursor.get(..4)?.try_into().ok()?) as usize;
        if size > MAX_PATH {
            return None;
        }
        let name = std::str::from_utf8(cursor.get(4..4 + size)?).ok()?;
        if !source(name) {
            return None;
        }
        cursor = cursor.get(4 + size + 16..)?;
        paths.push(root.join(name));
    }
    Some(paths)
}
pub fn restore(
    store: &StoredRecords,
    project: &Path,
    defines: &BTreeMap<String, String>,
    manifest: &dm_preprocess::regions::prepared_source::PreparedSource,
) -> Option<Vec<PathBuf>> {
    let root = project.parent()?;
    let index = store.get(
        slot(
            dm_query::hash_bytes(manifest.original().as_str().as_bytes()),
            defines,
        ),
        |data| (data.len() == BUCKETS * 16).then(|| data.to_vec()),
    )?;
    let mut files = Vec::new();
    for chunk in index.chunks_exact(16) {
        let id = u128::from_le_bytes(chunk.try_into().ok()?);
        if id == dm_query::hash_bytes(&[]) {
            continue;
        }
        let remaining = MAX_FILES.checked_sub(files.len())?;
        files.extend(store.get(key(id, 2), |bytes| decode(bytes, id, root, remaining))?);
    }
    Some(files)
}
pub fn stage(
    store: &StoredRecords,
    project: &Path,
    defines: &BTreeMap<String, String>,
    frontend: &dm_tree::frontend::ColdFrontend,
) {
    let Some(root) = project.parent() else { return };
    let Some(manifest) = frontend.plan.source_texts.get(project) else {
        return;
    };
    let mut groups: Vec<Rows> = (0..BUCKETS).map(|_| Rows::new()).collect();
    for file in frontend.files.iter().filter(|f| f.captured) {
        let Ok(path) = file.path.strip_prefix(root) else {
            continue;
        };
        if !path.to_str().is_some_and(source) {
            continue;
        }
        let bucket = super::bucket(path);
        groups[bucket].insert(
            (true, path.to_owned()),
            dm_query::hash_bytes(file.text.as_str().as_bytes()),
        );
    }
    let mut index = Vec::with_capacity(BUCKETS * 16);
    let mut payload = Vec::new();
    for rows in groups {
        payload.clear();
        for ((_, path), hash) in rows {
            let bytes = path.as_os_str().as_encoded_bytes();
            payload.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            payload.extend_from_slice(bytes);
            payload.extend_from_slice(&hash.to_le_bytes());
        }
        let id = dm_query::hash_bytes(&payload);
        index.extend_from_slice(&id.to_le_bytes());
        if !payload.is_empty()
            && store
                .get(key(id, 2), |old| (old == payload).then_some(()))
                .is_none()
        {
            store.put(key(id, 2), std::mem::take(&mut payload));
        }
    }
    let pointer = slot(dm_query::hash_bytes(manifest.as_str().as_bytes()), defines);
    if store.get(pointer, |old| Some(old == index)) != Some(true) {
        store.put(pointer, index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roster_keys_isolate_macro_views_and_manifest_changes() {
        let game = BTreeMap::new();
        let tests = BTreeMap::from([("CITESTING".to_owned(), String::new())]);
        assert_ne!(slot(1, &game).content, slot(1, &tests).content);
        assert_ne!(slot(1, &game).content, slot(2, &game).content);
    }
    #[test]
    fn page_rejects_external_or_partial_reads() {
        for name in [
            "../secret.dm",
            "/absolute.dm",
            "x:stream.dm",
            "not.dm.txt",
            "sub/a.dm",
        ] {
            let mut data = (name.len() as u32).to_le_bytes().to_vec();
            data.extend_from_slice(name.as_bytes());
            data.extend_from_slice(&42u128.to_le_bytes());
            let id = dm_query::hash_bytes(&data);
            assert_eq!(
                decode(&data, id, Path::new("root"), 1).is_some(),
                name == "sub/a.dm"
            );
            assert!(decode(&data, id, Path::new("root"), 0).is_none());
            data.pop();
            assert!(decode(&data, id, Path::new("root"), 1).is_none());
            assert!(decode(&data, dm_query::hash_bytes(&data), Path::new("root"), 1).is_none());
        }
    }
}
