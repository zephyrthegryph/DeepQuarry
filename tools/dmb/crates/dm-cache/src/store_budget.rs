//! Size budget for the shared cache directory, by recency of use.
//!
//! Every compiler build writes new immutable segments (a cold build of the production tree publishes about 700 MB of
//! lowering records keyed by the compiler's identity), and nothing removed them until they were 14 days old: the shared
//! cache reached 107 GB in three days, and every request opens the index of every segment (about 2.4 GB of heap at
//! that size, plus the open time). A segment's modification time is therefore kept meaningful: a segment that served a
//! record is touched (at most once per interval, `touch_used_segments`), and `evict_to_budget` deletes the least recently
//! used segments until the directory fits a byte budget. Segments are disposable memos: an evicted record is recomputed
//! and republished by the next compile that needs it; nothing here changes what any compile produces.
use super::*;
use std::time::{Duration, SystemTime};

#[derive(Debug, Default)]
pub struct BudgetReport {
    pub total_before: u64,
    pub total_after: u64,
    pub leaves: usize,
    pub deleted: usize,
    pub deleted_bytes: u64,
    pub deferred: usize,
    pub protected: usize,
    /// Leaves deleted for age alone (`max_age`), whatever the size.
    pub aged: usize,
    /// Staging files of a direct publish that never finished (a daemon killed or crashed mid-publish), deleted.
    pub orphans: usize,
    pub orphan_bytes: u64,
}

/// A direct publish (`Cache::publish_bytes`) stages `.{id:032x}-{pid}-{stamp}-{nonce}.tmp` in the cache root and renames it
/// within the same call; one older than this belongs to a process that died mid-publish. Such files are not segments, so the
/// size budget never counted or removed them (each can be as large as a segment).
pub const ORPHAN_TMP_AGE: Duration = Duration::from_secs(60 * 60);

/// Whether `name` is a direct publish's staging file (and nothing else that may live in the cache root).
pub(crate) fn direct_publish_staging_name(name: &str) -> bool {
    let Some(body) = name.strip_prefix('.').and_then(|rest| rest.strip_suffix(".tmp")) else {
        return false;
    };
    let mut parts = body.split('-');
    let id = parts.next().is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    let digits = |part: Option<&str>| part.is_some_and(|s| !s.is_empty() && s.len() <= 39 && s.bytes().all(|b| b.is_ascii_digit()));
    id && digits(parts.next()) && digits(parts.next()) && digits(parts.next()) && parts.next().is_none()
}

impl CacheSnapshot {
    /// Set the modification time of every segment that served a record to `now`, unless it was already touched within
    /// `interval`. Best effort: a segment that cannot be opened for writing (deleted, held) is skipped. Returns the number touched.
    pub fn touch_used_segments(&self, now: SystemTime, interval: Duration) -> usize {
        let used: Vec<usize> = self
            .used_segments
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .copied()
            .collect();
        let mut touched = 0;
        for ordinal in used {
            let Some((path, _)) = self.segments.get(ordinal) else { continue };
            let Ok(metadata) = fs::symlink_metadata(path) else { continue };
            if !metadata.is_file() {
                continue;
            }
            let recent = metadata
                .modified()
                .ok()
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|age| age < interval);
            if recent {
                continue;
            }
            let opened = fs::OpenOptions::new().write(true).open(path);
            if opened.and_then(|file| file.set_modified(now)).is_ok() {
                touched += 1;
            }
        }
        touched
    }
}

impl Cache {
    /// Delete the least recently modified segment and group leaves until the directory holds at most `budget_bytes`.
    /// Only the single newest leaf, and only while it is younger than `min_age`, is spared (a build in progress is
    /// publishing it): a budget that exempted every recent leaf was never met, because compiles keep rewriting
    /// multi-GB segments (22.7 GB on a 16 GB budget). A leaf some process holds open cannot be deleted (a Windows
    /// sharing violation: it is in use right now) and is skipped and counted. Takes the
    /// maintenance lock without waiting; a compaction in progress yields `CacheError::Busy`.
    pub fn evict_to_budget(
        &self,
        now: SystemTime,
        budget_bytes: u64,
        min_age: Duration,
    ) -> Result<BudgetReport, CacheError> {
        self.evict_to_limits(now, budget_bytes, min_age, None)
    }

    /// `evict_to_budget` plus an age cap: a leaf unused (not modified, which is what use touches) for longer than `max_age`
    /// is deleted even when the directory fits the budget, so a rarely used compiler identity's memos do not sit there until
    /// the size cap happens to reach them. `min_age` still protects fresh leaves.
    pub fn evict_to_limits(
        &self,
        now: SystemTime,
        budget_bytes: u64,
        min_age: Duration,
        max_age: Option<Duration>,
    ) -> Result<BudgetReport, CacheError> {
        let _lock = self.compact_lock(false)?;
        let mut leaves: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let (mut orphans, mut orphan_bytes) = (0usize, 0u64);
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_name().to_str().is_some_and(direct_publish_staging_name) {
                // A live publisher holds its file open (Windows refuses the delete) and renames it within seconds.
                let Ok(metadata) = fs::symlink_metadata(&path) else { continue };
                let old = metadata.modified().ok().and_then(|modified| now.duration_since(modified).ok()).is_some_and(|age| age > ORPHAN_TMP_AGE);
                if metadata.is_file() && !lifecycle::reparse(&metadata) && old && fs::remove_file(&path).is_ok() {
                    orphans += 1;
                    orphan_bytes += metadata.len();
                }
                continue;
            }
            if !path.extension().is_some_and(|ext| ext == "seg" || ext == "grp") {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else { continue };
            if !metadata.is_file() || lifecycle::reparse(&metadata) {
                continue;
            }
            let Ok(modified) = metadata.modified() else { continue };
            leaves.push((modified, metadata.len(), path));
        }
        let mut report = BudgetReport {
            total_before: leaves.iter().map(|(_, bytes, _)| *bytes).sum(),
            leaves: leaves.len(),
            orphans,
            orphan_bytes,
            ..BudgetReport::default()
        };
        report.total_after = report.total_before;
        leaves.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        let newest = leaves.len().saturating_sub(1);
        for (index, (modified, bytes, path)) in leaves.into_iter().enumerate() {
            let aged = max_age.is_some_and(|limit| now.duration_since(modified).is_ok_and(|age| age > limit));
            if report.total_after <= budget_bytes && !aged {
                // Oldest first: once a leaf is within the age cap and the size fits, every later one is too.
                break;
            }
            // A modification time in the future counts as fresh.
            let fresh = now.duration_since(modified).is_ok_and(|age| age < min_age) || modified > now;
            if fresh && index == newest {
                report.protected += 1;
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) => {
                    report.deleted += 1;
                    report.aged += usize::from(aged);
                    report.deleted_bytes += bytes;
                    report.total_after -= bytes;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => report.total_after -= bytes,
                Err(_) => report.deferred += 1,
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Limits, Record, RecordKey};
    use std::sync::Arc;

    fn record(content: u128, size: usize) -> Record {
        Record { key: RecordKey { stage: 2, version: 1, content }, payload: Arc::from(vec![7u8; size]), symbols: vec![] }
    }
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dm-cache-budget-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }
    fn set_age(path: &Path, now: SystemTime, age: Duration) {
        fs::OpenOptions::new().write(true).open(path).unwrap().set_modified(now - age).unwrap();
    }

    /// A daemon killed between staging and renaming a direct publish left its `.tmp` in the cache root, outside the budget,
    /// forever. The budget pass reaps old ones and leaves a fresh one (a publish in progress) and unrelated names alone.
    #[test]
    fn the_budget_pass_reaps_old_staging_files_of_a_crashed_publish() {
        let dir = scratch("orphans");
        let cache = Cache::open(&dir, Limits::default()).unwrap();
        let now = SystemTime::now();
        let old = dir.join(format!(".{:032x}-4242-1700000000000000000-7.tmp", 0xabcu128));
        let fresh = dir.join(format!(".{:032x}-4242-1700000000000000001-8.tmp", 0xdefu128));
        let other = dir.join(".batch-v2-1-2-3.tmp");
        for path in [&old, &fresh, &other] {
            fs::write(path, vec![1u8; 5000]).unwrap();
            set_age(path, now, Duration::from_secs(3 * 3600));
        }
        set_age(&fresh, now, Duration::from_secs(60));
        let report = cache.evict_to_budget(now, u64::MAX, Duration::from_secs(3600)).unwrap();
        assert_eq!((report.orphans, report.orphan_bytes), (1, 5000), "{report:?}");
        assert!(!old.exists(), "an old orphan is reaped");
        assert!(fresh.exists(), "a publish in progress is not touched");
        assert!(other.exists(), "batch spools have their own reaper");
        assert!(!direct_publish_staging_name("0123.seg"));
        assert!(!direct_publish_staging_name(".abc-1-2-3.tmp"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Each published segment is counted once in the disk-write accounting (it was counted by the rename and again by
    /// `publish_bytes`), and republishing identical bytes writes nothing.
    #[test]
    fn a_direct_publish_counts_its_bytes_once() {
        thread_local! {static WRITTEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };}
        fn observe(bytes: u64) {
            WRITTEN.with(|written| written.set(written.get() + bytes));
        }
        crate::set_write_observer(observe);
        let dir = scratch("accounting");
        let cache = Cache::open(&dir, Limits::default()).unwrap();
        WRITTEN.with(|written| written.set(0));
        let id = cache.publish(&[record(77, 20_000)]).unwrap();
        let size = fs::metadata(dir.join(format!("{id:032x}.seg"))).unwrap().len();
        assert_eq!(WRITTEN.with(|written| written.get()), size);
        cache.publish(&[record(77, 20_000)]).unwrap();
        assert_eq!(WRITTEN.with(|written| written.get()), size, "an identical segment already published writes nothing");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn eviction_deletes_least_recently_modified_first_and_spares_fresh_leaves() {
        let dir = scratch("evict");
        let cache = Cache::open(&dir, Limits::default()).unwrap();
        let ids: Vec<u128> = (0..4).map(|n| cache.publish(&[record(n + 1, 10_000)]).unwrap()).collect();
        let path = |id: u128| dir.join(format!("{id:032x}.seg"));
        let now = SystemTime::now();
        // Oldest ids[2], then ids[0], then ids[3]; ids[1] is fresh.
        set_age(&path(ids[2]), now, Duration::from_secs(30 * 3600));
        set_age(&path(ids[0]), now, Duration::from_secs(20 * 3600));
        set_age(&path(ids[3]), now, Duration::from_secs(10 * 3600));
        set_age(&path(ids[1]), now, Duration::from_secs(60));
        let one = fs::metadata(path(ids[0])).unwrap().len();
        // Budget for two segments: the two oldest go.
        let report = cache.evict_to_budget(now, one * 2 + one / 2, Duration::from_secs(3600)).unwrap();
        assert_eq!((report.deleted, report.deferred), (2, 0), "{report:?}");
        assert!(!path(ids[2]).exists() && !path(ids[0]).exists());
        assert!(path(ids[3]).exists() && path(ids[1]).exists());
        // A budget of zero still spares the one newest leaf while it is younger than min_age, and nothing else.
        let report = cache.evict_to_budget(now, 0, Duration::from_secs(3600)).unwrap();
        assert_eq!(report.deleted, 1);
        assert!(path(ids[1]).exists());
        assert_eq!(report.protected, 1);
        // Under budget: nothing happens.
        assert_eq!(cache.evict_to_budget(now, u64::MAX, Duration::ZERO).unwrap().deleted, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_segment_that_served_a_record_is_touched_and_survives_the_next_eviction() {
        let dir = scratch("touch");
        let cache = Cache::open(&dir, Limits::default()).unwrap();
        let hot = cache.publish(&[record(1, 10_000)]).unwrap();
        let cold = cache.publish(&[record(2, 10_000)]).unwrap();
        let path = |id: u128| dir.join(format!("{id:032x}.seg"));
        let now = SystemTime::now();
        for id in [hot, cold] {
            set_age(&path(id), now, Duration::from_secs(40 * 3600));
        }
        let snapshot = cache.snapshot().unwrap();
        let key = RecordKey { stage: 2, version: 1, content: 1 };
        assert!(snapshot.get_candidate(key, |_, _| Ok(true)).is_some());
        assert_eq!(snapshot.touch_used_segments(now, Duration::from_secs(3600)), 1);
        // Touching again within the interval does nothing.
        assert_eq!(snapshot.touch_used_segments(now, Duration::from_secs(3600)), 0);
        drop(snapshot);
        let one = fs::metadata(path(hot)).unwrap().len();
        let report = cache.evict_to_budget(now, one + one / 2, Duration::from_secs(3600)).unwrap();
        assert_eq!(report.deleted, 1);
        assert!(path(hot).exists(), "the used segment must survive");
        assert!(!path(cold).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaves_older_than_the_age_cap_go_even_when_the_directory_fits_the_budget() {
        let dir = scratch("aged");
        let cache = Cache::open(&dir, Limits::default()).unwrap();
        let ids: Vec<u128> = (0..3).map(|n| cache.publish(&[record(n + 1, 10_000)]).unwrap()).collect();
        let path = |id: u128| dir.join(format!("{id:032x}.seg"));
        let now = SystemTime::now();
        set_age(&path(ids[0]), now, Duration::from_secs(20 * 24 * 3600));
        set_age(&path(ids[1]), now, Duration::from_secs(3 * 24 * 3600));
        set_age(&path(ids[2]), now, Duration::from_secs(60));
        let week = Some(Duration::from_secs(7 * 24 * 3600));
        let report = cache.evict_to_limits(now, u64::MAX, Duration::from_secs(3600), week).unwrap();
        assert_eq!((report.deleted, report.aged), (1, 1), "{report:?}");
        assert!(!path(ids[0]).exists() && path(ids[1]).exists() && path(ids[2]).exists());
        // No age cap: the same directory is left alone.
        assert_eq!(cache.evict_to_limits(now, u64::MAX, Duration::from_secs(3600), None).unwrap().deleted, 0);
        // The newest fresh leaf is still spared by the age cap.
        let report = cache.evict_to_limits(now, u64::MAX, Duration::from_secs(3600), Some(Duration::from_secs(1))).unwrap();
        assert_eq!(report.deleted, 1);
        assert!(path(ids[2]).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
