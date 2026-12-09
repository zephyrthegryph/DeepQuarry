//! Sampled call stacks for the boot profile (`BVM_PROFILE=1` with `BVM_PROFILE_STACKS=<dir>`; `runtime/docs/boot_profile.md`).
//!
//! The profiling loop times one instruction in 64 ([`crate::Vm`]'s `step_profiled`). With stacks on, each timed instruction is
//! also charged to its whole call stack: the procs of the running fiber, outermost first, with the procs of every fiber below
//! a synchronous nested call ([`crate::Vm::call_sync`]: `new` run by a built-in, a native calling DM) in front of them, and
//! a leaf naming what ran (the opcode, and whether its decoded form or the generic path ran it). From one table the
//! analysis reads self time (the innermost proc), total time (every distinct proc on the stack), built-in time (the leaf) and
//! the type of the atom being set up (the outermost frame whose `src` is an atom).
//!
//! The time charged to an instruction excludes the nested calls it made: a nested run is timed apart ([`StackProf::nested_ns`])
//! and its own instructions are sampled with their own stacks, so `new` is charged its own work and `New()` its own.
//! Host-class opcodes are also timed on every run, not one in 64 ([`StackProf::host_exact`]), so a rare built-in (a Verdigris
//! bind) has an exact total.
//!
//! Nothing here changes what the interpreter does; every entry point is behind the profile flag.

use std::collections::HashMap;

use rustydream_image::TypeId;

use crate::fxhash::FxHashMap;

/// A leaf pseudo-frame: `LEAF | opcode` for an instruction run by the generic path (`exec`), `LEAF_FAST | opcode` for one run
/// by its decoded form (`fastcode.rs`).
pub const LEAF: u32 = 0x8000_0000;
pub const LEAF_FAST: u32 = 0xC000_0000;
/// Separates nested fibers in a stack key (the frames after it ran inside a synchronous nested call).
pub const NEST: u32 = 0x4000_0000;
/// No atom on the stack.
pub const NO_TYPE: u32 = u32::MAX;

/// The sampled stacks of one profile window and the exact host-class opcode times.
#[derive(Default)]
pub struct StackProf {
    /// Where the windows are written (`BVM_PROFILE_STACKS`).
    pub dir: String,
    /// `/atom`, found on first use: the stack's atom is the outermost `src` that descends from it.
    pub atom_root: Option<Option<TypeId>>,
    /// Procs of the fibers below the running one (outermost first, [`NEST`] after each fiber), while a nested call runs.
    pub outer: Vec<u32>,
    /// Per entry of [`StackProf::outer_marks`]: the length of `outer` before the fiber was pushed, and the atom type found so far.
    pub outer_marks: Vec<(usize, u32)>,
    /// Stack key (procs and leaf, then the atom type as the last element) -> (estimated ns, samples).
    pub stacks: FxHashMap<Box<[u32]>, (u64, u64)>,
    /// Wall time of the outermost synchronous nested calls in progress, added when each returns: an instruction's own time is
    /// its elapsed time less what this grew by while it ran.
    pub nested_ns: u64,
    /// Every host-class opcode run, timed: opcode -> (own ns, calls, ns including nested DM calls).
    pub host_exact: Vec<(u64, u64, u64)>,
    /// Instructions the generic path ran, by opcode (every run counted): which opcodes leave the decoded forms.
    pub generic_runs: HashMap<u32, u64>,
    /// Reused key buffer.
    pub scratch: Vec<u32>,
    /// Windows written so far (file name prefix).
    pub windows: u32,
    /// What an empty timed interval reads (median at start, ns): taken off every timed instruction's own time before it is
    /// charged, so a cheap instruction is not charged the timer.
    pub timer_ns: u64,
    /// Calls by proc at the last window (`Counters::proc_calls` is cumulative; a window writes the difference).
    pub last_calls: HashMap<u32, u64>,
}

impl StackProf {
    /// On when `BVM_PROFILE_STACKS=<dir>` is set (the caller also checks `BVM_PROFILE`).
    pub fn from_env() -> Option<Box<StackProf>> {
        let dir = std::env::var("BVM_PROFILE_STACKS")
            .ok()
            .filter(|d| !d.is_empty())?;
        let _ = std::fs::create_dir_all(&dir);
        let timer_ns = calibrate_timer();
        eprintln!("[profile] boot profile stacks to {dir}; an empty timed interval reads {timer_ns} ns (taken off each timed instruction)");
        Some(Box::new(StackProf {
            dir,
            timer_ns,
            ..Default::default()
        }))
    }

    /// Drop what was sampled since the last window (`PROFILE_CLEAR`): the next window starts here. `calls` is the cumulative
    /// call count by proc, so the next window's calls are counted from now.
    pub fn clear_window(&mut self, calls: &HashMap<u32, u64>) {
        self.stacks.clear();
        self.host_exact.clear();
        self.generic_runs.clear();
        self.last_calls = calls.clone();
    }

    /// Note a host-class opcode's run.
    #[inline]
    pub fn note_host(&mut self, op: usize, own: u64, all: u64) {
        if op >= self.host_exact.len() {
            self.host_exact.resize(op + 1, (0, 0, 0));
        }
        let e = &mut self.host_exact[op];
        e.0 += own.saturating_sub(self.timer_ns);
        e.1 += 1;
        e.2 += all.saturating_sub(self.timer_ns);
    }

    /// Charge `ns` (already scaled to an estimate) to the key in `scratch`.
    #[inline]
    pub fn charge_scratch(&mut self, ns: u64) {
        if let Some(e) = self.stacks.get_mut(&self.scratch[..]) {
            e.0 += ns;
            e.1 += 1;
        } else {
            self.stacks
                .insert(self.scratch.clone().into_boxed_slice(), (ns, 1));
        }
    }

    /// Take the window's stacks and exact host times (the counters start again at zero).
    pub fn take_window(
        &mut self,
    ) -> (
        FxHashMap<Box<[u32]>, (u64, u64)>,
        Vec<(u64, u64, u64)>,
        HashMap<u32, u64>,
    ) {
        self.windows += 1;
        (
            std::mem::take(&mut self.stacks),
            std::mem::take(&mut self.host_exact),
            std::mem::take(&mut self.generic_runs),
        )
    }
}

impl crate::Vm {
    /// `/atom`'s type, looked up once.
    fn sp_atom_root(&mut self) -> Option<TypeId> {
        if let Some(r) = self.stackprof.as_ref().and_then(|s| s.atom_root) {
            return r;
        }
        let r = self.type_by_path(b"/atom");
        if let Some(s) = self.stackprof.as_mut() {
            s.atom_root = Some(r);
        }
        r
    }

    /// The type of the outermost frame of `fib` whose `src` is an atom, or [`NO_TYPE`].
    fn sp_fiber_atom<H: crate::Host>(
        &self,
        host: &H,
        fib: &crate::Fiber,
        root: Option<TypeId>,
    ) -> u32 {
        let Some(root) = root else { return NO_TYPE };
        for f in &fib.frames {
            if let crate::Value::Obj(o) = &f.src {
                if let Some(t) = host.type_of(*o) {
                    if self.is_subtype(t, root) {
                        return t.0;
                    }
                }
            }
        }
        NO_TYPE
    }

    /// Before an instruction the generic path runs (it may start a nested call): note the running fiber's procs.
    pub(crate) fn sp_push_outer<H: crate::Host>(&mut self, host: &H, fib: &crate::Fiber) {
        let root = self.sp_atom_root();
        let known = self
            .stackprof
            .as_ref()
            .and_then(|s| s.outer_marks.last().map(|m| m.1))
            .unwrap_or(NO_TYPE);
        let atom = if known != NO_TYPE {
            known
        } else {
            self.sp_fiber_atom(host, fib, root)
        };
        let Some(sp) = self.stackprof.as_mut() else {
            return;
        };
        let len = sp.outer.len();
        sp.outer.extend(fib.frames.iter().map(|f| f.proc.0));
        sp.outer.push(NEST);
        sp.outer_marks.push((len, atom));
    }

    /// After that instruction.
    pub(crate) fn sp_pop_outer(&mut self) {
        let Some(sp) = self.stackprof.as_mut() else {
            return;
        };
        if let Some((len, _)) = sp.outer_marks.pop() {
            sp.outer.truncate(len);
        }
    }

    /// Charge a timed instruction's own time (estimated: ns x 64) to its stack.
    pub(crate) fn sp_sample<H: crate::Host>(
        &mut self,
        host: &H,
        fib: &crate::Fiber,
        leaf: u32,
        ns: u64,
    ) {
        let root = self.sp_atom_root();
        let known = self
            .stackprof
            .as_ref()
            .and_then(|s| s.outer_marks.last().map(|m| m.1))
            .unwrap_or(NO_TYPE);
        let atom = if known != NO_TYPE {
            known
        } else {
            self.sp_fiber_atom(host, fib, root)
        };
        let Some(mut sp) = self.stackprof.take() else {
            return;
        };
        let mut key = std::mem::take(&mut sp.scratch);
        key.clear();
        key.extend_from_slice(&sp.outer);
        key.extend(fib.frames.iter().map(|f| f.proc.0));
        key.push(leaf);
        key.push(atom);
        sp.scratch = key;
        let ns = ns.saturating_sub(sp.timer_ns);
        sp.charge_scratch(ns * 64);
        self.stackprof = Some(sp);
    }
}

/// Whether a decoded instruction can start a synchronous nested call (anything that may reach `exec`, a host write with side
/// effects or a call): the stack below is noted first. The forms that only move values, branch or count cannot.
#[inline]
pub(crate) fn may_nest(f: crate::fastcode::Fast) -> bool {
    use crate::fastcode::Fast::*;
    !matches!(
        f,
        Nop | Line
            | SetArg(_)
            | GetDot
            | SetDot
            | GetSrc
            | GetGlobal(_)
            | GetLocal(_)
            | GetArg(_)
            | SetLocal(_)
            | PushNum(_)
            | Jmp(_)
            | JmpBack(_)
            | Jnz(_)
            | Jz(_)
            | Test
            | PushNull
            | PushStr(_)
            | Not
            | IsNull
            | JmpOr(_)
            | JmpAnd(_)
            | Pop
            | PopN(_)
            | IsType
            | IncLocal { .. }
            | AugLocal { .. }
            | Check2
            | ForRangeLocal { .. }
    )
}

/// What an empty timed interval reads (`Instant::now()` then `elapsed()` with nothing between), median of 100 001 in ns: the
/// bias every timed instruction carries (about one clock read), not the cost of the pair (two reads).
fn calibrate_timer() -> u64 {
    let mut v: Vec<u64> = (0..100_001)
        .map(|_| {
            let t = std::time::Instant::now();
            t.elapsed().as_nanos() as u64
        })
        .collect();
    v.sort_unstable();
    v[50_000]
}
