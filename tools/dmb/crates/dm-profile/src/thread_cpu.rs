//! CPU of every live thread of this process by thread name, for a traced run's attribution of the CPU no stage covers
//! (helper threads and pools that carry no profiling context). Windows only; elsewhere empty.

/// One thread name's CPU (trailing digits of the name folded: `dm-build-3` -> `dm-build-N`).
#[derive(Clone, Debug, Default)]
pub struct ThreadCpu {
    pub name: String,
    pub threads: usize,
    pub user_s: f64,
    pub kernel_s: f64,
}

/// The process's live threads grouped by name, largest CPU first. Threads that already exited are not listed.
pub fn live_threads() -> Vec<ThreadCpu> {
    let mut groups: std::collections::BTreeMap<String, ThreadCpu> = Default::default();
    for (name, user, kernel) in platform::threads() {
        let folded = fold(&name);
        let entry = groups.entry(folded.clone()).or_insert_with(|| ThreadCpu { name: folded, ..Default::default() });
        entry.threads += 1;
        entry.user_s += user;
        entry.kernel_s += kernel;
    }
    let mut rows: Vec<ThreadCpu> = groups.into_values().collect();
    rows.sort_by(|a, b| (b.user_s + b.kernel_s).total_cmp(&(a.user_s + a.kernel_s)));
    rows
}

fn fold(name: &str) -> String {
    if name.is_empty() {
        return "(unnamed)".into();
    }
    let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if trimmed.len() < name.len() {
        format!("{trimmed}N")
    } else {
        name.to_owned()
    }
}

#[cfg(windows)]
mod platform {
    type Handle = *mut std::ffi::c_void;
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn seconds(&self) -> f64 {
            ((u64::from(self.high) << 32) | u64::from(self.low)) as f64 * 100e-9
        }
    }
    #[repr(C)]
    struct ThreadEntry32 {
        size: u32,
        usage: u32,
        thread_id: u32,
        owner_process_id: u32,
        base_priority: i32,
        delta_priority: i32,
        flags: u32,
    }
    const SNAP_THREAD: u32 = 0x4;
    const THREAD_QUERY_LIMITED_INFORMATION: u32 = 0x0800;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> Handle;
        fn Thread32First(snapshot: Handle, entry: *mut ThreadEntry32) -> i32;
        fn Thread32Next(snapshot: Handle, entry: *mut ThreadEntry32) -> i32;
        fn OpenThread(access: u32, inherit: i32, thread: u32) -> Handle;
        fn GetThreadTimes(
            thread: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn GetThreadDescription(thread: Handle, description: *mut *mut u16) -> i32;
        fn LocalFree(memory: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetCurrentProcessId() -> u32;
    }
    pub(super) fn threads() -> Vec<(String, f64, f64)> {
        let mut out = Vec::new();
        // SAFETY: plain Win32 calls on handles this function opens and closes; the entry is sized as the API requires.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(SNAP_THREAD, 0);
            if snapshot.is_null() || snapshot as isize == -1 {
                return out;
            }
            let process = GetCurrentProcessId();
            let mut entry = ThreadEntry32 {
                size: std::mem::size_of::<ThreadEntry32>() as u32,
                usage: 0,
                thread_id: 0,
                owner_process_id: 0,
                base_priority: 0,
                delta_priority: 0,
                flags: 0,
            };
            let mut more = Thread32First(snapshot, &mut entry) != 0;
            while more {
                if entry.owner_process_id == process {
                    let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, entry.thread_id);
                    if !thread.is_null() {
                        let (mut a, mut b, mut kernel, mut user) =
                            (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
                        let timed = GetThreadTimes(thread, &mut a, &mut b, &mut kernel, &mut user) != 0;
                        let mut name = String::new();
                        let mut description: *mut u16 = std::ptr::null_mut();
                        if GetThreadDescription(thread, &mut description) >= 0 && !description.is_null() {
                            let mut length = 0;
                            while *description.add(length) != 0 {
                                length += 1;
                            }
                            name = String::from_utf16_lossy(std::slice::from_raw_parts(description, length));
                            LocalFree(description.cast());
                        }
                        CloseHandle(thread);
                        if timed {
                            out.push((name, user.seconds(), kernel.seconds()));
                        }
                    }
                }
                entry.size = std::mem::size_of::<ThreadEntry32>() as u32;
                more = Thread32Next(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        out
    }
}
#[cfg(not(windows))]
mod platform {
    pub(super) fn threads() -> Vec<(String, f64, f64)> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_fold_their_index_and_the_current_thread_is_listed() {
        assert_eq!(super::fold("dm-build-12"), "dm-build-N");
        assert_eq!(super::fold("main"), "main");
        assert_eq!(super::fold(""), "(unnamed)");
        if cfg!(windows) {
            assert!(!super::live_threads().is_empty());
        }
    }
}
