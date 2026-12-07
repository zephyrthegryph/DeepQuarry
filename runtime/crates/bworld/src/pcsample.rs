//! `BWORLD_PCSAMPLE=<ms>`: a sampling profiler of the interpreter thread (Windows x64 only, no dependency).
//!
//! A helper thread suspends the booting thread every `ms` milliseconds, reads its instruction pointer and resumes it. At the
//! end the most sampled addresses are printed as module offsets (`[pcsample] 1234 0x6371a2`), and written in full to
//! `BWORLD_PCSAMPLE_OUT` (default `data/pcsample.txt`), ready for `llvm-symbolizer --obj=<exe> --adjust-vma=0x140000000`
//! with the build's `.pdb`, which names the inlined frames: the per-instruction cost of the interpreter is inside one
//! function (`Vm::run` with `exec` inlined), so a proc-level profile cannot show it.

#[cfg(all(windows, target_arch = "x86_64"))]
mod imp {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    type Handle = *mut std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> Handle;
        fn GetCurrentProcess() -> Handle;
        fn DuplicateHandle(sp: Handle, sh: Handle, tp: Handle, th: *mut Handle, access: u32, inherit: i32, options: u32) -> i32;
        fn SuspendThread(h: Handle) -> u32;
        fn ResumeThread(h: Handle) -> u32;
        fn GetThreadContext(h: Handle, ctx: *mut Context) -> i32;
        fn GetModuleHandleW(name: *const u16) -> Handle;
        fn CloseHandle(h: Handle) -> i32;
    }

    /// The x64 `CONTEXT` record (1232 bytes, 16-aligned): only `ContextFlags` (0x30) and `Rip` (0xf8) are used.
    #[repr(C, align(16))]
    pub struct Context {
        bytes: [u8; 1232],
    }

    const CONTEXT_CONTROL: u32 = 0x0010_0001;
    const DUPLICATE_SAME_ACCESS: u32 = 2;

    pub struct Sampler {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<HashMap<u64, u64>>>,
        base: u64,
    }

    struct SendHandle(Handle);
    unsafe impl Send for SendHandle {}

    impl Sampler {
        pub fn start(every_ms: u64) -> Option<Sampler> {
            let mut h: Handle = std::ptr::null_mut();
            // SAFETY: pseudo-handles of this process and thread, duplicated into a real handle the sampler thread can use.
            let ok = unsafe { DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &mut h, 0, 0, DUPLICATE_SAME_ACCESS) };
            if ok == 0 {
                return None;
            }
            let base = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
            let stop = Arc::new(AtomicBool::new(false));
            let s2 = stop.clone();
            let target = SendHandle(h);
            let thread = std::thread::spawn(move || {
                let target = target;
                let mut hist: HashMap<u64, u64> = HashMap::new();
                let mut ctx = Box::new(Context { bytes: [0; 1232] });
                while !s2.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(every_ms));
                    // SAFETY: the target thread is suspended while its context is read; the record is aligned and sized
                    // for x64, with ContextFlags set to read the control registers only.
                    unsafe {
                        if SuspendThread(target.0) == u32::MAX {
                            break;
                        }
                        ctx.bytes[0x30..0x34].copy_from_slice(&CONTEXT_CONTROL.to_le_bytes());
                        let got = GetThreadContext(target.0, &mut *ctx);
                        ResumeThread(target.0);
                        if got != 0 {
                            let rip = u64::from_le_bytes(ctx.bytes[0xf8..0x100].try_into().unwrap_or([0; 8]));
                            *hist.entry(rip).or_insert(0) += 1;
                        }
                    }
                }
                unsafe { CloseHandle(target.0) };
                hist
            });
            Some(Sampler { stop, thread: Some(thread), base })
        }

        pub fn finish(mut self) {
            self.stop.store(true, Ordering::Relaxed);
            let Some(hist) = self.thread.take().and_then(|t| t.join().ok()) else { return };
            let total: u64 = hist.values().sum();
            let mut rows: Vec<(u64, u64)> = hist.into_iter().collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1));
            let out = std::env::var("BWORLD_PCSAMPLE_OUT").unwrap_or_else(|_| "data/pcsample.txt".into());
            let text: String = rows.iter().map(|(rip, n)| format!("{n} 0x{:x}\n", rip.wrapping_sub(self.base))).collect();
            let _ = std::fs::write(&out, text);
            eprintln!("[pcsample] {total} samples, {} addresses; module base 0x{:x}; full list in {out}", rows.len(), self.base);
            for (rip, n) in rows.iter().take(20) {
                eprintln!("[pcsample] {n:>7} {:>5.1} % 0x{:x}", 100.0 * *n as f64 / total.max(1) as f64, rip.wrapping_sub(self.base));
            }
        }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod imp {
    pub struct Sampler;
    impl Sampler {
        pub fn start(_every_ms: u64) -> Option<Sampler> {
            eprintln!("[pcsample] BWORLD_PCSAMPLE is only built for Windows x64");
            None
        }
        pub fn finish(self) {}
    }
}

pub use imp::Sampler;

/// Start the sampler when `BWORLD_PCSAMPLE` names an interval in milliseconds.
pub fn from_env() -> Option<Sampler> {
    let ms: u64 = std::env::var("BWORLD_PCSAMPLE").ok()?.parse().ok()?;
    Sampler::start(ms.max(1))
}
