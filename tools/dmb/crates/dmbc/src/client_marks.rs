//! Client-side timeline of one `dmbc` invocation (`DMB_TIMINGS_DETAIL=1`): process creation to `main`, the compiler identity
//! hash, every daemon connect attempt with its error and wait, the request sent, the first reply and the exit. Each line carries
//! the seconds since `main` and the wall clock in epoch milliseconds, the clock the daemon's own logs (`crash_trace`, the
//! registry) use, so a gap before a request reaches the daemon can be matched with what the daemon was doing. A diagnostic only.
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static START: OnceLock<Instant> = OnceLock::new();

fn epoch_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis())
}

/// First thing in `main`: starts the timeline and prints how long the process took from creation to here.
pub fn begin() {
    START.get_or_init(Instant::now);
    if dm_profile::detail_enabled() {
        let created = os::seconds_since_creation().map_or_else(|| "unknown".to_owned(), |seconds| format!("{seconds:.3}s"));
        eprintln!(
            "client mark main.start: 0.000s at={} pid={} since_process_creation={created} priority_class={:#x}",
            epoch_ms(),
            std::process::id(),
            os::priority_class()
        );
    }
}

/// Seconds since `main` started (`begin`), whatever the detail setting: the process age a compile record reports.
pub fn since_main() -> Option<f64> {
    START.get().map(|start| start.elapsed().as_secs_f64())
}

/// One timeline line (`client mark <name>: <seconds since main> at=<epoch ms> <detail>`); free when the detail is off.
pub fn mark(name: &str, detail: impl FnOnce() -> String) {
    if !dm_profile::detail_enabled() {
        return;
    }
    let since = START.get().map_or(0.0, |start| start.elapsed().as_secs_f64());
    let detail = detail();
    let separator = if detail.is_empty() { "" } else { " " };
    eprintln!("client mark {name}: {since:.3}s at={}{separator}{detail}", epoch_ms());
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(
            process: *mut c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn GetSystemTimeAsFileTime(now: *mut FileTime);
        fn GetPriorityClass(process: *mut c_void) -> u32;
    }
    fn ticks(time: &FileTime) -> u64 {
        (u64::from(time.high) << 32) | u64::from(time.low)
    }
    pub(super) fn seconds_since_creation() -> Option<f64> {
        let (mut creation, mut exit, mut kernel, mut user, mut now) =
            (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        // SAFETY: the current-process pseudo handle and five owned out-parameters.
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut creation, &mut exit, &mut kernel, &mut user) } != 0;
        if !ok {
            return None;
        }
        // SAFETY: one owned out-parameter.
        unsafe { GetSystemTimeAsFileTime(&mut now) };
        Some(ticks(&now).saturating_sub(ticks(&creation)) as f64 / 10_000_000.0)
    }
    pub(super) fn priority_class() -> u32 {
        // SAFETY: the current-process pseudo handle.
        unsafe { GetPriorityClass(GetCurrentProcess()) }
    }
}

#[cfg(not(windows))]
mod os {
    pub(super) fn seconds_since_creation() -> Option<f64> {
        None
    }
    pub(super) fn priority_class() -> u32 {
        0
    }
}
