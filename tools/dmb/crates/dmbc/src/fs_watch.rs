//! Persistent directory watcher for the resident daemon (doc/retained_frontend.md, watcher).
//!
//! The per-request directory sweep (`filesystem_proofs::capture_canonical`) lists every recorded
//! input directory (about 1,400 on the production tree, 0.6 s). With a healthy watcher a directory's
//! proof stays valid until a change event names it, so a request recaptures only the directories
//! that changed.
//!
//! Soundness rests on three rules:
//! * a request first runs a sync cookie (`sync`): a file is created under the watched root and the
//!   request waits for the watcher thread to see it. Events on one directory handle are ordered, so
//!   every event for a write that preceded the request has been applied to the cache by then;
//! * a proof is cached only when no event of any kind arrived while it was being captured;
//! * a lost event (buffer overflow, read error, sync timeout) clears the cache and bumps the epoch.
//!
//! * a directory reached through a reparse point (junction or symlink) is never cached: change
//!   events are delivered for the watched tree itself, not for the target of a link inside it, so
//!   an edit below such a link would leave a stale proof. Compile roots made of junctions into
//!   worktrees (tools/build/lib/compile_root.ts) depend on this.
//!
//! Publication still restats every captured input live (`runner_freshness::admit_live`), so a missed
//! event can at worst make that admission refuse and rebuild; it cannot publish a stale build.
//! `DMB_WATCH=0` disables the watcher; `DMB_WATCH_VERIFY=1` recaptures every cached directory and
//! logs any difference from the cached proof.
use crate::filesystem_proofs::DirectoryProof;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

static ENABLED: AtomicBool = AtomicBool::new(false);
/// Every event or loss bumps this; a capture that straddles a bump is not cached.
static EVENTS: AtomicU64 = AtomicU64::new(0);
/// A directory's cached answer: its proof, or that it does not exist (a failed open is cached too:
/// the 1,100 or so absent search directories of the production tree cost a failing open each).
#[derive(Clone)]
enum Cached {
    Present(Arc<DirectoryProof>),
    Missing,
}
static CACHE: OnceLock<Mutex<BTreeMap<String, Cached>>> = OnceLock::new();
/// Directories whose proof was served from the cache or captured, for the request log.
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);

fn cache() -> &'static Mutex<BTreeMap<String, Cached>> {
    CACHE.get_or_init(Default::default)
}

/// Whether a directory key is itself a reparse point or lies below one, memoized per directory.
/// An event for a directory entry (created, removed, renamed) drops the memo of that entry and its subtree.
static BEHIND_LINK: OnceLock<Mutex<BTreeMap<String, bool>>> = OnceLock::new();
fn behind_link_memo() -> &'static Mutex<BTreeMap<String, bool>> {
    BEHIND_LINK.get_or_init(Default::default)
}

#[cfg(windows)]
fn is_reparse_point(path: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}
#[cfg(not(windows))]
fn is_reparse_point(path: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// True when `key` (a comparison key from [`key`]) is a link or below one. A key that cannot be inspected counts as not
/// behind a link only if it does not exist (absence is still reported through its parent's events).
fn behind_link(key: &str) -> bool {
    if let Some(known) = behind_link_memo().lock().unwrap_or_else(|e| e.into_inner()).get(key).copied() {
        return known;
    }
    let parent = key.rsplit_once('\\').map(|(parent, _)| parent).filter(|parent| parent.len() >= 3);
    let result = is_reparse_point(key) || parent.is_some_and(behind_link);
    behind_link_memo().lock().unwrap_or_else(|e| e.into_inner()).insert(key.to_string(), result);
    result
}

fn forget_links(path: &str, subtree: bool) {
    let mut memo = behind_link_memo().lock().unwrap_or_else(|e| e.into_inner());
    memo.remove(path);
    if !subtree {
        return;
    }
    let prefix = format!("{path}\\");
    let doomed: Vec<String> = memo
        .range(prefix.clone()..)
        .take_while(|(key, _)| key.starts_with(&prefix))
        .map(|(key, _)| key.clone())
        .collect();
    for key in doomed {
        memo.remove(&key);
    }
}

/// The daemon turns the watcher on once at start; one-shot processes never do.
pub fn enable() {
    if std::env::var_os("DMB_WATCH").is_none_or(|value| value != "0") {
        ENABLED.store(true, Ordering::Release);
    }
}
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

/// Comparison key of a directory: ASCII only, no short names, `\\?\` and case folded away.
fn key(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if !text.is_ascii() || text.contains('~') {
        return None;
    }
    let mut text = text.replace('/', "\\");
    if let Some(stripped) = text.strip_prefix("\\\\?\\") {
        text = stripped.to_string();
    }
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    Some(text.to_ascii_lowercase())
}

fn clear_all() {
    EVENTS.fetch_add(1, Ordering::AcqRel);
    lose_log();
    cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
    behind_link_memo().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Drop the proofs of the directory holding `path` and of `path` itself; with `subtree` also of
/// everything below it (a removed or renamed directory takes its subtree with it).
fn invalidate(path: &str, subtree: bool) {
    EVENTS.fetch_add(1, Ordering::AcqRel);
    log_change(path, subtree);
    forget_links(path, subtree);
    let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.rsplit_once('\\').map(|(parent, _)| parent) {
        cache.remove(parent);
    }
    cache.remove(path);
    if !subtree {
        return;
    }
    let prefix = format!("{path}\\");
    let doomed: Vec<String> = cache
        .range(prefix.clone()..)
        .take_while(|(key, _)| key.starts_with(&prefix))
        .map(|(key, _)| key.clone())
        .collect();
    for key in doomed {
        cache.remove(&key);
    }
}

/// Change log: what the watcher saw, in order, so a recorded input set can ask which of its directories changed since it
/// was last proven instead of proving every entry again (incremental_core.md, resources as queries).
///
/// Every event appends the changed entry and its directory under one sequence number, taken under the log lock, so a
/// [`WatchToken`] read under the same lock orders exactly: an event logged at or before the token was applied before
/// anything observed after it. A loss (overflow, read error, sync timeout) or a full log starts a new epoch, and a
/// token of another epoch proves nothing. A newly armed root is logged as one changed subtree once its watcher is
/// proven, so only tokens taken before that re-prove it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WatchToken {
    epoch: u64,
    seq: u64,
}
struct ChangeLog {
    epoch: u64,
    seq: u64,
    /// (sequence, directory or entry key, whether everything below the key changed too).
    entries: Vec<(u64, String, bool)>,
    /// The last sequence number that named each key (`entries` indexed), and each key whose subtree changed: what
    /// `Changes::clean` asks per directory without copying the log.
    last_named: BTreeMap<String, u64>,
    last_subtree: BTreeMap<String, u64>,
}
/// About 20 MB of keys at most; a burst beyond it (a whole checkout switched) starts a new epoch.
const LOG_LIMIT: usize = 200_000;
static LOG: Mutex<ChangeLog> = Mutex::new(ChangeLog {
    epoch: 1,
    seq: 0,
    entries: Vec::new(),
    last_named: BTreeMap::new(),
    last_subtree: BTreeMap::new(),
});
fn change_log() -> std::sync::MutexGuard<'static, ChangeLog> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}
impl ChangeLog {
    fn restart(&mut self) {
        self.epoch += 1;
        self.entries = Vec::new();
        self.last_named = BTreeMap::new();
        self.last_subtree = BTreeMap::new();
    }
    /// Whether an event after `since` (of `epoch`) named `key`, or changed the whole subtree of `key` or of a key above it.
    /// Events logged after the caller's token count too (that only re-proves more); another epoch proves nothing.
    fn named_after(&self, epoch: u64, since: u64, key: &str) -> bool {
        if self.epoch != epoch {
            return true;
        }
        let after = |index: &BTreeMap<String, u64>, key: &str| index.get(key).is_some_and(|seq| *seq > since);
        if after(&self.last_named, key) {
            return true;
        }
        let mut current = key;
        loop {
            if after(&self.last_subtree, current) {
                return true;
            }
            match current.rsplit_once('\\') {
                Some((parent, _)) if parent.len() == 2 => {
                    // A drive root's key keeps its separator.
                    return after(&self.last_subtree, &format!("{parent}\\"));
                }
                Some((parent, _)) if !parent.is_empty() => current = parent,
                _ => return false,
            }
        }
    }
    fn push(&mut self, seq: u64, key: &str, subtree: bool) {
        self.entries.push((seq, key.to_string(), subtree));
        let index = if subtree { &mut self.last_subtree } else { &mut self.last_named };
        index.insert(key.to_string(), seq);
    }
}
fn lose_log() {
    change_log().restart();
}
fn log_change(path: &str, subtree: bool) {
    let mut log = change_log();
    if log.entries.len() + 2 > LOG_LIMIT {
        log.restart();
    }
    log.seq += 1;
    let seq = log.seq;
    if let Some(parent) = path.rsplit_once('\\').map(|(parent, _)| parent) {
        log.push(seq, parent, false);
    }
    log.push(seq, path, subtree);
}

/// The watcher's position now. A provider takes it before its first observation; `None` when the watcher is off.
pub fn token() -> Option<WatchToken> {
    if !enabled() {
        return None;
    }
    let log = change_log();
    Some(WatchToken { epoch: log.epoch, seq: log.seq })
}

/// The earlier of two positions of one epoch: facts gathered at or after each are current at or after it. `None` across
/// epochs (a loss in between proves nothing).
pub fn earlier(a: WatchToken, b: WatchToken) -> Option<WatchToken> {
    (a.epoch == b.epoch).then(|| if a.seq <= b.seq { a } else { b })
}

/// What changed after a token: directories named by an event, and keys whose whole subtree changed. A view of the change
/// log's index (`ChangeLog::last_named`, `last_subtree`), not a copy of the log: every prepared input of a request takes one,
/// and copying every entry logged since its token, under the log's lock, once per input (6,921 of them) is what a hot edit's
/// input preparation spent its time on when the watched tree was busy.
pub struct Changes {
    epoch: u64,
    since: u64,
    count: usize,
}
impl Changes {
    /// True when nothing in `dir` (its listing, its entries' stamps) can have changed: it is watched by a healthy root,
    /// not reached through a link, and no event named it or a subtree above it.
    pub fn clean(&self, dir: &Path) -> bool {
        let Some(key) = key(dir) else {
            return false;
        };
        !change_log().named_after(self.epoch, self.since, &key) && covered(dir) && !behind_link(&key)
    }
    /// How many keys were logged after the token (directories and entries, with repeats).
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Changes logged after `since`, as seen by an observer positioned at `now` (events after `now` are included too:
/// that only re-proves more). `None` when either token is of another epoch than the log's, or out of order.
pub fn changes_since(since: WatchToken, now: WatchToken) -> Option<Changes> {
    if !enabled() || since.epoch != now.epoch || since.seq > now.seq {
        return None;
    }
    let log = change_log();
    if log.epoch != since.epoch {
        return None;
    }
    let start = log.entries.partition_point(|(seq, _, _)| *seq <= since.seq);
    Some(Changes { epoch: log.epoch, since: since.seq, count: log.entries.len() - start })
}

/// The entries an event named after `since` (seen from `now`), without the directories logged beside them: each event logs its
/// directory and then the entry under one sequence number (`log_change`), so the last key of each number is the entry. Each with
/// whether everything below it changed too. `None` when the tokens prove nothing (another epoch, a loss, the watcher off).
pub fn changed_entries_since(since: WatchToken, now: WatchToken) -> Option<Vec<(String, bool)>> {
    if !enabled() || since.epoch != now.epoch || since.seq > now.seq {
        return None;
    }
    let log = change_log();
    if log.epoch != since.epoch {
        return None;
    }
    let start = log.entries.partition_point(|(seq, _, _)| *seq <= since.seq);
    let rest = &log.entries[start..];
    let mut out = Vec::new();
    for (i, (seq, key, subtree)) in rest.iter().enumerate() {
        if rest.get(i + 1).is_none_or(|(next, _, _)| next != seq) {
            out.push((key.clone(), *subtree));
        }
    }
    Some(out)
}

/// The comparison key `path` has in the change log (lower case, `\` separators), if it can have one.
pub fn watch_key(path: &Path) -> Option<String> {
    key(path)
}

/// The cached proof of `path`, or a fresh capture that is cached when no event interfered.
pub(crate) fn shared_proof(
    path: &Path,
    capture: impl FnOnce(&Path) -> std::io::Result<DirectoryProof>,
) -> std::io::Result<Arc<DirectoryProof>> {
    let Some(key) = key(path).filter(|key| enabled() && covered(path) && !behind_link(key)) else {
        return capture(path).map(Arc::new);
    };
    if let Some(hit) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned() {
        HITS.fetch_add(1, Ordering::Relaxed);
        if verify_enabled() {
            match (capture(path), &hit) {
                (Ok(fresh), Cached::Present(cached)) if same(&fresh, cached) => {}
                (Err(error), Cached::Missing) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => crate::daemon_eprintln!("native fs watch VERIFY MISMATCH: {key}"),
            }
        }
        return match hit {
            Cached::Present(proof) => Ok(proof),
            Cached::Missing => Err(std::io::Error::new(std::io::ErrorKind::NotFound, "directory absent (watched)")),
        };
    }
    MISSES.fetch_add(1, Ordering::Relaxed);
    let before = EVENTS.load(Ordering::Acquire);
    let captured = capture(path).map(Arc::new);
    let entry = match &captured {
        Ok(proof) => Some(Cached::Present(Arc::clone(proof))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Cached::Missing),
        Err(_) => None,
    };
    if let Some(entry) = entry {
        if EVENTS.load(Ordering::Acquire) == before {
            let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
            // Re-check under the lock: an event applies its removal under this same lock.
            if EVENTS.load(Ordering::Acquire) == before {
                cache.insert(key, entry);
            }
        }
    }
    captured
}
fn same(a: &DirectoryProof, b: &DirectoryProof) -> bool {
    a.entries == b.entries
}
fn verify_enabled() -> bool {
    static VERIFY: OnceLock<bool> = OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_WATCH_VERIFY").is_some_and(|value| value == "1"))
}

pub fn counters() -> (u64, u64) {
    (HITS.swap(0, Ordering::Relaxed), MISSES.swap(0, Ordering::Relaxed))
}

#[cfg(windows)]
pub use windows::{arm, covered, sync};
#[cfg(not(windows))]
pub fn arm(_root: &Path) {}
#[cfg(not(windows))]
pub fn sync(_root: &Path) {}
#[cfg(not(windows))]
pub fn covered(_path: &Path) -> bool {
    false
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut c_void,
            disposition: u32,
            flags: u32,
            template: *mut c_void,
        ) -> *mut c_void;
        fn ReadDirectoryChangesW(
            handle: *mut c_void,
            buffer: *mut c_void,
            length: u32,
            subtree: i32,
            filter: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
            completion: *mut c_void,
        ) -> i32;
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
        fn CancelSynchronousIo(thread: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    /// THREAD_PRIORITY_HIGHEST: the daemon runs below normal, and on a loaded machine the starved
    /// watcher thread delayed every request's sync cookie by seconds. It only drains change events.
    const WATCHER_PRIORITY: i32 = 2;
    const INVALID: isize = -1;
    const BUFFER_BYTES: usize = 4 * 1024 * 1024;

    struct Root {
        /// Comparison key of the watched directory.
        key: String,
        /// Cookie names seen by the watcher thread, with a wake-up for waiters.
        seen: Mutex<Vec<String>>,
        wake: Condvar,
        healthy: AtomicBool,
        counter: AtomicU64,
        /// Set when this watcher is replaced or distrusted: its thread leaves at its next wake and logs nothing more.
        stopped: AtomicBool,
        /// The reader thread, until `stop` has ended it.
        thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    }
    static ROOTS: OnceLock<Mutex<Vec<Arc<Root>>>> = OnceLock::new();
    /// Serializes `arm`: two requests arming one root at once each passed the "already healthy?" check and each started a
    /// watcher (thread, directory handle, 4 MB buffer), and the loser's was never stopped.
    static ARMING: Mutex<()> = Mutex::new(());
    /// Reader threads alive now (for the arm log line).
    static LIVE_WATCHERS: AtomicU64 = AtomicU64::new(0);
    /// Reader threads alive now per watched directory (key): other tests arm roots of their own at the same time, so a
    /// test of one root counts that root's threads, not the process's.
    #[cfg(test)]
    static ROOT_WATCHERS: Mutex<Option<std::collections::HashMap<String, u64>>> = Mutex::new(None);
    #[cfg(test)]
    fn count_root_watcher(key: &str, alive: bool) {
        let mut counts = ROOT_WATCHERS.lock().unwrap_or_else(|e| e.into_inner());
        let count = counts.get_or_insert_with(Default::default).entry(key.to_owned()).or_default();
        *count = if alive { *count + 1 } else { count.saturating_sub(1) };
    }
    #[cfg(test)]
    pub(super) fn live_watchers_of(root: &Path) -> u64 {
        let root_key = key(root).unwrap();
        ROOT_WATCHERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|counts| counts.get(&root_key).copied())
            .unwrap_or(0)
    }
    /// What a sync-cookie timeout does to a root (`sync`), without waiting 3 s for one.
    #[cfg(test)]
    pub(super) fn distrust_for_test(root: &Path) {
        let root_key = key(root).unwrap();
        let state = roots().lock().unwrap().iter().find(|existing| existing.key == root_key).cloned().unwrap();
        let _arming = ARMING.lock().unwrap_or_else(|e| e.into_inner());
        stop(&state);
    }

    /// End a watcher's reader thread: it is blocked in a synchronous ReadDirectoryChangesW, which only CancelSynchronousIo
    /// on that thread interrupts. The thread closes its own directory handle and frees its buffer on the way out. A watcher
    /// that was replaced or distrusted kept its thread, handle and buffer forever and kept feeding the global change log.
    fn stop(state: &Root) {
        state.stopped.store(true, Ordering::Release);
        state.healthy.store(false, Ordering::Release);
        let Some(thread) = state.thread.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        use std::os::windows::io::AsRawHandle;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        // The cancel can land before the thread enters its read (nothing to cancel yet): repeat until it has left.
        while !thread.is_finished() && std::time::Instant::now() < deadline {
            // SAFETY: the JoinHandle keeps the thread handle open until it is joined or dropped.
            unsafe {
                CancelSynchronousIo(thread.as_raw_handle().cast());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if thread.is_finished() {
            let _ = thread.join();
        } else {
            crate::daemon_eprintln!("native fs watch: the old watcher of {} did not stop within 5 s; detached", state.key);
        }
    }
    fn roots() -> &'static Mutex<Vec<Arc<Root>>> {
        ROOTS.get_or_init(Default::default)
    }

    /// True when `path` lies under a watched root whose watcher is healthy.
    pub fn covered(path: &Path) -> bool {
        let Some(key) = key(path) else {
            return false;
        };
        roots().lock().unwrap_or_else(|e| e.into_inner()).iter().any(|root| {
            root.healthy.load(Ordering::Acquire)
                && (key == root.key || key.starts_with(&format!("{}\\", root.key)))
        })
    }

    /// Start watching `root` (idempotent). The first call arms and proves the watcher with a cookie. A previous watcher of the
    /// same root (distrusted after a sync timeout or a read failure) is stopped before its replacement starts.
    pub fn arm(root: &Path) {
        if !enabled() {
            return;
        }
        let Some(root_key) = key(root) else {
            return;
        };
        let _arming = ARMING.lock().unwrap_or_else(|e| e.into_inner());
        let previous = {
            let roots = roots().lock().unwrap_or_else(|e| e.into_inner());
            if roots.iter().any(|existing| existing.key == root_key && existing.healthy.load(Ordering::Acquire)) {
                return;
            }
            roots.iter().find(|existing| existing.key == root_key).cloned()
        };
        if let Some(previous) = previous {
            stop(&previous);
        }
        let wide: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: NUL-terminated wide path; no security attributes or template.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0x1,        // FILE_LIST_DIRECTORY
                0x7,        // share read, write, delete
                std::ptr::null_mut(),
                3,          // OPEN_EXISTING
                0x02000000, // FILE_FLAG_BACKUP_SEMANTICS
                std::ptr::null_mut(),
            )
        };
        if handle as isize == INVALID {
            crate::daemon_eprintln!("native fs watch: cannot open {}: {}", root.display(), std::io::Error::last_os_error());
            return;
        }
        let state = Arc::new(Root {
            key: root_key,
            seen: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            healthy: AtomicBool::new(false),
            counter: AtomicU64::new(0),
            stopped: AtomicBool::new(false),
            thread: Mutex::new(None),
        });
        {
            let mut all = roots().lock().unwrap_or_else(|e| e.into_inner());
            all.retain(|existing| existing.key != state.key);
            all.push(Arc::clone(&state));
        }
        let handle_value = handle as usize;
        let thread_state = Arc::clone(&state);
        let spawned = std::thread::Builder::new()
            .name("dmbc-fs-watch".into())
            .spawn(move || run(handle_value as *mut c_void, &thread_state));
        match spawned {
            Ok(thread) => *state.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(thread),
            Err(_) => {
                state.healthy.store(false, Ordering::Release);
                // SAFETY: the handle was opened above and no thread took it.
                unsafe {
                    CloseHandle(handle);
                }
                return;
            }
        }
        // Prove it: nothing may be cached from this root before a cookie round trip succeeds.
        state.healthy.store(false, Ordering::Release);
        // Changes are buffered per handle only from the first read call on, so a cookie written
        // before the thread reaches it is lost; a later one proves the watcher.
        // The first cookie is usually lost (the reader thread has not issued its first read yet), so
        // probe in short rounds: the same 3 s worst case as before, but a normal arm costs tens of ms.
        if (0..60).any(|_| cookie(root, &state, std::time::Duration::from_millis(50))) {
            // Nothing under this root was logged before the watcher was proven: a token taken earlier must not prove any
            // of it, so the whole root counts as changed at this point of the log.
            log_change(&state.key, true);
            state.healthy.store(true, Ordering::Release);
            crate::daemon_eprintln!(
                "native fs watch: armed {} (watcher threads alive: {})",
                root.display(),
                LIVE_WATCHERS.load(Ordering::Acquire)
            );
        } else {
            crate::daemon_eprintln!("native fs watch: sync cookie timed out for {}", root.display());
            stop(&state);
        }
    }

    /// Order a request after every earlier write under `root`. On timeout the watcher is distrusted
    /// and its cache dropped, so the request sweeps as before.
    pub fn sync(root: &Path) {
        if !enabled() {
            return;
        }
        let Some(root_key) = key(root) else {
            return;
        };
        let state = roots()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|existing| existing.key == root_key)
            .cloned();
        let Some(state) = state else {
            return;
        };
        if !cookie(root, &state, std::time::Duration::from_secs(3)) {
            state.healthy.store(false, Ordering::Release);
            clear_all();
            crate::daemon_eprintln!("native fs watch: sync cookie timed out; cache dropped, watcher stopped");
            // Distrusted: its thread must not outlive it (the next `arm` starts a fresh one).
            let _arming = ARMING.lock().unwrap_or_else(|e| e.into_inner());
            stop(&state);
        }
    }

    fn cookie(root: &Path, state: &Root, timeout: std::time::Duration) -> bool {
        let directory = root.join(".dmbc");
        let _ = std::fs::create_dir_all(&directory);
        let id = state.counter.fetch_add(1, Ordering::Relaxed);
        let name = format!("watch-cookie-{}-{id}", std::process::id());
        let path = directory.join(&name);
        if std::fs::write(&path, b"x").is_err() {
            return false;
        }
        let deadline = std::time::Instant::now() + timeout;
        let mut seen = state.seen.lock().unwrap_or_else(|e| e.into_inner());
        let found = loop {
            if let Some(at) = seen.iter().position(|seen| *seen == name) {
                seen.remove(at);
                break true;
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                break false;
            }
            seen = state
                .wake
                .wait_timeout(seen, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        };
        drop(seen);
        let _ = std::fs::remove_file(&path);
        found
    }

    /// Closes the watcher's directory handle and counts the thread out however it leaves.
    struct ReaderExit(*mut c_void, #[cfg(test)] String);
    impl Drop for ReaderExit {
        fn drop(&mut self) {
            #[cfg(test)]
            count_root_watcher(&self.1, false);
            // SAFETY: the reader thread owns the handle `arm` opened for it; nothing else closes it.
            unsafe {
                CloseHandle(self.0);
            }
            LIVE_WATCHERS.fetch_sub(1, Ordering::AcqRel);
        }
    }

    fn run(handle: *mut c_void, state: &Root) {
        LIVE_WATCHERS.fetch_add(1, Ordering::AcqRel);
        #[cfg(test)]
        count_root_watcher(&state.key, true);
        let _exit = ReaderExit(handle, #[cfg(test)] state.key.clone());
        // SAFETY: the pseudo handle of the calling thread; a failure leaves the default priority.
        unsafe {
            SetThreadPriority(GetCurrentThread(), WATCHER_PRIORITY);
        }
        let mut buffer = vec![0u32; BUFFER_BYTES / 4];
        loop {
            if state.stopped.load(Ordering::Acquire) {
                return;
            }
            let mut returned = 0u32;
            // SAFETY: the buffer is DWORD aligned and owns BUFFER_BYTES; the call is synchronous.
            let ok = unsafe {
                ReadDirectoryChangesW(
                    handle,
                    buffer.as_mut_ptr().cast(),
                    BUFFER_BYTES as u32,
                    1,
                    0x5F, // file name, dir name, attributes, size, last write, creation
                    &mut returned,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if state.stopped.load(Ordering::Acquire) {
                // Replaced or distrusted (its read was cancelled): the new watcher owns this root's events now.
                return;
            }
            if ok == 0 {
                state.healthy.store(false, Ordering::Release);
                clear_all();
                crate::daemon_eprintln!("native fs watch: read failed: {}", std::io::Error::last_os_error());
                return;
            }
            if returned == 0 {
                // Overflow: events were dropped.
                clear_all();
                continue;
            }
            // SAFETY: the kernel wrote `returned` bytes of FILE_NOTIFY_INFORMATION records.
            let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), returned as usize) };
            let mut offset = 0usize;
            let mut cookies = Vec::new();
            loop {
                let Some(head) = bytes.get(offset..offset + 12) else {
                    clear_all();
                    break;
                };
                let next = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
                let action = u32::from_le_bytes(head[4..8].try_into().unwrap());
                let length = u32::from_le_bytes(head[8..12].try_into().unwrap()) as usize;
                let Some(name) = bytes.get(offset + 12..offset + 12 + length) else {
                    clear_all();
                    break;
                };
                let units: Vec<u16> = name.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
                match String::from_utf16(&units) {
                    Ok(relative) => {
                        let relative = relative.replace('/', "\\");
                        if let Some(cookie) = relative.rsplit('\\').next().filter(|name| name.starts_with("watch-cookie-")) {
                            cookies.push(cookie.to_string());
                        }
                        let full = if relative.is_empty() {
                            state.key.clone()
                        } else {
                            format!("{}\\{}", state.key, relative.to_ascii_lowercase())
                        };
                        if relative.is_ascii() {
                            // Everything but a plain modification can add or remove a directory, and with it the
                            // cached answers (proofs and absences) of its whole subtree.
                            invalidate(&full, action != 3);
                        } else {
                            clear_all();
                        }
                    }
                    Err(_) => clear_all(),
                }
                if next == 0 {
                    break;
                }
                offset += next;
            }
            if !cookies.is_empty() {
                state.seen.lock().unwrap_or_else(|e| e.into_inner()).extend(cookies);
                state.wake.notify_all();
            }
        }
    }
}

#[cfg(all(test, windows))]
mod link_tests {
    use super::*;

    /// Re-arming a root after its watcher was distrusted, and two arms at once, leave one reader thread per root: the replaced
    /// watcher's thread (with its directory handle and 4 MB buffer) used to live on and keep feeding the change log.
    #[test]
    fn rearming_a_distrusted_root_stops_the_old_watcher() {
        enable();
        let base = std::env::temp_dir().join(format!("dmbc-rearm-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let before = windows::live_watchers_of(&base);
        arm(&base);
        assert!(covered(&base), "the first arm proves the watcher");
        assert_eq!(windows::live_watchers_of(&base), before + 1);
        for _ in 0..3 {
            windows::distrust_for_test(&base);
            assert!(!covered(&base));
            std::thread::scope(|scope| {
                scope.spawn(|| arm(&base));
                scope.spawn(|| arm(&base));
            });
            assert!(covered(&base), "the re-arm proves a new watcher");
            assert_eq!(windows::live_watchers_of(&base), before + 1, "exactly one reader thread per root");
        }
        windows::distrust_for_test(&base);
        assert_eq!(windows::live_watchers_of(&base), before, "a distrusted watcher's thread ends");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The indexed log answers exactly what scanning the entries after a token answered: a directory named after it, an entry
    /// below a changed subtree (a drive root too), nothing before it, and nothing across an epoch.
    #[test]
    fn the_change_index_answers_what_the_log_after_a_token_holds() {
        let mut log = ChangeLog { epoch: 7, seq: 0, entries: Vec::new(), last_named: BTreeMap::new(), last_subtree: BTreeMap::new() };
        let event = |log: &mut ChangeLog, path: &str, subtree: bool| {
            log.seq += 1;
            let seq = log.seq;
            if let Some(parent) = path.rsplit_once('\\').map(|(parent, _)| parent) {
                log.push(seq, parent, false);
            }
            log.push(seq, path, subtree);
        };
        event(&mut log, r"e:\a\b\old.dm", false);
        let since = log.seq;
        assert!(!log.named_after(7, since, r"e:\a\b"), "an event before the token proves nothing changed after it");
        event(&mut log, r"e:\a\c\new.dm", false);
        assert!(log.named_after(7, since, r"e:\a\c"), "the directory of a changed entry");
        assert!(!log.named_after(7, since, r"e:\a\b"), "a sibling directory");
        assert!(!log.named_after(7, since, r"e:\a"), "a parent is not named by its child's entry");
        event(&mut log, r"e:\a\b", true);
        assert!(log.named_after(7, since, r"e:\a\b\deep\er"), "below a changed subtree");
        assert!(!log.named_after(7, since, r"e:\a\bx"), "a key that only shares the prefix");
        assert!(log.named_after(8, since, r"e:\z"), "another epoch proves nothing");
        event(&mut log, r"e:\", true);
        assert!(log.named_after(7, since, r"e:\q"), "below a changed drive root");
        log.restart();
        assert!(!log.named_after(8, log.seq, r"e:\a\c"), "a restart forgets the index with the entries");
    }
    #[test]
    fn directories_behind_a_junction_are_never_cached() {
        let base = std::env::temp_dir().join(format!("dmbc-link-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let target = base.join("target");
        let root = base.join("root");
        std::fs::create_dir_all(target.join("child")).unwrap();
        std::fs::create_dir_all(root.join("plain")).unwrap();
        let junction = root.join("link");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&target)
            .output()
            .unwrap();
        assert!(status.status.success(), "mklink failed: {}", String::from_utf8_lossy(&status.stdout));
        let key_of = |path: &Path| key(path).unwrap();
        assert!(behind_link(&key_of(&junction)));
        assert!(behind_link(&key_of(&junction.join("child"))));
        assert!(!behind_link(&key_of(&root.join("plain"))));
        // Removing the junction (not its target) and recreating the entry as a plain directory is seen after the
        // watcher's event for the entry drops the memo.
        std::fs::remove_dir(&junction).unwrap();
        assert!(target.join("child").is_dir(), "removing a junction must not touch its target");
        invalidate(&key_of(&junction), true);
        std::fs::create_dir(&junction).unwrap();
        assert!(!behind_link(&key_of(&junction)));
        let _ = std::fs::remove_dir_all(&base);
    }
}
