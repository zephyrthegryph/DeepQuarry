//! Host-wide heavy-build admission. Locks are owned by open handles, never
//! stale PID files; process termination releases admission automatically.
use fs2::FileExt;
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(crate) struct NativeAdmission {
    _lock: File,
}
impl NativeAdmission {
    pub(crate) fn acquire(cancel: Option<&AtomicBool>) -> io::Result<Self> {
        let slots = match std::env::var("DM_NATIVE_BUILD_SLOTS") {
            Ok(value) => value
                .parse::<usize>()
                .ok()
                .filter(|slots| (1..=4).contains(slots))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "DM_NATIVE_BUILD_SLOTS must be between 1 and 4",
                    )
                })?,
            Err(std::env::VarError::NotPresent) => 1,
            Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidInput, error)),
        };
        // Fixed per-user directory, independent of repository/worktree/cache.
        let home = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("HOME"))
            .or_else(|| std::env::var_os("USERPROFILE"))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "native build admission requires a per-user home directory",
                )
            })?;
        let root = PathBuf::from(home)
            .join("deepquarry-compiler")
            .join("native-admission-v1");
        fs::create_dir_all(&root)?;
        let mut files: Vec<_> = (0..slots)
            .map(|slot| {
                OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(root.join(format!("slot-{slot}.lock")))
            })
            .collect::<io::Result<_>>()?;
        let started = Instant::now();
        loop {
            if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "native build admission cancelled",
                ));
            }
            for index in 0..files.len() {
                match files[index].try_lock_exclusive() {
                    Ok(()) => {
                        return Ok(Self {
                            _lock: files.swap_remove(index),
                        })
                    }
                    Err(error)
                        if error.kind() == io::ErrorKind::WouldBlock
                            || error.raw_os_error()
                                == fs2::lock_contended_error().raw_os_error() => {}
                    Err(error) => return Err(error),
                }
            }
            if started.elapsed() >= Duration::from_secs(1800) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "native build admission timed out after 30 minutes",
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
impl Drop for NativeAdmission {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self._lock);
    }
}
