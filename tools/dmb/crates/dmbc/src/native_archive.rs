//! Immutable native bundle archives. The lookup key describes ordered input
//! records. A previous path is a hint only: authenticate the linked inode
//! before admitting it, including when two worktrees share the payload.
use crate::publish::PairStore;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

type Key = [u8; 32];
type Published = (Key, PathBuf, Key);
static RECENT: Mutex<VecDeque<Published>> = Mutex::new(VecDeque::new());

pub(super) fn key<P>(publication: &rd_compiler::ProjectPublication<P>) -> Key {
    let resources = &publication.capture().expect("published assets").resources;
    // ResourceSet fingerprints include ordered names and payloads, but the
    // wire header also has IDs, encoding kinds and timestamps.
    let mut digest = Sha256::new();
    digest.update(resources.fingerprint);
    for input in &resources.inputs {
        let n = &input.named;
        digest.update([n.kind]);
        for value in [n.id, n.timestamp, n.source_timestamp, n.declared_size] {
            digest.update(value.to_le_bytes());
        }
    }
    digest.finalize().into()
}

pub(super) fn remember(key: Key, path: PathBuf, digest: Key) {
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    recent.retain(|v| v.0 != key);
    recent.push_front((key, path, digest));
    recent.truncate(32);
}

pub(super) fn publish<P>(
    publication: &rd_compiler::ProjectPublication<P>,
    key: Key,
    destination: &Path,
    reuse: bool,
) -> io::Result<(usize, Key, bool)> {
    if reuse && std::env::var_os("DMB_INSTALL_LINK").is_none_or(|v| v != "0") {
        let prior = RECENT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|v| v.0 == key)
            .cloned();
        if let Some((_, source, expected)) = prior {
            if let Ok(hit) = link_verified(&source, destination, expected) {
                return Ok(hit);
            }
        }
    }
    let file = fs::File::create_new(destination)?;
    let (len, digest) = publication.write_archive(&file)?;
    if reuse && std::env::var_os("DMB_INSTALL_LINK").is_none_or(|v| v != "0") {
        let mut permissions = file.metadata()?.permissions();
        permissions.set_readonly(true);
        file.set_permissions(permissions)?;
    }
    Ok((len, digest, false))
}

type Image = std::sync::Weak<rd_compiler::Build>;
static IMAGES: Mutex<VecDeque<(Image, PathBuf, Key)>> = Mutex::new(VecDeque::new());

pub(super) fn sibling(identity: &Image) -> Option<(PathBuf, Key)> {
    let cache = IMAGES.lock().ok()?;
    cache
        .iter()
        .find(|v| v.0.ptr_eq(identity))
        .map(|v| (v.1.clone(), v.2))
}

/// Only one distinct linked layout may stay resident for identical sibling
/// checkouts. Other layouts use their sealed pages immediately.
pub(super) fn remember_image(identity: Image, path: PathBuf, digest: Key) -> bool {
    let mut cache = IMAGES.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|v| v.0.strong_count() > 0 && !v.0.ptr_eq(&identity));
    if !cache.is_empty() {
        return false;
    }
    cache.push_front((identity, path, digest));
    true
}

pub(super) fn link_verified(
    source: &Path,
    destination: &Path,
    expected: Key,
) -> io::Result<(usize, Key, bool)> {
    if fs::symlink_metadata(source).is_ok_and(|m| m.is_file() && m.permissions().readonly())
        && fs::hard_link(source, destination).is_ok()
    {
        let verify = || -> io::Result<Option<usize>> {
            if !fs::symlink_metadata(destination)?.is_file() {
                return Ok(None);
            }
            let mut file = fs::File::open(destination)?;
            let mut hash = Sha256::new();
            let len = io::copy(&mut file, &mut hash)?;
            Ok((Key::from(hash.finalize()) == expected).then_some(len as usize))
        };
        if let Ok(Some(len)) = verify() {
            return Ok((len, expected, true));
        }
        PairStore::discard_native_link(destination);
    }
    Err(io::Error::other(
        "prior resource archive unavailable or corrupt",
    ))
}
