//! Machine-wide resident-daemon registry owned by the daemon itself: idle exit, superseded-version exit, provenance of the
//! running executable, and the lifecycle log. Daemons never replace each other: a client talks only to the daemon of its own
//! compiler version (the endpoint is keyed by image identity), a development build runs in a private namespace, and a daemon
//! leaves only for idleness, for being a superseded version nobody uses, or on an explicit retire request.
//!
//! State lives under `DMB_DAEMON_DIR` (default `E:/fluff-cache/dmb-daemon`, else `~/.cache/fluff/dmb-daemon`):
//! - `lifecycle.log`: stderr of every daemon; rotated to `lifecycle.log.1` when a daemon starts and it is over 1 MiB.
//! - `live/<pid>.json`: one record per daemon (heartbeat, busy flag, last activity).
//! - `live/<pid>.retire`: a request, from outside the process, that the daemon drain and exit.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DEFAULT_IDLE_EXIT_SECS: u64 = 3600;
const LOG_ROTATE_BYTES: u64 = 1 << 20;
/// A record whose heartbeat is older than this describes a wedged or dead daemon, not a busy one.
const BEAT_FRESH: Duration = Duration::from_secs(30);

static ACTIVITY_MS: AtomicU64 = AtomicU64::new(0);

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
/// Called when a connection arrives or a build ends: the LRU key other daemons rank this one by.
pub(super) fn touch() {
    ACTIVITY_MS.store(now_ms(), Ordering::Release);
}

pub fn state_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("DMB_DAEMON_DIR").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(machine) = dm_cache::machine_cache_root() {
        return machine.join("dmb-daemon");
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(std::env::temp_dir, PathBuf::from);
    home.join(".cache").join("fluff").join("dmb-daemon")
}

fn parse_idle(value: Option<&str>) -> io::Result<Option<Duration>> {
    match value {
        None => Ok(Some(Duration::from_secs(DEFAULT_IDLE_EXIT_SECS))),
        Some(text) => match text.parse::<u64>() {
            Ok(0) => Ok(None),
            Ok(seconds) => Ok(Some(Duration::from_secs(seconds))),
            Err(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "DMB_DAEMON_IDLE_EXIT_SECS must be a non-negative integer (0 disables idle exit)",
            )),
        },
    }
}
/// `DMB_DAEMON_IDLE_EXIT_SECS`: seconds without a connection or build before the daemon exits. 0 turns it off.
pub(super) fn idle_exit() -> Option<Duration> {
    parse_idle(std::env::var("DMB_DAEMON_IDLE_EXIT_SECS").ok().as_deref())
        .unwrap_or(Some(Duration::from_secs(DEFAULT_IDLE_EXIT_SECS)))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    pid: u32,
    exe: String,
    namespace: Option<String>,
    started_ms: u64,
    active_ms: u64,
    beat_ms: u64,
    busy: bool,
    /// True once this daemon drains for exit: new clients wait for it instead of starting a second daemon.
    #[serde(default)]
    retiring: bool,
}

fn live_dir(dir: &Path) -> PathBuf {
    dir.join("live")
}
fn record_path(dir: &Path, pid: u32) -> PathBuf {
    live_dir(dir).join(format!("{pid}.json"))
}
fn retire_flag(dir: &Path, pid: u32) -> PathBuf {
    live_dir(dir).join(format!("{pid}.retire"))
}

/// This daemon's registry record; removed on drop.
pub(super) struct Registration {
    dir: PathBuf,
    record: Record,
}
impl Registration {
    fn write(&self) {
        let path = record_path(&self.dir, self.record.pid);
        let temporary = path.with_extension("tmp");
        let written = serde_json::to_vec(&self.record)
            .map_err(io::Error::other)
            .and_then(|bytes| fs::write(&temporary, bytes))
            .and_then(|()| fs::rename(&temporary, &path));
        if let Err(error) = written {
            super::emit_stderr(format_args!("dmbd registry write failed: {error}"));
        }
    }
    /// Refresh the heartbeat; true when a newer daemon asked this one to retire.
    pub(super) fn beat(&mut self, busy: bool, retiring: bool) -> bool {
        let now = now_ms();
        if busy {
            touch();
        }
        self.record.beat_ms = now;
        self.record.busy = busy;
        self.record.retiring = retiring;
        self.record.active_ms = ACTIVITY_MS.load(Ordering::Acquire).max(self.record.started_ms);
        self.write();
        retire_flag(&self.dir, self.record.pid).exists()
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        let _ = fs::remove_file(record_path(&self.dir, self.record.pid));
        let _ = fs::remove_file(retire_flag(&self.dir, self.record.pid));
    }
}

/// Register this daemon in the machine registry (heartbeat, busy flag, retire flag). Registration never retires or counts other
/// daemons: a daemon leaves only for idleness (`idle_exit`), for being a superseded version nobody uses (`superseded`),
/// or on an explicit `--daemon-retire`. A newcomer never replaces an incumbent; each compiler version has its own daemon and
/// its own sessions, and a development build runs in a private namespace (`isolate_development_build`).
/// Failure to register is logged and never prevents the daemon from serving.
pub(super) fn register() -> Option<Registration> {
    touch();
    let dir = state_dir();
    if let Err(error) = fs::create_dir_all(live_dir(&dir)) {
        super::emit_stderr(format_args!("dmbd registry unavailable ({error}); not registered"));
        return None;
    }
    let started = now_ms();
    let registration = Registration {
        dir: dir.clone(),
        record: Record {
            pid: std::process::id(),
            exe: std::env::current_exe().map_or_else(|_| String::new(), |path| path.display().to_string()),
            namespace: std::env::var("DMB_DAEMON_NAMESPACE").ok(),
            started_ms: started,
            active_ms: started,
            beat_ms: started,
            busy: false,
            retiring: false,
        },
    };
    registration.write();
    super::emit_stderr(format_args!(
        "dmbd registered pid={} provenance={:?} namespace={:?} exe={}",
        registration.record.pid,
        provenance_of_self(),
        registration.record.namespace,
        registration.record.exe
    ));
    Some(registration)
}

/// Where a compiler executable comes from. The shared published layout is `<bin>/v/<id>/dmbc` with `<bin>/current` naming the id
/// every compile uses (tools/build/lib/dmbc_cache.ts).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Provenance {
    /// The version `<bin>/current` names right now.
    Current,
    /// The version `<bin>/next` names: published and being prewarmed (its session is built for the tree while the current
    /// daemon still serves); it becomes `current` once warm.
    Candidate,
    /// A published version that is neither current nor the candidate: a newer compiler is current.
    Superseded,
    /// Anything else: a worktree build, a cargo output, an explicit `DMBC_BIN`, a test fixture.
    Development,
}

fn provenance_of(exe: &Path, read_pointer: impl Fn(&Path, &str) -> Option<String>) -> Provenance {
    let (Some(version), Some(versions)) = (exe.parent(), exe.parent().and_then(Path::parent)) else {
        return Provenance::Development;
    };
    let id = version.file_name().and_then(|name| name.to_str()).unwrap_or("");
    let published = versions.file_name().is_some_and(|name| name == "v") && id.len() == 16 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    let Some(bin) = versions.parent().filter(|_| published) else {
        return Provenance::Development;
    };
    let is = |pointer: &str| read_pointer(bin, pointer).is_some_and(|value| value.eq_ignore_ascii_case(id));
    match read_pointer(bin, "current") {
        Some(_) if is("current") => Provenance::Current,
        Some(_) if is("next") => Provenance::Candidate,
        Some(_) => Provenance::Superseded,
        None => Provenance::Development,
    }
}

pub fn provenance_of_self() -> Provenance {
    std::env::current_exe().map_or(Provenance::Development, |exe| {
        provenance_of(&exe, |bin, pointer| fs::read_to_string(bin.join(pointer)).ok().map(|text| text.trim().to_owned()))
    })
}

/// A development build never touches the daemon of the published compiler: with no caller namespace it gets a private one
/// named after its own image identity, so its daemon, discovery endpoint, sessions and retirement are all its own. Called
/// first thing by `dmbc`, before any endpoint is computed.
pub fn isolate_development_build(identity: u128) {
    if std::env::var_os("DMB_DAEMON_NAMESPACE").is_some() || provenance_of_self() != Provenance::Development {
        return;
    }
    let name = format!("dev-{identity:032x}");
    // Single-threaded at process start; the transport layer reads the namespace back through the environment.
    std::env::set_var("DMB_DAEMON_NAMESPACE", &name[..20]);
}

/// How long an older-build daemon (one without the immediate self-exit) must be idle before the current daemon asks it to retire.
pub(super) const SUPERSEDED_IDLE: Duration = Duration::from_secs(120);

/// A published version that is not `<bin>/current` is superseded: one latest compiler serves everyone, so the daemon finishes its
/// in-flight builds, refuses new ones and exits as soon as nothing is running; clients resolve `current` per compile and reach the
/// new daemon (an old executable that still gets invoked forwards to it, see `forward_target`).
pub(super) fn superseded(provenance: Provenance) -> bool {
    provenance == Provenance::Superseded
}

/// The latest published compiler, when this executable is a superseded published version: where an old client forwards a request.
pub fn forward_target() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if provenance_of_self() != Provenance::Superseded {
        return None;
    }
    let bin = exe.parent()?.parent()?.parent()?;
    let id = fs::read_to_string(bin.join("current")).ok()?.trim().to_owned();
    let target = bin.join("v").join(&id).join(exe.file_name()?);
    target.is_file().then_some(target)
}

/// The published layout `<bin>/v/<id>/dmbc` split into (`<bin>`, id) when `exe` is a published compiler.
fn published_parts(exe: &Path) -> Option<(PathBuf, String)> {
    let version = exe.parent()?;
    let versions = version.parent()?;
    let id = version.file_name()?.to_str()?;
    let published = versions.file_name().is_some_and(|name| name == "v") && id.len() == 16 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    published.then(|| (versions.parent().map(Path::to_path_buf).unwrap_or_default(), id.to_ascii_lowercase()))
}

/// Peers (by pid) of a superseded published version that nobody is using: registered under the same `<bin>`, a version other than
/// `current`, alive (fresh heartbeat), not building, not already retiring, and idle for `SUPERSEDED_IDLE`. A superseded daemon
/// retires itself (`superseded`), but only a daemon that is new enough to contain that check does; the compiler that
/// published a newer version is the one party that is certain to, so it asks the older ones to drain through the same
/// `<pid>.retire` flag every earlier registry-aware build already honors in its heartbeat. A peer that never registered cannot be
/// seen here and still leaves by its own idle exit.
fn superseded_peers(records: &[Record], own_exe: &Path, current: &str, own_pid: u32, now: u64) -> Vec<u32> {
    let Some((own_bin, own_id)) = published_parts(own_exe) else { return Vec::new() };
    if !own_id.eq_ignore_ascii_case(current) {
        return Vec::new();
    }
    records
        .iter()
        .filter(|record| record.pid != own_pid && !record.busy && !record.retiring)
        .filter(|record| now.saturating_sub(record.beat_ms) < BEAT_FRESH.as_millis() as u64)
        .filter(|record| now.saturating_sub(record.active_ms) >= SUPERSEDED_IDLE.as_millis() as u64)
        .filter(|record| {
            published_parts(Path::new(&record.exe))
                .is_some_and(|(bin, id)| same_exe(&bin.display().to_string(), &own_bin.display().to_string()) && id != current.to_ascii_lowercase())
        })
        .map(|record| record.pid)
        .collect()
}

fn development_peers(records: &[Record], pid: u32, now: u64) -> Vec<u32> {
    let Some(me) = records.iter().find(|r| r.pid == pid) else { return vec![] };
    let dev = |r: &Record| r.namespace.as_deref().is_some_and(|n| n.starts_with("dev-"));
    if !dev(me) { return vec![] }
    records.iter().filter(|r| dev(r) && r.started_ms < me.started_ms && r.namespace != me.namespace
        && same_exe(&r.exe, &me.exe) && !r.busy && !r.retiring
        && now.saturating_sub(r.beat_ms) < BEAT_FRESH.as_millis() as u64
        && now.saturating_sub(r.active_ms) >= SUPERSEDED_IDLE.as_millis() as u64)
        .map(|r| r.pid).collect()
}

#[test]
fn development_only_drains_older_idle_builds_at_the_same_path() {
    let now = SUPERSEDED_IDLE.as_millis() as u64 + 10000;
    let mut rows: Vec<_> = (1..=6).map(|pid| Record {
        pid, exe: "dev/dmbc".into(), namespace: Some(format!("dev-{pid}")),
        started_ms: pid.into(), active_ms: 10, beat_ms: now, busy: false, retiring: false,
    }).collect();
    rows[1].busy = true;
    rows[2].exe = "other/dmbc".into();
    rows[3].active_ms = now;
    assert_eq!(development_peers(&rows, 5, now), vec![1]);
}

/// Ask every idle superseded peer to retire (see `superseded_peers`). Returns the pids asked.
pub(super) fn retire_superseded_peers() -> Vec<u32> {
    let Ok(own) = std::env::current_exe() else { return Vec::new() };
    let dir = state_dir();
    let records = read_records(&dir);
    let now = now_ms();
    let pids = if let Some((bin, _)) = published_parts(&own) {
        let Some(current) = fs::read_to_string(bin.join("current")).ok().map(|text| text.trim().to_owned()) else { return Vec::new() };
        superseded_peers(&records, &own, &current, std::process::id(), now)
    } else {
        // Development builds replace the executable in place. Only a newer
        // generation in the same checkout may drain an idle predecessor.
        development_peers(&records, std::process::id(), now)
    };
    let mut asked = Vec::new();
    for pid in pids {
        let flag = retire_flag(&dir, pid);
        if !flag.exists() && fs::write(&flag, b"superseded").is_ok() {
            super::emit_stderr(format_args!("dmbd asked superseded daemon pid={pid} to retire (a newer compiler is current and it has been idle)"));
            asked.push(pid);
        }
    }
    asked
}

/// A draining daemon of this very executable is still alive and recently heartbeating. A client that finds the endpoint
/// absent must wait for it to exit rather than start a second daemon beside it.
pub fn same_binary_draining() -> bool {
    let Ok(own) = std::env::current_exe() else { return false };
    let own = own.display().to_string();
    let now = now_ms();
    read_records(&state_dir()).iter().any(|record| {
        record.retiring
            && record.pid != std::process::id()
            && same_exe(&record.exe, &own)
            && now.saturating_sub(record.beat_ms) < BEAT_FRESH.as_millis() as u64
            && !wait_exit(record.pid, Duration::ZERO)
    })
}

/// A retiring daemon exits once it has been retiring this long with no running build and no accepted request (queued ones
/// included: their clients do not retry). Idle connections that were never accepted do not hold it.
pub(super) const RETIRE_GRACE: Duration = Duration::from_secs(30);
/// An accepted request ends by itself within its build deadline (and at once when its client goes away), so a retiring daemon
/// still holding one past this has a hung request: it exits anyway rather than live forever.
pub(super) const RETIRE_HARD_LIMIT: Duration =
    Duration::from_secs(super::transport::BUILD_DEADLINE.as_secs() + 120);
pub(super) fn retire_exit_due(retiring_for: Duration, running: usize, accepted: usize) -> Option<String> {
    if retiring_for >= RETIRE_HARD_LIMIT {
        Some(format!(
            "retiring for {}s with {running} running and {accepted} accepted request(s) still open (hard limit)",
            retiring_for.as_secs()
        ))
    } else if running == 0 && accepted == 0 && retiring_for >= RETIRE_GRACE {
        Some(format!("retiring for {}s with no running build and no accepted request", retiring_for.as_secs()))
    } else {
        None
    }
}

fn read_records(dir: &Path) -> Vec<Record> {
    let mut records = Vec::new();
    let Ok(entries) = fs::read_dir(live_dir(dir)) else {
        return records;
    };
    for entry in entries.flatten() {
        if entry.path().extension().is_some_and(|extension| extension == "json") {
            if let Some(record) = fs::read(entry.path()).ok().and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok()) {
                records.push(record);
            }
        }
    }
    records
}

fn same_exe(a: &str, b: &str) -> bool {
    !a.is_empty() && a.replace('\\', "/").eq_ignore_ascii_case(&b.replace('\\', "/"))
}

/// Rotate `lifecycle.log` when a daemon is about to inherit it as stderr.
pub(super) fn rotate_lifecycle_log(dir: &Path) {
    let log = dir.join("lifecycle.log");
    if fs::metadata(&log).is_ok_and(|meta| meta.len() > LOG_ROTATE_BYTES) {
        let _ = fs::remove_file(dir.join("lifecycle.log.1"));
        let _ = fs::rename(&log, dir.join("lifecycle.log.1"));
    }
}

#[cfg(windows)]
mod os {
    use std::{ffi::c_void, time::Duration};
    type Handle = *mut c_void;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    /// True when the process is gone (or never openable) within `timeout`.
    pub fn wait_exit(pid: u32, timeout: Duration) -> bool {
        unsafe {
            let handle = OpenProcess(SYNCHRONIZE, 0, pid);
            if handle.is_null() {
                return true;
            }
            let done = WaitForSingleObject(handle, timeout.as_millis().min(u32::MAX as u128 - 1) as u32) == 0;
            CloseHandle(handle);
            done
        }
    }
}

#[cfg(unix)]
mod os {
    use std::time::Duration;
    pub fn wait_exit(pid: u32, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        while std::path::Path::new(&format!("/proc/{pid}")).exists() {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    }
}

use os::wait_exit;

/// True when no process has this pid (diagnostics only: a reused pid reads as alive).
pub(super) fn process_gone(pid: u32) -> bool {
    wait_exit(pid, Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_exit_default_zero_and_garbage() {
        assert_eq!(parse_idle(None).unwrap(), Some(Duration::from_secs(3600)));
        assert_eq!(parse_idle(Some("0")).unwrap(), None);
        assert_eq!(parse_idle(Some("90")).unwrap(), Some(Duration::from_secs(90)));
        assert!(parse_idle(Some("soon")).is_err());
        assert!(parse_idle(Some("-1")).is_err());
    }

    #[test]
    fn provenance_separates_current_candidate_superseded_and_development_builds() {
        let pointers = |_: &Path, name: &str| match name {
            "current" => Some("ebfc6fb0e7c801a8".to_owned()),
            "next" => Some("aaaaaaaaaaaaaaaa".to_owned()),
            _ => None,
        };
        let exe = |id: &str| PathBuf::from(format!("E:/fluff-cache/dmb-bin/v/{id}/dmbc.exe"));
        assert_eq!(provenance_of(&exe("ebfc6fb0e7c801a8"), pointers), Provenance::Current);
        assert_eq!(provenance_of(&exe("aaaaaaaaaaaaaaaa"), pointers), Provenance::Candidate);
        assert_eq!(provenance_of(&exe("3ac37341c288ea49"), pointers), Provenance::Superseded);
        assert_eq!(provenance_of(&PathBuf::from("E:/fluff-cache/dmb-bin/dmbc.exe"), pointers), Provenance::Development);
        assert_eq!(provenance_of(&PathBuf::from("E:/projects/dq-wt/x/tools/dmb/target/release/dmbc.exe"), pointers), Provenance::Development);
        assert_eq!(provenance_of(&exe("not-a-version-id!"), pointers), Provenance::Development);
        assert_eq!(provenance_of(&exe("ebfc6fb0e7c801a8"), |_: &Path, _: &str| None), Provenance::Development);
    }

    #[test]
    fn only_a_published_version_that_is_not_current_is_superseded() {
        assert!(superseded(Provenance::Superseded));
        assert!(!superseded(Provenance::Current));
        assert!(!superseded(Provenance::Candidate));
        assert!(!superseded(Provenance::Development));
    }

    #[test]
    fn current_daemon_asks_only_idle_live_superseded_peers_of_its_own_bin_to_retire() {
        let exe = |bin: &str, id: &str| format!("{bin}/v/{id}/dmbc.exe");
        let record = |pid: u32, exe: String, active: u64, beat: u64, busy: bool, retiring: bool| Record {
            pid,
            exe,
            namespace: None,
            started_ms: 0,
            active_ms: active,
            beat_ms: beat,
            busy,
            retiring,
        };
        let now = 10_000_000u64;
        let idle = now - 121_000;
        let fresh = now - 1_000;
        let cur = "643a75e76011938e";
        let old = "ebfc6fb0e7c801a8";
        let own = PathBuf::from(exe("E:/fluff-cache/dmb-bin", cur));
        let records = vec![
            record(1, exe("E:/fluff-cache/dmb-bin", old), idle, fresh, false, false),
            record(2, exe("E:/fluff-cache/dmb-bin", old), now - 60_000, fresh, false, false),
            record(3, exe("E:/fluff-cache/dmb-bin", old), idle, fresh, true, false),
            record(4, exe("E:/fluff-cache/dmb-bin", old), idle, fresh, false, true),
            record(5, exe("E:/fluff-cache/dmb-bin", old), idle, now - 60_000, false, false),
            record(6, exe("E:/other-bin", old), idle, fresh, false, false),
            record(7, exe("E:/fluff-cache/dmb-bin", cur), idle, fresh, false, false),
            record(8, "E:/projects/dq-wt/x/tools/dmb/target/release/dmbc.exe".to_owned(), idle, fresh, false, false),
            record(9, exe("E:/fluff-cache/dmb-bin", "D6FFBB1A7A4FA369"), idle, fresh, false, false),
        ];
        // Only 1 (idle, alive, other version) and 9 (another old version, id compared case-blind) qualify.
        assert_eq!(superseded_peers(&records, &own, cur, 99, now), vec![1, 9]);
        // A daemon that is itself superseded, or a development build, asks nobody.
        assert!(superseded_peers(&records, &PathBuf::from(exe("E:/fluff-cache/dmb-bin", old)), cur, 99, now).is_empty());
        assert!(superseded_peers(&records, Path::new("E:/projects/x/target/release/dmbc.exe"), cur, 99, now).is_empty());
    }

    #[test]
    fn retiring_daemon_without_builds_exits_after_the_grace_never_during_a_build() {
        assert!(retire_exit_due(RETIRE_GRACE - Duration::from_secs(1), 0, 0).is_none());
        assert!(retire_exit_due(RETIRE_GRACE, 0, 0).is_some());
        assert!(retire_exit_due(Duration::from_secs(600), 1, 1).is_none());
        // A queued accepted request holds no permit, and it still holds the exit.
        assert!(retire_exit_due(Duration::from_secs(600), 0, 1).is_none());
        assert!(retire_exit_due(RETIRE_HARD_LIMIT, 1, 2).is_some());
    }

    #[test]
    fn log_rotation_keeps_one_generation_over_the_limit() {
        let dir = std::env::temp_dir().join(format!("dmbd-rotate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lifecycle.log"), vec![b'x'; 10]).unwrap();
        rotate_lifecycle_log(&dir);
        assert!(dir.join("lifecycle.log").exists() && !dir.join("lifecycle.log.1").exists());
        fs::write(dir.join("lifecycle.log"), vec![b'x'; (LOG_ROTATE_BYTES + 1) as usize]).unwrap();
        rotate_lifecycle_log(&dir);
        assert!(!dir.join("lifecycle.log").exists() && dir.join("lifecycle.log.1").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
