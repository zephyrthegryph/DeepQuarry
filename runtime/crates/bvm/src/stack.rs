//! Native stacks for fibers (aot-9 spike, `runtime/docs/aot.md` "Native bodies"): a DM fiber that runs compiled bodies can
//! sleep from inside them only if its whole native call chain can be put aside and taken up again. Each such fiber runs on a
//! stack of its own; a sleep switches back to the scheduler's stack and a wake switches in again.
//!
//! The interface is four operations, so another platform can supply its own: [`Coroutine::new`] (take a stack from the pool and
//! give it the body), [`Coroutine::resume`] (switch in until the body yields or ends), [`Suspend::suspend`] (from inside the
//! body, switch out to whoever resumed it) and drop (an unfinished body is resumed with a cancel so it unwinds, then its stack
//! goes back to the pool). On Windows it is the OS fiber API (`CreateFiberEx`, `SwitchToFiber`, `DeleteFiber`), which keeps the
//! thread's stack bounds, guard pages and SEH unwinding right without hand-written context switches.
//!
//! A pooled stack is a fiber whose start routine loops: it waits for a job, runs it, reports the end and waits again, so taking
//! a stack from the pool costs a `Vec::pop` and the first switch, not a `CreateFiberEx`.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;

/// How a resumed body came back.
#[derive(Debug, PartialEq, Eq)]
pub enum State {
    /// It called [`Suspend::suspend`]: resume it again to go on.
    Suspended,
    /// It returned.
    Done,
}

/// Why [`Suspend::suspend`] returned: go on, or unwind (the coroutine is being dropped unfinished).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Wake {
    Go,
    Cancel,
}

type Job = Box<dyn FnOnce(&Suspend)>;

/// What one pooled stack and its resumer share.
struct Slot {
    fiber: *mut c_void,
    /// The fiber that switched in last (the one to switch back to).
    back: Cell<*mut c_void>,
    job: RefCell<Option<Job>>,
    done: Cell<bool>,
    wake: Cell<Wake>,
    /// A panic in the body, carried to the resumer's stack and raised there.
    panic: RefCell<Option<Box<dyn std::any::Any + Send>>>,
}

/// The handle a body uses to suspend itself.
pub struct Suspend {
    slot: *const Slot,
}

impl Suspend {
    /// Switch back to whoever resumed this body; returns when it is resumed (or dropped: [`Wake::Cancel`], unwind and return).
    pub fn suspend(&self) -> Wake {
        // SAFETY: the slot outlives the body that runs on it (it is freed only after the body ends).
        let slot = unsafe { &*self.slot };
        imp::switch(slot.back.get());
        slot.wake.get()
    }
}

/// A body on a stack of its own.
pub struct Coroutine {
    slot: Option<Box<Slot>>,
}

/// A stack is being cancelled now ([`Coroutine`]'s drop): code unwinding on it must not touch what its body pointed at (the
/// owner may be going away).
pub fn cancelling() -> bool {
    CANCELLING.with(|c| c.get())
}

thread_local! {
    static CANCELLING: Cell<bool> = const { Cell::new(false) };
    static POOL: RefCell<Vec<Box<Slot>>> = const { RefCell::new(Vec::new()) };
}

/// Reserved size of each stack (address space; committed on touch): the VM's depth limit (200 DM frames) times the largest native
/// frame a body may need, nested synchronous calls (`call_sync`) included, with room. At most a handful are live at once.
pub const STACK_RESERVE: usize = 8 << 20;
/// Committed at creation; the rest is committed on touch behind the guard page.
pub const STACK_COMMIT: usize = 64 << 10;

extern "system" fn start(p: *mut c_void) {
    // SAFETY: `p` is the slot this fiber was created for; the slot lives as long as the fiber.
    let slot = unsafe { &*(p as *const Slot) };
    loop {
        let job = slot.job.borrow_mut().take();
        if let Some(job) = job {
            let s = Suspend { slot };
            // A panic must not cross the fiber boundary: it would unwind into the OS start routine.
            if let Err(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&s))) {
                *slot.panic.borrow_mut() = Some(p);
            }
        }
        slot.done.set(true);
        imp::switch(slot.back.get());
    }
}

impl Coroutine {
    /// Take a stack (from the pool, or a new one) and give it `body`. Nothing runs until [`Self::resume`].
    pub fn new(body: impl FnOnce(&Suspend) + 'static) -> Coroutine {
        let slot = POOL.with(|p| p.borrow_mut().pop()).unwrap_or_else(|| {
            let mut s = Box::new(Slot {
                fiber: std::ptr::null_mut(),
                back: Cell::new(std::ptr::null_mut()),
                job: RefCell::new(None),
                done: Cell::new(false),
                wake: Cell::new(Wake::Go),
                panic: RefCell::new(None),
            });
            s.fiber = imp::create(start, &*s as *const Slot as *mut c_void);
            s
        });
        slot.done.set(false);
        slot.wake.set(Wake::Go);
        *slot.job.borrow_mut() = Some(Box::new(body));
        Coroutine { slot: Some(slot) }
    }

    /// Switch in until the body suspends or ends.
    pub fn resume(&mut self) -> State {
        self.switch_in(Wake::Go)
    }

    fn switch_in(&mut self, wake: Wake) -> State {
        let slot = self.slot.as_ref().expect("resume after the end");
        if slot.done.get() {
            return State::Done;
        }
        slot.wake.set(wake);
        let me = imp::current();
        slot.back.set(me);
        imp::switch(slot.fiber);
        imp::set_current(me);
        if let Some(p) = slot.panic.borrow_mut().take() {
            std::panic::resume_unwind(p);
        }
        if slot.done.get() {
            State::Done
        } else {
            State::Suspended
        }
    }

    pub fn is_done(&self) -> bool {
        self.slot.as_ref().is_none_or(|s| s.done.get())
    }
}

impl Drop for Coroutine {
    fn drop(&mut self) {
        // An unfinished body is resumed with a cancel until it ends: its `suspend` returns `Wake::Cancel` and it unwinds, so
        // the values its frames hold are dropped on its own stack.
        let was = CANCELLING.with(|c| c.replace(true));
        while !self.is_done() {
            if self.switch_in(Wake::Cancel) == State::Done {
                break;
            }
        }
        CANCELLING.with(|c| c.set(was));
        if let Some(slot) = self.slot.take() {
            POOL.with(|p| p.borrow_mut().push(slot));
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::cell::Cell;
    use std::ffi::c_void;

    type Start = extern "system" fn(*mut c_void);

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ConvertThreadToFiber(p: *mut c_void) -> *mut c_void;
        fn CreateFiberEx(commit: usize, reserve: usize, flags: u32, start: Start, p: *mut c_void) -> *mut c_void;
        fn SwitchToFiber(f: *mut c_void);
    }

    thread_local! {
        /// The fiber this thread runs as (the thread converted once), or the pooled fiber running now.
        static CURRENT: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
        static THREAD_FIBER: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
    }

    fn thread_fiber() -> *mut c_void {
        THREAD_FIBER.with(|t| {
            if t.get().is_null() {
                // SAFETY: converting the calling thread once; the handle stays valid for the thread's life.
                let f = unsafe { ConvertThreadToFiber(std::ptr::null_mut()) };
                assert!(!f.is_null(), "ConvertThreadToFiber failed");
                t.set(f);
            }
            t.get()
        })
    }

    pub fn current() -> *mut c_void {
        CURRENT.with(|c| {
            if c.get().is_null() {
                c.set(thread_fiber());
            }
            c.get()
        })
    }

    pub fn create(start: Start, p: *mut c_void) -> *mut c_void {
        thread_fiber();
        // FIBER_FLAG_FLOAT_SWITCH (1): keep the floating-point state per fiber.
        // SAFETY: `start` and `p` stay valid for the fiber's life (the slot owns it).
        let f = unsafe { CreateFiberEx(super::STACK_COMMIT, super::STACK_RESERVE, 1, start, p) };
        assert!(!f.is_null(), "CreateFiberEx failed");
        f
    }

    /// After a switch back: the fiber running now is the one that switched out.
    pub fn set_current(f: *mut c_void) {
        CURRENT.with(|c| c.set(f));
    }

    pub fn switch(to: *mut c_void) {
        CURRENT.with(|c| c.set(to));
        // SAFETY: `to` is a live fiber of this thread (the thread's own or a pooled one).
        unsafe { SwitchToFiber(to) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn suspend_resume_and_cancel() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let mut c = Coroutine::new(move |s| {
            l.borrow_mut().push(1);
            assert_eq!(s.suspend(), Wake::Go);
            l.borrow_mut().push(2);
            if s.suspend() == Wake::Cancel {
                l.borrow_mut().push(99);
                return;
            }
            l.borrow_mut().push(3);
        });
        assert_eq!(c.resume(), State::Suspended);
        assert_eq!(c.resume(), State::Suspended);
        drop(c);
        assert_eq!(*log.borrow(), vec![1, 2, 99]);
    }

    /// `cargo test -p rustydream-bvm --profile lane stack_costs -- --ignored --nocapture`: switch and acquire costs.
    #[test]
    #[ignore]
    fn stack_costs() {
        let n = 1_000_000u32;
        let mut c = Coroutine::new(move |s| {
            for _ in 0..n {
                if s.suspend() == Wake::Cancel {
                    return;
                }
            }
        });
        let t = std::time::Instant::now();
        for _ in 0..n {
            c.resume();
        }
        let rt = t.elapsed().as_nanos() as f64 / n as f64;
        drop(c);
        // Warm the pool, then acquire + run-to-end + release.
        let m = 200_000u32;
        let t = std::time::Instant::now();
        for _ in 0..m {
            let mut c = Coroutine::new(|_| {});
            c.resume();
        }
        let acq = t.elapsed().as_nanos() as f64 / m as f64;
        let k = 2000;
        let t = std::time::Instant::now();
        let mut held = Vec::new();
        for _ in 0..k {
            let mut c = Coroutine::new(|s| {
                s.suspend();
            });
            c.resume();
            held.push(c);
        }
        let fresh = t.elapsed().as_nanos() as f64 / k as f64;
        drop(held);
        println!("stack_costs: resume+suspend round trip {rt:.1} ns; pooled acquire+run+release {acq:.1} ns; new stack (CreateFiberEx, first switch) {fresh:.0} ns");
    }
}
