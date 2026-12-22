//! Startup-only soft pressure policy; this is not a hard allocation bound.
//! DMB_DAEMON_SOFT_PRIVATE_BYTES accepts 256 MiB..32 GiB integer bytes.
//! Unset uses 5,333,333,332 bytes, the soft limit of an 8 GB budget (hard ceiling 8 GB): the daemon
//! must leave room for the player's machine, and retained sessions are being shrunk to fit.
use std::{ffi::OsStr, io};
pub(super) const DEFAULT: u64 = 5_333_333_332;
pub(super) fn startup() -> io::Result<u64> {
    if std::env::var_os("DMB_DAEMON_SOFT_PRIVATE_BYTES").is_none() {
        if let Some(budget) = std::env::var_os("DMB_DAEMON_MEMORY_BUDGET_GB") {
            return budget_soft(&budget);
        }
    }
    parse(std::env::var_os("DMB_DAEMON_SOFT_PRIVATE_BYTES").as_deref())
}
/// DMB_DAEMON_MEMORY_BUDGET_GB (unset keeps `DEFAULT`/1.5x for the fixed policy) is the whole daemon's private-memory budget across
/// every retained project: it becomes the hard ceiling (soft limit is two thirds of it). Above it the least recently used project
/// session is released whole.
fn budget_soft(value: &OsStr) -> io::Result<u64> {
    value.to_str().filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|gb| (1..=48).contains(gb))
        .map(|gb| gb * 1_000_000_000 / 3 * 2)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput,
            "DMB_DAEMON_MEMORY_BUDGET_GB must be an integer from 1 through 48"))
}
/// The whole daemon's retained-memory budget across every project session, independent of the machine-pressure policy below:
/// above it the least recently used idle session is released whole (`Shared::enforce_retained_budget`), never the most recently
/// used one and never one that is building. `DMB_DAEMON_MEMORY_BUDGET_GB` overrides (integer GB, 1 through 48).
///
/// 16 GB, sized to hold two sessions: one root's compile session and its analysis session (a separate bootstrap-catalog session
/// by design, `service::hosted_frontend`), or two roots. Measured 2026-11-30 from `compile-stats.jsonl` (3,000 daemon builds):
/// with one session resident the daemon's private bytes after a build are 7.8 GB median, 9.8 GB p90; with two, 8.8 GB median
/// (cold) and 12.7 GB p90 (hot), 14.1 GB max (the shared store deduplicates the define-independent part). At the old 8 GB default
/// at most one session was ever retained: compile and analysis of one tree evicted each other on every alternation, and
/// `evicted:memory-budget` was the reason for 283 of the 1,427 cold builds in that sample. The machine's free-RAM floor still
/// rules: `effective_retained_budget` lowers this to what keeps the adaptive reserve (12 GB) free.
pub(super) const DEFAULT_RETAINED_BUDGET: u64 = 16_000_000_000;
pub(super) fn retained_budget() -> u64 {
    std::env::var("DMB_DAEMON_MEMORY_BUDGET_GB")
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|gb| (1..=48).contains(gb))
        .map_or(DEFAULT_RETAINED_BUDGET, |gb| gb * 1_000_000_000)
}
/// The retained budget the daemon enforces now: the configured one, lowered while the adaptive budget is on so that keeping
/// sessions never leaves less than the reserve free on the machine (`private` plus what is still available, minus the reserve).
pub(super) fn effective_retained_budget(private: u64) -> u64 {
    let configured = retained_budget();
    match (adaptive_reserve(), available()) {
        (Some(reserve), Some(available)) => fit_to_reserve(configured, private, available, reserve),
        _ => configured,
    }
}
pub(super) fn fit_to_reserve(configured: u64, private: u64, available: u64, reserve: u64) -> u64 {
    configured.min(private.saturating_add(available.saturating_sub(reserve)))
}
/// The session to release for the budget: the least recently used idle one, never the most recently used of all sessions.
/// `sessions` is (key, last use, idle). None when fewer than two sessions exist or every other session is busy.
pub(super) fn budget_victim<K: Clone>(sessions: &[(K, std::time::Instant, bool)]) -> Option<K> {
    let newest = sessions.iter().map(|(_, last, _)| *last).max()?;
    sessions
        .iter()
        .filter(|(_, last, idle)| *idle && *last != newest)
        .min_by_key(|(_, last, _)| *last)
        .map(|(key, _, _)| key.clone())
}
/// Whether admitting a build that will add `need` bytes may release an idle session. Sessions are released for the retained budget
/// (`enforce_retained_budget`) and for a real shortage, never because an estimate of the build plus the reserve exceeds what is free
/// right now: that estimate (a full compile's growth, about 10 GB, even for a build that will patch) evicted resident sessions on a
/// machine with plenty of memory left. `available` below the reserve is a shortage; so is the daemon passing its budget with the build.
pub(super) fn admission_may_shed(available: u64, need: u64, reserve: u64, private: u64, budget: u64) -> bool {
    available < reserve || private.saturating_add(need) > budget
}
/// Ceiling above which the compact symbolic core, generation and link bindings
/// may be evicted. Below it pressure sheds only transient buffers, so the next
/// edit stays resident. DMB_DAEMON_HARD_PRIVATE_BYTES overrides; the default is
/// 1.5x the soft limit (measured: the full resident memo for FluffStation is about 6 GB private, of which about 2.3 GB is the compactable symbolic/classification stores that give edit hits) and an explicit value below the soft limit is rejected.
pub(super) fn hard(soft: u64) -> io::Result<u64> {
    match std::env::var_os("DMB_DAEMON_HARD_PRIVATE_BYTES") {
        None => Ok(soft.saturating_add(soft / 2)),
        Some(value) => parse(Some(&value)).and_then(|hard| {
            if hard >= soft {
                Ok(hard)
            } else {
                Err(io::Error::new(io::ErrorKind::InvalidInput,
                    "DMB_DAEMON_HARD_PRIVATE_BYTES must not be below the soft limit"))
            }
        }),
    }
}
fn parse(value: Option<&OsStr>) -> io::Result<u64> {
    let Some(value) = value else {
        return Ok(DEFAULT);
    };
    value.to_str().filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|value| (268_435_456..=34_359_738_368).contains(value))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput,
            "DMB_DAEMON_SOFT_PRIVATE_BYTES must be integer bytes from 268435456 through 34359738368"))
}

// ---------------------------------------------------------------------------------------------------------------------
// Adaptive budget. A fixed 8 GB budget evicted retained sessions while gigabytes of RAM were free (one FluffStation session is
// about 10 GB private), and a fixed number says nothing about the player's machine. Unless the budget is set explicitly, the
// limits follow what the machine has: pressure means "available physical memory is running out", not "this process is big".
//   hard      available physical memory < reserve (default 12 GB, DMB_DAEMON_FREE_RESERVE_GB), or private >= ceiling
//   soft      available physical memory < reserve + SOFT_MARGIN, or private >= ceiling
//   emergency available physical memory < reserve / 2: even the newest session loses its shield
// A compile is admitted only while available memory covers its expected growth on top of the reserve (see `Shared::await_memory`).
// DMB_DAEMON_ADAPTIVE=0, or an explicit DMB_DAEMON_SOFT_PRIVATE_BYTES / DMB_DAEMON_HARD_PRIVATE_BYTES / DMB_DAEMON_MEMORY_BUDGET_GB,
// keeps the fixed limits above.
use std::sync::atomic::{AtomicU64, Ordering};

/// 12 GB left free for the user's own apps before idle sessions are released (DMB_DAEMON_FREE_RESERVE_GB).
pub(super) const DEFAULT_RESERVE: u64 = 12_000_000_000;
pub(super) const SOFT_MARGIN: u64 = 4_000_000_000;
/// Private-bytes ceiling in adaptive mode: a runaway guard, never the working limit.
pub(super) const ADAPTIVE_CEILING: u64 = 40_000_000_000;
static RESERVE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Pressure {
    pub(super) soft: bool,
    pub(super) hard: bool,
    pub(super) emergency: bool,
}
pub(super) fn classify(available: u64, private: u64, reserve: u64) -> Pressure {
    let over_ceiling = private >= ADAPTIVE_CEILING;
    Pressure {
        soft: available < reserve.saturating_add(SOFT_MARGIN) || over_ceiling,
        hard: available < reserve || over_ceiling,
        emergency: available < reserve / 2,
    }
}
fn reserve_from(value: Option<&OsStr>) -> io::Result<u64> {
    let Some(value) = value else { return Ok(DEFAULT_RESERVE) };
    value.to_str().filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|gb| *gb <= 60)
        .map(|gb| gb * 1_000_000_000)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "DMB_DAEMON_FREE_RESERVE_GB must be an integer from 0 through 60"))
}
/// Turn the adaptive budget on when nothing sets an explicit one and the machine reports available memory. Returns the reserve.
pub(super) fn enable_adaptive() -> io::Result<Option<u64>> {
    let explicit = ["DMB_DAEMON_SOFT_PRIVATE_BYTES", "DMB_DAEMON_HARD_PRIVATE_BYTES", "DMB_DAEMON_MEMORY_BUDGET_GB"]
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    if explicit || std::env::var_os("DMB_DAEMON_ADAPTIVE").is_some_and(|value| value == "0") || available().is_none() {
        return Ok(None);
    }
    let reserve = reserve_from(std::env::var_os("DMB_DAEMON_FREE_RESERVE_GB").as_deref())?;
    RESERVE.store(reserve.max(1), Ordering::Release);
    Ok(Some(reserve))
}
pub(super) fn available() -> Option<u64> {
    super::transport::available_physical_bytes()
}
/// The configured reserve while the adaptive budget is on.
pub(super) fn adaptive_reserve() -> Option<u64> {
    match RESERVE.load(Ordering::Acquire) {
        0 => None,
        reserve => Some(reserve),
    }
}
/// Current pressure under the adaptive budget; None when it is off or the machine will not say.
pub(super) fn adaptive_pressure(private: u64) -> Option<Pressure> {
    let reserve = adaptive_reserve()?;
    Some(classify(available()?, private, reserve))
}

/// Builds admitted by memory and not finished yet (several compile at once: one per compile root, retained_frontend.md "Several
/// worktrees compiling at once"). Each entry is what the build was expected to add and the daemon's private bytes when it was admitted.
/// Free memory alone does not show what a build that just started will still take, so admission subtracts what the running builds
/// have not grown yet (`outstanding`): two compiles admitted a second apart would otherwise both see the same free memory and
/// together push the machine under its reserve.
#[derive(Default)]
pub(super) struct InFlight {
    next: u64,
    builds: std::collections::BTreeMap<u64, (u64, u64)>,
}
impl InFlight {
    pub(super) const EMPTY: Self = Self { next: 0, builds: std::collections::BTreeMap::new() };
    /// A process peak belongs to one build only if it was alone at the
    /// start and no other build was admitted before the final sample.
    pub(super) fn exclusive_epoch(&self, id: u64) -> Option<u64> {
        (self.builds.len() == 1 && self.builds.contains_key(&id)).then_some(self.next)
    }
    pub(super) fn insert(&mut self, expected: u64, private: u64) -> u64 {
        self.next += 1;
        self.builds.insert(self.next, (expected, private));
        self.next
    }
    pub(super) fn remove(&mut self, id: u64) {
        self.builds.remove(&id);
    }
    pub(super) fn len(&self) -> usize {
        self.builds.len()
    }
    /// Growth the running builds were expected to add and have not added yet: the sum of their expectations minus what the process
    /// grew since the earliest of them was admitted. The builds share one process, so growth is not attributed build by build; a
    /// process that shrank (a session released meanwhile) counts as no growth, which only overstates what is outstanding.
    pub(super) fn outstanding(&self, private: u64) -> u64 {
        let Some(earliest) = self.builds.values().map(|(_, start)| *start).min() else { return 0 };
        let expected = self.builds.values().fold(0u64, |sum, (expected, _)| sum.saturating_add(*expected));
        expected.saturating_sub(private.saturating_sub(earliest))
    }
}
/// Whether a build that will add `need` may start: what is free once the running builds have grown (`InFlight::outstanding`) still
/// covers it on top of the reserve.
pub(super) fn admits(available: u64, outstanding: u64, need: u64, reserve: u64) -> bool {
    available.saturating_sub(outstanding) >= reserve.saturating_add(need)
}

#[cfg(test)]
mod adaptive_tests {
    use super::*;
    #[test]
    fn admission_sheds_for_a_shortage_or_the_budget_never_for_a_full_compile_estimate() {
        const GB: u64 = 1_000_000_000;
        // 10 GB free, a build that may need 10.3 GB, 4 GB reserve, 9 GB resident of a 20 GB budget: nothing is released.
        assert!(!admission_may_shed(10 * GB, 10_300_000_000, 4 * GB, 9 * GB, 20 * GB));
        // Memory really short (under the reserve): release.
        assert!(admission_may_shed(3 * GB, GB, 4 * GB, 9 * GB, 20 * GB));
        // The budget would be passed with this build: release.
        assert!(admission_may_shed(30 * GB, 12 * GB, 4 * GB, 15 * GB, 20 * GB));
        // Two measured sessions (12.7 GB p90) fit the default budget when the machine has room to spare...
        assert!(fit_to_reserve(DEFAULT_RETAINED_BUDGET, 12_700_000_000, 20 * GB, 12 * GB) >= 12_700_000_000);
        // ...and the budget shrinks to keep the 12 GB reserve free when it does not: 6 GB free leaves room for nothing more.
        assert_eq!(fit_to_reserve(DEFAULT_RETAINED_BUDGET, 10 * GB, 6 * GB, 12 * GB), 10 * GB);
        assert_eq!(fit_to_reserve(DEFAULT_RETAINED_BUDGET, 10 * GB, 15 * GB, 12 * GB), 13 * GB);
    }
    #[test]
    fn concurrent_samples_cannot_train_one_builds_memory_estimate() {
        let mut active = InFlight::default();
        let first = active.insert(100, 0);
        let start = active.exclusive_epoch(first).unwrap();
        let second = active.insert(50, 10);
        assert_eq!(active.exclusive_epoch(second), None);
        active.remove(second);
        assert_ne!(active.exclusive_epoch(first), Some(start));
    }

    #[test]
    fn running_builds_reserve_what_they_have_not_grown_yet() {
        const GB: u64 = 1_000_000_000;
        let mut inflight = InFlight::default();
        assert_eq!(inflight.outstanding(7 * GB), 0);
        // A admitted at 7 GB expecting 2 GB; at 8 GB it still has 1 GB to go.
        let a = inflight.insert(2 * GB, 7 * GB);
        assert_eq!(inflight.outstanding(8 * GB), GB);
        // B admitted at 8 GB expecting 2 GB: 4 GB expected since 7 GB, 1 GB grown, 3 GB outstanding.
        let b = inflight.insert(2 * GB, 8 * GB);
        assert_eq!(inflight.len(), 2);
        assert_eq!(inflight.outstanding(8 * GB), 3 * GB);
        // Growth past the expectation is not credited back, and a process that shrank owes everything.
        assert_eq!(inflight.outstanding(20 * GB), 0);
        assert_eq!(inflight.outstanding(GB), 4 * GB);
        inflight.remove(a);
        assert_eq!(inflight.outstanding(9 * GB), GB);
        inflight.remove(b);
        assert_eq!((inflight.len(), inflight.outstanding(9 * GB)), (0, 0));
        // 30 GB free and a 12 GB reserve admit a 12 GB build alone, not beside 3 GB still outstanding.
        assert!(admits(30 * GB, 0, 12 * GB, 12 * GB));
        assert!(!admits(30 * GB, 7 * GB, 12 * GB, 12 * GB));
    }
    #[test]
    fn budget_releases_least_recently_used_idle_session_never_the_newest() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let at = |seconds: u64| now - Duration::from_secs(seconds);
        // Oldest idle goes first; the newest is exempt even though it is the only idle-and-over-budget candidate left.
        let sessions = [("a", at(300), true), ("b", at(100), true), ("c", at(10), true)];
        assert_eq!(budget_victim(&sessions), Some("a"));
        assert_eq!(budget_victim(&sessions[1..]), Some("b"));
        assert_eq!(budget_victim(&sessions[2..]), None);
        // A busy session is never a victim; the next idle one is.
        let busy = [("a", at(300), false), ("b", at(100), true), ("c", at(10), true)];
        assert_eq!(budget_victim(&busy), Some("b"));
        assert_eq!(budget_victim::<&str>(&[]), None);
    }
    #[test]
    fn retained_budget_defaults_to_two_sessions() {
        if std::env::var_os("DMB_DAEMON_MEMORY_BUDGET_GB").is_none() {
            assert_eq!(retained_budget(), 16_000_000_000);
        }
    }
    const GB: u64 = 1_000_000_000;
    #[test]
    fn pressure_follows_available_memory_not_process_size() {
        // A 12 GB daemon with 20 GB free is not under any pressure: the old fixed 8 GB budget evicted here.
        assert_eq!(classify(20 * GB, 12 * GB, 8 * GB), Pressure { soft: false, hard: false, emergency: false });
        assert_eq!(classify(11 * GB, 1 * GB, 8 * GB), Pressure { soft: true, hard: false, emergency: false });
        assert_eq!(classify(7 * GB, 1 * GB, 8 * GB), Pressure { soft: true, hard: true, emergency: false });
        assert_eq!(classify(3 * GB, 1 * GB, 8 * GB), Pressure { soft: true, hard: true, emergency: true });
        assert!(classify(50 * GB, ADAPTIVE_CEILING, 8 * GB).hard);
    }
    #[test]
    fn reserve_setting_is_validated() {
        assert_eq!(reserve_from(None).unwrap(), DEFAULT_RESERVE);
        assert_eq!(reserve_from(Some(OsStr::new("12"))).unwrap(), 12 * GB);
        for value in ["", "x", "-1", "61"] {
            assert!(reserve_from(Some(OsStr::new(value))).is_err());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hard_ceiling_defaults_above_soft_limit() {
        if std::env::var_os("DMB_DAEMON_HARD_PRIVATE_BYTES").is_none() {
            assert_eq!(hard(DEFAULT).unwrap(), 7_999_999_998);
        }
    }
    #[test]
    fn budget_maps_to_hard_ceiling() {
        assert_eq!(budget_soft(OsStr::new("8")).unwrap(), DEFAULT);
        assert_eq!(budget_soft(OsStr::new("6")).unwrap() + budget_soft(OsStr::new("6")).unwrap() / 2, 6_000_000_000);
        for value in ["", "0", "49", "x", "-3"] {
            assert!(budget_soft(OsStr::new(value)).is_err());
        }
    }
    #[test]
    fn startup_policy_default_bounds_and_overflow() {
        assert_eq!(parse(None).unwrap(), DEFAULT);
        for value in [268_435_456, 2_000_000_000, 34_359_738_368] {
            assert_eq!(parse(Some(OsStr::new(&value.to_string()))).unwrap(), value);
        }
        for value in [
            "",
            "0",
            "-1",
            " 268435456",
            "268435455",
            "34359738369",
            "18446744073709551616",
        ] {
            assert!(parse(Some(OsStr::new(value))).is_err());
        }
    }
}
