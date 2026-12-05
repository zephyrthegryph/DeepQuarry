//! One shared publication lease protects overlapping destinations across stores.
//!
//! Conservatively serializes conventional pair installation, including aliases
//! and absent destination parents. Encoding and immutable staging precede this
//! lease. No registry, destination parent creation, or path hash authority.
use super::*;
use std::time::{Duration, Instant};
pub(super) fn acquire() -> io::Result<File> {
    acquire_at(&control_root()?)
}
/// One lease directory per machine (every store, every worktree): under the machine cache root when there is one
/// (`TOOLS_CACHE_ROOT`, `E:/fluff-cache`), else the user's cache directory.
fn control_root() -> io::Result<PathBuf> {
    dm_cache::machine_cache_root()
        .or_else(dm_cache::user_cache_dir)
        .map(|root| root.join("dmbd").join("publication-leases"))
        .ok_or_else(|| invalid("publication lease control root unavailable: set TOOLS_CACHE_ROOT"))
}
fn open(root: &Path) -> io::Result<File> {
    fs::create_dir_all(root)?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("publication.lock"))
}
fn acquire_at(root: &Path) -> io::Result<File> {
    let deadline = Instant::now() + Duration::from_secs(300);
    let file = open(root)?;
    crate::request_lease::acquire_before(&file, deadline)?;
    Ok(file)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_stores_contend_on_shared_publication_lease() {
        let first = super::super::tests::store();
        let second = super::super::tests::store();
        assert_ne!(first.root, second.root);
        let control = first.root.join("shared-lease-control");
        let owner = acquire_at(&control).unwrap();
        let contender = open(&control).unwrap();
        assert!(fs2::FileExt::try_lock_exclusive(&contender).is_err());
        assert!(!first.root.join("absent-output").exists());
        assert!(!second.root.join("absent-output").exists());
        drop(owner);
        crate::request_lease::acquire(&contender).unwrap();
    }
}
